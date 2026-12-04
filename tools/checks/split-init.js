// For tools/checks/split-*.json (tools/browser-check.mjs --init): counts the fetches of a
// split build's lazy parts (<module>.<part>.wasm, not the main <module>_bg.wasm) by part, in
// window.__partFetches.
(() => {
  const original = window.fetch;
  window.__partFetches = {};
  window.fetch = function (input) {
    const url = String(input && input.url ? input.url : input);
    const part = /\.([A-Za-z0-9_-]+)\.wasm(?:$|\?)/.exec(url);
    if (part) window.__partFetches[part[1]] = (window.__partFetches[part[1]] || 0) + 1;
    return original.apply(this, arguments);
  };
})();
