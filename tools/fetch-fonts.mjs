#!/usr/bin/env node
// Fetches a font family as static TTFs that cover Latin, Greek and Cyrillic and nothing
// else: what an app for European traders draws, at a third of the full font's size. Google
// Fonts serves the subset: the request carries only the family, the weight and the
// characters.
//
//   node tools/fetch-fonts.mjs --family Inter --weights 400,500,600,700 --out examples/lam-asm/fonts/inter
//   node tools/fetch-fonts.mjs --family "JetBrains Mono" --weights 400,700 --out examples/lam-asm/fonts/jetbrains-mono
//
// It writes <Family>-<weight>.ttf and the family's license (OFL.txt, from Google Fonts'
// repository). Existing files are kept, so a re-run is offline unless a file is new;
// --force fetches again. Node's built-ins only.
//
// The characters: Google's own latin subset (Basic Latin, Latin-1, common punctuation and
// symbols) and the four arrows; Latin Extended-A, the Romanian comma letters and capital
// sharp s (every official language of the EU, and Turkish); Google's greek subset; and
// Google's cyrillic subset (Russian, Ukrainian, Belarusian, Bulgarian, Serbian,
// Macedonian, Kazakh's commonest letters).
//
// One file a weight, not a Latin core with the rest in a second file under the same
// family: GPUI knows a font by its family, weight and style, so two files that agree on
// those are one font to it, and glyphs of one are drawn from the other.

import fs from 'node:fs';
import path from 'node:path';

const argv = process.argv.slice(2);
const flag = (name, fallback = null) => {
  const at = argv.indexOf(name);
  return at < 0 ? fallback : argv[at + 1];
};
const family = flag('--family');
const weights = (flag('--weights') || '400').split(',').map(Number);
const out = flag('--out');
const force = argv.includes('--force');
if (!family || !out) {
  console.error('usage: node tools/fetch-fonts.mjs --family NAME --weights 400,700 --out DIR [--force]');
  process.exit(2);
}

// Inclusive code point ranges.
const RANGES = [
  // Google Fonts' latin subset, without the control characters.
  [0x0020, 0x007e], [0x00a0, 0x00ff], [0x0131, 0x0131], [0x0152, 0x0153], [0x02bb, 0x02bc], [0x02c6, 0x02c6],
  [0x02da, 0x02da], [0x02dc, 0x02dc], [0x0304, 0x0304], [0x0308, 0x0308], [0x0329, 0x0329], [0x2000, 0x206f],
  [0x20ac, 0x20ac], [0x2122, 0x2122], [0x2190, 0x2193], [0x2212, 0x2212], [0x2215, 0x2215], [0xfffd, 0xfffd],
  [0x0100, 0x017f], // Latin Extended-A
  [0x0218, 0x021b], // Romanian S and T with comma below
  [0x1e9e, 0x1e9e], // capital sharp s
  // Google Fonts' greek subset.
  [0x0370, 0x0377], [0x037a, 0x037f], [0x0384, 0x038a], [0x038c, 0x038c], [0x038e, 0x03a1], [0x03a3, 0x03ff],
  // Google Fonts' cyrillic subset.
  [0x0301, 0x0301], [0x0400, 0x045f], [0x0490, 0x0491], [0x04b0, 0x04b1], [0x2116, 0x2116],
];
const text = RANGES.flatMap(([from, to]) => Array.from({ length: to - from + 1 }, (_, i) => String.fromCodePoint(from + i))).join('');

const slug = family.replace(/\s+/g, '');
const query = encodeURIComponent(family).replace(/%20/g, '+');
fs.mkdirSync(out, { recursive: true });

async function ttf(cssUrl) {
  // No User-Agent of a browser: Google then answers with TrueType, which GPUI reads.
  const css = await (await fetch(cssUrl)).text();
  const url = /url\((https:[^)]+)\)/.exec(css)?.[1];
  if (!url) throw new Error('no font in ' + cssUrl.slice(0, 120));
  const response = await fetch(url);
  if (!response.ok) throw new Error(response.status + ' for ' + url);
  const bytes = Buffer.from(await response.arrayBuffer());
  if (bytes.readUInt32BE(0) !== 0x00010000) throw new Error('not TrueType: ' + url);
  return bytes;
}

let fetched = 0;
for (const weight of weights) {
  const file = path.join(out, slug + '-' + weight + '.ttf');
  if (fs.existsSync(file) && !force) continue;
  const bytes = await ttf('https://fonts.googleapis.com/css2?family=' + query + ':wght@' + weight + '&text=' + encodeURIComponent(text));
  fs.writeFileSync(file, bytes);
  fetched++;
  console.log(path.basename(file) + ': ' + bytes.length + ' bytes');
}
const license = path.join(out, 'OFL.txt');
if (!fs.existsSync(license) || force) {
  const dir = family.toLowerCase().replace(/\s+/g, '');
  const response = await fetch('https://raw.githubusercontent.com/google/fonts/main/ofl/' + dir + '/OFL.txt');
  if (response.ok) fs.writeFileSync(license, await response.text());
  else console.error('no license at google/fonts ofl/' + dir + ' (' + response.status + '): add OFL.txt by hand');
}
console.log(family + ': ' + weights.length + ' files, ' + fetched + ' fetched, in ' + out);
