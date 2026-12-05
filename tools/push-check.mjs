#!/usr/bin/env node
// The LAM ASM example's Web Push test, end to end in headless Chrome, with Node's built-ins only
// (docs/LAM_ASM.md, "What needs a real machine"). After cargo xtask web --app lam-asm --release
// (or, for an app in another repository with the same push test, rustryx web build --release):
//
//   node tools/push-check.mjs [--dir target/web/lam-asm] [--port 8093] [--gpu] [--path PATH]
//
// --path is the page to open, where {vapid} stands for the public key (default
// /?signed-in&vapid={vapid}#/settings/display, the example's Settings, Display). The key pair
// and the subscription are kept in target/push-test/ under the directory it runs in.
//
// It serves the build as a static host does, grants the page notifications, opens Settings,
// Display with ?vapid= (a key pair from tools/push-test.mjs, made if missing), presses the
// app's "Send test pushes to this browser" through the accessibility mirror, and checks that
// the browser subscribed and the page shows the subscription. Then:
// - tools/push-test.mjs sends a push to it, which the push service (FCM) must take (201: the
//   payload's encryption and the VAPID signature are accepted). Headless Chrome keeps no
//   connection to FCM, so the push itself never arrives here; a real browser shows it.
// - DevTools hands the service worker a push of its own, which it must show with its title,
//   body and url.
// - "Stop test pushes" must end the subscription.
// Exits with 1 when a check fails.

import { staticHost } from './static-host.mjs';
import { execFileSync, spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const args = process.argv.slice(2);
const opt = (name, fallback) => { const at = args.indexOf(name); return at >= 0 ? args[at + 1] : fallback; };
const dir = opt('--dir', 'target/web/lam-asm');
const port = Number(opt('--port', '8093'));
const gpu = args.includes('--gpu');
const path = opt('--path', '/?signed-in&vapid={vapid}#/settings/display');
// The sender beside this file, wherever it runs from.
const pushTest = fileURLToPath(new URL('./push-test.mjs', import.meta.url));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const log = (...a) => console.log(...a);

function findChrome() {
  if (process.env.CHROME) return process.env.CHROME;
  const candidates = process.platform === 'win32'
    ? [join(process.env.PROGRAMFILES ?? 'C:/Program Files', 'Google/Chrome/Application/chrome.exe'), join(process.env['PROGRAMFILES(X86)'] ?? 'C:/Program Files (x86)', 'Google/Chrome/Application/chrome.exe'), join(process.env.LOCALAPPDATA ?? '', 'Google/Chrome/Application/chrome.exe')]
    : process.platform === 'darwin' ? ['/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'] : ['/usr/bin/google-chrome', '/usr/bin/google-chrome-stable', '/usr/bin/chromium', '/usr/bin/chromium-browser'];
  const found = candidates.find((path) => existsSync(path));
  if (!found) throw new Error('no Chrome found: set CHROME');
  return found;
}

if (!existsSync(join(dir, 'index.html'))) { console.error('push-check: no build in ' + dir + ' (cargo xtask web --app lam-asm --release --no-serve, or rustryx web build --release)'); process.exit(1); }
const keysFile = 'target/push-test/vapid.json';
if (!existsSync(keysFile)) execFileSync(process.execPath, [pushTest, 'keys'], { stdio: 'ignore' });
const keys = JSON.parse(readFileSync(keysFile, 'utf8'));
const host = await staticHost({ dir, port });
const profile = mkdtempSync(join(tmpdir(), 'push-check-'));
const debugPort = port + 1000;
const chrome = spawn(findChrome(), ['--headless=new', '--do-not-de-elevate', '--no-first-run', '--no-default-browser-check', '--remote-debugging-port=' + debugPort, '--user-data-dir=' + profile, '--window-size=1300,900',
  ...(gpu ? ['--use-angle=' + (process.platform === 'win32' ? 'd3d11' : 'default'), '--enable-gpu'] : ['--use-angle=swiftshader', '--enable-unsafe-swiftshader']), 'about:blank'], { stdio: 'ignore' });
let id = 0; let ws; const pending = new Map(); const errors = []; const listeners = [];
const send = (method, params = {}) => new Promise((resolve, reject) => { const i = ++id; pending.set(i, { resolve, reject }); ws.send(JSON.stringify({ id: i, method, params })); });
const failures = [];
const check = (ok, what) => { log((ok ? 'ok   ' : 'FAIL ') + what); if (!ok) failures.push(what); };
const BUTTON = (label) => "[...document.querySelectorAll('[role=button], button')].find((e) => " + JSON.stringify(label) + " === ((e.getAttribute('aria-label') || '') + e.textContent).trim() || ((e.getAttribute('aria-label') || '') + e.textContent).includes(" + JSON.stringify(label) + "))";
try {
  for (let i = 0; i < 100; i++) { try { await (await fetch('http://127.0.0.1:' + debugPort + '/json/version')).json(); break; } catch { await sleep(200); } }
  const target = await (await fetch('http://127.0.0.1:' + debugPort + '/json/new?about:blank', { method: 'PUT' })).json();
  ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((r) => ws.addEventListener('open', r, { once: true }));
  ws.addEventListener('message', (e) => {
    const m = JSON.parse(e.data);
    if (m.id && pending.has(m.id)) { const p = pending.get(m.id); pending.delete(m.id); m.error ? p.reject(new Error(m.error.message)) : p.resolve(m.result); return; }
    if (m.method === 'Runtime.exceptionThrown') errors.push(m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text);
    if (m.method === 'Runtime.consoleAPICalled' && m.params.type === 'error') errors.push(m.params.args.map((a) => a.value ?? a.description).join(' '));
    for (const listener of listeners) listener(m);
  });
  await send('Runtime.enable'); await send('Page.enable');
  await send('Browser.grantPermissions', { origin: host.origin, permissions: ['notifications'] });
  const ev = async (expression) => { const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text); return r.result.value; };
  const until = async (expr, ms) => { const end = Date.now() + ms; for (;;) { const v = await ev(expr).catch(() => null); if (v) return v; if (Date.now() > end) return null; await sleep(300); } };
  await send('Page.navigate', { url: host.origin + path.replace('{vapid}', keys.publicKey) });
  check(await until("performance.getEntriesByName('rustryx:interactive').length > 0", 90000), 'the app drew');
  check(await until('navigator.serviceWorker.ready.then(() => true)', 30000), 'the service worker is ready');
  check(await until(BUTTON('Send test pushes to this browser') + ' && true', 15000), 'Settings offers the push test');
  // An accessibility press lands where the button is drawn: scroll it into view first.
  for (let i = 0; i < 12; i++) {
    const inView = await ev('(() => { const r = ' + BUTTON('Send test pushes to this browser') + '.getBoundingClientRect(); return r.top >= 0 && r.bottom <= innerHeight; })()');
    if (inView) break;
    await send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: 650, y: 450, deltaX: 0, deltaY: 300 });
    await sleep(200);
  }
  await ev(BUTTON('Send test pushes to this browser') + '.click()');
  const sub = await until("navigator.serviceWorker.ready.then((r) => r.pushManager.getSubscription()).then((s) => s && JSON.stringify(s))", 45000);
  check(sub, 'the app subscribed this browser' + (sub ? ' (' + new URL(JSON.parse(sub).endpoint).host + ')' : ''));
  if (!sub) throw new Error('no subscription');
  check(await until("[...document.querySelectorAll('[aria-label], [role=status]')].map((e) => (e.getAttribute('aria-label') || '') + e.textContent).join(' ').includes('This browser is subscribed') && document.body.innerText.includes('endpoint')", 15000), 'the page shows the subscription');
  mkdirSync('target/push-test', { recursive: true });
  writeFileSync('target/push-test/check-sub.json', sub);
  // A new subscription takes the push service a moment: it answers 410 at first.
  let taken = false;
  for (let attempt = 1; attempt <= 6 && !taken; attempt++) {
    await sleep(5000);
    try { execFileSync(process.execPath, [pushTest, 'send', '--sub', 'target/push-test/check-sub.json', '--body', 'push-check'], { stdio: 'pipe' }); taken = true; } catch {}
  }
  check(taken, 'the push service took an encrypted, signed push (201)');
  const registrations = [];
  listeners.push((m) => { if (m.method === 'ServiceWorker.workerRegistrationUpdated') registrations.push(...m.params.registrations); });
  await send('ServiceWorker.enable');
  await sleep(1000);
  const registration = registrations.find((r) => !r.isDeleted);
  await send('ServiceWorker.deliverPushMessage', { origin: host.origin, registrationId: registration.registrationId, data: JSON.stringify({ title: 'LAM ASM check', body: 'via DevTools', url: './#/console' }) });
  const shown = await until("navigator.serviceWorker.ready.then((r) => r.getNotifications()).then((ns) => ns.map((n) => n.title + ' | ' + n.body + ' | ' + n.data.url).find((t) => t.includes('via DevTools')))", 15000);
  check(shown === 'LAM ASM check | via DevTools | ./#/console', 'the service worker shows a push: ' + (shown ?? 'nothing'));
  await ev(BUTTON('Stop test pushes') + '.click()');
  check(await until('navigator.serviceWorker.ready.then((r) => r.pushManager.getSubscription()).then((s) => s === null)', 20000), '"Stop test pushes" ended the subscription');
  check(errors.length === 0, 'no errors on the page' + (errors.length ? ': ' + errors.slice(0, 3).join(' / ') : ''));
} catch (error) {
  failures.push(error.message);
  log('FAIL ' + error.message);
} finally {
  try { ws?.close(); } catch {}
  chrome.kill();
  host.close();
  await sleep(500);
  try { rmSync(profile, { recursive: true, force: true }); } catch {}
}
log(failures.length ? 'push-check: ' + failures.length + ' failed' : 'push-check: ok');
process.exitCode = failures.length ? 1 : 0;
