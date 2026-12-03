#!/usr/bin/env node
// Measures how a browser build loads: first paint, time to interactive, bytes on the wire,
// then the repeat visit from the service worker's cache. Headless Chrome over the DevTools
// protocol, Node's built-ins only (Node 22 or later).
//
//   node tools/web-load.mjs --serve target/web/lam-asm
//   node tools/web-load.mjs --serve target/web/lam-asm --network fast4g --cpu 4 --runs 3
//   node tools/web-load.mjs --serve apps/gallery/dist --gpu --json load.json
//
// The directory is served as a static host serves it: brotli for every text and wasm file
// (quality 11, kept in a cache folder beside the directory between runs), the right MIME
// types, revalidated caching. Each run starts a fresh Chrome profile, so the first load
// is cold: no HTTP cache and no service worker.
//
// What is measured, in milliseconds from the start of the navigation:
// - firstPaint, firstContentfulPaint: the page's own HTML and CSS (the shell).
// - interactive: the page's own `rustryx:interactive` mark, which the web template sets
//   when the app says its first frame is drawn (rustryx_primitives::web_start). A page
//   without the mark is interactive two animation frames after its splash (#splash) goes,
//   or after its first canvas arrives.
// - transferred: bytes on the wire until then; wasm: the module's share.
// The repeat visit reloads the page once the service worker holds the app's files.
//
// Options:
//   --serve DIR        the built app (required)
//   --path PATH        the page to open (default /); a route can go without its first
//                      slash (#/console), which Git Bash would rewrite as a file path
//   --network NAME     fast4g (Chrome's preset: 9 Mbit/s down scaled by 0.9, 165 ms
//                      latency), slow4g, broadband (50 Mbit/s down, 10 up, 20 ms: a home
//                      connection), or none (default none: as fast as this machine serves)
//   --cpu RATE         slow the page's main thread RATE times (Chrome's CPU throttling;
//                      compiling wasm runs on other threads and is not slowed)
//   --runs N           cold runs; the report gives each and the median (default 3)
//   --floor            also time the first paint of an empty page, each run in a fresh
//                      browser as the cold load is: what the browser itself takes before
//                      any page of this origin can paint
//   --no-repeat        skip the repeat visits
//   --repeats N        reloads after the cold load; the last is the repeat visit reported
//                      (default 2: the browser caches the compiled module after the first)
//   --repeat-delay MS  the wait before each reload (default 3000)
//   --mark-only        wait for the page's own mark, however early its splash goes
//   --verbose          each load's marks, resource timings and long tasks, as JSON lines
//   --gpu              the real GPU; otherwise SwiftShader, Chrome's software renderer
//   --simulate WHAT    no-webgpu: the browser has no `navigator.gpu`, so a page with two
//                      modules loads the one with the WebGL2 fallback. webgpu-fails: the
//                      page finds an adapter and the app then finds none, so the
//                      WebGPU-only module cannot start and the page must retreat
//   --port N           the server's port (default 8090)
//   --quality N        brotli quality for the served files (default 11)
//   --timeout MS       give up on a load after this long (default 120000)
//   --max-interactive MS, --max-repeat MS, --max-first-paint MS, --max-transfer BYTES
//                      fail (exit 1) when a median is over its budget
//   --idle SECONDS     after the first cold load, leave the app alone for this long and
//                      report what it did: animation-frame callbacks it ran and the main
//                      thread's busy share (an app with nothing to draw should run neither);
//                      --max-idle-frames N and --max-idle-busy PERCENT fail over a budget
//   --shot-shell PNG   a picture of the page 300 ms after its first paint of the first
//                      cold run: the shell, while the module still downloads
//   --json FILE        write the report as JSON
//   --chrome PATH      Chrome's executable (default: the usual install paths, or $CHROME)
//   --chrome-flag FLAG one more command-line flag for Chrome (repeatable), such as
//                      --enable-blink-features=ExtendedTextMetrics

import { spawn } from 'node:child_process';
import { createServer } from 'node:http';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, dirname, extname, join, relative, resolve } from 'node:path';
import zlib from 'node:zlib';

const argv = process.argv.slice(2);
const opts = { runs: 3, port: 8090, quality: 11, timeout: 120000, network: 'none', cpu: 1, path: '/', repeats: 2, repeatDelay: 3000 };
for (let i = 0; i < argv.length; i++) {
  const a = argv[i];
  const next = () => {
    if (i + 1 >= argv.length) fail(a + ' takes a value');
    return argv[++i];
  };
  switch (a) {
    case '--serve': opts.serve = next(); break;
    case '--path': opts.path = next(); break;
    case '--network': opts.network = next(); break;
    case '--cpu': opts.cpu = Number(next()); break;
    case '--runs': opts.runs = Number(next()); break;
    case '--no-repeat': opts.noRepeat = true; break;
    case '--floor': opts.floor = true; break;
    case '--verbose': opts.verbose = true; break;
    case '--mark-only': opts.markOnly = true; break;
    case '--repeats': opts.repeats = Number(next()); break;
    case '--repeat-delay': opts.repeatDelay = Number(next()); break;
    case '--gpu': opts.gpu = true; break;
    case '--simulate': opts.simulate = next(); break;
    case '--port': opts.port = Number(next()); break;
    case '--quality': opts.quality = Number(next()); break;
    case '--timeout': opts.timeout = Number(next()); break;
    case '--max-interactive': opts.maxInteractive = Number(next()); break;
    case '--max-repeat': opts.maxRepeat = Number(next()); break;
    case '--max-first-paint': opts.maxFirstPaint = Number(next()); break;
    case '--max-transfer': opts.maxTransfer = Number(next()); break;
    case '--idle': opts.idle = Number(next()); break;
    case '--max-idle-frames': opts.maxIdleFrames = Number(next()); break;
    case '--max-idle-busy': opts.maxIdleBusy = Number(next()); break;
    case '--shot-shell': opts.shotShell = next(); break;
    case '--json': opts.json = next(); break;
    case '--chrome': opts.chrome = next(); break;
    case '--chrome-flag': (opts.chromeFlags ??= []).push(next()); break;
    case '-h': case '--help':
      console.log(readFileSync(new URL(import.meta.url)).toString().split('\n').filter((l) => l.startsWith('//')).map((l) => l.slice(3)).join('\n'));
      process.exit(0);
    default: fail('unknown option ' + a);
  }
}
if (!opts.serve) fail('--serve DIR is required');

function fail(message) {
  console.error('web-load: ' + message);
  process.exit(2);
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// Chrome DevTools' own presets (front_end/core/sdk/NetworkManager.ts): bytes a second and
// milliseconds.
const NETWORKS = {
  none: null,
  fast4g: { downloadThroughput: ((9 * 1000 * 1000) / 8) * 0.9, uploadThroughput: ((1.5 * 1000 * 1000) / 8) * 0.9, latency: 60 * 2.75 },
  slow4g: { downloadThroughput: ((1.6 * 1000 * 1000) / 8) * 0.9, uploadThroughput: ((750 * 1000) / 8) * 0.9, latency: 150 * 3.75 },
  // Not a Chrome preset: an ordinary home connection.
  broadband: { downloadThroughput: (50 * 1000 * 1000) / 8, uploadThroughput: (10 * 1000 * 1000) / 8, latency: 20 },
};
if (!(opts.network in NETWORKS)) fail('--network takes ' + Object.keys(NETWORKS).join(', '));

// ---------------------------------------------------------------- the static host
const MIME = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.mjs': 'text/javascript; charset=utf-8',
  '.wasm': 'application/wasm', '.css': 'text/css; charset=utf-8', '.svg': 'image/svg+xml', '.ttf': 'font/ttf', '.otf': 'font/otf',
  '.woff2': 'font/woff2', '.json': 'application/json', '.png': 'image/png', '.webmanifest': 'application/manifest+json', '.map': 'application/json' };
// What a host compresses; woff2 and PNG already are.
const COMPRESSED = new Set(['.html', '.js', '.mjs', '.wasm', '.css', '.svg', '.ttf', '.otf', '.json', '.webmanifest']);
const root = resolve(opts.serve);
const cacheDir = join(dirname(root), '.web-load-cache', basename(root));
mkdirSync(cacheDir, { recursive: true });

/// A file's bytes and its brotli form, compressed once per content.
const files = new Map();
function load(path) {
  const stat = statSync(path);
  const key = path + ':' + stat.size + ':' + stat.mtimeMs;
  const hit = files.get(path);
  if (hit && hit.key === key) return hit;
  const body = readFileSync(path);
  const entry = { key, body, etag: '"' + createHash('sha1').update(body).digest('hex').slice(0, 16) + '"', br: null };
  if (COMPRESSED.has(extname(path)) && body.length > 256) {
    const cached = join(cacheDir, createHash('sha1').update(body).update('q' + opts.quality).digest('hex') + '.br');
    if (existsSync(cached)) entry.br = readFileSync(cached);
    else {
      entry.br = zlib.brotliCompressSync(body, { params: { [zlib.constants.BROTLI_PARAM_QUALITY]: opts.quality, [zlib.constants.BROTLI_PARAM_LGWIN]: 24, [zlib.constants.BROTLI_PARAM_SIZE_HINT]: body.length } });
      writeFileSync(cached, entry.br);
    }
  }
  files.set(path, entry);
  return entry;
}
function walk(dir, out = []) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = join(dir, entry.name);
    if (entry.isDirectory()) walk(full, out);
    else out.push(full);
  }
  return out;
}
const sizes = [];
for (const path of walk(root)) {
  const entry = load(path);
  sizes.push({ file: relative(root, path).replace(/\\/g, '/'), bytes: entry.body.length, brotli: entry.br ? entry.br.length : entry.body.length });
}

// The empty page --floor times.
const FLOOR = '__web-load-floor.html';
const server = createServer((req, res) => {
  let path = decodeURIComponent(req.url.split(/[?#]/)[0]).replace(/^\/+/, '') || 'index.html';
  if (path === FLOOR) {
    res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8', 'Cache-Control': 'no-store' });
    res.end('<!doctype html><html><head><meta charset="utf-8"><title>floor</title></head><body><p>floor</p></body></html>');
    return;
  }
  if (path.split('/').includes('..')) { res.writeHead(403).end(); return; }
  let file = join(root, path);
  // A route of the app (/mt-stats) is the page, as a host's single-page fallback serves it.
  if (!existsSync(file) && !extname(file)) file = join(root, 'index.html');
  let entry;
  try {
    entry = load(file);
  } catch {
    res.writeHead(404).end('not found');
    return;
  }
  const headers = { 'Content-Type': MIME[extname(file)] ?? 'application/octet-stream', 'Cache-Control': 'public, max-age=0, must-revalidate', ETag: entry.etag, Vary: 'Accept-Encoding' };
  if (req.headers['if-none-match'] === entry.etag) { res.writeHead(304, headers).end(); return; }
  const br = entry.br && /\bbr\b/.test(req.headers['accept-encoding'] ?? '');
  const body = br ? entry.br : entry.body;
  if (br) headers['Content-Encoding'] = 'br';
  headers['Content-Length'] = body.length;
  res.writeHead(200, headers);
  res.end(body);
});
await new Promise((r) => server.listen(opts.port, '127.0.0.1', r));
const origin = 'http://127.0.0.1:' + opts.port;

// ---------------------------------------------------------------- Chrome
function findChrome() {
  if (opts.chrome) return opts.chrome;
  if (process.env.CHROME) return process.env.CHROME;
  const candidates = process.platform === 'win32'
    ? [
        join(process.env['PROGRAMFILES'] ?? 'C:/Program Files', 'Google/Chrome/Application/chrome.exe'),
        join(process.env['PROGRAMFILES(X86)'] ?? 'C:/Program Files (x86)', 'Google/Chrome/Application/chrome.exe'),
        join(process.env['LOCALAPPDATA'] ?? '', 'Google/Chrome/Application/chrome.exe'),
        join(process.env['PROGRAMFILES(X86)'] ?? 'C:/Program Files (x86)', 'Microsoft/Edge/Application/msedge.exe'),
      ]
    : process.platform === 'darwin'
      ? ['/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', '/Applications/Chromium.app/Contents/MacOS/Chromium']
      : ['/usr/bin/google-chrome', '/usr/bin/google-chrome-stable', '/usr/bin/chromium', '/usr/bin/chromium-browser'];
  const found = candidates.find((c) => existsSync(c));
  if (!found) fail('no Chrome found; pass --chrome PATH or set CHROME');
  return found;
}

class Cdp {
  constructor(url) {
    this.ws = new WebSocket(url);
    this.id = 0;
    this.pending = new Map();
    this.listeners = [];
    this.ws.addEventListener('message', (event) => {
      const msg = JSON.parse(typeof event.data === 'string' ? event.data : Buffer.from(event.data).toString());
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        msg.error ? reject(new Error(msg.error.message)) : resolve(msg.result);
      } else if (msg.method) {
        for (const l of this.listeners) l(msg);
      }
    });
  }
  open() {
    return new Promise((resolve, reject) => {
      this.ws.addEventListener('open', resolve, { once: true });
      this.ws.addEventListener('error', reject, { once: true });
    });
  }
  send(method, params = {}) {
    const id = ++this.id;
    this.ws.send(JSON.stringify({ id, method, params }));
    return new Promise((resolve, reject) => this.pending.set(id, { resolve, reject }));
  }
  on(fn) { this.listeners.push(fn); }
  close() { try { this.ws.close(); } catch {} }
}

async function devtoolsPort(profile, child) {
  const file = join(profile, 'DevToolsActivePort');
  for (let i = 0; i < 300; i++) {
    if (child.exitCode !== null) fail('Chrome exited with ' + child.exitCode);
    if (existsSync(file)) {
      const [p] = readFileSync(file, 'utf8').split('\n');
      if (p) return Number(p);
    }
    await sleep(100);
  }
  fail('Chrome did not open its DevTools port');
}

// --simulate, in the page before any of its scripts.
const SIMULATE = {
  'no-webgpu': 'Object.defineProperty(Navigator.prototype, "gpu", { get: () => undefined, configurable: true });',
  // The first request (the page's own check) finds the real adapter; later ones find none.
  'webgpu-fails': '(() => { if (!navigator.gpu) return; const real = GPU.prototype.requestAdapter; let asked = 0; GPU.prototype.requestAdapter = function (...args) { return asked++ === 0 ? real.apply(this, args) : Promise.resolve(null); }; })();',
};
if (opts.simulate && !(opts.simulate in SIMULATE)) fail('--simulate takes ' + Object.keys(SIMULATE).join(' or '));

// Runs in the page before any of its scripts: notes when the splash goes (or, with no
// splash, when the first canvas arrives) and the second animation frame after it.
const PROBE = '(' + function () {
  const mark = { splash: null, interactive: null, frames: 0 };
  window.__rustryxLoad = mark;
  // Animation-frame callbacks the page runs, for --idle.
  window.__rustryxFrames = 0;
  const request = window.requestAnimationFrame.bind(window);
  window.requestAnimationFrame = (callback) => request((time) => {
    window.__rustryxFrames++;
    return callback(time);
  });
  // Long tasks on the main thread, for --verbose: [start, duration].
  window.__rustryxLong = [];
  try {
    new PerformanceObserver((list) => {
      for (const entry of list.getEntries()) window.__rustryxLong.push([Math.round(entry.startTime), Math.round(entry.duration)]);
    }).observe({ type: 'longtask', buffered: true });
  } catch {}
  const done = () => {
    if (mark.splash !== null) return;
    mark.splash = performance.now();
    requestAnimationFrame(() => requestAnimationFrame(() => { mark.interactive = performance.now(); }));
  };
  let hadSplash = false;
  const look = () => {
    const splash = document.getElementById('splash');
    if (splash) hadSplash = true;
    if (hadSplash ? !splash : document.querySelector('canvas')) {
      observer.disconnect();
      done();
    }
  };
  const observer = new MutationObserver(look);
  observer.observe(document, { childList: true, subtree: true });
}.toString() + ')()';

async function measure(cdp, navigate, shot = null, paintOnly = false) {
  const requests = new Map();
  let transferred = 0;
  let wasm = 0;
  const listener = (msg) => {
    if (msg.method === 'Network.responseReceived') requests.set(msg.params.requestId, msg.params.response.url);
    else if (msg.method === 'Network.loadingFinished') {
      const url = requests.get(msg.params.requestId) ?? '';
      transferred += msg.params.encodedDataLength;
      if (url.endsWith('.wasm')) wasm += msg.params.encodedDataLength;
    }
  };
  cdp.on(listener);
  const started = Date.now();
  await navigate();
  let state = null;
  while (Date.now() - started < opts.timeout) {
    const result = await cdp.send('Runtime.evaluate', {
      expression: 'JSON.stringify({mark: window.__rustryxLoad || null, app: (performance.getEntriesByName("rustryx:interactive")[0] || {}).startTime ?? null, marks: Object.fromEntries(performance.getEntriesByType("mark").map((m) => [m.name, Math.round(m.startTime)])), wasmEnd: (performance.getEntriesByType("resource").find((r) => r.name.endsWith(".wasm")) || {}).responseEnd ?? null, resources: performance.getEntriesByType("resource").map((r) => [r.name.split("/").pop(), r.initiatorType, Math.round(r.fetchStart), Math.round(r.responseStart), Math.round(r.responseEnd)]), longTasks: (window.__rustryxLong || []), paints: performance.getEntriesByType("paint").map((p) => [p.name, p.startTime]), nav: (() => { const n = performance.getEntriesByType("navigation")[0]; return n ? {workerStart: Math.round(n.workerStart), fetchStart: Math.round(n.fetchStart), requestStart: Math.round(n.requestStart), responseStart: n.responseStart, responseEnd: Math.round(n.responseEnd), domInteractive: Math.round(n.domInteractive), domContentLoaded: n.domContentLoadedEventEnd} : null; })(), error: (document.getElementById("status") || {}).textContent || ""})',
      returnByValue: true,
    }).catch(() => null);
    state = result?.result?.value ? JSON.parse(result.result.value) : null;
    if (shot && state?.paints?.length && Date.now() - started > state.paints[0][1] + 300) {
      const { data } = await cdp.send('Page.captureScreenshot', { format: 'png' });
      writeFileSync(shot, Buffer.from(data, 'base64'));
      shot = null;
    }
    // The paint entries can land a moment after the frame they describe.
    if (paintOnly && state?.paints?.length) break;
    if (paintOnly && Date.now() - started > 5000) break;
    const at = state?.app ?? (opts.markOnly ? null : state?.mark?.interactive);
    if (at != null && (state.paints.length >= 2 || Date.now() - started > at + 1500)) break;
    if (/could not start/.test(state?.error ?? '')) break;
    await sleep(50);
  }
  cdp.listeners.splice(cdp.listeners.indexOf(listener), 1);
  const paint = (name) => state?.paints?.find((p) => p[0] === name)?.[1] ?? null;
  const round = (n) => (n == null ? null : Math.round(n));
  return {
    ttfb: round(state?.nav?.responseStart),
    firstPaint: round(paint('first-paint')),
    firstContentfulPaint: round(paint('first-contentful-paint')),
    interactive: round(state?.app ?? (opts.markOnly ? null : state?.mark?.interactive)),
    // The steps on the way: the module's response began, its last byte, the app started.
    moduleResponse: state?.marks?.['rustryx:module'] ?? null,
    moduleEnd: round(state?.wasmEnd),
    started: state?.marks?.['rustryx:started'] ?? null,
    // A shell that is a form (a sign-in the visitor uses while the module downloads) says
    // when it can be used.
    shellReady: state?.marks?.['rustryx:shell-ready'] ?? null,
    transferred,
    wasm,
    detail: opts.verbose ? { marks: state?.marks, nav: state?.nav, resources: state?.resources, longTasks: state?.longTasks } : undefined,
    failed: (state?.app ?? (opts.markOnly ? null : state?.mark?.interactive)) == null ? (state?.error || 'timed out') : undefined,
  };
}

async function run(shellShot = null, floor = false) {
  const profile = mkdtempSync(join(tmpdir(), 'web-load-'));
  const angle = opts.gpu ? (process.platform === 'win32' ? ['--use-angle=d3d11'] : []) : ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'];
  const chrome = spawn(findChrome(), [
    '--headless=new', '--remote-debugging-port=0', '--user-data-dir=' + profile, '--no-first-run', '--no-default-browser-check',
  // An elevated Chrome relaunches itself de-elevated and the process started here exits,
  // which reads as Chrome quitting: keep it in the process this tool watches.
  '--do-not-de-elevate',
    '--window-size=1300,900', '--enable-unsafe-webgpu', '--disable-background-timer-throttling', '--disable-renderer-backgrounding',
    '--disable-backgrounding-occluded-windows', ...angle, ...(opts.chromeFlags ?? []), 'about:blank',
  ], { stdio: 'ignore' });
  try {
    const port = await devtoolsPort(profile, chrome);
    const target = await (await fetch('http://127.0.0.1:' + port + '/json/new?' + encodeURIComponent('about:blank'), { method: 'PUT' })).json();
    const cdp = new Cdp(target.webSocketDebuggerUrl);
    await cdp.open();
    const panics = [];
    cdp.on((msg) => {
      const text = msg.method === 'Runtime.consoleAPICalled' ? msg.params.args.map((a) => a.value ?? a.description ?? '').join(' ')
        : msg.method === 'Runtime.exceptionThrown' ? (msg.params.exceptionDetails.exception?.description ?? msg.params.exceptionDetails.text ?? '') + '' : '';
      if (text.includes('panicked at')) panics.push(text.split('\n')[0]);
    });
    await cdp.send('Runtime.enable');
    await cdp.send('Page.enable');
    await cdp.send('Network.enable');
    if (opts.simulate) await cdp.send('Page.addScriptToEvaluateOnNewDocument', { source: SIMULATE[opts.simulate] });
    await cdp.send('Page.addScriptToEvaluateOnNewDocument', { source: PROBE });
    const network = NETWORKS[opts.network];
    if (network) await cdp.send('Network.emulateNetworkConditions', { offline: false, ...network });
    if (opts.cpu > 1) await cdp.send('Emulation.setCPUThrottlingRate', { rate: opts.cpu });
    // A browser someone is using already has its GPU process running: start it before the
    // clock does, so a cold load is not also a cold browser.
    await cdp.send('Runtime.evaluate', {
      expression: 'new Promise((done) => { const c = document.createElement("canvas"); document.documentElement.appendChild(c); c.getContext("webgl2"); requestAnimationFrame(() => requestAnimationFrame(() => done(true))); setTimeout(() => done(false), 3000); })',
      awaitPromise: true,
    }).catch(() => {});
    if (floor) {
      const empty = await measure(cdp, () => cdp.send('Page.navigate', { url: origin + '/' + FLOOR }), null, true);
      cdp.close();
      return { floor: empty.firstPaint };
    }
    const url = origin + (opts.path.startsWith('/') ? '' : '/') + opts.path;
    const cold = await measure(cdp, () => cdp.send('Page.navigate', { url }), shellShot);
    const info = await cdp.send('Runtime.evaluate', {
      // Which renderer the app's canvas took: a canvas gives back its own kind of context
      // and null for any other.
      expression: 'JSON.stringify({webgpu: !!navigator.gpu, module: (performance.getEntriesByType("resource").find((r) => r.name.endsWith(".wasm")) || {name: ""}).name.split("/").pop(), renderer: (() => { for (const c of document.querySelectorAll("canvas")) { for (const kind of ["webgpu", "webgl2", "webgl", "2d"]) { try { if (c.getContext(kind)) return kind; } catch {} } } return null; })(), heap: performance.memory ? performance.memory.usedJSHeapSize : null, canvases: document.querySelectorAll("canvas").length})',
      returnByValue: true,
    }).catch(() => null);
    const result = { cold, panics, ...(info?.result?.value ? JSON.parse(info.result.value) : {}) };
    if (opts.idle && !cold.failed) {
      // Let the load's own work end (fonts that arrive later, the service worker), then watch.
      await sleep(4000);
      await cdp.send('Performance.enable');
      const read = async () => {
        const { metrics } = await cdp.send('Performance.getMetrics');
        const value = (name) => metrics.find((m) => m.name === name)?.value ?? 0;
        const frames = await cdp.send('Runtime.evaluate', { expression: 'window.__rustryxFrames', returnByValue: true });
        return { task: value('TaskDuration'), script: value('ScriptDuration'), at: Date.now(), frames: frames.result?.value ?? 0 };
      };
      const before = await read();
      await sleep(opts.idle * 1000);
      const after = await read();
      const seconds = (after.at - before.at) / 1000;
      result.idle = {
        seconds: Math.round(seconds * 10) / 10,
        frameCallbacks: after.frames - before.frames,
        framesPerSecond: Math.round(((after.frames - before.frames) / seconds) * 10) / 10,
        busyPercent: Math.round(((after.task - before.task) / seconds) * 1000) / 10,
        scriptPercent: Math.round(((after.script - before.script) / seconds) * 1000) / 10,
      };
    }
    if (!opts.noRepeat && !cold.failed) {
      // Wait for the service worker to hold the module, as it does a moment after a first visit.
      const held = await cdp.send('Runtime.evaluate', {
        expression: '(' + async function (ms) {
          if (!('serviceWorker' in navigator)) return 'no service worker support';
          const end = performance.now() + ms;
          while (performance.now() < end) {
            const registration = await navigator.serviceWorker.getRegistration();
            if (registration && registration.active && navigator.serviceWorker.controller) {
              for (const key of await caches.keys()) {
                const cache = await caches.open(key);
                if ((await cache.keys()).some((request) => request.url.endsWith('.wasm'))) return 'ok';
              }
            }
            await new Promise((r) => setTimeout(r, 100));
          }
          return 'the service worker did not cache the module';
        }.toString() + ')(60000)',
        awaitPromise: true,
        returnByValue: true,
      }).catch((error) => ({ result: { value: String(error.message) } }));
      if (held.result?.value === 'ok') {
        // The first load's own work (the browser caching the compiled module, the service
        // worker settling) is given time to end, as it has before a real second visit.
        await sleep(opts.repeatDelay);
        result.repeat = await measure(cdp, () => cdp.send('Page.reload'));
        result.repeats = [result.repeat];
        for (let n = 1; n < opts.repeats; n++) {
          await sleep(opts.repeatDelay);
          result.repeats.push(await measure(cdp, () => cdp.send('Page.reload')));
        }
        // The visit a returning user makes is the last: the browser's caches are warm.
        result.repeat = result.repeats[result.repeats.length - 1];
      } else result.repeatSkipped = held.result?.value;
    }
    cdp.close();
    return result;
  } finally {
    chrome.kill();
    await sleep(300);
    try { rmSync(profile, { recursive: true, force: true }); } catch {}
  }
}

// ---------------------------------------------------------------- the report
const median = (values) => {
  const sorted = values.filter((v) => v != null).sort((a, b) => a - b);
  return sorted.length ? sorted[Math.floor((sorted.length - 1) / 2)] : null;
};
const kb = (n) => (n == null ? '-' : (n / 1024).toFixed(0) + ' KB');
const ms = (n) => (n == null ? '-' : n + ' ms');

const first = sizes.filter((s) => /\.(html|js|wasm)$/.test(s.file) && !/(^|\/)sw\.js$/.test(s.file));
const firstBrotli = first.reduce((sum, s) => sum + s.brotli, 0);
console.log('serving ' + root + ' (brotli -' + opts.quality + '), network ' + opts.network + ', cpu x' + opts.cpu + (opts.gpu ? ', the GPU' : ', SwiftShader'));
for (const s of sizes.filter((s) => s.bytes > 20000).sort((a, b) => b.brotli - a.brotli)) console.log('  ' + s.file + ': ' + kb(s.bytes) + ', ' + kb(s.brotli) + ' with brotli');
console.log('  the page, its scripts and modules together: ' + kb(firstBrotli) + ' with brotli');

const runs = [];
const floors = [];
let failed = false;
try {
  if (opts.floor) {
    for (let i = 0; i < opts.runs; i++) floors.push((await run(null, true)).floor);
    console.log('an empty page paints at ' + floors.map(ms).join(', ') + ' in this browser: the floor under every first paint below');
  }
  for (let i = 0; i < opts.runs; i++) {
    const result = await run(i === 0 ? opts.shotShell ?? null : null);
    runs.push(result);
    const c = result.cold;
    console.log('run ' + (i + 1) + ': first paint ' + ms(c.firstPaint) + (c.shellReady != null ? ", the shell's form usable at " + ms(c.shellReady) : '') + (c.started != null ? ', module in ' + ms(c.moduleEnd) + ', app started ' + ms(c.started) : '') + ', interactive ' + ms(c.interactive) + ', ' + kb(c.transferred) + ' transferred' +
      (result.repeats ? '; repeat visits: ' + result.repeats.map((r) => 'first paint ' + ms(r.firstPaint) + (r.started != null ? ', app started ' + ms(r.started) : '') + ', interactive ' + ms(r.interactive)).join(' | ') : '') +
      (result.repeatSkipped ? '; no repeat visit: ' + result.repeatSkipped : '') + (c.failed ? '  FAILED: ' + c.failed : ''));
    if (opts.verbose) {
      console.log('  cold ' + JSON.stringify(c.detail));
      if (result.repeat) console.log('  repeat ' + JSON.stringify(result.repeat.detail));
    }
    if (result.idle) console.log('  idle for ' + result.idle.seconds + ' s: ' + result.idle.frameCallbacks + ' animation-frame callbacks (' + result.idle.framesPerSecond + ' a second), main thread busy ' + result.idle.busyPercent + ' % (script ' + result.idle.scriptPercent + ' %)');
    if (i === 0) console.log('  renderer: ' + (result.renderer ?? 'unknown') + (result.webgpu ? ' (WebGPU available)' : ' (no WebGPU)') + (result.module ? ', module ' + result.module : ''));
    for (const p of result.panics) console.log('  panic: ' + p);
    if (c.failed || result.panics.length) failed = true;
  }
} finally {
  server.close();
}
const summary = {
  firstPaint: median(runs.map((r) => r.cold.firstPaint)),
  firstPaintFloor: floors.length ? median(floors) : null,
  firstContentfulPaint: median(runs.map((r) => r.cold.firstContentfulPaint)),
  interactive: median(runs.map((r) => r.cold.interactive)),
  transferred: median(runs.map((r) => r.cold.transferred)),
  wasm: median(runs.map((r) => r.cold.wasm)),
  repeatFirstPaint: median(runs.map((r) => r.repeat?.firstPaint)),
  repeatInteractive: median(runs.map((r) => r.repeat?.interactive)),
  repeatTransferred: median(runs.map((r) => r.repeat?.transferred)),
  webgpu: runs[0]?.webgpu ?? null,
  renderer: runs[0]?.renderer ?? null,
  module: runs[0]?.module ?? null,
  idle: runs.find((r) => r.idle)?.idle ?? null,
  heap: median(runs.map((r) => r.heap)),
};
console.log('median: first paint ' + ms(summary.firstPaint) + ', interactive ' + ms(summary.interactive) + ', ' + kb(summary.transferred) + ' transferred (' + kb(summary.wasm) + ' of wasm)' +
  (summary.repeatInteractive != null ? '; repeat visit interactive ' + ms(summary.repeatInteractive) : ''));
const budgets = [
  ['first paint', summary.firstPaint, opts.maxFirstPaint, ms],
  ['interactive', summary.interactive, opts.maxInteractive, ms],
  ['repeat visit interactive', summary.repeatInteractive, opts.maxRepeat, ms],
  ['transferred', summary.transferred, opts.maxTransfer, kb],
  ['idle animation frames', summary.idle?.frameCallbacks, opts.maxIdleFrames, (n) => n + ' in ' + summary.idle?.seconds + ' s'],
  ['idle main thread', summary.idle?.busyPercent, opts.maxIdleBusy, (n) => n + ' %'],
];
for (const [name, value, limit, show] of budgets) {
  if (limit === undefined) continue;
  const over = value == null || value > limit;
  console.log((over ? 'OVER  ' : 'ok    ') + name + ': ' + show(value) + ' (budget ' + show(limit) + ')');
  failed ||= over;
}
if (opts.json) writeFileSync(opts.json, JSON.stringify({ served: root, network: opts.network, cpu: opts.cpu, gpu: !!opts.gpu, quality: opts.quality, files: sizes, firstBrotli, summary, runs }, null, 2));
process.exit(failed ? 1 : 0);
