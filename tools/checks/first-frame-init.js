// For tools/checks/first-frame.json (tools/browser-check.mjs --init): notes when the app says
// its first frame is drawn (the web template's rustryx:first-frame event, which
// rustryx_primitives::web_start::announce_first_frame dispatches), in window.__firstFrame. The
// page's own "interactive" mark also comes, a moment later, from an app that never says so.
addEventListener('rustryx:first-frame', () => { window.__firstFrame = performance.now(); }, { once: true });
// How often this tab loaded the page, and which graphics device the browser lost (fork patch
// R72's gpui:graphics-lost event): a page that loses WebGPU after its first frame reloads onto
// WebGL2, and loads twice (tools/checks/graphics-lost.json).
try {
  sessionStorage.setItem('rustryx:loads', String(Number(sessionStorage.getItem('rustryx:loads') || 0) + 1));
} catch {}
addEventListener('gpui:graphics-lost', (event) => {
  try {
    sessionStorage.setItem('rustryx:lost', String(event.detail));
  } catch {}
});
