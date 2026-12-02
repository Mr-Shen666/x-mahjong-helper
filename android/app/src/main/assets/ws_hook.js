(function () {
  if (window.__AKAGI_WS_HOOKED__) return;
  window.__AKAGI_WS_HOOKED__ = true;

  const NativeWebSocket = window.WebSocket;
  if (!NativeWebSocket) return;

  function bytesToBase64(uint8) {
    let binary = '';
    const chunk = 0x8000;
    for (let i = 0; i < uint8.length; i += chunk) {
      binary += String.fromCharCode.apply(null, uint8.subarray(i, i + chunk));
    }
    return btoa(binary);
  }

  function forwardFrame(direction, payload) {
    const bridge = window.AkagiBridge;
    if (!bridge) return;
    try {
      if (typeof payload === 'string') {
        bridge.onTextFrame(direction, payload);
      } else if (payload instanceof ArrayBuffer) {
        bridge.onBinaryFrame(direction, bytesToBase64(new Uint8Array(payload)));
      } else if (ArrayBuffer.isView(payload)) {
        const view = new Uint8Array(payload.buffer, payload.byteOffset, payload.byteLength);
        bridge.onBinaryFrame(direction, bytesToBase64(view));
      } else if (typeof Blob !== 'undefined' && payload instanceof Blob) {
        const reader = new FileReader();
        reader.onload = function () {
          if (reader.result instanceof ArrayBuffer) {
            try {
              bridge.onBinaryFrame(direction, bytesToBase64(new Uint8Array(reader.result)));
            } catch (_) {}
          }
        };
        reader.readAsArrayBuffer(payload);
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
