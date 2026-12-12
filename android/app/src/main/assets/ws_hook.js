(function () {
  const bridge = window.XMahjongBridge;
  const NativeWebSocket = window.WebSocket;
  if (window !== window.top || window.__XMH_WS_HOOKED__ ||
      !bridge || typeof bridge.postMessage !== 'function' || !NativeWebSocket) return;
  window.__XMH_WS_HOOKED__ = true;

  const maxFrameBytes = 2 * 1024 * 1024;
  let pendingFrames = 0;
  const maxPendingFrames = 24;
  let nextWsId = 1;

  function bytesToBase64(uint8) {
    let binary = '';
    const chunk = 0x8000;
    for (let i = 0; i < uint8.length; i += chunk) {
      binary += String.fromCharCode.apply(null, uint8.subarray(i, i + chunk));
    }
    return btoa(binary);
  }

  // Blob reads are asynchronous. Queue subsequent messages on this socket only,
  // so a response cannot overtake its request or block a different connection.
  function socketForwarder(wsId) {
    let tail = null;

    function send(direction, data) {
      try {
        bridge.postMessage(wsId + ':' + direction + data);
      } catch (_) {
        // The WebView may already have detached the listener.
      }
    }

    return function forward(direction, payload) {
      try {
        const blob = typeof Blob !== 'undefined' && payload instanceof Blob;
        if ((tail || blob) && pendingFrames >= maxPendingFrames) return;
        let data;
        if (blob) {
          if (payload.size > maxFrameBytes) return;
        } else if (typeof payload === 'string') {
          if (payload.length > maxFrameBytes) return;
          data = 't' + payload;
        } else {
          if (!(payload instanceof ArrayBuffer || ArrayBuffer.isView(payload)) ||
              payload.byteLength > maxFrameBytes) return;
          const view = payload instanceof ArrayBuffer ? new Uint8Array(payload)
            : new Uint8Array(payload.buffer, payload.byteOffset, payload.byteLength);
          // Snapshot mutable views before returning to the caller.
          data = 'b' + bytesToBase64(view);
        }
        if (!tail && !blob) return send(direction, data);

        pendingFrames++;
        const job = (tail || Promise.resolve()).then(async () => {
          if (blob) data = 'b' + bytesToBase64(new Uint8Array(await payload.arrayBuffer()));
          send(direction, data);
        }).catch(() => {}).finally(() => {
          pendingFrames--;
          if (tail === job) tail = null;
        });
        tail = job;
      } catch (_) {
        // Observation must never change the original socket's behavior.
      }
    };
  }

  function HookedWebSocket(url, protocols) {
    const forward = socketForwarder(nextWsId++);
    const ws =
      protocols !== undefined
        ? new NativeWebSocket(url, protocols)
        : new NativeWebSocket(url);

    const origSend = ws.send.bind(ws);

    ws.send = function (data) {
      const sent = origSend(data);
      if (ws.readyState === NativeWebSocket.OPEN) forward(0, data);
      return sent;
    };

    ws.addEventListener('message', function (event) {
      forward(1, event.data);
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
