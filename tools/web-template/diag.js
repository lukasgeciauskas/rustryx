// The diagnostics readout of an app built with Rustryx (tools/web-template): what a person
// testing on a phone or a tablet reads off the screen, or copies into a report. The page
// loads this file only when its address has `diag` (?diag, or &diag beside other switches),
// and installs it before the module starts, so it sees the context the app draws with; a
// page without the switch fetches nothing and runs none of it.
//
// It shows, once a second (a timer: a requestAnimationFrame loop of its own would make an idle
// page draw): the context the app drew with and the GPU adapter, the module, the screen, the
// page's load marks, the frames of the last 10 s and what they cost, the memory, the battery
// and the time since the page loaded. Copy puts it all on the clipboard as plain text; a tap
// anywhere else on it folds it to one line, and another opens it again.

const WINDOW_MS = 10000;
// Frames further apart than this are separate bursts, not a slow frame: the gap between
// them is the page resting, which an idle app should do.
const BURST_GAP_MS = 100;

const state = {
  module: '',
  // Whether a service worker served this load (its cache), as the page started.
  controlled: false,
  exports: null,
  contexts: [],
  adapter: null,
  battery: null,
  errors: 0,
  lastError: '',
  // Each animation-frame callback: when it ran, its frame's time and how long it took.
  callbacks: [],
};

const percentile = (values, p) => {
  if (!values.length) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.min(sorted.length - 1, Math.max(0, Math.ceil(p * sorted.length) - 1))];
};
const mb = (bytes) => (bytes / 1048576).toFixed(1) + ' MB';
const ms = (value) => (value < 10 ? value.toFixed(1) : Math.round(value)) + ' ms';
const since = (millis) => {
  const seconds = Math.floor(millis / 1000);
  return seconds < 60 ? seconds + ' s' : Math.floor(seconds / 60) + ' min ' + (seconds % 60) + ' s';
};

// The contexts the page's canvases were asked for. The app's is the one on the largest
// canvas in the page; others (a text measurer, the WebGL programs compiled ahead) are listed.
const getContext = HTMLCanvasElement.prototype.getContext;
HTMLCanvasElement.prototype.getContext = function (type, ...rest) {
  const context = getContext.call(this, type, ...rest);
  if (context && !state.contexts.some((entry) => entry.canvas === this && entry.type === type)) {
    state.contexts.push({canvas: this, type, context});
  }
  return context;
};
const appContext = () => {
  const area = (canvas) => (canvas.isConnected ? canvas.width * canvas.height : -1);
  return state.contexts.reduce((best, entry) => (!best || area(entry.canvas) > area(best.canvas) ? entry : best), null);
};

// The adapter WebGPU gave the app (the last one asked for).
if (window.GPU && GPU.prototype.requestAdapter) {
  const requestAdapter = GPU.prototype.requestAdapter;
  GPU.prototype.requestAdapter = function (...args) {
    return requestAdapter.apply(this, args).then((adapter) => {
      if (adapter) state.adapter = adapter;
      return adapter;
    });
  };
}

// The app's animation-frame callbacks, each timed.
const requestAnimationFrame = window.requestAnimationFrame;
window.requestAnimationFrame = function (callback) {
  return requestAnimationFrame.call(window, (time) => {
    const start = performance.now();
    try {
      callback(time);
    } finally {
      state.callbacks.push({start, time, work: performance.now() - start});
    }
  });
};

// Errors, which a phone has no console to show: a Rust panic logs "panicked at".
const remember = (text) => {
  state.errors += 1;
  state.lastError = String(text).split('\n')[0].slice(0, 160);
};
window.addEventListener('error', (event) => remember(event.message || event.error));
window.addEventListener('unhandledrejection', (event) => remember(event.reason && (event.reason.message || event.reason)));
const consoleError = console.error;
console.error = function (...args) {
  remember(args.map(String).join(' '));
  return consoleError.apply(this, args);
};

if (navigator.getBattery) {
  navigator.getBattery().then((battery) => (state.battery = battery), () => {});
}

const renderer = () => {
  const app = appContext();
  if (!app) return 'none yet';
  const others = [...new Set(state.contexts.filter((entry) => entry !== app).map((entry) => entry.type))];
  let text = app.type;
  if (app.type === 'webgpu' && state.adapter) {
    const info = state.adapter.info || {};
    const parts = [info.vendor, info.architecture, info.device, info.description].filter(Boolean);
    text += ' (' + (parts.join(', ') || 'adapter without info') + (state.adapter.isFallbackAdapter || info.isFallbackAdapter ? ', fallback adapter' : '') + ')';
  } else if (app.type === 'webgl2' || app.type === 'webgl') {
    try {
      const debug = app.context.getExtension('WEBGL_debug_renderer_info');
      if (debug) text += ' (' + app.context.getParameter(debug.UNMASKED_RENDERER_WEBGL) + ')';
    } catch {}
  }
  if (others.length) text += '; also ' + others.join(', ');
  return text;
};

// The page's marks (a split build's parts, marked as each arrives, as a count).
const marks = () => {
  const all = performance.getEntriesByType('paint').concat(performance.getEntriesByType('mark'));
  const parts = all.filter((entry) => entry.name.startsWith('rustryx:part '));
  const entries = all.filter((entry) => entry.entryType === 'paint' || (entry.name.startsWith('rustryx:') && !parts.includes(entry)));
  if (!entries.length) return 'none yet';
  const short = (name) => name.replace('rustryx:', '').replace('first-contentful-paint', 'fcp').replace('first-paint', 'fp');
  let text = entries
    .sort((a, b) => a.startTime - b.startTime)
    .map((entry) => short(entry.name) + ' ' + Math.round(entry.startTime))
    .join(', ') + ' ms';
  if (parts.length) text += '; ' + parts.length + ' lazy parts in, the last at ' + Math.round(Math.max(...parts.map((part) => part.startTime))) + ' ms';
  return text;
};

const moduleLine = () => {
  if (!state.module) return 'loading';
  const file = state.module + '_bg.wasm';
  const entry = performance.getEntriesByType('resource').find((resource) => resource.name.endsWith('/' + file));
  const cached = state.controlled ? ', from the service worker' : '';
  if (!entry || !entry.decodedBodySize) return file + cached;
  const wire = entry.transferSize ? ', ' + mb(entry.transferSize) + ' over the network' : '';
  return file + ' (' + mb(entry.decodedBodySize) + wire + cached + ')';
};

const frames = () => {
  const now = performance.now();
  state.callbacks = state.callbacks.filter((callback) => now - callback.start <= WINDOW_MS);
  // A frame is the callbacks that share one frame time.
  const byFrame = new Map();
  for (const callback of state.callbacks) {
    const frame = byFrame.get(callback.time) || {start: callback.start, work: 0};
    frame.work += callback.work;
    byFrame.set(callback.time, frame);
  }
  const times = [...byFrame.keys()].sort((a, b) => a - b);
  const gaps = [];
  for (let i = 1; i < times.length; i++) {
    const gap = times[i] - times[i - 1];
    if (gap < BURST_GAP_MS) gaps.push(gap);
  }
  const work = [...byFrame.values()].map((frame) => frame.work);
  return {
    count: times.length,
    callbacks: state.callbacks.length,
    workP50: percentile(work, 0.5),
    workP95: percentile(work, 0.95),
    intervalP95: percentile(gaps, 0.95),
    drawing: gaps.length,
  };
};

const lines = () => {
  const f = frames();
  const memory = [];
  const buffer = state.exports && state.exports.memory && state.exports.memory.buffer;
  memory.push('wasm ' + (buffer ? mb(buffer.byteLength) : 'not started'));
  if (performance.memory) memory.push('JS heap ' + mb(performance.memory.usedJSHeapSize));
  const viewport = window.visualViewport;
  const scale = viewport && viewport.scale !== 1 ? ', zoomed ' + viewport.scale.toFixed(2) + 'x' : '';
  const rows = [
    ['renderer', renderer()],
    ['module', moduleLine()],
    ['screen', 'dpr ' + window.devicePixelRatio + ', viewport ' + window.innerWidth + 'x' + window.innerHeight + scale],
    ['marks', marks()],
    [
      'frames',
      f.count + ' in the last 10 s (' + f.callbacks + ' callbacks)' +
        (f.count ? '; work p50 ' + ms(f.workP50) + ', p95 ' + ms(f.workP95) : '') +
        (f.drawing ? '; interval p95 ' + ms(f.intervalP95) + ' while drawing' : ''),
    ],
    ['memory', memory.join(', ')],
  ];
  if (state.battery) {
    rows.push(['battery', Math.round(state.battery.level * 100) + ' %' + (state.battery.charging ? ', charging' : '')]);
  }
  rows.push(['up', since(performance.now())]);
  if (state.errors) rows.push(['errors', state.errors + ', last: ' + state.lastError]);
  rows.push(['browser', navigator.userAgent]);
  return {rows, short: (appContext() ? appContext().type : '…') + ' · ' + f.count + ' frames/10 s · ' + memory[0]};
};

const text = () => {
  const {rows} = lines();
  return ['Rustryx diag, ' + location.href, ...rows.map(([key, value]) => key.padEnd(9) + value)].join('\n');
};

// The panel: its own element above the canvas, in a corner clear of the safe areas, light
// text on a dark glass whatever the app's theme. It is a child of the root element rather
// than the body, so a sign-in shell that makes what is under it inert leaves it alone.
let panel;
let body;
let summary;
let collapsed = false;
const show = () => {
  if (!panel) return;
  const {rows, short} = lines();
  summary.textContent = short;
  if (collapsed) return;
  body.replaceChildren(
    ...rows.map(([key, value]) => {
      const row = document.createElement('div');
      const label = document.createElement('b');
      label.textContent = key + ' ';
      row.append(label, value);
      return row;
    }),
  );
};

const build = () => {
  panel = document.createElement('div');
  panel.id = 'rustryx-diag';
  panel.setAttribute('role', 'status');
  panel.setAttribute('aria-label', 'Diagnostics');
  panel.style.cssText = [
    'position: fixed',
    'z-index: 2147483647',
    'left: calc(8px + env(safe-area-inset-left, 0px))',
    'bottom: calc(8px + env(safe-area-inset-bottom, 0px))',
    'max-width: min(420px, calc(100vw - 16px - env(safe-area-inset-left, 0px) - env(safe-area-inset-right, 0px)))',
    'max-height: 60vh',
    'overflow: auto',
    'box-sizing: border-box',
    'padding: 6px 8px',
    'border-radius: 8px',
    'border: 1px solid rgba(255, 255, 255, 0.3)',
    'background: rgba(10, 10, 10, 0.86)',
    'color: #f5f5f5',
    'font: 11px/15px ui-monospace, SFMono-Regular, Menlo, Consolas, monospace',
    'overflow-wrap: anywhere',
    'pointer-events: auto',
    'user-select: text',
    'cursor: default',
  ].join(';');
  const head = document.createElement('div');
  head.style.cssText = 'display: flex; align-items: center; gap: 8px';
  summary = document.createElement('span');
  summary.style.cssText = 'flex: 1; font-weight: 600';
  const copy = document.createElement('button');
  copy.type = 'button';
  copy.textContent = 'Copy';
  copy.style.cssText = 'font: inherit; color: #0a0a0a; background: #f5f5f5; border: 0; border-radius: 4px; padding: 2px 8px; cursor: pointer';
  copy.addEventListener('click', (event) => {
    event.stopPropagation();
    const report = text();
    const done = () => {
      copy.textContent = 'Copied';
      setTimeout(() => (copy.textContent = 'Copy'), 1500);
    };
    const fallback = () => {
      const area = document.createElement('textarea');
      area.value = report;
      area.style.cssText = 'position: fixed; opacity: 0';
      document.documentElement.append(area);
      area.select();
      const ok = document.execCommand('copy');
      area.remove();
      if (ok) done();
      else copy.textContent = 'Copy failed';
    };
    if (navigator.clipboard && navigator.clipboard.writeText) navigator.clipboard.writeText(report).then(done, fallback);
    else fallback();
  });
  head.append(summary, copy);
  body = document.createElement('div');
  body.style.cssText = 'margin-top: 4px';
  panel.append(head, body);
  // A tap folds it to its first line, or opens it again; a press does not take the
  // keyboard's focus from the app.
  panel.addEventListener('mousedown', (event) => {
    if (event.target !== copy) event.preventDefault();
  });
  panel.addEventListener('click', () => {
    if (window.getSelection && String(window.getSelection())) return;
    collapsed = !collapsed;
    body.style.display = collapsed ? 'none' : '';
    show();
  });
  document.documentElement.append(panel);
  show();
};

// Called by the page before the module starts, with the module's name.
export function install(module) {
  state.module = module;
  state.controlled = Boolean(navigator.serviceWorker && navigator.serviceWorker.controller);
  if (document.body) build();
  else document.addEventListener('DOMContentLoaded', build, {once: true});
  setInterval(show, 1000);
  return {
    // The module's exports once it started (its memory).
    started(exports) {
      state.exports = exports;
      show();
    },
    text,
  };
}
