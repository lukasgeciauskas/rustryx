#!/usr/bin/env node
// What is in a wasm module, by crate and by kind: the size report behind the browser
// build's download budget (docs/HANDOFF.md, "Performance").
//
//   node tools/wasm-size.mjs <module.wasm> [--map <link.map>] [--assets <dir>[,<dir>...]]
//        [--top N] [--json <out.json>] [--max-brotli <bytes>]
//
// The module must still have its name section: build with the workspace's wasm-release
// profile and read cargo's own output (target/wasm32-unknown-unknown/wasm-release/*.wasm),
// or run wasm-bindgen without --remove-name-section. Node's built-ins only.
//
// - Code is attributed by function name. Rust's v0 symbols name the crate that defines a
//   function and, for a generic one, the crate that instantiated it; both are reported,
//   and generic instances are summed per generic function (what "twiggy monos" prints).
// - Data has no names in a wasm module. --assets finds files embedded with include_bytes!
//   or include_str! by their bytes (fonts, icons). --map reads wasm-ld's link map
//   (-C link-arg=--Map=<file>; `cargo xtask web --release` writes <bin>.map beside the
//   module) for every piece of data and its size. A named static names its crate. An
//   anonymous constant is `.Lanon.<hash>.<n>`, where the hash stands for the crate's
//   codegen unit: the tool finds which functions load each constant's address, and gives
//   every constant of a hash to the crate whose functions use that hash most.
// - --compressed adds what each group costs on the wire: its code and data compressed on
//   their own with brotli (quality 9). The parts sum to a little more than the module's
//   own brotli size, since a group cannot borrow from its neighbours' bytes.
// - --votes shows how each codegen unit's constants were given to a crate.
// - --max-brotli fails (exit 1) when the module's brotli size is over the budget.

import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';

// ---------------------------------------------------------------- arguments
const args = process.argv.slice(2);
const flag = (name) => {
  const at = args.indexOf(name);
  if (at < 0) return null;
  const value = args[at + 1];
  args.splice(at, 2);
  return value;
};
const mapPath = flag('--map');
const assetDirs = (flag('--assets') || '').split(',').filter(Boolean);
const top = Number(flag('--top') || 25);
const jsonPath = flag('--json');
const maxBrotli = flag('--max-brotli');
const noCompress = args.includes('--no-compress');
const compressed = args.includes('--compressed');
const file = args.find((a) => !a.startsWith('--'));
if (!file) {
  console.error('usage: node tools/wasm-size.mjs <module.wasm> [--map link.map] [--assets dir,dir] [--top N] [--json out.json] [--max-brotli bytes]');
  process.exit(2);
}

// ---------------------------------------------------------------- the module
const buf = fs.readFileSync(file);
if (buf.readUInt32LE(0) !== 0x6d736100) throw new Error(file + ' is not a wasm module');

function leb(at) {
  let result = 0;
  let shift = 0;
  let byte;
  let i = at;
  do {
    byte = buf[i++];
    result += (byte & 0x7f) * 2 ** shift;
    shift += 7;
  } while (byte & 0x80);
  return [result, i];
}

const SECTION = ['custom', 'type', 'import', 'function', 'table', 'memory', 'global', 'export', 'start', 'element', 'code', 'data', 'datacount', 'tag'];
const sections = [];
let importedFunctions = 0;
let code = null;
let data = null;
let nameSection = null;
for (let p = 8; p < buf.length; ) {
  const id = buf[p++];
  const [size, start] = leb(p);
  let name = SECTION[id] || 'section ' + id;
  let body = start;
  if (id === 0) {
    const [length, at] = leb(start);
    name = 'custom: ' + buf.toString('utf8', at, at + length);
    body = at + length;
    if (name === 'custom: name') nameSection = [body, start + size];
  }
  if (id === 2) importedFunctions = countImportedFunctions(start);
  if (id === 10) code = [start, start + size];
  if (id === 11) data = [start, start + size];
  sections.push({ name, size: size + (start - p) + 1 });
  p = start + size;
}

function countImportedFunctions(at) {
  let [count, i] = leb(at);
  let functions = 0;
  for (let k = 0; k < count; k++) {
    let length;
    [length, i] = leb(i);
    i += length;
    [length, i] = leb(i);
    i += length;
    const kind = buf[i++];
    if (kind === 0) {
      functions++;
      [, i] = leb(i);
    } else if (kind === 1) {
      i++;
      const limits = buf[i++];
      [, i] = leb(i);
      if (limits & 1) [, i] = leb(i);
    } else if (kind === 2) {
      const limits = buf[i++];
      [, i] = leb(i);
      if (limits & 1) [, i] = leb(i);
    } else if (kind === 3) {
      i += 2;
    } else if (kind === 4) {
      i++;
      [, i] = leb(i);
    }
  }
  return functions;
}

// Function names, by index.
const names = new Map();
if (nameSection) {
  for (let [i, end] = nameSection; i < end; ) {
    const id = buf[i++];
    const [size, start] = leb(i);
    if (id === 1) {
      let [count, j] = leb(start);
      for (let k = 0; k < count; k++) {
        let index;
        let length;
        [index, j] = leb(j);
        [length, j] = leb(j);
        names.set(index, buf.toString('utf8', j, j + length));
        j += length;
      }
    }
    i = start + size;
  }
}

// Function bodies, by index.
const functions = [];
if (code) {
  let [count, i] = leb(code[0]);
  for (let k = 0; k < count; k++) {
    const [size, start] = leb(i);
    functions.push({ index: importedFunctions + k, size: size + (start - i), start, end: start + size });
    i = start + size;
  }
}

// Data segments: where each sits in memory and in the file.
const segments = [];
if (data) {
  let [count, i] = leb(data[0]);
  for (let k = 0; k < count; k++) {
    const kind = buf[i++];
    let offset = null;
    if (kind === 0 || kind === 2) {
      if (kind === 2) [, i] = leb(i);
      i++; // i32.const
      [offset, i] = leb(i);
      i++; // end
    }
    const [size, start] = leb(i);
    segments.push({ offset, size, start });
    i = start + size;
  }
}

// ---------------------------------------------------------------- Rust v0 symbols
// https://doc.rust-lang.org/rustc/symbol-mangling/v0.html, read just far enough to name
// the crate a symbol belongs to, a readable path, and the path with its generic arguments
// erased.
const BASIC = { a: 'i8', b: 'bool', c: 'char', d: 'f64', e: 'str', f: 'f32', h: 'u8', i: 'isize', j: 'usize', l: 'i32', m: 'u32', n: 'i128', o: 'u128', p: '_', s: 'i16', t: 'u16', u: '()', v: '...', x: 'i64', y: 'u64', z: '!' };

class V0 {
  constructor(text) {
    this.s = text;
    this.i = 0;
    this.depth = 0;
  }
  eat(c) {
    if (this.s[this.i] === c) {
      this.i++;
      return true;
    }
    return false;
  }
  base62() {
    if (this.eat('_')) return 0;
    let value = 0;
    while (!this.eat('_')) {
      const c = this.s.charCodeAt(this.i++);
      let digit;
      if (c >= 48 && c <= 57) digit = c - 48;
      else if (c >= 97 && c <= 122) digit = c - 97 + 10;
      else if (c >= 65 && c <= 90) digit = c - 65 + 36;
      else throw new Error('base-62');
      value = value * 62 + digit;
    }
    return value + 1;
  }
  disambiguator() {
    return this.eat('s') ? this.base62() + 1 : 0;
  }
  identifier() {
    this.disambiguator();
    return this.plainIdentifier();
  }
  plainIdentifier() {
    this.eat('u');
    let length = 0;
    for (let c; (c = this.s.charCodeAt(this.i)) >= 48 && c <= 57; this.i++) {
      length = length * 10 + (c - 48);
      if (length === 0) {
        this.i++;
        break;
      }
    }
    this.eat('_');
    const text = this.s.substr(this.i, length);
    if (text.length !== length) throw new Error('identifier');
    this.i += length;
    return text;
  }
  backref(read) {
    const at = this.base62();
    if (at >= this.i || ++this.depth > 400) throw new Error('backref');
    const resume = this.i;
    this.i = at;
    const value = read();
    this.i = resume;
    this.depth--;
    return value;
  }
  // { text, erased, crate, generic }
  path() {
    const c = this.s[this.i++];
    switch (c) {
      case 'C': {
        const name = this.identifier();
        return { text: name, erased: name, crate: name, generic: false };
      }
      case 'M': {
        this.disambiguator();
        const impl = this.path();
        const type = this.type();
        return { text: '<' + type.text + '>', erased: '<' + type.erased + '>', crate: impl.crate, generic: type.generic };
      }
      case 'X': {
        this.disambiguator();
        const impl = this.path();
        const type = this.type();
        const trait = this.path();
        return {
          text: '<' + type.text + ' as ' + trait.text + '>',
          erased: '<' + type.erased + ' as ' + trait.erased + '>',
          crate: impl.crate,
          generic: type.generic || trait.generic,
        };
      }
      case 'Y': {
        const type = this.type();
        const trait = this.path();
        return {
          text: '<' + type.text + ' as ' + trait.text + '>',
          erased: '<' + type.erased + ' as ' + trait.erased + '>',
          crate: trait.crate,
          generic: type.generic || trait.generic,
        };
      }
      case 'N': {
        const namespace = this.s[this.i++];
        const inner = this.path();
        const number = this.disambiguator();
        const name = this.plainIdentifier();
        let segment = name;
        if (namespace === 'C') segment = '{closure' + (name ? ':' + name : '') + '#' + number + '}';
        else if (namespace === 'S') segment = '{shim' + (name ? ':' + name : '') + '#' + number + '}';
        else if (!name) segment = '{' + namespace + '#' + number + '}';
        return { text: inner.text + '::' + segment, erased: inner.erased + '::' + segment, crate: inner.crate, generic: inner.generic };
      }
      case 'I': {
        const inner = this.path();
        const list = [];
        while (!this.eat('E')) list.push(this.genericArg());
        return { text: inner.text + '<' + list.join(', ') + '>', erased: inner.erased + '<_>', crate: inner.crate, generic: true };
      }
      case 'B':
        return this.backref(() => this.path());
      default:
        throw new Error('path ' + c);
    }
  }
  genericArg() {
    if (this.eat('L')) {
      this.base62();
      return "'_";
    }
    if (this.eat('K')) return this.constant();
    return this.type().text;
  }
  // { text, erased, generic }
  type() {
    const c = this.s[this.i];
    if (BASIC[c]) {
      this.i++;
      return { text: BASIC[c], erased: BASIC[c], generic: false };
    }
    const wrap = (prefix, inner, suffix = '') => ({ text: prefix + inner.text + suffix, erased: prefix + inner.erased + suffix, generic: inner.generic });
    switch (c) {
      case 'A': {
        this.i++;
        const inner = this.type();
        const length = this.constant();
        return wrap('[', inner, '; ' + length + ']');
      }
      case 'S':
        this.i++;
        return wrap('[', this.type(), ']');
      case 'T': {
        this.i++;
        const list = [];
        while (!this.eat('E')) list.push(this.type());
        return { text: '(' + list.map((t) => t.text).join(', ') + ')', erased: '(' + list.map((t) => t.erased).join(', ') + ')', generic: list.some((t) => t.generic) };
      }
      case 'R':
      case 'Q':
        this.i++;
        if (this.eat('L')) this.base62();
        return wrap(c === 'R' ? '&' : '&mut ', this.type());
      case 'P':
        this.i++;
        return wrap('*const ', this.type());
      case 'O':
        this.i++;
        return wrap('*mut ', this.type());
      case 'F':
        this.i++;
        return this.fnSig();
      case 'D':
        this.i++;
        return this.dynBounds();
      case 'B':
        this.i++;
        return this.backref(() => this.type());
      default: {
        const p = this.path();
        return { text: p.text, erased: p.erased, generic: p.generic };
      }
    }
  }
  fnSig() {
    if (this.eat('G')) this.base62();
    this.eat('U');
    if (this.eat('K')) {
      if (!this.eat('C')) this.plainIdentifier();
    }
    const list = [];
    while (!this.eat('E')) list.push(this.type());
    const output = this.type();
    const text = 'fn(' + list.map((t) => t.text).join(', ') + ')' + (output.text === '()' ? '' : ' -> ' + output.text);
    return { text, erased: 'fn(..)', generic: false };
  }
  dynBounds() {
    if (this.eat('G')) this.base62();
    const list = [];
    while (!this.eat('E')) {
      const trait = this.path();
      let text = trait.text;
      while (this.eat('p')) {
        const name = this.plainIdentifier();
        text += '<' + name + ' = ' + this.type().text + '>';
      }
      list.push(text);
    }
    if (!this.eat('L')) throw new Error('dyn lifetime');
    this.base62();
    const text = 'dyn ' + list.join(' + ');
    return { text, erased: text.length > 80 ? 'dyn ..' : text, generic: false };
  }
  constant() {
    const c = this.s[this.i];
    if (c === 'p') {
      this.i++;
      return '_';
    }
    if (c === 'B') {
      this.i++;
      return this.backref(() => this.constant());
    }
    if (c === 'e') {
      this.i++;
      this.hex();
      return '"…"';
    }
    if (c === 'R' || c === 'Q') {
      this.i++;
      return '&' + this.constant();
    }
    if (c === 'A' || c === 'T') {
      this.i++;
      const list = [];
      while (!this.eat('E')) list.push(this.constant());
      return (c === 'A' ? '[' : '(') + list.join(', ') + (c === 'A' ? ']' : ')');
    }
    if (c === 'V') {
      this.i++;
      const adt = this.path();
      if (this.eat('U')) return adt.text;
      if (this.eat('T')) {
        const list = [];
        while (!this.eat('E')) list.push(this.constant());
        return adt.text + '(' + list.join(', ') + ')';
      }
      if (this.eat('S')) {
        const list = [];
        while (!this.eat('E')) {
          const name = this.identifier();
          list.push(name + ': ' + this.constant());
        }
        return adt.text + ' { ' + list.join(', ') + ' }';
      }
      throw new Error('const adt');
    }
    const type = this.type();
    const negative = this.eat('n');
    const digits = this.hex();
    if (type.text === 'bool') return digits === '1' ? 'true' : 'false';
    if (type.text === 'char') return 'char';
    const value = digits.length <= 12 ? parseInt(digits || '0', 16) : '0x' + digits;
    return (negative ? '-' : '') + value;
  }
  hex() {
    const start = this.i;
    while (this.s[this.i] !== '_') {
      if (this.i >= this.s.length) throw new Error('hex');
      this.i++;
    }
    return this.s.slice(start, this.i++);
  }
}

/// A symbol's crate, readable name, generic-erased name and instantiating crate.
function describe(symbol) {
  if (symbol.startsWith('_R')) {
    try {
      const parser = new V0(symbol.slice(2));
      const p = parser.path();
      let instantiating = null;
      const rest = parser.s[parser.i];
      if (rest !== undefined && rest !== '.' && rest !== '$') instantiating = parser.path().crate;
      return { crate: p.crate, text: p.text, erased: p.erased, generic: p.generic, instantiating };
    } catch {
      return { crate: '(unparsed)', text: symbol, erased: symbol, generic: false, instantiating: null };
    }
  }
  if (symbol.startsWith('__wbindgen_describe') || symbol.startsWith('__wbg_') || symbol.startsWith('__wbindgen') || symbol.startsWith('__externref'))
    return { crate: '(wasm-bindgen glue)', text: symbol, erased: symbol, generic: false, instantiating: null };
  return { crate: '(C and compiler builtins)', text: symbol, erased: symbol, generic: false, instantiating: null };
}

// ---------------------------------------------------------------- groups
// The report's rows: Rustryx's own crates one by one, everything else by what it is for.
const GROUPS = [
  [/^rustryx_lam_asm_example$|^lam_asm_example$/, 'the app (examples/lam-asm)'],
  [/^rustryx_gallery$/, 'the app (gallery)'],
  [/^rustryx_/, null],
  [/^gpui(_|$)|^gpui$|^collections$|^refineable$|^sum_tree$|^util$|^scheduler$|^http_client$|^media$|^zlog$|^ztracing|^perf$|^util_macros$/, 'gpui (elements, window, text system, platform)'],
  [/^wgpu|^naga|^glow$|^gpu_alloc|^gpu_descriptor|^wgpu_hal$|^spirv|^codespan/, 'wgpu, naga, glow (the renderer and shader compiler)'],
  [/^taffy$|^grid$|^slotmap$/, 'taffy (layout)'],
  [/^cosmic_text$|^harfrust$|^harfbuzz|^rustybuzz$|^swash$|^skrifa$|^read_fonts$|^font_types$|^ttf_parser$|^fontdb$|^zeno$|^yazi$|^sys_locale$|^unicode_bidi$|^unicode_script$|^unicode_linebreak$|^unicode_segmentation$|^unicode_properties$|^unicode_ccc$|^unicode_bidi_mirroring$|^unicode_general_category$|^unicode_vo$|^rangemap$/, 'text shaping and fonts (cosmic-text, harfrust, swash, skrifa, unicode tables)'],
  [/^resvg$|^usvg$|^tiny_skia|^svgtypes$|^roxmltree$|^simplecss$|^kurbo$|^lyon|^strict_num$|^xmlwriter$|^data_url$|^imagesize$|^pico_args$/, 'SVG and paths (resvg, usvg, tiny-skia, lyon)'],
  [/^image$|^png$|^jpeg|^zune_|^gif$|^weezl$|^tiff$|^image_webp$|^fdeflate$|^miniz_oxide$|^flate2$|^color_quant$|^byteorder|^qoi$|^bytemuck$|^ravif$|^rav1e$|^avif|^exr$|^lebe$|^half$|^moxcms$|^pxfm$/, 'image decoding (image, png, jpeg, gif, webp)'],
  [/^icu_|^zerovec|^zerotrie$|^yoke|^tinystr$|^litemap$|^writeable$|^potential_utf$|^zerofrom|^fixed_decimal$|^calendrical_calculations$|^ixdtf$|^icu$|^databake$|^utf8_iter$|^utf16_iter$|^write16$/, 'ICU4X (dates, numbers, plurals, collation, segmentation)'],
  [/^jiff/, 'jiff (time zones)'],
  [/^regex|^fancy_regex$|^aho_corasick$|^memchr$|^bit_set$|^bit_vec$/, 'regex, fancy-regex'],
  [/^spellbook$|^hashbrown$|^foldhash$|^ahash$/, 'spellbook, hashbrown'],
  [/^serde|^ryu$|^itoa$|^zmij$|^schemars|^toml|^indexmap$/, 'serde, serde_json'],
  [/^wasm_bindgen|^js_sys$|^web_sys$|^console_error_panic_hook$|^wasm_bindgen_futures$|^gloo|^web_time$/, 'wasm-bindgen, js-sys, web-sys'],
  [/^std$|^core$|^alloc$|^compiler_builtins$|^panic_abort$|^panic_unwind$|^dlmalloc$|^rustc_demangle$|^std_detect$|^addr2line$|^gimli$|^object$|^miniz$|^adler/, 'std, core, alloc'],
  [/^url$|^idna|^percent_encoding$|^form_urlencoded$|^unicode_normalization$|^tinyvec/, 'url, idna'],
];
function group(crate) {
  for (const [pattern, label] of GROUPS) if (pattern.test(crate)) return label ?? crate.replace(/_/g, '-');
  return crate.startsWith('(') ? crate : 'other crates: ' + crate;
}

// ---------------------------------------------------------------- code
const byDefining = new Map();
const byOwner = new Map();
// Each group's bytes, for --compressed: label -> { code: [Buffer], data: [Buffer] }.
const groupBytes = new Map();
const bytesOf = (label) => {
  let entry = groupBytes.get(label);
  if (!entry) groupBytes.set(label, (entry = { code: [], data: [] }));
  return entry;
};
const generics = new Map();
const largest = [];
let genericBytes = 0;
let stdGenericBytes = 0;
let glueBytes = 0;
const STD = new Set(['std', 'core', 'alloc', 'hashbrown']);
for (const f of functions) {
  const symbol = names.get(f.index) || 'function ' + f.index;
  const d = describe(symbol);
  f.name = d.text;
  const defining = group(d.crate);
  // Who pays: a generic function belongs to the crate that instantiated it.
  const owner = d.instantiating ? group(d.instantiating) : defining;
  f.owner = d.instantiating || d.crate;
  byDefining.set(defining, (byDefining.get(defining) || 0) + f.size);
  byOwner.set(owner, (byOwner.get(owner) || 0) + f.size);
  if (compressed) bytesOf(owner).code.push(buf.subarray(f.start, f.end));
  if (d.crate === '(wasm-bindgen glue)' && symbol.startsWith('__wbindgen_describe')) glueBytes += f.size;
  if (d.generic) {
    genericBytes += f.size;
    if (STD.has(d.crate)) stdGenericBytes += f.size;
    const entry = generics.get(d.erased) || { size: 0, count: 0, largest: 0 };
    entry.size += f.size;
    entry.count++;
    entry.largest = Math.max(entry.largest, f.size);
    generics.set(d.erased, entry);
  }
  largest.push(f);
}
largest.sort((a, b) => b.size - a.size);
const codeBytes = functions.reduce((sum, f) => sum + f.size, 0);

// ---------------------------------------------------------------- data
const dataBytes = segments.reduce((sum, s) => sum + s.size, 0);
const assetGroups = new Map();
const assetFiles = [];
let assetBytes = 0;
if (assetDirs.length && data) {
  const haystack = buf.subarray(data[0], data[1]);
  const walk = (dir) => {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      const full = path.join(dir, entry.name);
      if (entry.isDirectory()) walk(full);
      else if (entry.isFile()) assetFiles.push(full);
    }
  };
  for (const dir of assetDirs) walk(dir);
  const seen = new Set();
  for (const full of assetFiles) {
    const bytes = fs.readFileSync(full);
    if (bytes.length < 64) continue;
    const at = haystack.indexOf(bytes);
    if (at < 0 || seen.has(at)) continue;
    seen.add(at);
    const label = path.relative(process.cwd(), path.dirname(full)).replace(/\\/g, '/');
    const entry = assetGroups.get(label) || { size: 0, count: 0 };
    entry.size += bytes.length;
    entry.count++;
    assetGroups.set(label, entry);
    assetBytes += bytes.length;
  }
}

// wasm-ld's link map. Its columns are "Addr Off Size Out In Symbol": an output section or
// segment (DATA, .rodata) directly after the size, an input piece ("<object>:(<name>)")
// eight columns further in, and its symbols eight more.
const mapGroups = new Map();
const mapCrates = new Map();
const pieces = [];
let mapBytes = 0;
let mergedStrings = 0;
if (mapPath) {
  const text = fs.readFileSync(mapPath, 'utf8');
  let inData = false;
  let segment = '';
  for (const line of text.split(/\r?\n/)) {
    const m = line.match(/^\s*([0-9a-f]+|-)\s+([0-9a-f]+)\s+([0-9a-f]+) ( *)(.*)$/);
    if (!m) continue;
    const indent = m[4].length;
    const what = m[5];
    if (indent === 0) {
      if (what.startsWith('.')) segment = what;
      else inData = what === 'DATA';
      continue;
    }
    // .bss is zeroed memory, not bytes in the file.
    if (!inData || indent !== 8 || segment === '.bss') continue;
    const input = what.match(/^(.*):\((.*)\)$/);
    if (!input) continue;
    const size = parseInt(m[3], 16);
    if (!size) continue;
    pieces.push({ address: parseInt(m[1], 16), offset: parseInt(m[2], 16), size, object: input[1], name: input[2].replace(/^\.(rodata|data|tdata)\.?/, '') });
    mapBytes += size;
  }
  pieces.sort((a, b) => a.address - b.address);

  // Which functions load which anonymous constants: an i32.const (0x41) whose operand is the
  // address a constant starts at. Read without decoding the instructions around it, so a
  // reading can be chance (a number that happens to be an address); a hash's crate is
  // decided by all of its constants together, which are hundreds for any real crate.
  const low = pieces.length ? pieces[0].address : 0;
  const last = pieces[pieces.length - 1];
  const high = pieces.length ? last.address + last.size : 0;
  const pieceAt = (address) => {
    let a = 0;
    let b = pieces.length - 1;
    while (a <= b) {
      const mid = (a + b) >> 1;
      const p = pieces[mid];
      if (address < p.address) b = mid - 1;
      else if (address >= p.address + p.size) a = mid + 1;
      else return p;
    }
    return null;
  };
  const votes = new Map();
  for (const f of functions) {
    if (!f.owner || f.owner.startsWith('(')) continue;
    const seen = new Set();
    for (let i = f.start; i < f.end - 1; i++) {
      if (buf[i] !== 0x41) continue;
      let value = 0;
      let shift = 0;
      let j = i + 1;
      let byte;
      do {
        byte = buf[j++];
        value += (byte & 0x7f) * 2 ** shift;
        shift += 7;
      } while (byte & 0x80 && shift < 35);
      if (value < low || value >= high) continue;
      const piece = pieceAt(value);
      if (!piece || piece.address !== value) continue;
      const hash = piece.name.match(/^\.Lanon\.([0-9a-f]+)\./);
      if (!hash || seen.has(piece)) continue;
      seen.add(piece);
      let tally = votes.get(hash[1]);
      if (!tally) votes.set(hash[1], (tally = new Map()));
      tally.set(f.owner, (tally.get(f.owner) || 0) + 1);
    }
  }
  const crateOfHash = new Map();
  for (const [hash, tally] of votes) crateOfHash.set(hash, [...tally.entries()].sort((a, b) => b[1] - a[1])[0][0]);
  if (args.includes('--votes')) {
    // How each hash was decided: its size, and the crates whose functions load its constants.
    const sizes = new Map();
    for (const p of pieces) {
      const hash = p.name.match(/^\.Lanon\.([0-9a-f]+)\./);
      if (hash) sizes.set(hash[1], (sizes.get(hash[1]) || 0) + p.size);
    }
    console.log('\nAnonymous constants by codegen unit: size, then the crates that load them (functions)');
    for (const [hash, size] of [...sizes.entries()].sort((a, b) => b[1] - a[1]).slice(0, 60)) {
      const tally = [...(votes.get(hash) || new Map()).entries()].sort((a, b) => b[1] - a[1]).slice(0, 4);
      console.log(String(Math.round(size / 1024)).padStart(8) + ' KB  ' + hash.slice(0, 8) + '  ' + tally.map(([crate, n]) => crate + ' ' + n).join(', '));
    }
  }

  for (const p of pieces) {
    const hash = p.name.match(/^\.Lanon\.([0-9a-f]+)\./);
    if (p.name.startsWith('_R')) p.crate = describe(p.name).crate;
    else if (hash) p.crate = crateOfHash.get(hash[1]) || '(constants no function loads directly)';
    else if (p.name.startsWith('.Lswitch.table.')) p.crate = describe(p.name.slice('.Lswitch.table.'.length)).crate;
    else if (p.object === '<internal>') {
      p.crate = '(string literals, merged across crates)';
      mergedStrings += p.size;
    } else p.crate = '(other)';
    p.kind = sniff(p);
    const label = group(p.crate);
    mapGroups.set(label, (mapGroups.get(label) || 0) + p.size);
    if (compressed) {
      const at = fileOffset(p.address);
      if (at !== null) bytesOf(label).data.push(buf.subarray(at, at + p.size));
    }
    mapCrates.set(p.crate, (mapCrates.get(p.crate) || 0) + p.size);
  }
}
// Where a memory address sits in the file (the map's own offsets can be a few bytes out).
function fileOffset(address) {
  for (const s of segments) if (s.offset !== null && address >= s.offset && address < s.offset + s.size) return s.start + (address - s.offset);
  return null;
}
// What a large piece of data is, from its first bytes.
function sniff(piece) {
  if (piece.size < 512) return '';
  const at = fileOffset(piece.address);
  if (at === null) return '';
  const head = buf.subarray(at, at + 16);
  const magic = head.readUInt32BE(0);
  if (magic === 0x00010000 || magic === 0x4f54544f || magic === 0x74727565) return 'a TrueType/OpenType font';
  if (magic === 0x774f4632 || magic === 0x774f4646) return 'a WOFF font';
  if (magic === 0x89504e47) return 'a PNG';
  const text = head.toString('latin1');
  if (text.startsWith('<svg') || text.startsWith('<?xml')) return 'an SVG';
  if (text.startsWith('TZif')) return 'the time zone database';
  return '';
}

// ---------------------------------------------------------------- report
const mib = (n) => (n / 1048576).toFixed(2) + ' MB';
const kib = (n) => (n / 1024).toFixed(0).padStart(8) + ' KB';
const share = (n, of) => ((n / of) * 100).toFixed(1).padStart(5) + '%';
const rows = (map, total, limit = 100) =>
  [...map.entries()]
    .sort((a, b) => b[1] - a[1])
    .slice(0, limit)
    .map(([label, size]) => kib(size) + ' ' + share(size, total) + '  ' + label)
    .join('\n');

const report = { file, bytes: buf.length };
console.log(file);
if (!noCompress) {
  report.gzip = zlib.gzipSync(buf, { level: 9 }).length;
  report.brotli = zlib.brotliCompressSync(buf, { params: { [zlib.constants.BROTLI_PARAM_QUALITY]: 11, [zlib.constants.BROTLI_PARAM_LGWIN]: 24, [zlib.constants.BROTLI_PARAM_SIZE_HINT]: buf.length } }).length;
  console.log('  ' + mib(buf.length) + ' raw, ' + mib(report.gzip) + ' gzip -9, ' + mib(report.brotli) + ' brotli -11');
} else {
  console.log('  ' + mib(buf.length) + ' raw');
}

console.log('\nSections');
for (const s of sections) if (s.size >= 1024) console.log(kib(s.size) + ' ' + share(s.size, buf.length) + '  ' + s.name);
report.sections = Object.fromEntries(sections.map((s) => [s.name, s.size]));

if (!names.size) {
  console.log('\nNo name section: code cannot be attributed. Use the module cargo wrote, before wasm-bindgen strips it.');
} else {
  console.log('\nCode by crate, a generic function counted for the crate that instantiated it (' + mib(codeBytes) + ' in ' + functions.length + ' functions)');
  console.log(rows(byOwner, codeBytes, 40));
  console.log('\nCode by the crate that defines the function');
  console.log(rows(byDefining, codeBytes, 20));
  console.log('\nGeneric instances: ' + mib(genericBytes) + ' (' + share(genericBytes, codeBytes).trim() + ' of code), of which std, core, alloc and hashbrown generics ' + mib(stdGenericBytes));
  console.log('  total       instances  largest   generic function');
  const monos = [...generics.entries()].sort((a, b) => b[1].size - a[1].size).slice(0, top);
  for (const [name, entry] of monos) console.log(kib(entry.size) + String(entry.count).padStart(8) + ' ' + kib(entry.largest) + '   ' + (name.length > 150 ? name.slice(0, 150) + '…' : name));
  console.log('\nLargest functions');
  for (const f of largest.slice(0, top)) console.log(kib(f.size) + '  ' + (f.name.length > 170 ? f.name.slice(0, 170) + '…' : f.name));
  if (glueBytes) console.log('\nwasm-bindgen removes its describe functions when it writes *_bg.wasm: ' + kib(glueBytes).trim() + ' of the code above.');
  report.code = { bytes: codeBytes, byOwner: Object.fromEntries(byOwner), byDefining: Object.fromEntries(byDefining), genericBytes, stdGenericBytes };
}

console.log('\nData: ' + mib(dataBytes) + ' in ' + segments.length + ' segments');
report.data = { bytes: dataBytes };
if (assetDirs.length) {
  console.log('Embedded files found by their bytes (' + assetFiles.length + ' candidates): ' + mib(assetBytes));
  for (const [label, entry] of [...assetGroups.entries()].sort((a, b) => b[1].size - a[1].size)) console.log(kib(entry.size) + ' ' + share(entry.size, dataBytes) + '  ' + label + ' (' + entry.count + ' files)');
  report.data.assets = Object.fromEntries([...assetGroups.entries()].map(([k, v]) => [k, v.size]));
}
if (mapPath) {
  console.log('\nData by crate, from the link map (' + mib(mapBytes) + ' in ' + pieces.length + ' pieces)');
  console.log(rows(mapGroups, mapBytes, 40));
  const fonts = pieces.filter((p) => p.kind.includes('font'));
  const fontBytes = fonts.reduce((sum, p) => sum + p.size, 0);
  console.log('\nFonts in the data: ' + mib(fontBytes) + ' in ' + fonts.length + ' files (' + share(fontBytes, mapBytes).trim() + ' of data)');
  const fontsByCrate = new Map();
  for (const p of fonts) fontsByCrate.set(p.crate, (fontsByCrate.get(p.crate) || 0) + p.size);
  for (const [crate, size] of [...fontsByCrate.entries()].sort((a, b) => b[1] - a[1])) console.log(kib(size) + '  ' + crate);
  console.log('\nLargest pieces of data');
  for (const p of [...pieces].sort((a, b) => b.size - a.size).slice(0, top)) {
    const name = p.name.startsWith('_R') ? describe(p.name).text : p.name.replace(/^\.Lanon\.[0-9a-f]+\.\d+$/, 'a constant');
    console.log(kib(p.size) + '  ' + p.crate + ': ' + (p.kind || (name.length > 110 ? name.slice(0, 110) + '…' : name)));
  }
  report.data.byGroup = Object.fromEntries(mapGroups);
  report.data.byCrate = Object.fromEntries(mapCrates);
  report.data.fontBytes = fontBytes;
  report.data.mergedStrings = mergedStrings;
}

if (compressed && names.size) {
  const brotli = (parts) => (parts.length ? zlib.brotliCompressSync(Buffer.concat(parts), { params: { [zlib.constants.BROTLI_PARAM_QUALITY]: 9, [zlib.constants.BROTLI_PARAM_LGWIN]: 24 } }).length : 0);
  const table = [];
  for (const [label, entry] of groupBytes) {
    const codeRaw = entry.code.reduce((sum, b) => sum + b.length, 0);
    const dataRaw = entry.data.reduce((sum, b) => sum + b.length, 0);
    table.push({ label, codeRaw, dataRaw, codeBrotli: brotli(entry.code), dataBrotli: brotli(entry.data) });
  }
  table.sort((a, b) => b.codeBrotli + b.dataBrotli - (a.codeBrotli + a.dataBrotli));
  const sum = table.reduce((total, row) => total + row.codeBrotli + row.dataBrotli, 0);
  console.log('\nOn the wire, by group (brotli -9 of each group alone; the parts sum to ' + mib(sum) + ')');
  console.log('    code      data     brotli: code    data   total  share');
  for (const row of table.slice(0, 40)) {
    const total = row.codeBrotli + row.dataBrotli;
    if (total < 2048) continue;
    console.log(kib(row.codeRaw) + kib(row.dataRaw) + '      ' + kib(row.codeBrotli) + kib(row.dataBrotli) + kib(total) + ' ' + share(total, sum) + '  ' + row.label);
  }
  report.onTheWire = table;
}

if (jsonPath) fs.writeFileSync(jsonPath, JSON.stringify(report, null, 2));
if (maxBrotli && report.brotli > Number(maxBrotli)) {
  console.error('\nOver budget: ' + report.brotli + ' bytes with brotli, the limit is ' + maxBrotli + '.');
  process.exit(1);
}
