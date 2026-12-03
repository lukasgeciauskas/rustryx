#!/usr/bin/env node
// Captures upstream Astryx's Storybook stories one by one, for a side-by-side check of the
// port (docs/PLAN.md, M21 stage 2): each story's rendered root, cropped, as a PNG.
// Node's built-ins only, headless Chrome over the DevTools protocol, as browser-check.mjs.
//
//   node tools/storybook-shots.mjs --dist ../Astryx/apps/storybook/dist --out-dir shots/sb \
//     [--match core-button] [--first] [--theme neutral] [--mode light] [--dir ltr] [--list]
//
// Build the Storybook first without installing anything (pnpm 11 installs before a run):
//   cd ../Astryx/apps/storybook && node ../../scripts/generate-i18n-runtime.mjs &&
//   STORYBOOK_DISABLE_TELEMETRY=1 node_modules/.bin/storybook build -o dist
//
// --match keeps stories whose id contains any of the comma-separated strings; --first keeps
// each component's first story; --list prints the chosen ids and stops.

import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { extname, join, resolve } from 'node:path';

const argv = process.argv.slice(2);
const opt = (name, fallback) => {
  const i = argv.indexOf('--' + name);
  return i >= 0 && argv[i + 1] && !argv[i + 1].startsWith('--') ? argv[i + 1] : fallback;
};
const flag = (name) => argv.includes('--' + name);
const dist = resolve(opt('dist', '../Astryx/apps/storybook/dist'));
const outDir = resolve(opt('out-dir', 'shots/storybook'));
const port = Number(opt('port', '8091'));
const [width, height] = opt('size', '1280x900').split('x').map(Number);
const waitMs = Number(opt('wait', '400'));
const globals = 'astryxTheme:' + opt('theme', 'neutral') + ';colorMode:' + opt('mode', 'light') + ';direction:' + opt('dir', 'ltr');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const fail = (m) => { console.error('storybook-shots: ' + m); process.exit(2); };

const index = JSON.parse(readFileSync(join(dist, 'index.json'), 'utf8'));
let stories = Object.values(index.entries ?? index.stories).filter((e) => e.type === 'story');
const match = opt('match', '');
if (match) {
  const parts = match.toLowerCase().split(',');
  stories = stories.filter((s) => parts.some((p) => s.id.includes(p)));
}
if (flag('first')) {
  const seen = new Set();
  stories = stories.filter((s) => (seen.has(s.title) ? false : (seen.add(s.title), true)));
}
if (flag('list')) {
  for (const s of stories) console.log(s.id + '\t' + s.title + ' / ' + s.name);
  process.exit(0);
}
if (!stories.length) fail('no story matches');

function findChrome() {
  if (process.env.CHROME) return process.env.CHROME;
  const c = process.platform === 'win32'
    ? [join(process.env.PROGRAMFILES ?? 'C:/Program Files', 'Google/Chrome/Application/chrome.exe'),
       join(process.env['PROGRAMFILES(X86)'] ?? 'C:/Program Files (x86)', 'Google/Chrome/Application/chrome.exe'),
       join(process.env.LOCALAPPDATA ?? '', 'Google/Chrome/Application/chrome.exe')]
    : process.platform === 'darwin'
      ? ['/Applications/Google Chrome.app/Contents/MacOS/Google Chrome']
      : ['/usr/bin/google-chrome', '/usr/bin/chromium', '/usr/bin/chromium-browser'];
  return c.find((p) => existsSync(p)) ?? fail('no Chrome found; set CHROME');
}

const MIME = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8', '.svg': 'image/svg+xml', '.json': 'application/json', '.png': 'image/png',
  '.jpg': 'image/jpeg', '.woff2': 'font/woff2', '.woff': 'font/woff', '.ttf': 'font/ttf', '.mp4': 'video/mp4', '.webm': 'video/webm', '.vtt': 'text/vtt' };
const server = createServer((req, res) => {
  const path = decodeURIComponent(req.url.split(/[?#]/)[0]).replace(/^\/+/, '') || 'index.html';
  if (path.split('/').includes('..')) { res.writeHead(403).end(); return; }
  try {
    const file = join(dist, path);
    res.writeHead(200, { 'Content-Type': MIME[extname(file)] ?? 'application/octet-stream' });
    res.end(readFileSync(file));
  } catch { res.writeHead(404).end(); }
});
await new Promise((r) => server.listen(port, '127.0.0.1', r));

class Cdp {
  constructor(url) {
    this.ws = new WebSocket(url); this.id = 0; this.pending = new Map(); this.listeners = [];
    this.ws.addEventListener('message', (event) => {
      const msg = JSON.parse(typeof event.data === 'string' ? event.data : Buffer.from(event.data).toString());
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        msg.error ? reject(new Error(msg.error.message)) : resolve(msg.result);
      } else if (msg.method) for (const l of this.listeners) l(msg);
    });
  }
  open() { return new Promise((res, rej) => { this.ws.addEventListener('open', res, { once: true }); this.ws.addEventListener('error', rej, { once: true }); }); }
  send(method, params = {}) { const id = ++this.id; this.ws.send(JSON.stringify({ id, method, params })); return new Promise((res, rej) => this.pending.set(id, { resolve: res, reject: rej })); }
  on(fn) { this.listeners.push(fn); }
}

const profile = mkdtempSync(join(tmpdir(), 'storybook-shots-'));
const chrome = spawn(findChrome(), ['--headless=new', '--remote-debugging-port=0', '--user-data-dir=' + profile,
  '--window-size=' + width + ',' + height, '--hide-scrollbars', '--no-first-run', '--no-default-browser-check',
  // An elevated Chrome relaunches itself de-elevated and the process started here exits,
  // which reads as Chrome quitting: keep it in the process this tool watches.
  '--do-not-de-elevate',
  '--use-angle=swiftshader', '--enable-unsafe-swiftshader', 'about:blank'], { stdio: 'ignore' });
let devtools;
for (let i = 0; i < 300 && !devtools; i++) {
  const f = join(profile, 'DevToolsActivePort');
  if (existsSync(f)) devtools = Number(readFileSync(f, 'utf8').split('\n')[0]);
  else await sleep(100);
}
if (!devtools) fail('Chrome did not open its DevTools port');
const target = await (await fetch('http://127.0.0.1:' + devtools + '/json/new?about:blank', { method: 'PUT' })).json();
const cdp = new Cdp(target.webSocketDebuggerUrl);
await cdp.open();
const errors = [];
cdp.on((m) => { if (m.method === 'Runtime.exceptionThrown') errors.push(m.params.exceptionDetails?.exception?.description ?? m.params.exceptionDetails?.text); });
await cdp.send('Page.enable');
await cdp.send('Runtime.enable');
await cdp.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
mkdirSync(outDir, { recursive: true });

let done = 0;
for (const story of stories) {
  const url = 'http://127.0.0.1:' + port + '/iframe.html?id=' + encodeURIComponent(story.id) + '&viewMode=story&globals=' + encodeURIComponent(globals);
  const loaded = new Promise((r) => { const l = (m) => { if (m.method === 'Page.loadEventFired') r(); }; cdp.on(l); });
  await cdp.send('Page.navigate', { url });
  await Promise.race([loaded, sleep(20000)]);
  // The story has rendered once the root holds elements; then fonts and effects settle.
  for (let i = 0; i < 150; i++) {
    const ready = await cdp.send('Runtime.evaluate', {
      expression: '(() => { const r = document.getElementById("storybook-root"); return !!r && r.querySelector("*") !== null && document.fonts.status === "loaded"; })()',
      returnByValue: true,
    });
    if (ready.result.value) break;
    await sleep(100);
  }
  await sleep(waitMs);
  // The union of the root's visible descendants (a theme wrapper can be display: contents).
  const rect = await cdp.send('Runtime.evaluate', {
    expression: 'JSON.stringify((() => { const r = document.getElementById("storybook-root"); let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity; for (const el of r ? r.querySelectorAll("*") : []) { const b = el.getBoundingClientRect(); if (b.width < 1 || b.height < 1) continue; x0 = Math.min(x0, b.left); y0 = Math.min(y0, b.top); x1 = Math.max(x1, b.right); y1 = Math.max(y1, b.bottom); } if (!isFinite(x0)) return { x: 0, y: 0, w: 1, h: 1 }; return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }; })())',
    returnByValue: true,
  });
  const b = JSON.parse(rect.result.value);
  if (flag('debug')) console.log(story.id, JSON.stringify(b), errors.slice(-3));
  const clip = { x: Math.max(0, b.x), y: Math.max(0, b.y), width: Math.min(b.w, width), height: Math.min(b.h, 4000), scale: 1 };
  const { data } = await cdp.send('Page.captureScreenshot', { format: 'png', clip, captureBeyondViewport: true });
  writeFileSync(join(outDir, story.id + '.png'), Buffer.from(data, 'base64'));
  done += 1;
  if (done % 20 === 0) console.log('PROGRESS: ' + done + '/' + stories.length + ' stories');
}
console.log('captured ' + done + ' stories into ' + outDir + (errors.length ? ' (' + errors.length + ' page exceptions)' : ''));
chrome.kill();
server.close();
try { rmSync(profile, { recursive: true, force: true }); } catch {}
process.exit(0);
