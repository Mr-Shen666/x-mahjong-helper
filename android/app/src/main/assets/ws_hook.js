(function () {
  const bridge = window.XMahjongBridge;
  const NativeWebSocket = window.WebSocket;
  if (window !== window.top || window.__XMH_WS_HOOKED__ ||
      !bridge || typeof bridge.postMessage !== 'function' || !NativeWebSocket) return;
  window.__XMH_WS_HOOKED__ = true;

  const maxFrameBytes = 2 * 1024 * 1024;
  let pendingBlobs = 0;
  let nextWsId = 1;
  const wsRegistry = Object.create(null);

  function forwardBinary(wsId, direction, bytes) {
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

  function trackUplinkMsgId(wsId, payload) {
    const entry = wsRegistry[wsId];
    if (!entry) return;
    let view = null;
    if (payload instanceof ArrayBuffer) {
      view = new Uint8Array(payload);
    } else if (ArrayBuffer.isView(payload)) {
      view = new Uint8Array(payload.buffer, payload.byteOffset, payload.byteLength);
    }
    if (view && view.byteLength >= 3 && view[0] === 2) {
      const msgId = view[1] | (view[2] << 8);
      if (msgId > entry.maxMsgId) {
        entry.maxMsgId = msgId;
      }
    }
  }

  function forwardFrame(wsId, direction, payload) {
    try {
      if (direction === 0) trackUplinkMsgId(wsId, payload);
      if (typeof payload === 'string') {
        if (payload.length <= maxFrameBytes) {
          bridge.postMessage(wsId + ':' + direction + 't' + payload);
        }
      } else if (payload instanceof ArrayBuffer) {
        forwardBinary(wsId, direction, new Uint8Array(payload));
      } else if (ArrayBuffer.isView(payload)) {
        const view = new Uint8Array(payload.buffer, payload.byteOffset, payload.byteLength);
        forwardBinary(wsId, direction, view);
      } else if (typeof Blob !== 'undefined' && payload instanceof Blob) {
        if (payload.size > maxFrameBytes || pendingBlobs >= 24) return;
        pendingBlobs++;
        payload.arrayBuffer()
          .then(buffer => forwardBinary(wsId, direction, new Uint8Array(buffer)))
          .catch(() => {})
          .finally(() => { pendingBlobs--; });
      }
    } catch (_) {
      // Never interfere with the game's WebSocket execution.
    }
  }

  // Helper exposed to Android AutoPlayer for Unity WebGL Lobby matchGame injection
  window.__xmhLobbyInfo = function (preferredWsId) {
    let entry = preferredWsId && wsRegistry[preferredWsId];
    if (!entry || entry.ws.readyState !== NativeWebSocket.OPEN) {
      const ids = Object.keys(wsRegistry);
      for (let i = 0; i < ids.length; i++) {
        const cand = wsRegistry[ids[i]];
        if (cand && cand.ws.readyState === NativeWebSocket.OPEN) {
          entry = cand;
          break;
        }
      }
    }
    const ver = typeof window.__webglProductVersion === 'string'
      ? ('web-' + window.__webglProductVersion)
      : '';
    if (!entry) return JSON.stringify({ ok: false, ver });
    // Use high-bit msgId range (0x8001..0xfffe) so injected requests never collide
    // with Unity's own sequential 1, 2, 3... RPC correlation IDs.
    let nextMsgId = ((entry.injectedMsgId || 0x8000) + 1) & 0xffff;
    if (nextMsgId < 0x8001 || nextMsgId === 0xffff) {
      nextMsgId = 0x8001;
    }
    entry.injectedMsgId = nextMsgId;
    return JSON.stringify({ ok: true, wsId: entry.wsId, nextMsgId, ver });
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
    wsRegistry[wsId] = { wsId, ws, origSend, maxMsgId: 0, injectedMsgId: 0x8000 };

    ws.send = function (data) {
      forwardFrame(wsId, 0, data);
      return origSend(data);
    };

    ws.addEventListener('message', function (event) {
      forwardFrame(wsId, 1, event.data);
    });

    ws.addEventListener('close', function () {
      delete wsRegistry[wsId];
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
