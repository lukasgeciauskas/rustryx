#!/usr/bin/env node
// Checks pages in Safari through safaridriver (the classic WebDriver HTTP API).
//
// Node's built-ins only (Node 22 or later), on macOS with Safari's driver enabled once
// (sudo safaridriver --enable). Safari has no headless mode: it opens a window of its own,
// which is what CI's macOS runner is for. For each page the tool navigates, waits, runs
// scripted input, reads the console messages and JavaScript errors a script of its own
// collected (Safari's driver reports no console: with --serve that script is added to the
// page's HTML before any of the page's own, so it hears the start; with --url it is
// added after the load), notes the renderer and the page's fonts, and saves a screenshot.
// It exits with 1 when a page panicked ("panicked at") or threw, and 2 when it could not
// run. Its session is deleted and the driver it started is stopped at the end, also on
// failure.
//
//   node tools/safari-check.mjs --serve target/web/lam-asm --path "?signed-in" --out safari.png
//   node tools/safari-check.mjs --serve target/web/lam-asm --path "?signed-in" \
//       --path "?signed-in#/mt-stats" --out-dir target/safari --json target/safari/report.json
//
// Options:
//   --url URL           a full URL (repeatable); errors before the load are not heard
//   --serve DIR         serve DIR for the run as a static host does (tools/static-host.mjs:
//                       brotli, a route of the app is the page), with the tool's script
//                       first in each page
//   --path P            a page of the served directory (repeatable; default /), such as
//                       "?signed-in#/mt-stats"
//   --port N            the server's port (default 8092; 0 picks a free one)
//   --driver PATH       safaridriver (default /usr/bin/safaridriver)
//   --driver-port N     its port (default: a free one)
//   --driver-url URL    a WebDriver server already running (safaridriver on another Mac, say),
//                       neither started nor stopped here
//   --size WxH          the window (default 1300x900; the screenshot is its page area)
//   --wait-for JS       after the load, poll the expression until it is truthy (up to
//                       --timeout), e.g. "performance.getEntriesByName('rustryx:interactive').length"
//   --wait MS           time after the load (and --wait-for) before the steps (default 4000)
//   --steps JSON        input after the wait: a JSON array (or a file holding one), as
//                       tools/firefox-check.mjs takes it: {"move"|"click"|"dblclick": [x, y]},
//                       {"drag": [x1, y1, x2, y2]}, {"wheel": [x, y, dx, dy]},
//                       {"key": "c", "meta": true} (also "ctrl", "shift", "alt"),
//                       {"type": "text"}, {"insert": "text"}, {"eval": "JS"},
//                       {"shot": "name.png"}, {"wait": MS}
//   --eval JS           an expression evaluated after the steps; its value is printed
//   --out PNG           the screenshot (one page); --out-dir DIR for one per page
//   --json FILE         write the report as JSON
//   --timeout MS        a page load's and --wait-for's limit (default 90000)
//   --restart           a new session (a new Safari) for each page
//   --quiet             print only the summary lines

import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { dirname, join } from 'node:path';
import { KEYS, PROBE, clipboardHook, consoleHook, graphemes, printReport, shotName } from './page-check.mjs';
import { staticHost } from './static-host.mjs';

const argv = process.argv.slice(2);
const opts = { urls: [], paths: [] };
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
    case '--driver': opts.driver = next(); break;
    case '--driver-port': opts.driverPort = Number(next()); break;
    case '--driver-url': opts.driverUrl = next().replace(/\/+$/, ''); break;
    case '--size': opts.size = next(); break;
    case '--wait-for': opts.waitFor = next(); break;
    case '--wait': opts.wait = Number(next()); break;
    case '--steps': { const v = next(); opts.steps = JSON.parse(existsSync(v) ? readFileSync(v, 'utf8') : v); break; }
    case '--eval': opts.eval = next(); break;
    case '--out': opts.out = next(); break;
    case '--out-dir': opts.outDir = next(); break;
    case '--json': opts.json = next(); break;
    case '--timeout': opts.timeout = Number(next()); break;
    case '--restart': opts.restart = true; break;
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
const timeoutMs = opts.timeout ?? 90000;
if (opts.steps && !Array.isArray(opts.steps)) fail('--steps takes a JSON array');
if (opts.paths.length && !opts.serve) fail('--path takes --serve');

function fail(message) {
  console.error('safari-check: ' + message);
  process.exit(2);
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const log = (...args) => { if (!opts.quiet) console.log(...args); };

// The tool's script in the page: the console and errors, and the clipboard's writes.
const HOOK_PATH = '__safari-check-hook.js';
const HOOK = '(' + consoleHook.toString() + ')();\n(' + clipboardHook.toString() + ')();\n';

// ---------------------------------------------------------------- the driver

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

let driver = null;
let driverUrl = null;
let driverOutput = '';

async function startDriver() {
  if (opts.driverUrl) {
    driverUrl = opts.driverUrl;
    const ready = await fetch(driverUrl + '/status', { signal: AbortSignal.timeout(10000) }).then((r) => r.json()).catch(() => null);
    if (!ready) throw new Error('no WebDriver server answers at ' + driverUrl);
    return;
  }
  const exe = opts.driver ?? '/usr/bin/safaridriver';
  if (!existsSync(exe)) throw new Error('no safaridriver at ' + exe + ' (Safari on macOS; pass --driver PATH)');
  const port = opts.driverPort ?? (await freePort());
  driver = spawn(exe, ['-p', String(port)], { stdio: ['ignore', 'pipe', 'pipe'] });
  const note = (chunk) => { driverOutput = (driverOutput + chunk.toString()).slice(-20000); };
  driver.stdout.on('data', note);
  driver.stderr.on('data', note);
  driverUrl = 'http://127.0.0.1:' + port;
  for (let i = 0; i < 150; i++) {
    if (driver.exitCode !== null) throw new Error('safaridriver exited with ' + driver.exitCode + ':\n' + driverOutput.slice(-2000) + '\n(enable it once: sudo safaridriver --enable)');
    const ready = await fetch(driverUrl + '/status', { signal: AbortSignal.timeout(2000) }).then((r) => r.json()).catch(() => null);
    if (ready?.value?.ready !== undefined || ready?.value) return;
    await sleep(200);
  }
  throw new Error('safaridriver did not answer on ' + driverUrl + ':\n' + driverOutput.slice(-2000));
}

/// One WebDriver command; resolves its value, throws its error.
async function wd(method, path, body, ms = timeoutMs + 30000) {
  const response = await fetch(driverUrl + path, {
    method,
    headers: { 'Content-Type': 'application/json; charset=utf-8' },
    body: body === undefined ? undefined : JSON.stringify(body),
    signal: AbortSignal.timeout(ms),
  });
  const answer = await response.json().catch(() => ({}));
  if (!response.ok || answer?.value?.error) {
    throw new Error(method + ' ' + path + ': ' + (answer?.value?.error ?? 'HTTP ' + response.status) + (answer?.value?.message ? ': ' + answer.value.message : ''));
  }
  return answer.value;
}

let session = null;

async function newSession() {
  // Safari allows one automation session: one left by a crashed run would hold it.
  const created = await wd('POST', '/session', {
    capabilities: { alwaysMatch: { browserName: 'safari', 'safari:automaticInspection': false, 'safari:automaticProfiling': false } },
  }, 120000);
  session = { id: created.sessionId, version: created.capabilities?.browserVersion };
  await wd('POST', '/session/' + session.id + '/timeouts', { script: timeoutMs, pageLoad: timeoutMs, implicit: 0 });
  await wd('POST', '/session/' + session.id + '/window/rect', { x: 0, y: 0, width, height }).catch((e) => log('  window: ' + e.message));
  return session;
}

async function endSession() {
  if (!session) return;
  const id = session.id;
  session = null;
  await wd('DELETE', '/session/' + id, undefined, 30000).catch(() => {});
}

const at = (x, y) => ({ x: Math.round(x), y: Math.round(y) });

/// Evaluates an expression in the page (a promise is awaited) and returns its value
/// through JSON.
async function evaluate(expression) {
  const script = 'const done = arguments[arguments.length - 1];\n' +
    'Promise.resolve().then(async () => await (' + expression + '\n)).then(' +
    '(v) => { try { done(JSON.stringify({ value: v === undefined ? null : v })); } catch (e) { done(JSON.stringify({ value: String(v) })); } },' +
    '(e) => done(JSON.stringify({ error: String(e && (e.stack || e.message) || e) })));';
  const raw = await wd('POST', '/session/' + session.id + '/execute/async', { script, args: [] });
  const answer = JSON.parse(raw);
  if (answer.error) throw new Error(answer.error.split('\n')[0]);
  return answer.value;
}

async function perform(actions) {
  await wd('POST', '/session/' + session.id + '/actions', { actions });
  await wd('DELETE', '/session/' + session.id + '/actions').catch(() => {});
}

const mouse = (actions) => ({ type: 'pointer', id: 'mouse', parameters: { pointerType: 'mouse' }, actions });

async function shoot(file) {
  const data = await wd('GET', '/session/' + session.id + '/screenshot');
  mkdirSync(dirname(file) || '.', { recursive: true });
  writeFileSync(file, Buffer.from(data, 'base64'));
  return file;
}

async function inputStep(step, report, shotPath) {
  if (step.move) {
    await perform([mouse([{ type: 'pointerMove', ...at(...step.move), duration: 0 }])]);
  } else if (step.click || step.dblclick) {
    const point = at(...(step.click ?? step.dblclick));
    const press = [{ type: 'pointerDown', button: 0 }, { type: 'pointerUp', button: 0 }];
    await perform([mouse([{ type: 'pointerMove', ...point, duration: 0 }, ...press, ...(step.dblclick ? press : [])])]);
  } else if (step.drag) {
    const [x1, y1, x2, y2] = step.drag;
    const moves = [];
    for (let i = 1; i <= 8; i++) moves.push({ type: 'pointerMove', ...at(x1 + ((x2 - x1) * i) / 8, y1 + ((y2 - y1) * i) / 8), duration: 16 });
    await perform([mouse([{ type: 'pointerMove', ...at(x1, y1), duration: 0 }, { type: 'pointerDown', button: 0 }, ...moves, { type: 'pointerUp', button: 0 }])]);
  } else if (step.wheel) {
    const [x, y, deltaX, deltaY] = step.wheel;
    await perform([{ type: 'wheel', id: 'wheel', actions: [{ type: 'scroll', ...at(x, y), deltaX: Math.round(deltaX), deltaY: Math.round(deltaY), duration: 100 }] }]);
  } else if (step.key) {
    const key = KEYS[step.key] ?? step.key;
    const modifiers = [step.ctrl && KEYS.Control, step.shift && KEYS.Shift, step.alt && KEYS.Alt, step.meta && KEYS.Meta].filter(Boolean);
    await perform([{
      type: 'key', id: 'keyboard',
      actions: [...modifiers.map((value) => ({ type: 'keyDown', value })), { type: 'keyDown', value: key }, { type: 'keyUp', value: key }, ...[...modifiers].reverse().map((value) => ({ type: 'keyUp', value }))],
    }]);
  } else if (step.type !== undefined) {
    for (const cluster of graphemes(String(step.type))) {
      try {
        await perform([{ type: 'key', id: 'keyboard', actions: [{ type: 'keyDown', value: cluster }, { type: 'keyUp', value: cluster }] }]);
      } catch (error) {
        // A cluster no key types: as an input method commits it.
        report.notes.push('typed ' + JSON.stringify(cluster) + ' as an insertion: ' + error.message.split('\n')[0]);
        await evaluate('document.execCommand("insertText", false, ' + JSON.stringify(cluster) + ')');
      }
      await sleep(20);
    }
  } else if (step.insert !== undefined) {
    const done = await evaluate('document.activeElement && document.execCommand("insertText", false, ' + JSON.stringify(String(step.insert)) + ')');
    if (!done) report.notes.push('insert ' + JSON.stringify(step.insert) + ': the page had no editable focus');
  } else if (step.eval) {
    const value = await evaluate(step.eval).catch((e) => 'threw: ' + e.message);
    report.evaluatedSteps.push({ expression: step.eval, value });
    log('  step eval: ' + (typeof value === 'string' ? value : JSON.stringify(value)));
  } else if (step.shot) {
    report.stepShots.push(await shoot(shotPath(step.shot)));
  }
  await sleep(step.wait ?? 150);
}

// ---------------------------------------------------------------- a page

async function checkPage(url, shot, index, count) {
  const report = { url, console: [], errors: [], panics: [], notes: [], evaluatedSteps: [], stepShots: [] };
  // A fresh document for each page (a change of the fragment alone would not load one).
  await wd('POST', '/session/' + session.id + '/url', { url: 'about:blank' }).catch(() => {});
  const started = Date.now();
  try {
    await wd('POST', '/session/' + session.id + '/url', { url }, timeoutMs + 10000);
  } catch (error) {
    report.notes.push('navigation: ' + error.message);
  }
  report.loadMs = Date.now() - started;
  // A page the tool does not serve gets its script now: what happened before is not heard.
  const hooked = await evaluate('!!window.__checkLog').catch(() => false);
  if (!hooked) {
    report.notes.push('the console script was added after the load: errors before it are not heard');
    await evaluate('(() => { ' + HOOK + ' return true; })()').catch((e) => report.notes.push('adding the console script: ' + e.message));
  }
  if (opts.waitFor) {
    const until = Date.now() + timeoutMs;
    let ready = false;
    while (!ready && Date.now() < until) {
      ready = !!(await evaluate(opts.waitFor).catch(() => false));
      if (!ready) await sleep(200);
    }
    report.readyMs = ready ? Date.now() - started : null;
    if (!ready) report.notes.push('--wait-for was still false after ' + timeoutMs + ' ms');
  }
  await sleep(waitMs);
  const shotPath = (name) => join(opts.outDir ?? (opts.out ? dirname(opts.out) : '.'), (count > 1 ? index + '-' : '') + name);
  for (const step of opts.steps ?? []) {
    try {
      await inputStep(step, report, shotPath);
    } catch (error) {
      report.notes.push('step ' + JSON.stringify(step) + ': ' + error.message.split('\n')[0]);
    }
  }
  if (opts.eval) report.evaluated = await evaluate(opts.eval).catch((e) => 'threw: ' + e.message);
  Object.assign(report, (await evaluate(PROBE).catch((e) => ({ probeError: e.message }))) ?? {});
  const entries = await evaluate('window.__checkLog ? window.__checkLog.slice() : null').catch(() => null);
  if (!entries) report.notes.push('the console script is gone (the page reloaded or its process ended)');
  for (const entry of entries ?? []) {
    if (entry.type === 'javascript') report.errors.push(entry.text);
    else report.console.push({ level: entry.level, text: entry.text });
    if (String(entry.text).includes('panicked at')) report.panics.push(entry.text);
  }
  if (shot) report.screenshot = await shoot(shot).catch((e) => { report.notes.push('screenshot: ' + e.message); return undefined; });
  return report;
}

// ---------------------------------------------------------------- the run

let host = null;
let failed = false;
const reports = [];
const cleanup = async () => {
  await endSession();
  if (driver && driver.exitCode === null) {
    driver.kill();
    for (let i = 0; i < 20 && driver.exitCode === null; i++) await sleep(100);
    if (driver.exitCode === null) driver.kill('SIGKILL');
  }
  await host?.close();
};
for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, () => { cleanup().finally(() => process.exit(130)); });

try {
  if (opts.serve) {
    // Each page of the app (its HTML, and a route of it) starts with the tool's script.
    let page = null;
    host = await staticHost({
      dir: opts.serve,
      port: opts.port ?? 8092,
      extra: (path, req, res) => {
        if (path === HOOK_PATH) {
          res.writeHead(200, { 'Content-Type': 'text/javascript; charset=utf-8', 'Cache-Control': 'no-store' });
          res.end(HOOK);
          return true;
        }
        const isPage = path === 'index.html' || (!/\.[A-Za-z0-9]+$/.test(path) && !existsSync(join(host?.root ?? opts.serve, path)));
        if (!isPage) return false;
        page ??= readFileSync(join(opts.serve, 'index.html'), 'utf8');
        const tag = '<script src="/' + HOOK_PATH + '"></script>';
        const html = /<head[^>]*>/i.test(page) ? page.replace(/<head[^>]*>/i, (head) => head + tag) : tag + page;
        res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8', 'Cache-Control': 'no-store' });
        res.end(html);
        return true;
      },
    });
    log('serving ' + host.root + ' at ' + host.origin);
  }
  const urls = [...opts.urls, ...opts.paths.map((p) => host.origin + '/' + p.replace(/^\/+/, ''))];
  if (!urls.length) {
    if (!host) throw new Error('pass --url or --serve');
    urls.push(host.origin + '/');
  }
  if (opts.outDir) mkdirSync(opts.outDir, { recursive: true });
  await startDriver();
  for (const [i, url] of urls.entries()) {
    if (!session || opts.restart) {
      await endSession();
      await newSession();
      if (i === 0) log('Safari ' + (session.version ?? '?'));
    }
    const shot = opts.outDir ? join(opts.outDir, shotName(url, i)) : urls.length === 1 ? opts.out : null;
    let report;
    try {
      report = await checkPage(url, shot, i, urls.length);
    } catch (error) {
      // The session may be gone with the page: the next page starts a new one.
      report = { url, console: [], errors: ['the check failed: ' + error.message], panics: [], notes: [], evaluatedSteps: [], stepShots: [] };
      await endSession();
    }
    report.browser = 'Safari ' + (session?.version ?? '?');
    // A page that never became ready, or whose session died with it, did not pass: the
    // first CI run reported such pages as fine.
    const lost = /invalid session id/.test(report.probeError ?? '') ||
      report.notes.some((note) => /invalid session id/.test(note));
    if (lost) {
      report.notes.push('the session ended with the page (its process may have crashed)');
      await endSession();
    }
    const unready = opts.waitFor && report.readyMs == null;
    report.ok = !report.panics.length && !report.errors.length && !lost && !unready;
    failed ||= !report.ok;
    reports.push(report);
    printReport(report, log);
  }
} catch (error) {
  console.error('safari-check: ' + (error?.stack ?? error));
  failed = 2;
} finally {
  await cleanup();
}
if (opts.json) {
  mkdirSync(dirname(opts.json) || '.', { recursive: true });
  writeFileSync(opts.json, JSON.stringify(reports, null, 2));
}
process.exit(failed === 2 ? 2 : failed ? 1 : 0);
