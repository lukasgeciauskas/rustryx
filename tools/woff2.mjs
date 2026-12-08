// WOFF2 to TrueType, with Node's built-ins only (zlib's brotli): the table directory, the
// glyf and loca transform and the hmtx transform of the WOFF2 specification
// (https://www.w3.org/TR/WOFF2/). tools/fetch-fonts.mjs --variable uses it: Google Fonts serves a
// variable font only as WOFF2, and GPUI reads TrueType (the browser's text system reads a font's
// tables itself, fork patch R59). Checked against fontTools' decoder on Inter's variable subset
// (2026-12-08): the same 840 glyphs (points, contours, flags, bounds, instructions), the same
// metrics and every other table byte for byte.
//
//   import { woff2ToSfnt } from './woff2.mjs';
//   const ttf = woff2ToSfnt(fs.readFileSync('font.woff2'));
import zlib from 'node:zlib';

const KNOWN_TAGS = ['cmap', 'head', 'hhea', 'hmtx', 'maxp', 'name', 'OS/2', 'post', 'cvt ', 'fpgm', 'glyf', 'loca', 'prep', 'CFF ', 'VORG', 'EBDT', 'EBLC', 'gasp', 'hdmx', 'kern', 'LTSH', 'PCLT', 'VDMX', 'vhea', 'vmtx', 'BASE', 'GDEF', 'GPOS', 'GSUB', 'EBSC', 'JSTF', 'MATH', 'CBDT', 'CBLC', 'COLR', 'CPAL', 'SVG ', 'sbix', 'acnt', 'avar', 'bdat', 'bloc', 'bsln', 'cvar', 'fdsc', 'feat', 'fmtx', 'fvar', 'gvar', 'hsty', 'just', 'lcar', 'mort', 'morx', 'opbd', 'prop', 'trak', 'Zapf', 'Silf', 'Glat', 'Gloc', 'Feat', 'Sill'];

class Reader {
  constructor(buffer, offset = 0, end = buffer.length) { this.b = buffer; this.p = offset; this.end = end; }
  need(n) { if (this.p + n > this.end) throw new Error('WOFF2: read past the end of a stream'); }
  u8() { this.need(1); return this.b[this.p++]; }
  u16() { this.need(2); const v = this.b.readUInt16BE(this.p); this.p += 2; return v; }
  i16() { this.need(2); const v = this.b.readInt16BE(this.p); this.p += 2; return v; }
  u32() { this.need(4); const v = this.b.readUInt32BE(this.p); this.p += 4; return v; }
  bytes(n) { this.need(n); const v = this.b.subarray(this.p, this.p + n); this.p += n; return v; }
  base128() {
    let value = 0;
    for (let i = 0; i < 5; i++) {
      const byte = this.u8();
      if (i === 0 && byte === 0x80) throw new Error('WOFF2: UIntBase128 with a leading zero');
      if (value & 0xfe000000) throw new Error('WOFF2: UIntBase128 overflows');
      value = value * 128 + (byte & 0x7f);
      if (!(byte & 0x80)) return value;
    }
    throw new Error('WOFF2: UIntBase128 longer than five bytes');
  }
  u255() {
    const code = this.u8();
    if (code === 253) return this.u16();
    if (code === 255) return this.u8() + 253;
    if (code === 254) return this.u8() + 506;
    return code;
  }
}

/** One point's delta from WOFF2's triplet encoding (the specification's table, as arithmetic). */
function triplet(flag, data) {
  const sign = (f, value) => ((f & 1) ? value : -value);
  if (flag < 10) return [0, sign(flag, ((flag & 14) << 7) + data[0]), 1];
  if (flag < 20) return [sign(flag, (((flag - 10) & 14) << 7) + data[0]), 0, 1];
  if (flag < 84) {
    const b0 = flag - 20, b1 = data[0];
    return [sign(flag, 1 + (b0 & 0x30) + (b1 >> 4)), sign(flag >> 1, 1 + ((b0 & 0x0c) << 2) + (b1 & 0x0f)), 1];
  }
  if (flag < 120) {
    const b0 = flag - 84;
    return [sign(flag, 1 + (Math.floor(b0 / 12) << 8) + data[0]), sign(flag >> 1, 1 + (((b0 % 12) >> 2) << 8) + data[1]), 2];
  }
  if (flag < 124) {
    const b2 = data[1];
    return [sign(flag, (data[0] << 4) + (b2 >> 4)), sign(flag >> 1, ((b2 & 0x0f) << 8) + data[2]), 3];
  }
  return [sign(flag, (data[0] << 8) + data[1]), sign(flag >> 1, (data[2] << 8) + data[3]), 4];
}

/** A simple glyph's points as glyf stores them: flags with short vectors and repeats. */
function encodeSimple(endPoints, instructions, points, overlap, bbox) {
  const parts = [];
  const header = Buffer.alloc(10 + endPoints.length * 2 + 2);
  header.writeInt16BE(endPoints.length, 0);
  bbox.forEach((v, i) => header.writeInt16BE(v, 2 + i * 2));
  endPoints.forEach((v, i) => header.writeUInt16BE(v, 10 + i * 2));
  header.writeUInt16BE(instructions.length, 10 + endPoints.length * 2);
  parts.push(header, instructions);
  const flags = [], xs = [], ys = [];
  let lastX = 0, lastY = 0;
  points.forEach(([x, y, onCurve], i) => {
    let flag = onCurve ? 0x01 : 0;
    if (i === 0 && overlap) flag |= 0x40;
    const dx = x - lastX, dy = y - lastY;
    lastX = x; lastY = y;
    if (dx === 0) flag |= 0x10;
    else if (dx >= -255 && dx <= 255) { flag |= 0x02 | (dx > 0 ? 0x10 : 0); xs.push(Math.abs(dx)); }
    else { const b = Buffer.alloc(2); b.writeInt16BE(dx); xs.push(b[0], b[1]); }
    if (dy === 0) flag |= 0x20;
    else if (dy >= -255 && dy <= 255) { flag |= 0x04 | (dy > 0 ? 0x20 : 0); ys.push(Math.abs(dy)); }
    else { const b = Buffer.alloc(2); b.writeInt16BE(dy); ys.push(b[0], b[1]); }
    flags.push(flag);
  });
  // Runs of the same flag as one flag and a repeat count.
  const packed = [];
  for (let i = 0; i < flags.length;) {
    let run = 1;
    while (i + run < flags.length && flags[i + run] === flags[i] && run < 256) run++;
    if (run > 1) { packed.push(flags[i] | 0x08, run - 1); i += run; } else { packed.push(flags[i]); i++; }
  }
  parts.push(Buffer.from(packed), Buffer.from(xs), Buffer.from(ys));
  return Buffer.concat(parts);
}

function reconstructGlyf(data, wantLongLoca) {
  const r = new Reader(data);
  r.u16(); // reserved
  const optionFlags = r.u16();
  const numGlyphs = r.u16();
  const indexFormat = r.u16();
  const sizes = Array.from({ length: 7 }, () => r.u32());
  let at = r.p;
  const stream = (size) => { const s = new Reader(data, at, at + size); at += size; return s; };
  const nContours = stream(sizes[0]), nPoints = stream(sizes[1]), flagStream = stream(sizes[2]);
  const glyphStream = stream(sizes[3]), composite = stream(sizes[4]), bboxAll = stream(sizes[5]), instructionStream = stream(sizes[6]);
  const bitmapBytes = ((numGlyphs + 31) >> 5) * 4;
  const bboxBitmap = bboxAll.bytes(bitmapBytes);
  const overlapBitmap = (optionFlags & 1) ? data.subarray(at, at + ((numGlyphs + 7) >> 3)) : null;
  const hasBit = (bitmap, i) => bitmap && (bitmap[i >> 3] & (0x80 >> (i & 7)));
  const glyphs = [];
  const xMins = [];
  for (let i = 0; i < numGlyphs; i++) {
    const contours = nContours.i16();
    const explicitBbox = hasBit(bboxBitmap, i);
    if (contours === 0) {
      if (explicitBbox) throw new Error('WOFF2: an empty glyph with a bounding box');
      glyphs.push(Buffer.alloc(0)); xMins.push(0);
      continue;
    }
    if (contours === -1) {
      if (!explicitBbox) throw new Error('WOFF2: a composite glyph without a bounding box');
      const start = composite.p;
      let more = true, instructions = false;
      while (more) {
        const flags = composite.u16();
        composite.u16(); // glyph index
        let size = (flags & 0x0001) ? 4 : 2;
        if (flags & 0x0008) size += 2; else if (flags & 0x0040) size += 4; else if (flags & 0x0080) size += 8;
        composite.bytes(size);
        if (flags & 0x0100) instructions = true;
        more = Boolean(flags & 0x0020);
      }
      const components = data.subarray(start, composite.p);
      const bbox = [bboxAll.i16(), bboxAll.i16(), bboxAll.i16(), bboxAll.i16()];
      const head = Buffer.alloc(10);
      head.writeInt16BE(-1, 0); bbox.forEach((v, k) => head.writeInt16BE(v, 2 + k * 2));
      const parts = [head, components];
      if (instructions) {
        const length = glyphStream.u255();
        const len = Buffer.alloc(2); len.writeUInt16BE(length);
        parts.push(len, instructionStream.bytes(length));
      }
      glyphs.push(Buffer.concat(parts)); xMins.push(bbox[0]);
      continue;
    }
    const endPoints = [];
    let total = 0;
    for (let c = 0; c < contours; c++) { total += nPoints.u255(); endPoints.push(total - 1); }
    const points = [];
    let x = 0, y = 0;
    for (let p = 0; p < total; p++) {
      const flag = flagStream.u8();
      const low = flag & 0x7f;
      const n = low < 84 ? 1 : low < 120 ? 2 : low < 124 ? 3 : 4;
      const bytes = glyphStream.bytes(n);
      const [dx, dy] = triplet(low, bytes);
      x += dx; y += dy;
      points.push([x, y, !(flag & 0x80)]);
    }
    const instructionLength = glyphStream.u255();
    const instructions = instructionStream.bytes(instructionLength);
    let bbox;
    if (explicitBbox) bbox = [bboxAll.i16(), bboxAll.i16(), bboxAll.i16(), bboxAll.i16()];
    else {
      bbox = [Infinity, Infinity, -Infinity, -Infinity];
      for (const [px, py] of points) { bbox[0] = Math.min(bbox[0], px); bbox[1] = Math.min(bbox[1], py); bbox[2] = Math.max(bbox[2], px); bbox[3] = Math.max(bbox[3], py); }
      if (!points.length) bbox = [0, 0, 0, 0];
    }
    glyphs.push(encodeSimple(endPoints, instructions, points, hasBit(overlapBitmap, i), bbox));
    xMins.push(bbox[0]);
  }
  const long = Boolean(indexFormat) || wantLongLoca;
  const pad = long ? 4 : 2;
  const offsets = [0];
  const padded = glyphs.map((g) => {
    const extra = (pad - (g.length % pad)) % pad;
    return extra ? Buffer.concat([g, Buffer.alloc(extra)]) : g;
  });
  for (const g of padded) offsets.push(offsets[offsets.length - 1] + g.length);
  const glyf = Buffer.concat(padded);
  const loca = Buffer.alloc(offsets.length * (long ? 4 : 2));
  offsets.forEach((o, i) => (long ? loca.writeUInt32BE(o, i * 4) : loca.writeUInt16BE(o / 2, i * 2)));
  return { glyf, loca, indexFormat: long ? 1 : 0, numGlyphs, xMins };
}

function reconstructHmtx(data, numGlyphs, numberOfHMetrics, xMins) {
  const r = new Reader(data);
  const flags = r.u8();
  const advances = Array.from({ length: numberOfHMetrics }, () => r.u16());
  const lsbs = Array.from({ length: numberOfHMetrics }, (_, i) => ((flags & 1) ? xMins[i] : r.i16()));
  const rest = Array.from({ length: numGlyphs - numberOfHMetrics }, (_, i) => ((flags & 2) ? xMins[numberOfHMetrics + i] : r.i16()));
  const out = Buffer.alloc(numberOfHMetrics * 4 + rest.length * 2);
  advances.forEach((a, i) => { out.writeUInt16BE(a, i * 4); out.writeInt16BE(lsbs[i], i * 4 + 2); });
  rest.forEach((l, i) => out.writeInt16BE(l, numberOfHMetrics * 4 + i * 2));
  return out;
}

function checksum(buffer) {
  let sum = 0;
  const padded = buffer.length % 4 ? Buffer.concat([buffer, Buffer.alloc(4 - (buffer.length % 4))]) : buffer;
  for (let i = 0; i < padded.length; i += 4) sum = (sum + padded.readUInt32BE(i)) >>> 0;
  return sum;
}

/** The TrueType font a WOFF2 file holds. */
export function woff2ToSfnt(woff2) {
  const r = new Reader(woff2);
  if (r.u32() !== 0x774f4632) throw new Error('not WOFF2');
  const flavor = r.u32();
  if (flavor === 0x74746366) throw new Error('WOFF2: font collections are not supported');
  r.u32(); // length
  const numTables = r.u16();
  r.u16(); r.u32(); // reserved, totalSfntSize
  const compressedSize = r.u32();
  r.p = 48;
  const tables = [];
  for (let i = 0; i < numTables; i++) {
    const flags = r.u8();
    const tag = (flags & 63) === 63 ? r.bytes(4).toString('latin1') : KNOWN_TAGS[flags & 63];
    const version = flags >> 6;
    const origLength = r.base128();
    const transformed = tag === 'glyf' || tag === 'loca' ? version !== 3 : version !== 0;
    const length = transformed ? r.base128() : origLength;
    tables.push({ tag, transformed, origLength, length });
  }
  const stream = zlib.brotliDecompressSync(woff2.subarray(r.p, r.p + compressedSize));
  let at = 0;
  for (const t of tables) { t.data = stream.subarray(at, at + t.length); at += t.length; }
  const byTag = Object.fromEntries(tables.map((t) => [t.tag, t]));
  const out = new Map();
  for (const t of tables) if (!t.transformed) out.set(t.tag, Buffer.from(t.data));
  const head = out.get('head');
  if (byTag.glyf && byTag.glyf.transformed) {
    const { glyf, loca, indexFormat, numGlyphs, xMins } = reconstructGlyf(byTag.glyf.data, head && head.readInt16BE(50) === 1);
    out.set('glyf', glyf); out.set('loca', loca);
    if (head) head.writeInt16BE(indexFormat, 50);
    if (byTag.hmtx && byTag.hmtx.transformed) {
      const numberOfHMetrics = out.get('hhea').readUInt16BE(34);
      out.set('hmtx', reconstructHmtx(byTag.hmtx.data, numGlyphs, numberOfHMetrics, xMins));
    }
  } else if (byTag.hmtx && byTag.hmtx.transformed) {
    throw new Error('WOFF2: a transformed hmtx without a transformed glyf');
  }
  // The sfnt: its tables in tag order, each on four bytes, with their checksums and the
  // head table's adjustment.
  const tags = [...out.keys()].sort();
  if (head) head.writeUInt32BE(0, 8);
  const n = tags.length;
  let power = 1, log = 0;
  while (power * 2 <= n) { power *= 2; log++; }
  const directory = Buffer.alloc(12 + 16 * n);
  directory.writeUInt32BE(flavor, 0);
  directory.writeUInt16BE(n, 4);
  directory.writeUInt16BE(power * 16, 6);
  directory.writeUInt16BE(log, 8);
  directory.writeUInt16BE(n * 16 - power * 16, 10);
  const bodies = [];
  let offset = directory.length;
  tags.forEach((tag, i) => {
    const data = out.get(tag);
    directory.write(tag, 12 + i * 16, 'latin1');
    directory.writeUInt32BE(checksum(data), 16 + i * 16);
    directory.writeUInt32BE(offset, 20 + i * 16);
    directory.writeUInt32BE(data.length, 24 + i * 16);
    const padded = data.length % 4 ? Buffer.concat([data, Buffer.alloc(4 - (data.length % 4))]) : data;
    bodies.push(padded);
    offset += padded.length;
  });
  const font = Buffer.concat([directory, ...bodies]);
  if (head) {
    const headAt = directory.readUInt32BE(20 + tags.indexOf('head') * 16);
    font.writeUInt32BE((0xb1b0afba - checksum(font)) >>> 0, headAt + 8);
  }
  return font;
}
