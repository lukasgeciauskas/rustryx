#!/usr/bin/env node
// Fetches a font family as static TTFs that cover Latin, Greek and Cyrillic and nothing
// else: what an app for European traders draws, at a third of the full font's size. Google
// Fonts serves the subset: the request carries only the family, the weight and the
// characters.
//
//   node tools/fetch-fonts.mjs --family Inter --weights 400,500,600,700 --out examples/lam-asm/fonts/inter
//   node tools/fetch-fonts.mjs --family "JetBrains Mono" --weights 400,700 --out examples/lam-asm/fonts/jetbrains-mono
//   node tools/fetch-fonts.mjs --family Inter --variable 400..700 --out examples/lam-asm/fonts/inter
//
// It writes <Family>-<weight>.ttf and the family's license (OFL.txt, from Google Fonts'
// repository). --variable MIN..MAX writes one variable font for those weights instead,
// <Family>-<MIN>-<MAX>.ttf, its `wght` axis cut to the range (Inter's three weights of 94 KB
// each, 39 KB with brotli, are one file of 147 KB, 58 KB with brotli). Google serves a variable
// font only as WOFF2, and only to a browser, so it is asked as one and the WOFF2 decoded here
// (tools/woff2.mjs). Google cuts the axis to the range asked for only some of the time (the
// same request answered 400 to 700 and 100 to 900 on 2026-12-08; the whole axis is 81 KB with
// brotli), so a wider axis is cut here with fontTools' instancer (Python: `pip install
// fonttools`; PYTHON names the interpreter), the one step that is not Node's. A browser build
// draws every weight of the range from the file (fork patch R73); GPUI on the desktop reads
// static weights, so a native build keeps --weights' files. Existing files are kept, so a re-run is offline unless a file is new;
// --force fetches again. Node's built-ins only.
//
// The characters: Google's own latin subset (Basic Latin, Latin-1, common punctuation and
// symbols) and the four arrows; Latin Extended-A, the Romanian comma letters and capital
// sharp s (every official language of the EU, and Turkish); Google's greek subset; and
// Google's cyrillic subset (Russian, Ukrainian, Belarusian, Bulgarian, Serbian,
// Macedonian, Kazakh's commonest letters).
//
// --full builds the same files from the family's full font in google/fonts on GitHub
// (ofl/<family>/<Family>[<axes>].ttf) instead of Google's subset service, which drops every
// stylistic set and character variant (Inter's cv11, ss01, ss03 and zero; found by LAM ASM's
// redesign, 2026-12-12). fontTools cuts it here (Python, PYTHON names the interpreter): each
// --weights is a static instance and --variable a cut of the axis, --opsz N pins an optical
// size axis (Inter's text cut is 14), --freeze cv11,ss01,ss03 makes those features' glyphs the
// defaults (every text gets them without asking for them), and the subset keeps every layout
// feature (tnum, zero, frac, ...) for the characters below. A static weight between the named
// ones (JetBrains Mono's 450) is only possible this way.
//
//   node tools/fetch-fonts.mjs --full --family Inter --weights 400,500,600,700 --variable 400..700 --opsz 14 --freeze cv11,ss01,ss03 --out DIR
//   node tools/fetch-fonts.mjs --full --family "JetBrains Mono" --weights 400,450,500,600,700 --variable 400..700 --out DIR
//
// One file a weight, not a Latin core with the rest in a second file under the same
// family: GPUI knows a font by its family, weight and style, so two files that agree on
// those are one font to it, and glyphs of one are drawn from the other.

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { woff2ToSfnt } from './woff2.mjs';

const argv = process.argv.slice(2);
const flag = (name, fallback = null) => {
  const at = argv.indexOf(name);
  return at < 0 ? fallback : argv[at + 1];
};
const family = flag('--family');
const variable = flag('--variable');
const weights = (flag('--weights') || (variable ? '' : '400')).split(',').filter(Boolean).map(Number);
const out = flag('--out');
const force = argv.includes('--force');
const full = argv.includes('--full');
const opsz = flag('--opsz');
const freeze = (flag('--freeze') || '').split(',').filter(Boolean);
if (!full && (opsz || freeze.length)) {
  console.error('--opsz and --freeze need --full: the subset service has no optical size axis and no stylistic sets');
  process.exit(2);
}
const range = variable && /^(\d+)\.\.(\d+)$/.exec(variable);
if (!family || !out || (variable && !range)) {
  console.error('usage: node tools/fetch-fonts.mjs [--full [--opsz N] [--freeze cv11,ss01]] --family NAME [--weights 400,700] [--variable 400..700] --out DIR [--force]');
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

// A variable font: Google answers a browser (and nothing else) with WOFF2 holding the axis.
const BROWSER = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36';
async function variableTtf(cssUrl) {
  const css = await (await fetch(cssUrl, { headers: { 'User-Agent': BROWSER } })).text();
  const urls = [...css.matchAll(/url\((https:[^)]+)\) format\('woff2'\)/g)].map((match) => match[1]);
  if (urls.length !== 1) throw new Error('expected one variable WOFF2 in ' + cssUrl.slice(0, 120) + ', found ' + urls.length);
  const response = await fetch(urls[0], { headers: { 'User-Agent': BROWSER } });
  if (!response.ok) throw new Error(response.status + ' for ' + urls[0]);
  const bytes = woff2ToSfnt(Buffer.from(await response.arrayBuffer()));
  if (bytes.readUInt32BE(0) !== 0x00010000) throw new Error('not TrueType: ' + urls[0]);
  return bytes;
}

// A font's `wght` axis, its least and greatest weights; null without one.
function weightAxis(ttf) {
  const tables = ttf.readUInt16BE(4);
  for (let i = 0; i < tables; i++) {
    const record = 12 + 16 * i;
    if (ttf.toString('latin1', record, record + 4) !== 'fvar') continue;
    const fvar = ttf.readUInt32BE(record + 8);
    const [axes, count, size] = [ttf.readUInt16BE(fvar + 4), ttf.readUInt16BE(fvar + 8), ttf.readUInt16BE(fvar + 10)];
    for (let axis = 0; axis < count; axis++) {
      const at = fvar + axes + axis * size;
      if (ttf.toString('latin1', at, at + 4) === 'wght') return [ttf.readInt32BE(at + 4) / 65536, ttf.readInt32BE(at + 12) / 65536];
    }
  }
  return null;
}

// fontTools' part of --full: instance (pin the optical size, cut or pin the weight), freeze
// features into the character map, and subset to the characters with every layout feature.
const CUT_PY = String.raw`
import json, sys
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer
from fontTools import subset

src, dst, spec = sys.argv[1], sys.argv[2], json.loads(sys.argv[3])
font = TTFont(src, lazy=False)
if 'fvar' in font:
    limits = {}
    axes = {a.axisTag: a for a in font['fvar'].axes}
    if spec.get('opsz') is not None and 'opsz' in axes:
        limits['opsz'] = float(spec['opsz'])
    if spec.get('wght') is not None:
        w = spec['wght']
        limits['wght'] = float(w) if not isinstance(w, list) else instancer.AxisTriple(float(w[0]), float(max(w[0], min(w[1], axes['wght'].defaultValue))), float(w[1]))
    for tag, axis in axes.items():
        if tag not in limits:
            limits[tag] = axis.defaultValue
    font = instancer.instantiateVariableFont(font, limits, updateFontNames=False)
    # Save and read the instance again: the subsetter then sees every table whole.
    import io
    buffer = io.BytesIO()
    font.save(buffer)
    buffer.seek(0)
    font = TTFont(buffer, lazy=False)
frozen = []
if spec.get('freeze'):
    gsub = font['GSUB'].table
    wanted = set(spec['freeze'])
    lookups = set()
    for record in gsub.FeatureList.FeatureRecord:
        if record.FeatureTag in wanted:
            lookups.update(record.Feature.LookupListIndex)
            frozen.append(record.FeatureTag)
    mapping = {}
    for index in sorted(lookups):
        lookup = gsub.LookupList.Lookup[index]
        for sub in lookup.SubTable:
            if lookup.LookupType == 7:
                sub = sub.ExtSubTable
            if hasattr(sub, 'mapping'):
                mapping.update(sub.mapping)
            elif hasattr(sub, 'alternates'):
                mapping.update({k: v[0] for k, v in sub.alternates.items() if v})
    for table in font['cmap'].tables:
        if table.isUnicode():
            table.cmap = {u: mapping.get(g, g) for u, g in table.cmap.items()}
options = subset.Options()
# The usual features and the numeric ones; the other stylistic sets and character variants
# would keep their glyphs for nothing (a frozen one is in the character map already).
options.layout_features += ['tnum', 'pnum', 'zero', 'frac', 'numr', 'dnom', 'sups', 'subs', 'case', 'ordn']
options.name_IDs = ['*']
options.name_languages = ['*']
options.notdef_outline = True
options.glyph_names = False
sub = subset.Subsetter(options)
sub.populate(unicodes=spec['unicodes'])
sub.subset(font)
if spec.get('weight_class') is not None:
    # A static weight names itself as Google's static files do (GPUI on Windows finds a weight
    # of a family through these), with the typographic family beside: 400 and 700 are the
    # family's Regular and Bold, every other weight a family of its own name.
    weight = int(spec['weight_class'])
    styles = {100: 'Thin', 200: 'ExtraLight', 300: 'Light', 400: 'Regular', 450: 'Book', 500: 'Medium', 600: 'SemiBold', 700: 'Bold', 800: 'ExtraBold', 900: 'Black'}
    style = styles.get(weight, str(weight))
    family = spec['family']
    names = {
        1: family if weight in (400, 700) else family + ' ' + style,
        2: 'Bold' if weight == 700 else 'Regular',
        4: family + ' ' + style,
        6: family.replace(' ', '') + '-' + style,
        16: family,
        17: style,
    }
    table = font['name']
    for name_id, value in names.items():
        table.removeNames(nameID=name_id)
        table.setName(value, name_id, 3, 1, 0x409)
        table.setName(value, name_id, 1, 0, 0)
    os2 = font['OS/2']
    os2.usWeightClass = weight
    os2.fsSelection = (os2.fsSelection & ~0x61) | (0x20 if weight == 700 else 0x40)
    font['head'].macStyle = (font['head'].macStyle & ~1) | (1 if weight == 700 else 0)
font.save(dst)
print(json.dumps({'frozen': sorted(set(frozen))}))
`;

async function fullTtf() {
  const dir = family.toLowerCase().replace(/\s+/g, '');
  const api = 'https://api.github.com/repos/google/fonts/contents/ofl/' + dir;
  const listing = await (await fetch(api, { headers: { 'User-Agent': 'rustryx-fetch-fonts' } })).json();
  if (!Array.isArray(listing)) throw new Error('no ofl/' + dir + ' in google/fonts: ' + JSON.stringify(listing).slice(0, 200));
  const upright = listing.find((entry) => entry.name.endsWith('.ttf') && !/italic/i.test(entry.name));
  if (!upright) throw new Error('no upright TTF in ofl/' + dir);
  const response = await fetch(upright.download_url);
  if (!response.ok) throw new Error(response.status + ' for ' + upright.download_url);
  console.log(family + ': ' + upright.name + ' from google/fonts');
  return Buffer.from(await response.arrayBuffer());
}

function cut(source, file, spec) {
  const script = path.join(os.tmpdir(), 'fetch-fonts-cut-' + process.pid + '.py');
  fs.writeFileSync(script, CUT_PY);
  try {
    const unicodes = RANGES.flatMap(([from, to]) => Array.from({ length: to - from + 1 }, (_, i) => from + i));
    const answer = execFileSync(process.env.PYTHON || 'python', ['-I', script, source, file, JSON.stringify({ ...spec, unicodes })], { encoding: 'utf8' });
    const frozen = JSON.parse(answer.trim().split('\n').pop()).frozen;
    const missing = (spec.freeze || []).filter((tag) => !frozen.includes(tag));
    if (missing.length) throw new Error(family + ' has no ' + missing.join(', ') + ' to freeze');
  } catch (error) {
    throw new Error('cutting ' + path.basename(file) + ' needs fontTools (pip install fonttools): ' + error.message);
  } finally {
    fs.rmSync(script, { force: true });
  }
}

let fetched = 0;
if (full) {
  const files = [...(range ? [[path.join(out, slug + '-' + range[1] + '-' + range[2] + '.ttf'), [Number(range[1]), Number(range[2])], null]] : []), ...weights.map((w) => [path.join(out, slug + '-' + w + '.ttf'), w, w])];
  const todo = files.filter(([file]) => force || !fs.existsSync(file));
  if (todo.length) {
    const source = path.join(os.tmpdir(), 'fetch-fonts-full-' + process.pid + '.ttf');
    fs.writeFileSync(source, await fullTtf());
    try {
      for (const [file, wght, weightClass] of todo) {
        cut(source, file, { wght, opsz: opsz === null ? null : Number(opsz), freeze, weight_class: weightClass, family });
        fetched++;
        console.log(path.basename(file) + ': ' + fs.statSync(file).size + ' bytes' + (freeze.length ? ', ' + freeze.join(' ') + ' frozen' : ''));
      }
    } finally {
      fs.rmSync(source, { force: true });
    }
  }
}
if (range && !full) {
  const [least, greatest] = [Number(range[1]), Number(range[2])];
  const file = path.join(out, slug + '-' + least + '-' + greatest + '.ttf');
  if (!fs.existsSync(file) || force) {
    let bytes = await variableTtf('https://fonts.googleapis.com/css2?family=' + query + ':wght@' + least + '..' + greatest + '&text=' + encodeURIComponent(text));
    const axis = weightAxis(bytes);
    if (!axis) throw new Error(family + ' came back without a weight axis');
    if (axis[0] < least || axis[1] > greatest) {
      // Google sent more of the axis than asked: cut it with fontTools' instancer.
      const wide = path.join(os.tmpdir(), 'fetch-fonts-' + process.pid + '.ttf');
      fs.writeFileSync(wide, bytes);
      try {
        execFileSync(process.env.PYTHON || 'python', ['-m', 'fontTools.varLib.instancer', wide, 'wght=' + least + ':' + greatest, '--no-recalc-timestamp', '-o', file, '-q'], { stdio: 'inherit' });
      } catch (error) {
        throw new Error('Google sent weights ' + axis.join(' to ') + '; cutting them to ' + least + ' to ' + greatest + ' needs fontTools (pip install fonttools): ' + error.message);
      } finally {
        fs.rmSync(wide, { force: true });
      }
      bytes = fs.readFileSync(file);
      console.log(path.basename(file) + ': Google sent weights ' + axis.join(' to ') + ', cut with fontTools');
    } else {
      fs.writeFileSync(file, bytes);
    }
    const cut = weightAxis(bytes);
    if (!cut || cut[0] !== least || cut[1] !== greatest) throw new Error(path.basename(file) + ' spans ' + cut + ', not ' + least + ' to ' + greatest);
    fetched++;
    console.log(path.basename(file) + ': ' + bytes.length + ' bytes, weights ' + least + ' to ' + greatest);
  }
}
for (const weight of full ? [] : weights) {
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
console.log(family + ': ' + (weights.length + (range ? 1 : 0)) + ' files, ' + fetched + ' fetched, in ' + out);
