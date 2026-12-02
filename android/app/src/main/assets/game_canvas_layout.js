(() => {
    if (window.__akagiCanvasLayout) return;
    window.__akagiCanvasLayout = 'waiting-for-unity';

    const deadline = Date.now() + 60000;
    const timer = window.setInterval(repair, 250);
    let resizeRequested = false;

    function repair() {
        if (Date.now() >= deadline) {
            window.clearInterval(timer);
            window.__akagiCanvasLayout = 'timed-out';
            return;
        }
        if (!window.unityInstance || document.hidden) return;

        const container = document.getElementById('unity-container');
        const canvas = document.getElementById('unity-canvas');
        const width = window.innerWidth;
        const height = window.innerHeight;
        if (!container || !canvas || !container.contains(canvas) ||
                width <= 0 || height <= 0 || width < height) return;

        if (isVisible(container, canvas, width, height)) {
            window.clearInterval(timer);
            window.__akagiCanvasLayout = resizeRequested ? 'site-resize' : 'site-layout';
            return;
        }

        if (!resizeRequested) {
            // Let the game's own orientation handler restore its layout before applying a fallback.
            resizeRequested = true;
            window.__akagiCanvasLayout = 'resize-requested';
            window.dispatchEvent(new Event('resize'));
            return;
        }

        window.clearInterval(timer);
        const sheet = document.createElement('style');
        sheet.textContent = `
            #unity-container {
                position: fixed !important;
                inset: 0 !important;
                width: 100vw !important;
                height: 100vh !important;
                margin: 0 !important;
                display: flex !important;
                justify-content: center !important;
                align-items: center !important;
                transform: none !important;
                visibility: visible !important;
                opacity: 1 !important;
            }
            #unity-container #unity-canvas {
                position: static !important;
                display: block !important;
                width: min(100vw, 177.7778vh) !important;
                height: min(100vh, 56.25vw) !important;
                transform: none !important;
                visibility: visible !important;
                opacity: 1 !important;
            }
        `;
        document.head.appendChild(sheet);

        if (canvas.width === 0 || canvas.height === 0) {
            // Match the game's default mobile backing-buffer size.
            canvas.width = 1920;
            canvas.height = 1080;
        }
        window.__akagiCanvasLayout = isVisible(container, canvas, width, height)
            ? 'fullscreen-fallback' : 'fallback-still-hidden';
    }

    function isVisible(container, canvas, width, height) {
        const bounds = canvas.getBoundingClientRect();
        const box = container.getBoundingClientRect();
        const style = getComputedStyle(canvas);
        const parentStyle = getComputedStyle(container);
        return canvas.width > 0 && canvas.height > 0 &&
            bounds.width > 0 && bounds.height > 0 && box.width > 0 && box.height > 0 &&
            Math.min(bounds.right, box.right, width) > Math.max(bounds.left, box.left, 0) &&
            Math.min(bounds.bottom, box.bottom, height) > Math.max(bounds.top, box.top, 0) &&
            style.visibility === 'visible' && style.opacity !== '0' &&
            parentStyle.visibility === 'visible' && parentStyle.opacity !== '0';
    }
})();
