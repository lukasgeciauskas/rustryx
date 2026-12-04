#!/usr/bin/env node
// Guards what an app's browser build links. It runs `cargo tree` for wasm32-unknown-unknown
// (normal dependencies, with the features the build turns on) and fails when a crate the
// web build leaves out on purpose is back, saying why it is out, what to use instead and who
// pulls it in (`cargo tree -i`). So an app that links crates of its own (LAM ASM's
// lamasm-core, say) does not bring back a regex engine, a zone database, ICU4X's date or
// number formatting, an SVG renderer or, in a WebGPU-only module, the WebGL2 path. Node's
// built-ins only.
//
//   node tools/wasm-guard.mjs --package <pkg> [--features a,b] [--no-default-features]
//        [--webgpu-only] [--manifest-path Cargo.toml] [--max-brotli <bytes> --module <file>]
//
//   node tools/wasm-guard.mjs --package rustryx-lam-asm-example
//   node tools/wasm-guard.mjs --package rustryx-lam-asm-example --no-default-features --webgpu-only
//
// Options:
//   --package PKG          the app's package (cargo's -p)
//   --features A,B         features to turn on, as the browser build does (web/app.json's
//                          "features"; "split" for a split build)
//   --no-default-features  without the package's default features
//   --webgpu-only          the module draws with WebGPU only (web/app.json's "webgpu_module":
//                          its second module, built without default features): no naga,
//                          wgpu-core or wgpu-hal either
//   --manifest-path PATH   the workspace's Cargo.toml, when not run from inside it
//   --allow CRATE          leave a crate of the list out of the check (repeatable), for one the
//                          app links on purpose
//   --max-brotli BYTES     with --module FILE: also fail when that module is over BYTES with
//                          brotli (tools/wasm-size.mjs's budget check; cargo's own output, which
//                          keeps the names: target/wasm32-unknown-unknown/wasm-release/<bin>.wasm)
//
// Exit status: 0 when the build links nothing on the list (and the module is within its
// budget), 1 when it does (or is over), 2 on a wrong option or a cargo error.

import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

// What the browser build leaves out, why, and what takes its place.
const DENY = [
  {
    crates: ['fancy-regex', 'regex', 'regex-syntax'],
    why: 'a regular-expression engine (about 234 KB with brotli)',
    instead: "rustryx_regex, which runs on the page's RegExp (fork patch R57)",
  },
  {
    crates: ['jiff-tzdb', 'jiff-tzdb-platform'],
    why: "jiff's bundled time zone database (about 76 KB)",
    instead: "rustryx_intl::Zone, the page's Intl; and jiff without its zone features (default-features = false, no tzdb-bundle-*)",
  },
  {
    crates: ['icu_datetime', 'icu_time'],
    why: "ICU4X's date and time formatting and its tables (about 225 KB)",
    instead: "rustryx_intl, which formats dates, times, ranges and relative times with the page's Intl",
  },
  {
    crates: ['icu_decimal', 'icu_plurals', 'icu_list', 'icu_experimental', 'icu_casemap', 'icu_pattern', 'fixed_decimal', 'regex-automata'],
    why: "ICU4X's number, plural, list and unit formatting, their data and what they bring (icu_list's regex-automata; about 17 KB with brotli)",
    instead: "rustryx_intl's NumberFormat, PluralRules and ListFormat, which ask the page's Intl.NumberFormat, Intl.PluralRules and Intl.ListFormat",
  },
  {
    crates: ['usvg', 'resvg', 'tiny-skia'],
    why: 'an SVG renderer and its rasterizer (about 250 KB)',
    instead: 'GPUI draws SVG through the page in the browser (fork patch R58): no renderer of its own',
  },
  {
    crates: ['png'],
    why: 'a PNG decoder',
    instead: 'GPUI decodes images with the browser (fork patch R58)',
  },
  {
    crates: ['naga', 'wgpu-core', 'wgpu-hal'],
    webgpuOnly: true,
    why: "the WebGL2 path: naga translates the shaders to GLSL at run time, under wgpu-core and wgpu-hal's GLES backend (about 470 KB)",
    instead: "a WebGPU-only module builds without the WebGL2 fallback (gpui_platform without its webgl feature, fork patch R50; the example's default \"webgl\" feature off)",
  },
];

const argv = process.argv.slice(2);
const opts = { allow: [] };
for (let i = 0; i < argv.length; i++) {
  const a = argv[i];
  const next = () => {
    if (i + 1 >= argv.length) usage(a + ' takes a value');
    return argv[++i];
  };
  switch (a) {
    case '--package': case '-p': opts.package = next(); break;
    case '--features': opts.features = next(); break;
    case '--no-default-features': opts.noDefault = true; break;
    case '--webgpu-only': opts.webgpuOnly = true; break;
    case '--manifest-path': opts.manifest = next(); break;
    case '--allow': opts.allow.push(next()); break;
    case '--max-brotli': opts.maxBrotli = next(); break;
    case '--module': opts.module = next(); break;
    case '-h': case '--help':
      console.log(readFileSync(fileURLToPath(import.meta.url), 'utf8').split('\n').filter((l) => l.startsWith('//')).map((l) => l.slice(3)).join('\n'));
      process.exit(0);
    default: usage('unknown option ' + a);
  }
}
if (!opts.package) usage('--package is required');
if ((opts.maxBrotli === undefined) !== (opts.module === undefined)) usage('--max-brotli and --module go together');
if (opts.maxBrotli !== undefined && !(Number(opts.maxBrotli) > 0)) usage('--max-brotli takes a number of bytes');

function usage(message) {
  console.error('wasm-guard: ' + message);
  console.error('usage: node tools/wasm-guard.mjs --package <pkg> [--features a,b] [--no-default-features] [--webgpu-only] [--manifest-path Cargo.toml] [--allow crate] [--max-brotli <bytes> --module <file>]');
  process.exit(2);
}

// The package's graph for the browser: its normal dependencies on wasm32, with its features.
const selection = ['--target', 'wasm32-unknown-unknown', '-e', 'normal', '-p', opts.package];
if (opts.features) selection.push('--features', opts.features);
if (opts.noDefault) selection.push('--no-default-features');
if (opts.manifest) selection.push('--manifest-path', opts.manifest);

function cargo(args) {
  const run = spawnSync(process.env.CARGO || 'cargo', ['tree', ...selection, ...args], { encoding: 'utf8', maxBuffer: 256 * 1024 * 1024 });
  if (run.error) {
    console.error('wasm-guard: could not run cargo: ' + run.error.message);
    process.exit(2);
  }
  if (run.status !== 0) {
    console.error('wasm-guard: cargo tree failed:\n' + run.stderr.trim());
    process.exit(2);
  }
  return run.stdout;
}

// Every package in the graph, by name, with its versions.
const linked = new Map();
for (const line of cargo(['--prefix', 'none', '--format', '{p}']).split('\n')) {
  const found = /^(\S+) v(\S+)/.exec(line.trim());
  if (!found) continue;
  if (!linked.has(found[1])) linked.set(found[1], new Set());
  linked.get(found[1]).add(found[2]);
}

const what = [opts.package, opts.features ? 'features ' + opts.features : null, opts.noDefault ? 'no default features' : null, opts.webgpuOnly ? 'WebGPU only' : null].filter(Boolean).join(', ');
const rules = DENY.filter((rule) => !rule.webgpuOnly || opts.webgpuOnly);
const checked = rules.flatMap((rule) => rule.crates).filter((name) => !opts.allow.includes(name));
let hits = 0;
for (const rule of rules) {
  for (const name of rule.crates) {
    if (opts.allow.includes(name) || !linked.has(name)) continue;
    for (const version of linked.get(name)) {
      hits++;
      console.log('wasm-guard: ' + what + ' links ' + name + ' v' + version + ': ' + rule.why + '.');
      console.log('  instead: ' + rule.instead + '.');
      console.log('  who pulls it in (cargo tree -i ' + name + '@' + version + '):');
      const tree = cargo(['-i', name + '@' + version]).trimEnd().split('\n');
      const shown = tree.slice(0, 60);
      for (const line of shown) console.log('    ' + line);
      if (tree.length > shown.length) console.log('    ... ' + (tree.length - shown.length) + ' more lines');
      console.log('  the features that bring it: cargo tree -e features -i ' + name + '@' + version + ' ' + selection.join(' '));
    }
  }
}
if (hits) {
  console.log('wasm-guard: FAIL, ' + hits + ' crate' + (hits === 1 ? '' : 's') + ' the browser build leaves out (' + linked.size + ' packages in the graph)');
} else {
  console.log('wasm-guard: ok, ' + what + ' links none of the ' + checked.length + ' crates the browser build leaves out (' + linked.size + ' packages in the graph)');
}

let over = false;
if (opts.module) {
  if (!existsSync(opts.module)) usage('no module ' + opts.module);
  const sizeTool = fileURLToPath(new URL('./wasm-size.mjs', import.meta.url));
  const run = spawnSync(process.execPath, [sizeTool, opts.module, '--max-brotli', String(opts.maxBrotli), '--top', '0'], { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 });
  // Its summary line: "<n> MB raw, <n> MB gzip -9, <n> MB brotli -11".
  const brotli = /([\d.]+ [KMG]?i?B) brotli -11/.exec(run.stdout ?? '');
  if (run.status === 0) {
    console.log('wasm-guard: ok, ' + opts.module + ' is within ' + opts.maxBrotli + ' bytes with brotli' + (brotli ? ' (' + brotli[1] + ')' : ''));
  } else {
    over = true;
    process.stdout.write(run.stdout ?? '');
    process.stderr.write(run.stderr ?? '');
    console.log('wasm-guard: FAIL, ' + opts.module + (run.status === 1 ? ' is over ' + opts.maxBrotli + ' bytes with brotli' : ': tools/wasm-size.mjs exited with ' + run.status));
  }
}
process.exit(hits || over ? 1 : 0);
