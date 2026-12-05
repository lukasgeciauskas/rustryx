// For tools/checks/first-frame.json (tools/browser-check.mjs --init): notes when the app says
// its first frame is drawn (the web template's rustryx:first-frame event, which
// rustryx_primitives::web_start::announce_first_frame dispatches), in window.__firstFrame. The
// page's own "interactive" mark also comes, a moment later, from an app that never says so.
addEventListener('rustryx:first-frame', () => { window.__firstFrame = performance.now(); }, { once: true });
