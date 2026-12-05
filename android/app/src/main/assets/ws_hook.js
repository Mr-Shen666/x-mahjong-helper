(function () {
  const bridge = window.XMahjongBridge;
  const NativeWebSocket = window.WebSocket;
  if (window !== window.top || window.__XMH_WS_HOOKED__ ||
      !bridge || typeof bridge.postMessage !== 'function' || !NativeWebSocket) return;
  window.__XMH_WS_HOOKED__ = true;

  // Keep Unity WebGL's main loop ticking at ~30fps when unfocused/backgrounded
  // (e.g. Android split-screen or brief app switch) so heartbeats & match transitions stay alive.
  const origRAF = window.requestAnimationFrame ? window.requestAnimationFrame.bind(window) : null;
  const origCAF = window.cancelAnimationFrame ? window.cancelAnimationFrame.bind(window) : null;
  if (origRAF) {
    const bgTimers = Object.create(null);
    let nextBgId = -1;
    window.requestAnimationFrame = function (cb) {
      if (!document.hidden) {
        return origRAF(cb);
      }
      const id = nextBgId--;
      bgTimers[id] = window.setTimeout(function () {
        delete bgTimers[id];
        cb(performance.now());
      }, 33);
      return id;
    };
    window.cancelAnimationFrame = function (id) {
      if (id < 0) {
        if (bgTimers[id] !== undefined) {
          window.clearTimeout(bgTimers[id]);
          delete bgTimers[id];
        }
      } else if (origCAF) {
        origCAF(id);
      }
    };
  }

  const maxFrameBytes = 2 * 1024 * 1024;
  let nextWsId = 1;
  const wsRegistry = Object.create(null);

  function postBinary(wsId, direction, bytes) {
    if (bytes.byteLength <= maxFrameBytes) {
      bridge.postMessage(wsId + ':' + direction + 'b' + bytesToBase64(bytes));
    }
  }

  function bytesToBase64(uint8) {
    let binary = '';
    const chunk = 0x8000;
    for (let i = 0; i < uint8.length; i += chunk) {
      binary += String.fromCharCode.apply(null, uint8.subarray(i, i + chunk));
    }
    return btoa(binary);
  }

  function base64ToBytes(b64) {
    const bin = atob(b64);
    const out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) {
      out[i] = bin.charCodeAt(i);
    }
    return out;
  }

  function inspectLiqiHeader(entry, direction, view) {
    if (!entry || !view || view.byteLength < 4) return;
    const msgType = view[0];
    if (direction === 0 && msgType === 2) {
      const msgId = view[1] | (view[2] << 8);
      if (msgId < 0x8000 && msgId > entry.maxMsgId) {
        entry.maxMsgId = msgId;
      }
    }
    const wrapperOffset = msgType === 1 ? 1 : (msgType === 2 ? 3 : -1);
    if (wrapperOffset < 0 || view.byteLength <= wrapperOffset + 2) return;
    if (view[wrapperOffset] !== 0x0a) return;
    const nameLen = view[wrapperOffset + 1];
    if (nameLen <= 0 || nameLen >= 0x80 || wrapperOffset + 2 + nameLen > view.byteLength) return;
    let method = '';
    const limit = Math.min(nameLen, 20);
    for (let i = 0; i < limit; i++) {
      method += String.fromCharCode(view[wrapperOffset + 2 + i]);
    }
    if (method.indexOf('.lq.FastTest.') === 0) {
      entry.isGame = true;
    } else if (method.indexOf('.lq.Lobby.') === 0 || method.indexOf('.lq.Route.') === 0) {
      entry.isLobby = true;
    }
  }

  function enqueueTask(entry, fn) {
    if (!entry) {
      try { fn(); } catch (_) {}
      return;
    }
    entry.chain = entry.chain.then(fn, fn);
  }

  function forwardFrame(wsId, direction, payload) {
    try {
      const entry = wsRegistry[wsId];
      if (typeof payload === 'string') {
        if (payload.length <= maxFrameBytes) {
          enqueueTask(entry, function () {
            bridge.postMessage(wsId + ':' + direction + 't' + payload);
          });
        }
      } else if (payload instanceof ArrayBuffer) {
        const copy = new Uint8Array(payload.slice(0));
        inspectLiqiHeader(entry, direction, copy);
        enqueueTask(entry, function () {
          postBinary(wsId, direction, copy);
        });
      } else if (ArrayBuffer.isView(payload)) {
        const copy = new Uint8Array(
          payload.buffer.slice(payload.byteOffset, payload.byteOffset + payload.byteLength)
        );
        inspectLiqiHeader(entry, direction, copy);
        enqueueTask(entry, function () {
          postBinary(wsId, direction, copy);
        });
      } else if (typeof Blob !== 'undefined' && payload instanceof Blob) {
        if (payload.size > maxFrameBytes) return;
        enqueueTask(entry, function () {
          return payload.arrayBuffer().then(function (buffer) {
            const bytes = new Uint8Array(buffer);
            inspectLiqiHeader(entry, direction, bytes);
            postBinary(wsId, direction, bytes);
          }).catch(function () {});
        });
      }
    } catch (_) {
      // Never interfere with the game's WebSocket execution.
    }
  }

  function hasOpenGameSocket() {
    const ids = Object.keys(wsRegistry);
    for (let i = 0; i < ids.length; i++) {
      const cand = wsRegistry[ids[i]];
      if (cand && cand.isGame && cand.ws.readyState === NativeWebSocket.OPEN) {
        return true;
      }
    }
    return false;
  }

  window.__xmhHasOpenGameWs = hasOpenGameSocket;

  // Helper exposed to Android AutoPlayer for Unity WebGL Lobby startUnifiedMatch injection
  window.__xmhLobbyInfo = function (preferredWsId) {
    const hasOpenGameWs = hasOpenGameSocket();
    let entry = preferredWsId && wsRegistry[preferredWsId];
    if (!entry || entry.isGame || entry.ws.readyState !== NativeWebSocket.OPEN) {
      entry = null;
      const ids = Object.keys(wsRegistry);
      // Prefer the newest verified Lobby socket (handles mobile network reconnects)
      for (let i = ids.length - 1; i >= 0; i--) {
        const cand = wsRegistry[ids[i]];
        if (cand && cand.isLobby && !cand.isGame && cand.ws.readyState === NativeWebSocket.OPEN) {
          entry = cand;
          break;
        }
      }
      if (!entry) {
        for (let i = 0; i < ids.length; i++) {
          const cand = wsRegistry[ids[i]];
          if (cand && !cand.isGame && cand.ws.readyState === NativeWebSocket.OPEN) {
            entry = cand;
            break;
          }
        }
      }
    }
    const ver = typeof window.__webglProductVersion === 'string'
      ? ('web-' + window.__webglProductVersion)
      : '';
    if (!entry) return JSON.stringify({ ok: false, ver, hasOpenGameWs });
    // Use high-bit msgId range (0x8001..0xfffe) so injected requests never collide
    // with Unity's own sequential 1, 2, 3... RPC correlation IDs.
    let nextMsgId = ((entry.injectedMsgId || 0x8000) + 1) & 0xffff;
    if (nextMsgId < 0x8001 || nextMsgId === 0xffff) {
      nextMsgId = 0x8001;
    }
    entry.injectedMsgId = nextMsgId;
    return JSON.stringify({ ok: true, wsId: entry.wsId, nextMsgId, ver, hasOpenGameWs });
  };

  window.__xmhSendBinary = function (wsId, b64) {
    const entry = wsRegistry[wsId];
    if (!entry || entry.ws.readyState !== NativeWebSocket.OPEN) return 'ws_closed';
    try {
      const bytes = base64ToBytes(b64);
      entry.origSend(bytes.buffer);
      return 'sent:' + bytes.byteLength;
    } catch (e) {
      return 'err:' + e;
    }
  };

  function HookedWebSocket(url, protocols) {
    const wsId = nextWsId++;
    const ws =
      protocols !== undefined
        ? new NativeWebSocket(url, protocols)
        : new NativeWebSocket(url);

    const origSend = ws.send.bind(ws);
    const entry = {
      wsId,
      ws,
      origSend,
      maxMsgId: 0,
      injectedMsgId: 0x8000,
      isLobby: false,
      isGame: false,
      chain: Promise.resolve(),
    };
    wsRegistry[wsId] = entry;

    ws.send = function (data) {
      forwardFrame(wsId, 0, data);
      return origSend(data);
    };

    ws.addEventListener('message', function (event) {
      forwardFrame(wsId, 1, event.data);
    });

    ws.addEventListener('close', function () {
      delete wsRegistry[wsId];
      enqueueTask(entry, function () {
        try { bridge.postMessage(wsId + ':c'); } catch (_) {}
      });
    });

    return ws;
  }

  HookedWebSocket.prototype = NativeWebSocket.prototype;
  HookedWebSocket.CONNECTING = NativeWebSocket.CONNECTING;
  HookedWebSocket.OPEN = NativeWebSocket.OPEN;
  HookedWebSocket.CLOSING = NativeWebSocket.CLOSING;
  HookedWebSocket.CLOSED = NativeWebSocket.CLOSED;

  try {
    Object.defineProperty(window, 'WebSocket', {
      value: HookedWebSocket,
      writable: true,
      configurable: true,
    });
  } catch (_) {
    window.WebSocket = HookedWebSocket;
  }
})();
