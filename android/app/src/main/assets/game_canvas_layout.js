(() => {
    if (window.__akagiCanvasLayout) return;
    window.__akagiCanvasLayout = 'waiting-for-canvas';

    const deadline = Date.now() + 60000;
    const timer = window.setInterval(repair, 250);
    let resizeRequested = false;
    let inlineAttempts = 0;

    function findCanvas() {
        const moduleCanvas = window.unityInstance?.Module?.canvas;
        if (moduleCanvas?.tagName === 'CANVAS' && moduleCanvas.isConnected) {
            return moduleCanvas;
        }
        return (
            document.getElementById('unity-canvas') ||
            document.getElementById('layaCanvas') ||
            document.querySelector('canvas')
        );
    }

    function repair() {
        if (Date.now() >= deadline) {
            window.clearInterval(timer);
            if (window.__akagiCanvasLayout !== 'inline-still-hidden') {
                window.__akagiCanvasLayout = 'timed-out';
            }
            return;
        }
        if (document.hidden) return;

        const canvas = findCanvas();
        const container = canvas?.closest('#unity-container') || canvas?.parentElement;
        const width = window.innerWidth;
        const height = window.innerHeight;
        if (!container || !canvas || width <= 0 || height <= 0 || width < height) return;

        if (isVisible(container, canvas, width, height)) {
            finish(inlineAttempts ? 'inline-layout' : resizeRequested ? 'site-resize' : 'site-layout');
            return;
        }

        if (!resizeRequested) {
            // Give the game's own resize handler a chance to restore its layout first.
            resizeRequested = true;
            window.__akagiCanvasLayout = 'resize-requested';
            window.dispatchEvent(new Event('resize'));
            return;
        }

        inlineAttempts++;
        applyLandscapeLayout(container, canvas, width, height);
        if (isVisible(container, canvas, width, height)) {
            finish('inline-layout');
        } else {
            window.__akagiCanvasLayout = 'inline-still-hidden';
            if (inlineAttempts >= 4) window.clearInterval(timer);
        }

        function finish(status) {
            window.clearInterval(timer);
            window.__akagiCanvasLayout = status;
            if (inlineAttempts > 0) {
                window.addEventListener('resize', () => {
                    clearTimeout(window.__akagiCanvasResizeTimer);
                    window.__akagiCanvasResizeTimer = setTimeout(() => {
                        if (canvas.isConnected && window.innerWidth > 0 && window.innerHeight > 0) {
                            applyLandscapeLayout(container, canvas, window.innerWidth, window.innerHeight);
                        }
                    }, 150);
                });
            }
        }
    }

    function applyLandscapeLayout(container, canvas, viewportWidth, viewportHeight) {
        // Ensure no ancestor hides the game container with display:none or content-visibility:hidden.
        for (let parent = container.parentElement; parent; parent = parent.parentElement) {
            const style = getComputedStyle(parent);
            if (style.display === 'none') parent.style.setProperty('display', 'block', 'important');
            if (style.contentVisibility === 'hidden') {
                parent.style.setProperty('content-visibility', 'visible', 'important');
            }
        }

        const canvasWidth = Math.max(1, Math.floor(Math.min(viewportWidth, viewportHeight * 16 / 9)));
        const canvasHeight = Math.max(1, Math.floor(Math.min(viewportHeight, canvasWidth * 9 / 16)));
        setStyles(container, {
            display: 'block', position: 'fixed', inset: '0 auto auto 0',
            width: viewportWidth + 'px', height: viewportHeight + 'px',
            'min-width': '0', 'min-height': '0', 'max-width': 'none', 'max-height': 'none',
            margin: '0', padding: '0', 'box-sizing': 'border-box',
            transform: 'none', contain: 'none', 'content-visibility': 'visible',
            visibility: 'visible', opacity: '1'
        });
        setStyles(canvas, {
            display: 'block', position: 'absolute',
            inset: Math.floor((viewportHeight - canvasHeight) / 2) + 'px auto auto ' +
                Math.floor((viewportWidth - canvasWidth) / 2) + 'px',
            width: canvasWidth + 'px', height: canvasHeight + 'px',
            'min-width': '0', 'min-height': '0', 'max-width': 'none', 'max-height': 'none',
            margin: '0', padding: '0', 'box-sizing': 'border-box',
            transform: 'none', contain: 'none', 'content-visibility': 'visible',
            visibility: 'visible', opacity: '1'
        });

        if (canvas.width === 0 || canvas.height === 0) {
            canvas.width = 1920;
            canvas.height = 1080;
        }
    }

    function setStyles(element, properties) {
        for (const [name, value] of Object.entries(properties)) {
            element.style.setProperty(name, value, 'important');
        }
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
