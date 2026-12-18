#!/usr/bin/env node
// Checks pages of the browser gallery in headless Chrome over the DevTools protocol.
//
// Node's built-ins only (Node 22 or later: global fetch and WebSocket). For each page it
// collects console messages and exceptions (a Rust panic logs "panicked at"), samples
// requestAnimationFrame intervals, and saves a screenshot. It exits with 1 when a page
// panicked, threw, or (with --max-p95) drew too slowly.
//
//   node tools/browser-check.mjs --page Buttons --out shot.png
//   node tools/browser-check.mjs --serve apps/gallery/dist --pages "Buttons,Overlays,Lab" --out-dir shots/
//   node tools/browser-check.mjs --url "http://127.0.0.1:8080/?page=Dates&mode=dark" --gpu
//
// Options:
//   --url URL            a full URL (repeatable); otherwise --base with --page/--pages
//   --base URL           the gallery's address (default http://127.0.0.1:8080/)
//   --page NAME          one gallery page by title; --pages "A,B,C" for several
//   --all-pages          every page the gallery lists (read from its ?list=pages output)
//   --theme T --mode M --scroll PX --section S --dir rtl --backend webgl|webgpu
//                        appended to each page's query
//   --serve DIR          serve DIR on --port (default 8080) for the run, every file no-store
//   --host DIR           serve DIR on --port as a static host does (tools/static-host.mjs:
//                        brotli, ETags, revalidated caching, a route is the page), so a
//                        service worker keeps what it would keep in production
//   --counter PREFIX     with --serve or --host: answer every path under PREFIX (repeatable;
//                        api/ is /api/, which Git Bash would rewrite as a path) with the number
//                        of requests that path has had, so a page can tell a fresh answer from
//                        a kept one; Cache-Control is the request's ?cache= value, else no-cache
//   --block PATTERN      requests to a URL pattern fail from the start, for the page and its
//                        service workers (repeatable; the "block" step changes it)
//   --gpu                the real GPU (--use-angle=d3d11 on Windows, default ANGLE elsewhere);
//                        otherwise SwiftShader, Chrome's software renderer
//   --chrome PATH        Chrome's executable (default: the usual install paths, or $CHROME)
//   --chrome-flag FLAG   one more command-line flag for Chrome (repeatable), such as
//                        --enable-blink-features=ExtendedTextMetrics
//   --cpu RATE           slow the page's main thread RATE times (Chrome's CPU throttling)
//   --dpr N              the device pixel ratio (a 2 shows text as a high-density screen draws it)
//   --init JS            run a script in the page before any of its own (repeatable; or a file
//                        holding one)
//   --steps JSON         input after the wait, before sampling and the screenshot: a JSON array
//                        (or a file holding one) of {"drag": [x1, y1, x2, y2]}, {"click": [x, y]},
//                        {"key": "c", "ctrl": true}, {"type": "text"}, {"wait": ms}, and:
//                          {"offline": true|false}  the network gone or back, for the page and
//                                                   its service workers (navigator.onLine follows)
//                          {"block": ["*.stats.wasm"]}  requests to those URL patterns fail, for
//                                                   the page and its workers; [] lets them through
//                          {"eval": "JS"}           run an expression (a promise is awaited)
//                          {"check": "JS", "name": "..."}  fail the page unless it is truthy
//                          {"until": "JS", "timeout": ms}  wait until it is truthy (default 15 s),
//                                                   and fail the page if it never is
//                          {"shot": "file.png"}     a screenshot now
//                          {"painted": N}           fail the page unless a screenshot now holds at
//                                                   least N colours (a blank canvas holds one or two)
//                        each followed by "wait" ms (default 150). Kept checks: tools/checks/*.json
//   --size WxH           the window (default 1300x900)
//   --wait MS            time after load before sampling (default 4000)
//   --sample MS          how long to sample frames (default 3000)
//   --out PNG            the screenshot (one page); --out-dir DIR for one per page
//   --json FILE          write the report as JSON
//   --max-p95 MS         fail a page whose 95th-percentile frame interval is above MS
//   --no-console-errors  also fail a page whose console logged an error (console.error, or the
//                        browser's own, such as a file that failed to load), besides a panic or
//                        an exception
//   --expect SELECTOR    fail a page where no element matches the CSS selector (repeatable;
//                        each match count is reported): DOM overlays such as a credential
//                        field's input[autocomplete=username] or a DOM host's [data-gpui-host]
//   --wheel              send a wheel and a Ctrl+wheel to the page's middle and fail unless the
//                        app took the first and left the second to the browser (its zoom,
//                        which is also how a trackpad's pinch arrives; fork patch R55)
//   --wheel-glide        a person's mouse wheel over the page's middle (a notch of deltaY 100, Chrome's on
//                        Windows, every 60 ms: 20 down, 20 up), then a trackpad-like stream (deltaY 4 a frame,
//                        0.5 s down and up), every frame recording how far the content moved (the median move of
//                        up to five leaf nodes of the accessibility mirror #gpui-a11y, as LAM ASM's
//                        ui/perf/perf.mjs --suite wheel reads it): the share of the frames that moved while the
//                        wheel turned (and of those whose anchors could be read), the largest step, and precise
//                        input's lag (fork patch R79;
//                        LAM ASM's scroll-smooth goal: 90% of the frames, a quarter of a notch at most). It fails
//                        nothing: the numbers are the report's (wheelGlide in --json)
//   --pinch page|app     as a phone (390x844, touch): pinch the page's middle with two fingers
//                        and fail unless the page zoomed (page) or did not (app); what an
//                        app chose with web_start::zoom_page_on_pinch (fork patch R56)
//   --eval JS            run an expression in the page after the wait and print its value (a
//                        promise is awaited): fill and send a form, then say what the page
//                        shows
//   --grant PERMISSION   grant the page's origin a permission without asking (repeatable):
//                        notifications, so a Web Push test subscribes in headless Chrome
//   --quiet              print only the summary lines
//
// Kept checks of the web template on the LAM ASM example (after cargo xtask web --app lam-asm
// --release --no-serve; each with --host target/web/lam-asm --port 8090 --sample 0 --url
// "http://127.0.0.1:8090/?signed-in", and --gpu for the real GPU; screenshots go to
// target/checks/):
//   the service worker leaves the app's server to the network (web/app.json's network_only):
//     --counter api/ --counter count/ --steps tools/checks/sw-network-only.json
//   a page opened offline waits for the connection and draws when it is back, with no reload
//   (Save-Data keeps the background fetch away; the other script counts the parts' fetches):
//     --init tools/checks/split-init.js --init tools/checks/save-data.js
//     --steps tools/checks/split-offline.json
//   a part the background fetch could not bring does not stop it, and opens later:
//     --init tools/checks/split-init.js --block "*.stats.wasm"
//     --steps tools/checks/split-prefetch-fails.json
//   the shell's overlays are a part of their own: Ctrl+K fetches it and the palette opens,
//   picks and closes as before; a safety confirmation acts only from its dialog:
//     --init tools/checks/split-init.js --init tools/checks/save-data.js
//     --steps tools/checks/split-overlays.json
//   an overlay opened offline is a notice until the connection is back, then opens:
//     --init tools/checks/split-init.js --init tools/checks/save-data.js
//     --steps tools/checks/split-overlays-offline.json
//   the background fetch brings the overlays after the pages, and the palette opens at once:
//     --init tools/checks/split-init.js --steps tools/checks/split-overlays-prefetch.json
//   the diagnostics readout (?diag) names the renderer, the module, the marks, the frames and
//   the memory, copies itself and folds on a tap (--url "http://127.0.0.1:8090/?diag&signed-in&live=40#/mt-stats"):
//     --steps tools/checks/diag.json
//   without diag there is none: --steps '[{"check":"!document.getElementById(\"rustryx-diag\")"}]'

import { spawn } from 'node:child_process';
import { createServer } from 'node:http';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, extname, join, resolve } from 'node:path';
import { staticHost } from './static-host.mjs';

const argv = process.argv.slice(2);
const opts = { urls: [], pages: [] };
for (let i = 0; i < argv.length; i++) {
  const a = argv[i];
  const next = () => {
    if (i + 1 >= argv.length) fail(a + ' takes a value');
    return argv[++i];
  };
  switch (a) {
    case '--url': opts.urls.push(next()); break;
    case '--base': opts.base = next(); break;
    case '--page': opts.pages.push(next()); break;
    case '--pages': opts.pages.push(...next().split(',').map((s) => s.trim()).filter(Boolean)); break;
    case '--all-pages': opts.allPages = true; break;
    case '--theme': case '--mode': case '--scroll': case '--section': case '--dir': case '--backend':
      (opts.query ??= []).push([a.slice(2), next()]); break;
    case '--serve': opts.serve = next(); break;
    case '--host': opts.host = next(); break;
    case '--counter': (opts.counters ??= []).push(next()); break;
    case '--block': (opts.block ??= []).push(next()); break;
    case '--port': opts.port = Number(next()); break;
    case '--gpu': opts.gpu = true; break;
    case '--chrome': opts.chrome = next(); break;
    case '--chrome-flag': (opts.chromeFlags ??= []).push(next()); break;
    case '--cpu': opts.cpu = Number(next()); break;
    case '--dpr': opts.dpr = Number(next()); break;
    case '--init': { const v = next(); (opts.init ??= []).push(existsSync(v) ? readFileSync(v, 'utf8') : v); break; }
    case '--steps': { const v = next(); opts.steps = JSON.parse(existsSync(v) ? readFileSync(v, 'utf8') : v); break; }
    case '--size': opts.size = next(); break;
    case '--wait': opts.wait = Number(next()); break;
    case '--sample': opts.sample = Number(next()); break;
    case '--out': opts.out = next(); break;
    case '--out-dir': opts.outDir = next(); break;
    case '--json': opts.json = next(); break;
    case '--max-p95': opts.maxP95 = Number(next()); break;
    case '--expect': (opts.expect ??= []).push(next()); break;
    case '--no-console-errors': opts.noConsoleErrors = true; break;
    case '--wheel': opts.wheel = true; break;
    case '--wheel-glide': opts.wheelGlide = true; break;
    case '--eval': opts.eval = next(); break;
    case '--pinch': opts.pinch = next(); if (!['page', 'app'].includes(opts.pinch)) fail('--pinch takes page or app'); break;
    case '--grant': (opts.grant ??= []).push(next()); break;
    case '--quiet': opts.quiet = true; break;
    case '-h': case '--help':
      console.log(readFileSync(new URL(import.meta.url)).toString().split('\n').filter((l) => l.startsWith('//')).map((l) => l.slice(3)).join('\n'));
      process.exit(0);
    default: fail('unknown option ' + a);
  }
}
const port = opts.port ?? 8080;
const base = opts.base ?? 'http://127.0.0.1:' + port + '/';
const [width, height] = (opts.size ?? '1300x900').split('x').map(Number);
const waitMs = opts.wait ?? 4000;
const sampleMs = opts.sample ?? 3000;

function fail(message) {
  console.error('browser-check: ' + message);
  process.exit(2);
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const log = (...args) => { if (!opts.quiet) console.log(...args); };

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

const MIME = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.wasm': 'application/wasm',
  '.css': 'text/css; charset=utf-8', '.svg': 'image/svg+xml', '.ttf': 'font/ttf', '.json': 'application/json', '.png': 'image/png',
  '.webmanifest': 'application/manifest+json' };
// --counter: a path whose answer changes with every request.
const counts = new Map();
function counter(path, req, res) {
  if (!(opts.counters ?? []).some((prefix) => path.startsWith('/' + prefix.replace(/^\/+/, '')))) return false;
  const n = (counts.get(path) ?? 0) + 1;
  counts.set(path, n);
  const cache = new URL(req.url, 'http://host').searchParams.get('cache');
  res.writeHead(200, { 'Content-Type': 'text/plain; charset=utf-8', 'Cache-Control': cache ?? 'no-cache' });
  res.end(path + ' ' + n);
  return true;
}

function serve(dir) {
  const root = resolve(dir);
  const server = createServer((req, res) => {
    if (counter(req.url.split(/[?#]/)[0], req, res)) return;
    let path = decodeURIComponent(req.url.split(/[?#]/)[0]).replace(/^\/+/, '') || 'index.html';
    if (path.split('/').includes('..')) { res.writeHead(403).end(); return; }
    const file = join(root, path);
    try {
      const body = readFileSync(file);
      res.writeHead(200, { 'Content-Type': MIME[extname(file)] ?? 'application/octet-stream', 'Cache-Control': 'no-store' });
      res.end(body);
    } catch {
      res.writeHead(404).end('not found');
    }
  });
  return new Promise((r) => server.listen(port, '127.0.0.1', () => r(server)));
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
  send(method, params = {}, sessionId) {
    const id = ++this.id;
    this.ws.send(JSON.stringify(sessionId ? { id, method, params, sessionId } : { id, method, params }));
    return new Promise((resolve, reject) => this.pending.set(id, { resolve, reject }));
  }
  on(fn) { this.listeners.push(fn); }
  close() { try { this.ws.close(); } catch {} }
}

// The network as the page and its service workers see it (--block, and the offline and
// block steps). A worker's fetches are its own, not the page's, so each service worker is
// attached over the browser's own connection and given the same conditions as it starts.
class Network {
  constructor(page) {
    this.page = page;
    this.offline = false;
    this.blocked = opts.block ?? [];
    this.sessions = new Set();
  }
  async start(port) {
    const version = await (await fetch('http://127.0.0.1:' + port + '/json/version')).json();
    this.browser = new Cdp(version.webSocketDebuggerUrl);
    await this.browser.open();
    this.browser.on((msg) => {
      if (msg.method === 'Target.targetCreated' && msg.params.targetInfo.type === 'service_worker') {
        this.attach(msg.params.targetInfo.targetId).catch(() => {});
      } else if (msg.method === 'Target.detachedFromTarget') {
        this.sessions.delete(msg.params.sessionId);
      }
    });
    await this.browser.send('Target.setDiscoverTargets', { discover: true });
    await this.apply((method, params) => this.page.send(method, params));
  }
  async attach(targetId) {
    const { sessionId } = await this.browser.send('Target.attachToTarget', { targetId, flatten: true });
    this.sessions.add(sessionId);
    await this.apply((method, params) => this.browser.send(method, params, sessionId));
  }
  async apply(send) {
    await send('Network.enable').catch(() => {});
    await send('Network.emulateNetworkConditions', { offline: this.offline, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
    await send('Network.setBlockedURLs', { urls: this.blocked });
  }
  async set(change) {
    Object.assign(this, change);
    // The workers first: the page hears 'online' when its worker can fetch again.
    for (const sessionId of this.sessions) {
      await this.apply((method, params) => this.browser.send(method, params, sessionId)).catch(() => {});
    }
    await this.apply((method, params) => this.page.send(method, params));
  }
  close() {
    this.browser?.close();
  }
}

// The colours of a base64 PNG, counted in the page (every seventh pixel; at most 4096).
async function countColours(png) {
  const image = new Image();
  image.src = 'data:image/png;base64,' + png;
  await image.decode();
  const canvas = new OffscreenCanvas(image.naturalWidth, image.naturalHeight);
  const context = canvas.getContext('2d');
  context.drawImage(image, 0, 0);
  const pixels = context.getImageData(0, 0, canvas.width, canvas.height).data;
  const seen = new Set();
  for (let i = 0; i < pixels.length && seen.size < 4096; i += 28) seen.add((pixels[i] << 16) | (pixels[i + 1] << 8) | pixels[i + 2]);
  return seen.size;
}

// A step of --steps that is not input: the network, a script, a check, a screenshot.
async function pageStep(cdp, net, step, report) {
  const evaluate = async (expression) => {
    const answer = await cdp.send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }).catch((e) => ({ error: e.message }));
    if (answer.error) return { error: answer.error };
    if (answer.exceptionDetails) return { error: answer.exceptionDetails.exception?.description ?? answer.exceptionDetails.text };
    return { value: answer.result?.value };
  };
  if ('offline' in step || 'block' in step) {
    await net.set('offline' in step ? { offline: Boolean(step.offline) } : { blocked: step.block });
    report.steps.push({ step: 'offline' in step ? (step.offline ? 'offline' : 'online') : 'block ' + JSON.stringify(step.block), ok: true });
  } else if (step.eval !== undefined) {
    const answer = await evaluate(step.eval);
    report.steps.push({ step: 'eval', name: step.name ?? step.eval, value: answer.error ?? answer.value, ok: !answer.error });
  } else if (step.check !== undefined) {
    const answer = await evaluate(step.check);
    report.steps.push({ step: 'check', name: step.name ?? step.check, value: answer.error ?? answer.value, ok: !answer.error && Boolean(answer.value) });
  } else if (step.until !== undefined) {
    const started = Date.now();
    const end = started + (step.timeout ?? 15000);
    let answer;
    for (;;) {
      answer = await evaluate(step.until);
      if ((!answer.error && answer.value) || Date.now() > end) break;
      await sleep(100);
    }
    report.steps.push({ step: 'until', name: step.name ?? step.until, value: answer.error ?? answer.value, ms: Date.now() - started, ok: !answer.error && Boolean(answer.value) });
  } else if (step.painted !== undefined) {
    // The page as it is on screen (a screenshot) decoded by the page's own image decoder:
    // how many colours it holds, sampled. A canvas that draws nothing leaves the page's
    // background, one or two colours.
    const { data } = await cdp.send('Page.captureScreenshot', { format: 'png' });
    const answer = await evaluate('(' + countColours.toString() + ')(' + JSON.stringify(data) + ')');
    report.steps.push({ step: 'painted', name: step.name ?? 'at least ' + step.painted + ' colours on screen', value: answer.error ?? answer.value + ' colours', ok: !answer.error && answer.value >= step.painted });
  } else if (step.shot) {
    mkdirSync(dirname(resolve(step.shot)), { recursive: true });
    const { data } = await cdp.send('Page.captureScreenshot', { format: 'png' });
    writeFileSync(step.shot, Buffer.from(data, 'base64'));
    report.steps.push({ step: 'shot', name: step.shot, ok: true });
  } else {
    return false;
  }
  await sleep(step.wait ?? 150);
  return true;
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

function pageUrl(page) {
  const params = new URLSearchParams();
  if (page) params.set('page', page);
  for (const [k, v] of opts.query ?? []) params.set(k, v);
  const q = params.toString().replace(/\+/g, '%20');
  return base + (q ? '?' + q : '');
}

function stats(intervals) {
  if (!intervals.length) return { frames: 0 };
  const sorted = [...intervals].sort((a, b) => a - b);
  const at = (p) => sorted[Math.min(sorted.length - 1, Math.floor(p * sorted.length))];
  const mean = intervals.reduce((a, b) => a + b, 0) / intervals.length;
  const round = (n) => Math.round(n * 10) / 10;
  return {
    frames: intervals.length + 1,
    mean: round(mean), p50: round(at(0.5)), p95: round(at(0.95)), p99: round(at(0.99)), max: round(sorted[sorted.length - 1]),
    over33: intervals.filter((i) => i > 33.4).length,
  };
}

// --wheel-glide's sampler: each animation frame, the median move since the frame before of up to five
// leaf nodes of the accessibility mirror right of the page's first quarter (the content, not a side
// nav; they move with the content in the frame that draws it), and each wheel event the page heard.
const GLIDE_SAMPLER = '(' + function () {
  const W = { samples: [], wheels: [] };
  window.__glide = W;
  addEventListener('wheel', (e) => W.wheels.push([e.timeStamp, e.deltaY, e.deltaMode, e.wheelDeltaY]), { capture: true, passive: true });
  let anchors = [];
  let last = null;
  const pick = () => [...document.querySelectorAll('#gpui-a11y span')]
    .filter((e) => !e.childElementCount && e.textContent.trim())
    .filter((e) => { const r = e.getBoundingClientRect(); return r.left > innerWidth / 4 && r.top > 40 && r.bottom < innerHeight - 40; })
    .slice(0, 5);
  const frame = (t) => {
    anchors = anchors.filter((e) => e.isConnected);
    let fresh = false;
    if (anchors.length < 3) { anchors = pick(); fresh = true; }
    const tops = new Map(anchors.map((e) => [e, e.getBoundingClientRect().top]));
    const moves = [];
    if (last && !fresh) for (const [e, top] of tops) if (last.has(e)) moves.push(top - last.get(e));
    last = tops;
    if ([...tops.values()].some((top) => top < 0 || top > innerHeight)) anchors = [];
    moves.sort((a, b) => a - b);
    W.samples.push([t, moves.length ? moves[moves.length >> 1] : null]);
    requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);
}.toString() + ')()';

async function wheelGlide(cdp) {
  const at = { x: Math.round(width / 2), y: Math.round(height / 2) };
  const wheel = (dy) => cdp.send('Input.dispatchMouseEvent', { type: 'mouseWheel', ...at, deltaX: 0, deltaY: dy }).catch(() => {});
  const take = async () => {
    const answer = await cdp.send('Runtime.evaluate', { expression: 'JSON.stringify((() => { const W = window.__glide; return { samples: W.samples.splice(0), wheels: W.wheels.splice(0) }; })())', returnByValue: true });
    return JSON.parse(answer.result.value);
  };
  const r1 = (v) => Math.round(v * 10) / 10;
  const q = (v, k) => (v.length ? r1([...v].sort((a, b) => a - b)[Math.min(v.length - 1, Math.floor(v.length * k))]) : null);
  await cdp.send('Runtime.evaluate', { expression: GLIDE_SAMPLER });
  await sleep(500);
  await take();
  // A person's wheel: a notch every 60 ms, 20 down then 20 up.
  const started = Date.now();
  for (let i = 0; i < 40; i++) {
    const wait = started + i * 60 - Date.now();
    if (wait > 0) await sleep(wait);
    await wheel(i < 20 ? 100 : -100);
  }
  await sleep(500);
  const n = await take();
  const first = n.wheels.length ? n.wheels[0][0] : 0;
  const lastWheel = n.wheels.length ? n.wheels[n.wheels.length - 1][0] : 0;
  const during = n.samples.filter((s) => s[0] >= first && s[0] <= lastWheel);
  const known = during.filter((s) => s[1] !== null);
  const moved = known.filter((s) => Math.abs(s[1]) >= 0.5);
  const steps = moved.map((s) => Math.abs(s[1]));
  const notches = {
    sent: n.wheels.length,
    frames: during.length,
    unknown: during.length - known.length,
    movedShare: during.length ? r1((100 * moved.length) / during.length) : null,
    movedShareRead: known.length ? r1((100 * moved.length) / known.length) : null,
    stepMax: steps.length ? r1(Math.max(...steps)) : null,
    stepP50: q(steps, 0.5),
    events: [...new Set(n.wheels.map((w) => w[1] + '/' + w[2] + '/' + w[3]))].slice(0, 4),
  };
  // Precise input: deltaY 4 a frame, 0.5 s down then up; the lag from each event to the frame that moved after it.
  for (const dy of [4, -4]) {
    const from = Date.now();
    while (Date.now() - from < 500) { await wheel(dy); await sleep(5); }
  }
  await sleep(300);
  const p = await take();
  const movedFrames = p.samples.filter((s) => s[1] !== null && Math.abs(s[1]) >= 0.5);
  const lags = [];
  for (const [t] of p.wheels) { const f = movedFrames.find((s) => s[0] >= t); if (f) lags.push(f[0] - t); }
  const precise = { sent: p.wheels.length, lagP50: q(lags, 0.5), lagP95: q(lags, 0.95), stepMax: movedFrames.length ? r1(Math.max(...movedFrames.map((s) => Math.abs(s[1])))) : null };
  return { notches, precise };
}

// One step of --steps, dispatched as the user's input.
async function inputStep(cdp, step) {
  const mouse = (type, x, y, extra = {}) => cdp.send('Input.dispatchMouseEvent', { type, x, y, button: 'left', ...extra });
  if (step.drag) {
    const [x1, y1, x2, y2] = step.drag;
    await mouse('mouseMoved', x1, y1, { button: 'none' });
    await mouse('mousePressed', x1, y1, { buttons: 1, clickCount: 1 });
    for (let i = 1; i <= 8; i++) {
      await mouse('mouseMoved', x1 + ((x2 - x1) * i) / 8, y1 + ((y2 - y1) * i) / 8, { buttons: 1 });
      await sleep(16);
    }
    await mouse('mouseReleased', x2, y2, { buttons: 0, clickCount: 1 });
  } else if (step.click) {
    const [x, y] = step.click;
    await mouse('mouseMoved', x, y, { button: 'none' });
    await mouse('mousePressed', x, y, { buttons: 1, clickCount: 1 });
    await mouse('mouseReleased', x, y, { buttons: 0, clickCount: 1 });
  } else if (step.key) {
    const key = step.key;
    const upper = key.length === 1 ? key.toUpperCase() : key;
    const modifiers = (step.ctrl ? 2 : 0) | (step.shift ? 8 : 0);
    const code = key.length === 1 ? 'Key' + upper : key;
    const keyCode = key.length === 1 ? upper.charCodeAt(0) : ({ Enter: 13, Backspace: 8, ArrowLeft: 37, ArrowRight: 39, Home: 36, End: 35 })[key] ?? 0;
    await cdp.send('Input.dispatchKeyEvent', { type: 'rawKeyDown', key, code, windowsVirtualKeyCode: keyCode, modifiers });
    await cdp.send('Input.dispatchKeyEvent', { type: 'keyUp', key, code, windowsVirtualKeyCode: keyCode, modifiers });
  } else if (step.type) {
    await cdp.send('Input.insertText', { text: step.type });
  }
  await sleep(step.wait ?? 150);
}

async function checkPage(port, url, shot) {
  const target = await (await fetch('http://127.0.0.1:' + port + '/json/new?' + encodeURIComponent('about:blank'), { method: 'PUT' })).json();
  const cdp = new Cdp(target.webSocketDebuggerUrl);
  await cdp.open();
  const report = { url, console: [], exceptions: [], panics: [], steps: [] };
  cdp.on((msg) => {
    if (msg.method === 'Runtime.consoleAPICalled') {
      const text = msg.params.args.map((a) => a.value ?? a.description ?? '').join(' ');
      report.console.push({ type: msg.params.type, text });
      if (text.includes('panicked at')) report.panics.push(text);
    } else if (msg.method === 'Runtime.exceptionThrown') {
      const d = msg.params.exceptionDetails;
      const text = (d.exception?.description ?? d.text ?? '') + '';
      report.exceptions.push(text);
      if (text.includes('panicked at')) report.panics.push(text);
    } else if (msg.method === 'Log.entryAdded') {
      const e = msg.params.entry;
      if (e.level === 'error') report.console.push({ type: 'log-error', text: e.text + (e.url ? ' (' + e.url + ')' : '') });
    }
  });
  await cdp.send('Runtime.enable');
  await cdp.send('Log.enable');
  await cdp.send('Page.enable');
  await cdp.send('Emulation.setFocusEmulationEnabled', { enabled: true }).catch(() => {});
  if (opts.pinch) {
    // A phone: a narrow page that honours its viewport tag, and touches for a pointer.
    await cdp.send('Emulation.setDeviceMetricsOverride', { width: 390, height: 844, deviceScaleFactor: 2, mobile: true });
    await cdp.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
  }
  if (opts.cpu) await cdp.send('Emulation.setCPUThrottlingRate', { rate: opts.cpu });
  if (opts.dpr && !opts.pinch) {
    const [w, h] = (opts.size ?? '1300x900').split('x').map(Number);
    await cdp.send('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: opts.dpr, mobile: false });
  }
  for (const source of opts.init ?? []) await cdp.send('Page.addScriptToEvaluateOnNewDocument', { source });
  if (opts.grant?.length) await cdp.send('Browser.grantPermissions', { origin: new URL(url).origin, permissions: opts.grant });
  const network = (opts.steps ?? []).some((step) => 'offline' in step || 'block' in step) || opts.block?.length ? new Network(cdp) : null;
  await network?.start(port);
  const loaded = new Promise((r) => cdp.on((m) => { if (m.method === 'Page.loadEventFired') r(); }));
  const started = Date.now();
  await cdp.send('Page.navigate', { url });
  await Promise.race([loaded, sleep(60000)]);
  report.loadMs = Date.now() - started;
  await sleep(waitMs);
  for (const step of opts.steps ?? []) {
    if (!(await pageStep(cdp, network, step, report))) await inputStep(cdp, step);
  }
  const sampled = await cdp.send('Runtime.evaluate', {
    expression: '(' + function (ms) {
      return new Promise((resolve) => {
        const times = [];
        const end = performance.now() + ms;
        const tick = (t) => { times.push(t); if (t < end) requestAnimationFrame(tick); else resolve(times); };
        requestAnimationFrame(tick);
        setTimeout(() => resolve(times), ms + 5000);
      });
    }.toString() + ')(' + sampleMs + ')',
    awaitPromise: true,
    returnByValue: true,
  }).catch((e) => ({ result: { value: [] }, error: e.message }));
  const times = sampled.result?.value ?? [];
  report.frameTiming = stats(times.slice(1).map((t, i) => t - times[i]));
  const info = await cdp.send('Runtime.evaluate', {
    expression: 'JSON.stringify({renderer: (() => { try { const c = document.createElement("canvas"); const g = c.getContext("webgl2"); const e = g && g.getExtension("WEBGL_debug_renderer_info"); return e ? g.getParameter(e.UNMASKED_RENDERER_WEBGL) : null; } catch { return null; } })(), webgpu: !!navigator.gpu, memory: performance.memory ? performance.memory.usedJSHeapSize : null})',
    returnByValue: true,
  }).catch(() => null);
  if (info?.result?.value) Object.assign(report, JSON.parse(info.result.value));
  report.expected = [];
  for (const selector of opts.expect ?? []) {
    const found = await cdp.send('Runtime.evaluate', {
      expression: 'document.querySelectorAll(' + JSON.stringify(selector) + ').length',
      returnByValue: true,
    }).catch(() => null);
    report.expected.push({ selector, count: found?.result?.value ?? 0 });
  }
  if (opts.eval) {
    const answer = await cdp.send('Runtime.evaluate', { expression: opts.eval, awaitPromise: true, returnByValue: true }).catch((e) => ({ error: e.message }));
    report.evaluated = answer.error ?? answer.exceptionDetails?.exception?.description ?? answer.result?.value ?? null;
  }
  if (opts.wheel) {
    // A listener on the window hears each wheel after the canvas's own, and so knows
    // whether the app prevented the browser's default for it.
    await cdp.send('Runtime.evaluate', {
      expression: 'window.__wheels = []; window.addEventListener("wheel", (e) => window.__wheels.push([e.ctrlKey, e.defaultPrevented]))',
    });
    const at = { x: Math.round(width / 2), y: Math.round(height / 2) };
    for (const modifiers of [0, 2]) {
      await cdp.send('Input.dispatchMouseEvent', { type: 'mouseWheel', ...at, deltaX: 0, deltaY: 120, modifiers }).catch(() => {});
      await sleep(300);
    }
    const heard = await cdp.send('Runtime.evaluate', { expression: 'JSON.stringify(window.__wheels)', returnByValue: true }).catch(() => null);
    const wheels = JSON.parse(heard?.result?.value ?? '[]');
    const prevented = (ctrl) => wheels.find((w) => w[0] === ctrl)?.[1];
    report.wheel = { plainPrevented: prevented(false), ctrlPrevented: prevented(true) };
  }
  if (opts.wheelGlide) report.wheelGlide = await wheelGlide(cdp);
  if (opts.pinch) {
    // Two fingers that start close together and move apart, as touches the browser's own
    // gesture recognition sees.
    const fingers = (gap) => [{ x: 195 - gap, y: 420, id: 1 }, { x: 195 + gap, y: 420, id: 2 }];
    try {
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: fingers(20) });
      for (let gap = 30; gap <= 150; gap += 10) {
        await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: fingers(gap) });
        await sleep(16);
      }
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    } catch (e) {
      report.pinchError = e.message;
    }
    await sleep(500);
    const scale = await cdp.send('Runtime.evaluate', { expression: 'window.visualViewport ? window.visualViewport.scale : 1', returnByValue: true }).catch(() => null);
    report.pinch = { scale: scale?.result?.value ?? null, viewport: null };
    const meta = await cdp.send('Runtime.evaluate', { expression: 'document.querySelector("meta[name=viewport]")?.content ?? null', returnByValue: true }).catch(() => null);
    report.pinch.viewport = meta?.result?.value ?? null;
    // What the fingers were on, and what it and its ancestors let the browser do.
    const under = await cdp.send('Runtime.evaluate', {
      expression: '(() => { const chain = []; for (let e = document.elementFromPoint(195, 420); e; e = e.parentElement) chain.push(e.tagName.toLowerCase() + (e.id ? "#" + e.id : "") + ":" + getComputedStyle(e).touchAction); return chain.join(" < "); })()',
      returnByValue: true,
    }).catch(() => null);
    report.pinch.under = under?.result?.value ?? null;
  }
  if (shot) {
    const { data } = await cdp.send('Page.captureScreenshot', { format: 'png' });
    writeFileSync(shot, Buffer.from(data, 'base64'));
    report.screenshot = shot;
  }
  cdp.close();
  network?.close();
  await fetch('http://127.0.0.1:' + port + '/json/close/' + target.id).catch(() => {});
  return report;
}

const host = opts.host ? await staticHost({ dir: opts.host, port, extra: (path, req, res) => counter('/' + path, req, res) }) : null;
const server = opts.serve ? await serve(opts.serve) : host?.server ?? null;
let urls = [...opts.urls];
if (opts.allPages) {
  const listed = await fetch(base + 'pages.json').then((r) => (r.ok ? r.json() : null)).catch(() => null);
  if (!listed) fail('--all-pages reads pages.json beside the gallery; pass --pages instead');
  opts.pages.push(...listed);
}
urls.push(...opts.pages.map(pageUrl));
if (!urls.length) urls.push(pageUrl(null));
if (opts.outDir) mkdirSync(opts.outDir, { recursive: true });

const profile = mkdtempSync(join(tmpdir(), 'browser-check-'));
const angle = opts.gpu ? (process.platform === 'win32' ? ['--use-angle=d3d11'] : []) : ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'];
const chrome = spawn(findChrome(), [
  '--headless=new', '--remote-debugging-port=0', '--user-data-dir=' + profile, '--no-first-run', '--no-default-browser-check',
  // An elevated Chrome relaunches itself de-elevated and the process started here exits,
  // which reads as Chrome quitting: keep it in the process this tool watches.
  '--do-not-de-elevate',
  '--window-size=' + width + ',' + height, '--enable-unsafe-webgpu', '--disable-background-timer-throttling',
  '--disable-renderer-backgrounding', '--disable-backgrounding-occluded-windows', ...angle,
  // A desktop Chrome zooms the page under a touch pinch only when told to.
  ...(opts.pinch ? ['--enable-pinch', '--touch-events=enabled', '--enable-viewport'] : []), ...(opts.chromeFlags ?? []), 'about:blank',
], { stdio: 'ignore' });

let failed = false;
const reports = [];
try {
  const port = await devtoolsPort(profile, chrome);
  for (const [i, url] of urls.entries()) {
    const name = opts.pages[i - opts.urls.length] ?? 'page-' + i;
    const shot = opts.outDir ? join(opts.outDir, name.replace(/[^A-Za-z0-9_-]+/g, '_') + '.png') : urls.length === 1 ? opts.out : null;
    const report = await checkPage(port, url, shot);
    const t = report.frameTiming;
    const slow = opts.maxP95 !== undefined && t.frames && t.p95 > opts.maxP95;
    const missing = report.expected.filter((e) => !e.count);
    // A plain wheel is the app's (the page behind the canvas must not scroll); a Ctrl+wheel
    // over a page that does not zoom itself is the browser's.
    const wheelWrong = report.wheel && (report.wheel.plainPrevented !== true || report.wheel.ctrlPrevented !== false);
    const zoomed = report.pinch && report.pinch.scale > 1.2;
    const pinchWrong = report.pinch && (opts.pinch === 'page') !== zoomed;
    const stepsFailed = report.steps.some((step) => !step.ok);
    const consoleErrors = opts.noConsoleErrors ? report.console.filter((c) => c.type === 'error' || c.type === 'log-error').length : 0;
    report.ok = !report.panics.length && !report.exceptions.length && !slow && !missing.length && !wheelWrong && !pinchWrong && !stepsFailed && !consoleErrors;
    failed ||= !report.ok;
    reports.push(report);
    console.log((report.ok ? 'ok   ' : 'FAIL ') + url + '  frames ' + (t.frames ?? 0) + ', mean ' + t.mean + ' ms, p95 ' + t.p95 +
      ' ms, max ' + t.max + ' ms' + (report.panics.length ? ', PANIC' : '') + (report.exceptions.length ? ', ' + report.exceptions.length + ' exceptions' : '') +
      (slow ? ', slow' : '') + (stepsFailed ? ', a step failed' : '') + (consoleErrors ? ', ' + consoleErrors + ' console errors' : ''));
    for (const s of report.steps) {
      const value = s.value === undefined ? '' : ': ' + (typeof s.value === 'string' ? s.value : JSON.stringify(s.value));
      log('  ' + (s.ok ? 'step ' : 'STEP FAILED ') + (s.step === 'eval' || s.step === 'check' || s.step === 'until' || s.step === 'painted' ? s.step + ' ' + s.name : s.step === 'shot' ? 'shot ' + s.name : s.step) + (s.ms !== undefined ? ' (' + s.ms + ' ms)' : '') + value.slice(0, 400));
    }
    for (const e of report.expected) log('  ' + (e.count ? 'found ' : 'MISSING ') + e.count + ' x ' + e.selector);
    if (report.wheel) log('  ' + (wheelWrong ? 'WRONG ' : '') + 'wheel: the app ' + (report.wheel.plainPrevented ? 'took' : 'left') + ' a plain wheel and ' + (report.wheel.ctrlPrevented ? 'took' : 'left') + ' a Ctrl+wheel');
    if (report.wheelGlide) {
      const { notches: n, precise: p } = report.wheelGlide;
      log('  wheel glide: ' + n.sent + ' notches, the content moved on ' + n.movedShare + '% of ' + n.frames + ' frames (' + n.movedShareRead + '% of the ' + (n.frames - n.unknown) + ' read), largest step ' + n.stepMax +
        ' px (median ' + n.stepP50 + '); precise (4 px a frame): lag p50 ' + p.lagP50 + ' ms, p95 ' + p.lagP95 + ' ms, largest step ' + p.stepMax + ' px; events ' + n.events.join(', '));
    }
    for (const p of report.panics) log('  panic: ' + p.split('\n')[0]);
    for (const e of report.exceptions.slice(0, 5)) log('  exception: ' + e.split('\n')[0]);
    for (const c of report.console.filter((c) => c.type === 'error' || c.type === 'log-error').slice(0, 5)) log('  ' + c.type + ': ' + c.text.split('\n')[0]);
    if (report.pinch) log('  ' + (pinchWrong ? 'WRONG ' : '') + 'pinch: the page is at ' + report.pinch.scale + 'x after a two-finger pinch (viewport: ' + report.pinch.viewport + '; under the fingers: ' + report.pinch.under + ')' + (report.pinchError ? ' [' + report.pinchError + ']' : ''));
    if (report.evaluated !== undefined) log('  evaluated: ' + (typeof report.evaluated === 'string' ? report.evaluated : JSON.stringify(report.evaluated)));
    if (report.renderer) log('  renderer: ' + report.renderer + (report.webgpu ? ' (WebGPU available)' : ''));
  }
} finally {
  chrome.kill();
  server?.close();
  await sleep(300);
  try { rmSync(profile, { recursive: true, force: true }); } catch {}
}
if (opts.json) writeFileSync(opts.json, JSON.stringify(reports, null, 2));
process.exit(failed ? 1 : 0);
