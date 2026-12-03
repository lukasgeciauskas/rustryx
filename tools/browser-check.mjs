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
//   --serve DIR          serve DIR on --port (default 8080) for the run
//   --gpu                the real GPU (--use-angle=d3d11 on Windows, default ANGLE elsewhere);
//                        otherwise SwiftShader, Chrome's software renderer
//   --chrome PATH        Chrome's executable (default: the usual install paths, or $CHROME)
//   --size WxH           the window (default 1300x900)
//   --wait MS            time after load before sampling (default 4000)
//   --sample MS          how long to sample frames (default 3000)
//   --out PNG            the screenshot (one page); --out-dir DIR for one per page
//   --json FILE          write the report as JSON
//   --max-p95 MS         fail a page whose 95th-percentile frame interval is above MS
//   --expect SELECTOR    fail a page where no element matches the CSS selector (repeatable;
//                        each match count is reported): DOM overlays such as a credential
//                        field's input[autocomplete=username] or a DOM host's [data-gpui-host]
//   --wheel              send a wheel and a Ctrl+wheel to the page's middle and fail unless the
//                        app took the first and left the second to the browser (its zoom,
//                        which is also how a trackpad's pinch arrives; fork patch R55)
//   --pinch page|app     as a phone (390x844, touch): pinch the page's middle with two fingers
//                        and fail unless the page zoomed (page) or did not (app); what an
//                        app chose with web_start::zoom_page_on_pinch (fork patch R56)
//   --eval JS            run an expression in the page after the wait and print its value (a
//                        promise is awaited): fill and send a form, then say what the page
//                        shows
//   --quiet              print only the summary lines

import { spawn } from 'node:child_process';
import { createServer } from 'node:http';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { extname, join, resolve } from 'node:path';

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
    case '--port': opts.port = Number(next()); break;
    case '--gpu': opts.gpu = true; break;
    case '--chrome': opts.chrome = next(); break;
    case '--size': opts.size = next(); break;
    case '--wait': opts.wait = Number(next()); break;
    case '--sample': opts.sample = Number(next()); break;
    case '--out': opts.out = next(); break;
    case '--out-dir': opts.outDir = next(); break;
    case '--json': opts.json = next(); break;
    case '--max-p95': opts.maxP95 = Number(next()); break;
    case '--expect': (opts.expect ??= []).push(next()); break;
    case '--wheel': opts.wheel = true; break;
    case '--eval': opts.eval = next(); break;
    case '--pinch': opts.pinch = next(); if (!['page', 'app'].includes(opts.pinch)) fail('--pinch takes page or app'); break;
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
function serve(dir) {
  const root = resolve(dir);
  const server = createServer((req, res) => {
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

async function checkPage(port, url, shot) {
  const target = await (await fetch('http://127.0.0.1:' + port + '/json/new?' + encodeURIComponent('about:blank'), { method: 'PUT' })).json();
  const cdp = new Cdp(target.webSocketDebuggerUrl);
  await cdp.open();
  const report = { url, console: [], exceptions: [], panics: [] };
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
  const loaded = new Promise((r) => cdp.on((m) => { if (m.method === 'Page.loadEventFired') r(); }));
  const started = Date.now();
  await cdp.send('Page.navigate', { url });
  await Promise.race([loaded, sleep(60000)]);
  report.loadMs = Date.now() - started;
  await sleep(waitMs);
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
  await fetch('http://127.0.0.1:' + port + '/json/close/' + target.id).catch(() => {});
  return report;
}

const server = opts.serve ? await serve(opts.serve) : null;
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
  ...(opts.pinch ? ['--enable-pinch', '--touch-events=enabled', '--enable-viewport'] : []), 'about:blank',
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
    report.ok = !report.panics.length && !report.exceptions.length && !slow && !missing.length && !wheelWrong && !pinchWrong;
    failed ||= !report.ok;
    reports.push(report);
    console.log((report.ok ? 'ok   ' : 'FAIL ') + url + '  frames ' + (t.frames ?? 0) + ', mean ' + t.mean + ' ms, p95 ' + t.p95 +
      ' ms, max ' + t.max + ' ms' + (report.panics.length ? ', PANIC' : '') + (report.exceptions.length ? ', ' + report.exceptions.length + ' exceptions' : '') +
      (slow ? ', slow' : ''));
    for (const e of report.expected) log('  ' + (e.count ? 'found ' : 'MISSING ') + e.count + ' x ' + e.selector);
    if (report.wheel) log('  ' + (wheelWrong ? 'WRONG ' : '') + 'wheel: the app ' + (report.wheel.plainPrevented ? 'took' : 'left') + ' a plain wheel and ' + (report.wheel.ctrlPrevented ? 'took' : 'left') + ' a Ctrl+wheel');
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
