(function () {
  const bridge = window.AkagiBridge;
  const NativeWebSocket = window.WebSocket;
  if (window !== window.top || window.__AKAGI_WS_HOOKED__ ||
      !bridge || typeof bridge.postMessage !== 'function' || !NativeWebSocket) return;
  window.__AKAGI_WS_HOOKED__ = true;

  const maxFrameBytes = 2 * 1024 * 1024;
  let pendingBlobs = 0;

  function forwardBinary(direction, bytes) {
    if (bytes.byteLength <= maxFrameBytes) {
      bridge.postMessage(direction + 'b' + bytesToBase64(bytes));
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

  function forwardFrame(direction, payload) {
    try {
      if (typeof payload === 'string') {
        if (payload.length <= maxFrameBytes) bridge.postMessage(direction + 't' + payload);
      } else if (payload instanceof ArrayBuffer) {
        forwardBinary(direction, new Uint8Array(payload));
      } else if (ArrayBuffer.isView(payload)) {
        const view = new Uint8Array(payload.buffer, payload.byteOffset, payload.byteLength);
        forwardBinary(direction, view);
      } else if (typeof Blob !== 'undefined' && payload instanceof Blob) {
        if (payload.size > maxFrameBytes || pendingBlobs >= 24) return;
        pendingBlobs++;
        payload.arrayBuffer()
          .then(buffer => forwardBinary(direction, new Uint8Array(buffer)))
          .catch(() => {})
          .finally(() => { pendingBlobs--; });
      }
    } catch (_) {
      // Never interfere with the game's WebSocket execution.
    }
  }

  function HookedWebSocket(url, protocols) {
    const ws =
      protocols !== undefined
        ? new NativeWebSocket(url, protocols)
        : new NativeWebSocket(url);

    const origSend = ws.send.bind(ws);
    ws.send = function (data) {
      forwardFrame(0, data);
      return origSend(data);
    };

    ws.addEventListener('message', function (event) {
      forwardFrame(1, event.data);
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
