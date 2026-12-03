#!/usr/bin/env node
// Checks pages in headless Firefox over WebDriver BiDi.
//
// Node's built-ins only (Node 22 or later: the global WebSocket). Firefox starts headless
// with a fresh profile and its remote agent; for each page the tool navigates, waits, runs
// scripted input, collects console messages and JavaScript errors (log.entryAdded; a Rust
// panic logs "panicked at"), notes the renderer and the page's fonts, and saves a
// screenshot. It exits with 1 when a page panicked or threw, and 2 when it could not run.
// The browser it started (and only it: found by its profile folder) is stopped at the end,
// also on failure.
//
//   node tools/firefox-check.mjs --serve target/web/lam-asm --path "?signed-in" --out ff.png
//   node tools/firefox-check.mjs --serve target/web/lam-asm --path "?signed-in" \
//       --path "?signed-in#/mt-stats" --out-dir shots/firefox
//   node tools/firefox-check.mjs --url "http://127.0.0.1:8080/?page=Buttons" --out buttons.png
//
// Options:
//   --url URL           a full URL (repeatable)
//   --serve DIR         serve DIR for the run as a static host does (tools/static-host.mjs:
//                       brotli, a route of the app is the page)
//   --path P            a page of the served directory (repeatable; default /): "?signed-in",
//                       "?signed-in#/mt-stats" (no leading slash needed, which Git Bash would
//                       rewrite as a file path)
//   --port N            the server's port (default 8091; 0 picks a free one)
//   --firefox PATH      Firefox's executable (default $FIREFOX, then the usual install paths)
//   --pref NAME=VALUE   one more preference for the profile (repeatable; true, false and
//                       numbers are read as such), e.g. --pref dom.webgpu.enabled=false
//   --size WxH          the viewport in CSS pixels (default 1300x900)
//   --dpr N             the device pixel ratio
//   --init JS           a script run in each page before any of its own (repeatable)
//   --wait-for JS       after the load, poll the expression until it is truthy (up to
//                       --timeout), e.g. "performance.getEntriesByName('rustryx:interactive').length"
//   --wait MS           time after the load (and --wait-for) before the steps (default 4000)
//   --steps JSON        input after the wait, before the screenshot: a JSON array (or a file
//                       holding one) of
//                         {"move": [x, y]}, {"click": [x, y]}, {"dblclick": [x, y]},
//                         {"drag": [x1, y1, x2, y2]} (pressed, moved in 8 steps, released),
//                         {"wheel": [x, y, dx, dy]} (a mouse wheel over x, y, in CSS pixels),
//                         {"key": "c", "ctrl": true} (also "shift", "alt", "meta"; named keys:
//                         Enter, Backspace, Tab, Escape, Delete, Home, End, PageUp, PageDown,
//                         ArrowLeft, ArrowRight, ArrowUp, ArrowDown),
//                         {"type": "text"} (a key press per grapheme cluster),
//                         {"insert": "text"} (as an input method commits it: the focused
//                         field's beforeinput and input, through execCommand("insertText")),
//                         {"eval": "JS"} (its value printed), {"shot": "name.png"} (a
//                         screenshot now, beside --out or in --out-dir), {"wait": MS}
//                       each step then waits its "wait" (default 150 ms)
//   --eval JS           an expression evaluated after the steps; its value is printed (a
//                       promise is awaited)
//   --out PNG           the screenshot (one page); --out-dir DIR for one per page
//   --json FILE         write the report as JSON
//   --timeout MS        a navigation's and --wait-for's limit (default 60000)
//   --restart           a fresh browser and profile for each page (no cache, no service worker)
//   --keep-profile      leave the profile folder in place (its path is printed)
//   --quiet             print only the summary lines
//
// Each page's report has: its console warnings and errors, JavaScript errors, panics, the
// renderer (WebGPU's adapter, or WebGL's renderer string), the wasm modules the page
// fetched, document.fonts by status, and what the page wrote to the clipboard
// (navigator.clipboard.writeText and copy events are recorded by a script the tool adds).

import { spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { basename, dirname, join } from 'node:path';
import { KEYS, PROBE, clipboardHook, graphemes, printReport, shotName } from './page-check.mjs';
import { staticHost } from './static-host.mjs';

const argv = process.argv.slice(2);
const opts = { urls: [], paths: [], prefs: [], init: [] };
for (let i = 0; i < argv.length; i++) {
  const a = argv[i];
  const next = () => {
    if (i + 1 >= argv.length) fail(a + ' takes a value');
    return argv[++i];
  };
  switch (a) {
    case '--url': opts.urls.push(next()); break;
    case '--serve': opts.serve = next(); break;
    case '--path': opts.paths.push(next()); break;
    case '--port': opts.port = Number(next()); break;
    case '--firefox': opts.firefox = next(); break;
    case '--pref': opts.prefs.push(next()); break;
    case '--size': opts.size = next(); break;
    case '--dpr': opts.dpr = Number(next()); break;
    case '--init': opts.init.push(next()); break;
    case '--wait-for': opts.waitFor = next(); break;
    case '--wait': opts.wait = Number(next()); break;
    case '--steps': { const v = next(); opts.steps = JSON.parse(existsSync(v) ? readFileSync(v, 'utf8') : v); break; }
    case '--eval': opts.eval = next(); break;
    case '--out': opts.out = next(); break;
    case '--out-dir': opts.outDir = next(); break;
    case '--json': opts.json = next(); break;
    case '--timeout': opts.timeout = Number(next()); break;
    case '--restart': opts.restart = true; break;
    case '--keep-profile': opts.keepProfile = true; break;
    case '--quiet': opts.quiet = true; break;
    case '-h': case '--help':
      console.log(readFileSync(new URL(import.meta.url)).toString().split('\n').filter((l) => l.startsWith('//')).map((l) => l.slice(3)).join('\n'));
      process.exit(0);
    default: fail('unknown option ' + a);
  }
}
const [width, height] = (opts.size ?? '1300x900').split('x').map(Number);
if (!(width > 0 && height > 0)) fail('--size takes WxH');
const waitMs = opts.wait ?? 4000;
const timeoutMs = opts.timeout ?? 60000;
if (opts.steps && !Array.isArray(opts.steps)) fail('--steps takes a JSON array');
if (opts.paths.length && !opts.serve) fail('--path takes --serve');

function fail(message) {
  console.error('firefox-check: ' + message);
  process.exit(2);
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const log = (...args) => { if (!opts.quiet) console.log(...args); };

function findFirefox() {
  if (opts.firefox) return opts.firefox;
  if (process.env.FIREFOX) return process.env.FIREFOX;
  const home = process.env.USERPROFILE ?? process.env.HOME ?? '';
  const candidates = process.platform === 'win32'
    ? [
        join(process.env['PROGRAMFILES'] ?? 'C:/Program Files', 'Mozilla Firefox/firefox.exe'),
        join(process.env['PROGRAMFILES(X86)'] ?? 'C:/Program Files (x86)', 'Mozilla Firefox/firefox.exe'),
        join(process.env['LOCALAPPDATA'] ?? '', 'Mozilla Firefox/firefox.exe'),
        // The owner's portable copy (extracted from Mozilla's signed installer).
        join(home, 'tools/firefox-161.0.1/app/core/firefox.exe'),
      ]
    : process.platform === 'darwin'
      ? ['/Applications/Firefox.app/Contents/MacOS/firefox', '/Applications/Firefox Nightly.app/Contents/MacOS/firefox']
      : ['/usr/bin/firefox', '/usr/local/bin/firefox', '/snap/bin/firefox', '/usr/lib/firefox/firefox'];
  const found = candidates.find((c) => existsSync(c));
  if (!found) fail('no Firefox found; pass --firefox PATH or set FIREFOX');
  return found;
}

// ---------------------------------------------------------------- the profile

// Quiet, offline and unattended: no first-run pages, updates, telemetry, crash dialogs or
// safe-mode prompts; the remote agent speaks WebDriver BiDi only.
const PREFS = {
  'app.normandy.enabled': false,
  'app.update.auto': false,
  'app.update.checkInstallTime': false,
  'app.update.disabledForTesting': true,
  'app.update.enabled': false,
  'browser.aboutwelcome.enabled': false,
  'browser.newtabpage.enabled': false,
  'browser.region.network.url': '',
  'browser.region.update.enabled': false,
  'browser.safebrowsing.blockedURIs.enabled': false,
  'browser.safebrowsing.downloads.enabled': false,
  'browser.safebrowsing.malware.enabled': false,
  'browser.safebrowsing.phishing.enabled': false,
  'browser.sessionstore.resume_from_crash': false,
  'browser.shell.checkDefaultBrowser': false,
  'browser.startup.homepage': 'about:blank',
  'browser.startup.homepage_override.mstone': 'ignore',
  'browser.startup.page': 0,
  'browser.tabs.warnOnClose': false,
  'browser.tabs.warnOnCloseOtherTabs': false,
  'browser.translations.automaticallyPopup': false,
  'browser.uitour.enabled': false,
  'browser.warnOnQuit': false,
  'datareporting.healthreport.uploadEnabled': false,
  'datareporting.policy.dataSubmissionEnabled': false,
  'datareporting.policy.dataSubmissionPolicyBypassNotification': true,
  'dom.disable_beforeunload': true,
  'dom.ipc.reportProcessHangs': false,
  'extensions.autoDisableScopes': 0,
  'extensions.blocklist.enabled': false,
  'extensions.enabledScopes': 5,
  'extensions.getAddons.cache.enabled': false,
  'extensions.update.enabled': false,
  'geo.provider.network.url': '',
  'network.captive-portal-service.enabled': false,
  'network.connectivity-service.enabled': false,
  'remote.active-protocols': 1,
  'services.settings.server': 'http://127.0.0.1:9/remote-settings-off',
  'toolkit.startup.max_resumed_crashes': -1,
  'toolkit.telemetry.enabled': false,
  'toolkit.telemetry.reportingpolicy.firstRun': false,
  'toolkit.telemetry.server': '',
};

function userJs() {
  const prefs = { ...PREFS };
  for (const pair of opts.prefs) {
    const at = pair.indexOf('=');
    if (at < 1) fail('--pref takes NAME=VALUE');
    const raw = pair.slice(at + 1);
    prefs[pair.slice(0, at)] = raw === 'true' ? true : raw === 'false' ? false : /^-?\d+$/.test(raw) ? Number(raw) : raw;
  }
  return Object.entries(prefs).map(([k, v]) => 'user_pref(' + JSON.stringify(k) + ', ' + JSON.stringify(v) + ');').join('\n') + '\n';
}

// ---------------------------------------------------------------- Firefox and BiDi

class Bidi {
  constructor(url) {
    this.ws = new WebSocket(url);
    this.id = 0;
    this.pending = new Map();
    this.listeners = [];
    this.ws.addEventListener('message', (event) => {
      const msg = JSON.parse(typeof event.data === 'string' ? event.data : Buffer.from(event.data).toString());
      if (msg.id !== undefined && this.pending.has(msg.id)) {
        const { resolve, reject, method } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.type === 'error') reject(new Error(method + ': ' + msg.error + ': ' + msg.message));
        else resolve(msg.result);
      } else if (msg.type === 'event') {
        for (const l of this.listeners) l(msg);
      }
    });
    this.ws.addEventListener('close', () => {
      for (const { reject, method } of this.pending.values()) reject(new Error(method + ': the connection closed'));
      this.pending.clear();
    });
  }
  open() {
    return new Promise((resolve, reject) => {
      this.ws.addEventListener('open', resolve, { once: true });
      this.ws.addEventListener('error', () => reject(new Error('could not connect to ' + this.ws.url)), { once: true });
    });
  }
  send(method, params = {}, ms = timeoutMs + 30000) {
    const id = ++this.id;
    this.ws.send(JSON.stringify({ id, method, params }));
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(method + ': no answer in ' + ms + ' ms'));
      }, ms);
      this.pending.set(id, {
        method,
        resolve: (v) => { clearTimeout(timer); resolve(v); },
        reject: (e) => { clearTimeout(timer); reject(e); },
      });
    });
  }
  on(fn) { this.listeners.push(fn); }
  off(fn) { this.listeners = this.listeners.filter((l) => l !== fn); }
  close() { try { this.ws.close(); } catch {} }
}

function freePort() {
  return new Promise((resolve, reject) => {
    const probe = createServer();
    probe.once('error', reject);
    probe.listen(0, '127.0.0.1', () => {
      const { port } = probe.address();
      probe.close(() => resolve(port));
    });
  });
}

/// The processes whose command line names the profile folder: the browser this tool
/// started and nothing else.
function profileProcesses(marker) {
  if (process.platform === 'win32') {
    const script = "Get-CimInstance Win32_Process -Filter \"Name='firefox.exe'\" | Where-Object { $_.CommandLine -and $_.CommandLine.Contains('" + marker.replace(/'/g, "''") + "') } | ForEach-Object { $_.ProcessId }";
    const out = spawnSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', script], { encoding: 'utf8', windowsHide: true });
    return (out.stdout ?? '').split(/\s+/).filter(Boolean).map(Number);
  }
  const out = spawnSync('pgrep', ['-f', marker], { encoding: 'utf8' });
  return (out.stdout ?? '').split(/\s+/).filter(Boolean).map(Number).filter((pid) => pid !== process.pid);
}

function killProcesses(pids) {
  for (const pid of pids) {
    if (process.platform === 'win32') spawnSync('taskkill', ['/PID', String(pid), '/T', '/F'], { stdio: 'ignore', windowsHide: true });
    else { try { process.kill(pid, 'SIGKILL'); } catch {} }
  }
}

async function launch() {
  const profile = mkdtempSync(join(tmpdir(), 'firefox-check-'));
  writeFileSync(join(profile, 'user.js'), userJs());
  const port = await freePort();
  const exe = findFirefox();
  const child = spawn(exe, [
    '--headless', '--no-remote', '--new-instance', '--profile', profile,
    '--remote-debugging-port', String(port), '--remote-allow-hosts', '127.0.0.1,localhost',
    // An elevated Chrome relaunches itself de-elevated and the process a tool started
    // exits (HANDOFF); Firefox's launcher process can de-elevate too. These keep the
    // browser in the process started here and have the launcher wait for it (harmless
    // when not elevated; an elevated start is untested).
    '--no-deelevate', '--wait-for-browser',
    '--window-size', width + ',' + height, 'about:blank',
  ], {
    stdio: ['ignore', 'pipe', 'pipe'],
    windowsHide: true,
    env: {
      ...process.env,
      MOZ_HEADLESS: '1',
      // No crash reporter window and no "start in safe mode?" prompt after a crash.
      MOZ_CRASHREPORTER_DISABLE: '1',
      MOZ_DISABLE_AUTO_SAFE_MODE: '1',
    },
  });
  const browser = { child, profile, port, marker: basename(profile), stderr: '' };
  let announced = null;
  const listen = (chunk) => {
    browser.stderr += chunk.toString();
    if (browser.stderr.length > 200000) browser.stderr = browser.stderr.slice(-100000);
    const m = /WebDriver BiDi listening on (ws:\/\/\S+)/.exec(browser.stderr);
    if (m) announced = m[1];
  };
  child.stdout.on('data', listen);
  child.stderr.on('data', listen);
  try {
    const deadline = Date.now() + 60000;
    // The remote agent says where it listens on stderr, and (newer versions) in the profile.
    while (!announced && Date.now() < deadline) {
      const file = join(profile, 'WebDriverBiDiServer.json');
      if (existsSync(file)) {
        try {
          const info = JSON.parse(readFileSync(file, 'utf8'));
          if (info.ws_port) announced = 'ws://' + (info.ws_host ?? '127.0.0.1') + ':' + info.ws_port;
        } catch {}
      }
      if (!announced && child.exitCode !== null && !profileProcesses(browser.marker).length) {
        throw new Error('Firefox exited with ' + child.exitCode + ' before its remote agent started:\n' + browser.stderr.slice(-2000));
      }
      if (!announced) await sleep(100);
    }
    if (!announced) throw new Error('Firefox did not start its remote agent in 60 s:\n' + browser.stderr.slice(-2000));
    const base = announced.replace(/\/session\/?$/, '').replace(/\/$/, '');
    browser.bidi = new Bidi(base + '/session');
    await browser.bidi.open();
    const session = await browser.bidi.send('session.new', { capabilities: { alwaysMatch: { acceptInsecureCerts: true, unhandledPromptBehavior: { default: 'dismiss' } } } }, 20000)
      .catch((error) => { throw new Error(error.message + '\n' + browser.stderr.slice(-2000)); });
    browser.version = session.capabilities?.browserVersion;
    await browser.bidi.send('session.subscribe', { events: ['log.entryAdded'] });
    // A script in every page before its own: the clipboard's writes and copy events are
    // recorded, and then --init's scripts.
    await browser.bidi.send('script.addPreloadScript', { functionDeclaration: '(' + clipboardHook.toString() + ')' });
    for (const source of opts.init) {
      await browser.bidi.send('script.addPreloadScript', { functionDeclaration: '() => {\n' + source + '\n}' });
    }
    return browser;
  } catch (error) {
    await stop(browser);
    throw error;
  }
}

/// A browser that fails to start is stopped and started again, twice at most. Firefox 161
/// sometimes never answers the first session.new (about one start in four here, its remote
/// agent waiting on the first window), and a new browser then starts at once.
async function launchWithRetry() {
  for (let attempt = 1; ; attempt++) {
    try {
      return await launch();
    } catch (error) {
      if (attempt >= 3) throw error;
      const lines = error.message.split('\n');
      console.error('firefox-check: ' + lines[0] + '; starting Firefox again');
      if (!opts.quiet) console.error(lines.slice(1).filter(Boolean).slice(-8).map((l) => '  | ' + l).join('\n'));
    }
  }
}

/// Closes the browser through its agent, then stops whatever is left of it (found by its
/// profile folder), and removes the profile.
async function stop(browser) {
  if (!browser || browser.stopped) return;
  browser.stopped = true;
  if (browser.bidi) {
    await browser.bidi.send('browser.close', {}, 5000).catch(() => {});
    browser.bidi.close();
  }
  for (let i = 0; i < 50 && browser.child.exitCode === null; i++) await sleep(100);
  for (let attempt = 0; attempt < 3; attempt++) {
    const left = [...new Set([...(browser.child.exitCode === null ? [browser.child.pid] : []), ...profileProcesses(browser.marker)])];
    if (!left.length) break;
    killProcesses(left);
    await sleep(500);
  }
  if (opts.keepProfile) {
    console.log('profile kept: ' + browser.profile);
    return;
  }
  for (let attempt = 0; attempt < 10; attempt++) {
    try { rmSync(browser.profile, { recursive: true, force: true }); break; } catch { await sleep(300); }
  }
}

// ---------------------------------------------------------------- in the page

/// Evaluates an expression in the page and returns its value (a JSON round trip; a promise
/// is awaited). Throws the page's exception.
async function evaluate(bidi, context, expression) {
  const wrapped = '(async () => { const v = await (' + expression + '\n); try { return JSON.stringify(v === undefined ? null : v); } catch { return JSON.stringify(String(v)); } })()';
  const answer = await bidi.send('script.evaluate', { expression: wrapped, target: { context }, awaitPromise: true, resultOwnership: 'none', userActivation: true });
  if (answer.type === 'exception') throw new Error(answer.exceptionDetails?.text ?? 'the page threw');
  const value = answer.result?.value;
  return typeof value === 'string' ? JSON.parse(value) : value ?? null;
}

// ---------------------------------------------------------------- input

const at = (x, y) => ({ x: Math.round(x), y: Math.round(y) });

async function perform(bidi, context, actions) {
  await bidi.send('input.performActions', { context, actions });
  await bidi.send('input.releaseActions', { context }).catch(() => {});
}

function mouse(actions) {
  return { type: 'pointer', id: 'mouse', parameters: { pointerType: 'mouse' }, actions };
}

async function shoot(bidi, context, file) {
  const { data } = await bidi.send('browsingContext.captureScreenshot', { context, origin: 'viewport', format: { type: 'image/png' } });
  mkdirSync(dirname(file) || '.', { recursive: true });
  writeFileSync(file, Buffer.from(data, 'base64'));
  return file;
}

async function inputStep(bidi, context, step, report, shotPath) {
  if (step.move) {
    await perform(bidi, context, [mouse([{ type: 'pointerMove', ...at(...step.move), duration: 0 }])]);
  } else if (step.click || step.dblclick) {
    const point = at(...(step.click ?? step.dblclick));
    const press = [{ type: 'pointerDown', button: 0 }, { type: 'pointerUp', button: 0 }];
    await perform(bidi, context, [mouse([{ type: 'pointerMove', ...point, duration: 0 }, ...press, ...(step.dblclick ? press : [])])]);
  } else if (step.drag) {
    const [x1, y1, x2, y2] = step.drag;
    const moves = [];
    for (let i = 1; i <= 8; i++) moves.push({ type: 'pointerMove', ...at(x1 + ((x2 - x1) * i) / 8, y1 + ((y2 - y1) * i) / 8), duration: 16 });
    await perform(bidi, context, [mouse([{ type: 'pointerMove', ...at(x1, y1), duration: 0 }, { type: 'pointerDown', button: 0 }, ...moves, { type: 'pointerUp', button: 0 }])]);
  } else if (step.wheel) {
    const [x, y, deltaX, deltaY] = step.wheel;
    await perform(bidi, context, [{ type: 'wheel', id: 'wheel', actions: [{ type: 'scroll', ...at(x, y), deltaX: Math.round(deltaX), deltaY: Math.round(deltaY), duration: 100 }] }]);
  } else if (step.key) {
    const key = KEYS[step.key] ?? step.key;
    const modifiers = [step.ctrl && KEYS.Control, step.shift && KEYS.Shift, step.alt && KEYS.Alt, step.meta && KEYS.Meta].filter(Boolean);
    await perform(bidi, context, [{
      type: 'key', id: 'keyboard',
      actions: [...modifiers.map((value) => ({ type: 'keyDown', value })), { type: 'keyDown', value: key }, { type: 'keyUp', value: key }, ...[...modifiers].reverse().map((value) => ({ type: 'keyUp', value }))],
    }]);
  } else if (step.type !== undefined) {
    for (const cluster of graphemes(String(step.type))) {
      try {
        await perform(bidi, context, [{ type: 'key', id: 'keyboard', actions: [{ type: 'keyDown', value: cluster }, { type: 'keyUp', value: cluster }] }]);
      } catch (error) {
        // A cluster no key can type (Firefox takes one code point a key): as an input
        // method commits it.
        report.notes.push('typed ' + JSON.stringify(cluster) + ' as an insertion: ' + error.message.split('\n')[0]);
        await evaluate(bidi, context, 'document.execCommand("insertText", false, ' + JSON.stringify(cluster) + ')');
      }
      await sleep(20);
    }
  } else if (step.insert !== undefined) {
    const done = await evaluate(bidi, context, 'document.activeElement && document.execCommand("insertText", false, ' + JSON.stringify(String(step.insert)) + ')');
    if (!done) report.notes.push('insert ' + JSON.stringify(step.insert) + ': the page had no editable focus');
  } else if (step.eval) {
    const value = await evaluate(bidi, context, step.eval).catch((e) => 'threw: ' + e.message);
    report.evaluatedSteps.push({ expression: step.eval, value });
    log('  step eval: ' + (typeof value === 'string' ? value : JSON.stringify(value)));
  } else if (step.shot) {
    const file = shotPath(step.shot);
    await shoot(bidi, context, file);
    report.stepShots.push(file);
  }
  await sleep(step.wait ?? 150);
}

// ---------------------------------------------------------------- a page

async function checkPage(browser, url, shot, index, count) {
  const { bidi } = browser;
  const report = { url, console: [], errors: [], panics: [], notes: [], evaluatedSteps: [], stepShots: [] };
  const { context } = await bidi.send('browsingContext.create', { type: 'tab', background: false });
  const listener = (msg) => {
    if (msg.method !== 'log.entryAdded' || msg.params.source?.context !== context) return;
    const e = msg.params;
    const text = String(e.text ?? (e.args ?? []).map((a) => a.value ?? a.type).join(' '));
    if (e.type === 'javascript' && e.level === 'error') {
      const frame = e.stackTrace?.callFrames?.[0];
      report.errors.push(text + (frame ? ' (' + frame.url + ':' + frame.lineNumber + ')' : ''));
    } else {
      report.console.push({ level: e.level, text });
    }
    if (text.includes('panicked at')) report.panics.push(text);
  };
  bidi.on(listener);
  try {
    await bidi.send('browsingContext.activate', { context }).catch(() => {});
    await bidi.send('browsingContext.setViewport', { context, viewport: { width, height }, ...(opts.dpr ? { devicePixelRatio: opts.dpr } : {}) });
    const started = Date.now();
    try {
      await bidi.send('browsingContext.navigate', { context, url, wait: 'complete' }, timeoutMs);
    } catch (error) {
      report.notes.push('navigation: ' + error.message);
    }
    report.loadMs = Date.now() - started;
    if (opts.waitFor) {
      const until = Date.now() + timeoutMs;
      let ready = false;
      while (!ready && Date.now() < until) {
        ready = !!(await evaluate(bidi, context, opts.waitFor).catch(() => false));
        if (!ready) await sleep(100);
      }
      report.readyMs = ready ? Date.now() - started : null;
      if (!ready) report.notes.push('--wait-for was still false after ' + timeoutMs + ' ms');
    }
    await sleep(waitMs);
    // A step's screenshot, named per page when there are several.
    const shotPath = (name) => join(opts.outDir ?? (opts.out ? dirname(opts.out) : '.'), (count > 1 ? index + '-' : '') + name);
    for (const step of opts.steps ?? []) {
      try {
        await inputStep(bidi, context, step, report, shotPath);
      } catch (error) {
        report.notes.push('step ' + JSON.stringify(step) + ': ' + error.message.split('\n')[0]);
      }
    }
    if (opts.eval) report.evaluated = await evaluate(bidi, context, opts.eval).catch((e) => 'threw: ' + e.message);
    Object.assign(report, (await evaluate(bidi, context, PROBE).catch((e) => ({ probeError: e.message }))) ?? {});
    if (shot) report.screenshot = await shoot(bidi, context, shot);
  } finally {
    bidi.off(listener);
    await bidi.send('browsingContext.close', { context }, 10000).catch(() => {});
  }
  return report;
}

// ---------------------------------------------------------------- the run

let host = null;
let browser = null;
let failed = false;
const reports = [];
const cleanup = async () => {
  await stop(browser);
  await host?.close();
};
for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, () => { cleanup().finally(() => process.exit(130)); });

try {
  if (opts.serve) {
    host = await staticHost({ dir: opts.serve, port: opts.port ?? 8091 });
    log('serving ' + host.root + ' at ' + host.origin);
  }
  const urls = [...opts.urls, ...opts.paths.map((p) => host.origin + '/' + p.replace(/^\/+/, ''))];
  if (!urls.length) {
    if (!host) throw new Error('pass --url or --serve');
    urls.push(host.origin + '/');
  }
  if (opts.outDir) mkdirSync(opts.outDir, { recursive: true });
  for (const [i, url] of urls.entries()) {
    if (!browser || opts.restart) {
      await stop(browser);
      browser = await launchWithRetry();
      if (i === 0) log('Firefox ' + (browser.version ?? '?') + ' (profile ' + browser.profile + ')');
    }
    const shot = opts.outDir ? join(opts.outDir, shotName(url, i)) : urls.length === 1 ? opts.out : null;
    const report = await checkPage(browser, url, shot, i, urls.length);
    report.browser = 'Firefox ' + (browser.version ?? '?');
    report.ok = !report.panics.length && !report.errors.length;
    failed ||= !report.ok;
    reports.push(report);
    printReport(report, log);
  }
} catch (error) {
  console.error('firefox-check: ' + (error?.stack ?? error));
  failed = 2;
} finally {
  await cleanup();
}
if (opts.json) writeFileSync(opts.json, JSON.stringify(reports, null, 2));
process.exit(failed === 2 ? 2 : failed ? 1 : 0);
