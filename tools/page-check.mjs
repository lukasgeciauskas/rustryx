// What tools/firefox-check.mjs and tools/safari-check.mjs share: scripts that run in the
// page, the probe read after a page's steps, the keys of WebDriver's input actions, and
// the screenshots' names. Node's built-ins only.

/// Runs in every page before its scripts: records what the page writes to the clipboard
/// (navigator.clipboard.writeText and write, and copy events) in window.__checkClipboard.
export function clipboardHook() {
  if (window.__checkClipboard) return;
  const copied = [];
  Object.defineProperty(window, '__checkClipboard', { value: copied, configurable: true });
  const note = (how, text) => copied.push({ how, text: String(text) });
  try {
    const clipboard = window.Clipboard && window.Clipboard.prototype;
    if (clipboard && clipboard.writeText) {
      const writeText = clipboard.writeText;
      clipboard.writeText = function (text) {
        note('writeText', text);
        return writeText.apply(this, arguments);
      };
    }
    if (clipboard && clipboard.write) {
      const write = clipboard.write;
      clipboard.write = function (items) {
        try {
          for (const item of items) {
            if (item.types && item.types.includes('text/plain')) item.getType('text/plain').then((blob) => blob.text()).then((text) => note('write', text), () => {});
          }
        } catch {}
        return write.apply(this, arguments);
      };
    }
  } catch {}
  document.addEventListener('copy', (event) => {
    setTimeout(() => {
      try {
        const text = event.clipboardData && event.clipboardData.getData('text/plain');
        if (text) note('copy-event', text);
      } catch {}
    }, 0);
  }, true);
}

/// Runs in every page before its scripts where the browser's driver reports no console
/// (Safari): console messages, uncaught errors and unhandled rejections go to
/// window.__checkLog as { level, text, type } (type "javascript" for an error).
export function consoleHook() {
  if (window.__checkLog) return;
  const entries = [];
  Object.defineProperty(window, '__checkLog', { value: entries, configurable: true });
  const push = (entry) => {
    // Bounded: an app that logs every frame keeps its errors and its last messages.
    if (entries.length >= 3000) {
      const at = entries.findIndex((e) => e.level !== 'error');
      entries.splice(at < 0 ? 0 : at, 1);
    }
    entries.push(entry);
  };
  const text = (args) => Array.from(args).map((a) => {
    try {
      if (typeof a === 'string') return a;
      if (a instanceof Error) return a.stack || a.message;
      return JSON.stringify(a);
    } catch {
      return String(a);
    }
  }).join(' ');
  for (const level of ['error', 'warn', 'info', 'log', 'debug']) {
    const original = console[level];
    if (typeof original !== 'function') continue;
    console[level] = function () {
      try { push({ level: level === 'log' ? 'info' : level, text: text(arguments) }); } catch {}
      return original.apply(this, arguments);
    };
  }
  window.addEventListener('error', (event) => {
    if (event instanceof ErrorEvent) {
      push({ level: 'error', type: 'javascript', text: (event.message || 'error') + (event.filename ? ' (' + event.filename + ':' + event.lineno + ')' : '') + (event.error && event.error.stack ? '\n' + event.error.stack : '') });
    } else if (event.target && event.target !== window) {
      // A resource that failed to load.
      push({ level: 'warn', text: 'failed to load ' + (event.target.src || event.target.href || event.target.tagName) });
    }
  }, true);
  window.addEventListener('unhandledrejection', (event) => {
    const reason = event.reason;
    push({ level: 'error', type: 'javascript', text: 'unhandled rejection: ' + ((reason && (reason.stack || reason.message)) || String(reason)) });
  });
}

/// What the page runs on and holds, read after the steps: an expression whose value (a
/// promise) is an object.
export const PROBE = '(' + async function () {
  const out = { userAgent: navigator.userAgent, webgpu: !!navigator.gpu, adapter: null, webgl: null, wasm: [], fonts: {}, fontsNotLoaded: [] };
  try {
    if (navigator.gpu) {
      const adapter = await navigator.gpu.requestAdapter();
      if (adapter) {
        const info = adapter.info || {};
        out.adapter = [info.vendor, info.architecture, info.device, info.description].filter(Boolean).join(' / ') || 'an adapter (no info)';
      } else {
        out.adapter = 'none';
      }
    }
  } catch (e) {
    out.adapter = 'error: ' + e.message;
  }
  try {
    const gl = document.createElement('canvas').getContext('webgl2');
    if (gl) {
      const ext = gl.getExtension('WEBGL_debug_renderer_info');
      out.webgl = ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
    }
  } catch {}
  out.wasm = [...new Set(performance.getEntriesByType('resource').map((e) => e.name).filter((n) => /\.wasm($|\?)/.test(n)).map((n) => n.replace(/^.*\//, '')))];
  try {
    for (const face of document.fonts) {
      out.fonts[face.status] = (out.fonts[face.status] || 0) + 1;
      if (face.status !== 'loaded') out.fontsNotLoaded.push(face.family + ' ' + face.weight + ' ' + face.status);
    }
  } catch {}
  out.interactiveMs = (performance.getEntriesByName('rustryx:interactive')[0] || {}).startTime ?? null;
  out.clipboard = window.__checkClipboard || [];
  return out;
}.toString() + ')()';

/// WebDriver's codes for named keys (input actions).
export const KEYS = {
  Enter: '\uE007', Backspace: '\uE003', Tab: '\uE004', Escape: '\uE00C', Delete: '\uE017', Home: '\uE011', End: '\uE010',
  PageUp: '\uE00E', PageDown: '\uE00F', ArrowLeft: '\uE012', ArrowUp: '\uE013', ArrowRight: '\uE014', ArrowDown: '\uE015',
  Shift: '\uE008', Control: '\uE009', Alt: '\uE00A', Meta: '\uE03D', ' ': ' ',
};

export const graphemes = (text) => [...new Intl.Segmenter(undefined, { granularity: 'grapheme' }).segment(text)].map((s) => s.segment);

/// A page's screenshot name: its index, then its path, query and fragment.
export function shotName(url, index) {
  let tail = url;
  try {
    const u = new URL(url);
    tail = (u.pathname.replace(/^\/+|\/+$/g, '') + ' ' + u.search.slice(1) + ' ' + u.hash.slice(1)).trim();
  } catch {}
  const name = tail.replace(/[^A-Za-z0-9_-]+/g, '_').replace(/^_+|_+$/g, '').slice(0, 80) || 'home';
  return index + '-' + name + '.png';
}

/// One line about a page's report, and the lines under it.
export function printReport(report, log) {
  console.log((report.ok ? 'ok   ' : 'FAIL ') + report.url + '  load ' + report.loadMs + ' ms' + (report.readyMs !== undefined ? ', ready ' + report.readyMs + ' ms' : '') +
    (report.panics.length ? ', PANIC' : '') + (report.errors.length ? ', ' + report.errors.length + ' errors' : ''));
  for (const p of report.panics) log('  panic: ' + p.split('\n')[0]);
  for (const e of report.errors.slice(0, 5)) log('  error: ' + e.split('\n')[0]);
  for (const c of report.console.filter((c) => c.level === 'error' || c.level === 'warn').slice(0, 8)) log('  ' + c.level + ': ' + c.text.split('\n')[0].slice(0, 300));
  for (const n of report.notes) log('  note: ' + n);
  if (report.probeError) log('  probe: ' + report.probeError);
  log('  renderer: ' + (report.adapter && report.adapter !== 'none' ? 'WebGPU (' + report.adapter + ')' : 'no WebGPU adapter') + '; WebGL2: ' + (report.webgl ?? 'none') + '; modules: ' + (report.wasm ?? []).join(', '));
  log('  fonts: ' + JSON.stringify(report.fonts ?? {}) + (report.fontsNotLoaded?.length ? ', not loaded: ' + report.fontsNotLoaded.join('; ') : ''));
  if (report.clipboard?.length) log('  clipboard: ' + report.clipboard.map((c) => c.how + ' ' + JSON.stringify(c.text)).join(', '));
  if (report.evaluated !== undefined) log('  evaluated: ' + (typeof report.evaluated === 'string' ? report.evaluated : JSON.stringify(report.evaluated)));
  if (report.screenshot) log('  screenshot: ' + report.screenshot);
}
