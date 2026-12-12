const {test} = require('node:test');
const assert = require('node:assert/strict');
const vm = require('node:vm');
const fs = require('node:fs');
const hook = fs.readFileSync(__dirname + '/../android/app/src/main/assets/ws_hook.js', 'utf8');

function setup() {
  const log = [];
  class Socket {
    static OPEN = 1;
    readyState = 1;
    addEventListener(name, fn) { this[name] = fn; }
    send() {
      if (this.fail) throw Error('failed');
      log.push('native');
    }
  }
  const w = {WebSocket: Socket, XMahjongBridge: { postMessage: m => log.push(m) }};
  w.top = w;
  vm.runInNewContext(hook, {window:w, btoa, ArrayBuffer, Uint8Array, Blob});
  return {w, socket: new w.WebSocket(), log};
}
test('no helper API to send lobby requests', () => {
  const {w} = setup();
  assert.equal(w.__xmhSendBinary, undefined);
  assert.equal(w.__xmhSendMatch, undefined);
});
test('failed native send does not reach Rust', () => {
  const {socket, log} = setup();
  socket.fail = true;
  assert.throws(() => socket.send(Buffer.from([2,42,0])));
  assert.deepEqual(log, []);
});
test('game request and response are observed in order', () => {
  const {socket, log} = setup();
  socket.send(Buffer.from([2,42,0]));
  socket.message({data:Buffer.from([3,42,0])});
  assert.deepEqual(log, ['native', '1:0bAioA', '1:1bAyoA']);
});
test('closing socket cannot produce fake pending state', () => {
  const {socket, log} = setup();
  socket.readyState = 2;
  socket.send(Buffer.from([2,42,0]));
  assert.deepEqual(log, ['native']);
});
test('a delayed Blob preserves socket order and snapshots mutable views', async () => {
  const {w, socket, log} = setup();
  let release;
  const delayed = new Blob(['a']);
  const ready = new Promise(resolve => { release = resolve; });
  delayed.arrayBuffer = () => ready;
  socket.send(delayed);
  const frame = new Uint8Array([1, 2, 3]);
  socket.message({data:frame.subarray(1, 2)});
  frame[1] = 99;
  socket.message({data:'after'});
  new w.WebSocket().message({data:'independent'});
  assert.deepEqual(log, ['native', '2:1tindependent']);
  release(new Uint8Array([97]).buffer);
  await new Promise(setImmediate);
  assert.deepEqual(log, ['native', '2:1tindependent', '1:0bYQ==', '1:1bAg==', '1:1tafter']);
});

test('failed Blob reads release the queue and oversized payloads are ignored', async () => {
  const {socket, log} = setup();
  const broken = new Blob(['x']);
  broken.arrayBuffer = async () => { throw Error('unreadable'); };
  socket.message({data:broken});
  socket.message({data:new Uint8Array(2 * 1024 * 1024 + 1)});
  socket.message({data:'next'});
  await new Promise(setImmediate);
  socket.message({data:'immediate'});
  assert.deepEqual(log, ['1:1tnext', '1:1timmediate']);
});
