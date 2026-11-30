// Draws the template's default app icons (a bolt on a dark tile, Rustryx's accent) as PNGs
// and an SVG, with Node's built-ins only:
//   node tools/web-template/make-icons.mjs [out-dir] [--background #1b1b1b] [--accent #22d3ee]
// The PNGs are 192 and 512 px ("any") and 512 px maskable (full bleed, the mark inside the
// 80 % safe zone), what Chrome, Edge, Android and iOS ask a web app manifest for.

import {mkdirSync, writeFileSync} from 'node:fs';
import {join, dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
import {deflateSync} from 'node:zlib';

const args = process.argv.slice(2);
const option = (name, fallback) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : fallback;
};
const out = args[0] && !args[0].startsWith('--') ? args[0] : join(dirname(fileURLToPath(import.meta.url)), 'icons');
const background = option('--background', '#1b1b1b');
const accent = option('--accent', '#22d3ee');

const rgb = hex => [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16));

// Heroicons' bolt (MIT), in its 24-unit box.
const BOLT = [[3.75, 13.5], [14.25, 2.25], [12, 10.5], [20.25, 10.5], [9.75, 21.75], [12, 13.5]];

function inPolygon(x, y, points) {
  let inside = false;
  for (let i = 0, j = points.length - 1; i < points.length; j = i++) {
    const [xi, yi] = points[i];
    const [xj, yj] = points[j];
    if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) inside = !inside;
  }
  return inside;
}

function inRoundedRect(x, y, size, radius) {
  if (radius <= 0) return x >= 0 && y >= 0 && x <= size && y <= size;
  const cx = Math.min(Math.max(x, radius), size - radius);
  const cy = Math.min(Math.max(y, radius), size - radius);
  return (x - cx) ** 2 + (y - cy) ** 2 <= radius ** 2;
}

// An icon: the tile (rounded unless maskable) and the bolt scaled to a share of it.
function draw(size, {maskable}) {
  const radius = maskable ? 0 : size * 0.22;
  const mark = maskable ? 0.5 : 0.62;
  const scale = (size * mark) / 24;
  const offset = (size - 24 * scale) / 2;
  const bolt = BOLT.map(([x, y]) => [offset + x * scale, offset + y * scale]);
  const [br, bg, bb] = rgb(background);
  const [ar, ag, ab] = rgb(accent);
  const pixels = Buffer.alloc(size * size * 4);
  const n = 4;
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      let tile = 0;
      let ink = 0;
      for (let sy = 0; sy < n; sy++) {
        for (let sx = 0; sx < n; sx++) {
          const px = x + (sx + 0.5) / n;
          const py = y + (sy + 0.5) / n;
          if (inRoundedRect(px, py, size, radius)) {
            tile++;
            if (inPolygon(px, py, bolt)) ink++;
          }
        }
      }
      const i = (y * size + x) * 4;
      const t = ink / tile || 0;
      pixels[i] = Math.round(br + (ar - br) * t);
      pixels[i + 1] = Math.round(bg + (ag - bg) * t);
      pixels[i + 2] = Math.round(bb + (ab - bb) * t);
      pixels[i + 3] = Math.round((255 * tile) / (n * n));
    }
  }
  return png(size, size, pixels);
}

const CRC = new Uint32Array(256).map((_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});
function crc32(bytes) {
  let c = 0xffffffff;
  for (const b of bytes) c = CRC[(c ^ b) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
function chunk(type, data) {
  const length = Buffer.alloc(4);
  length.writeUInt32BE(data.length);
  const body = Buffer.concat([Buffer.from(type, 'ascii'), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body));
  return Buffer.concat([length, body, crc]);
}
function png(width, height, rgba) {
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header[8] = 8; // bits per channel
  header[9] = 6; // RGBA
  const rows = Buffer.alloc((width * 4 + 1) * height);
  for (let y = 0; y < height; y++) {
    rows[y * (width * 4 + 1)] = 0; // no filter
    rgba.copy(rows, y * (width * 4 + 1) + 1, y * width * 4, (y + 1) * width * 4);
  }
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', header),
    chunk('IDAT', deflateSync(rows, {level: 9})),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

const svg = [
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">',
  '  <rect width="24" height="24" rx="5.28" fill="' + background + '"/>',
  '  <path transform="translate(4.56 4.56) scale(0.62)" d="M3.75 13.5 14.25 2.25 12 10.5h8.25L9.75 21.75 12 13.5H3.75z" fill="' + accent + '"/>',
  '</svg>',
  '',
].join('\n');

mkdirSync(out, {recursive: true});
writeFileSync(join(out, 'icon-192.png'), draw(192, {maskable: false}));
writeFileSync(join(out, 'icon-512.png'), draw(512, {maskable: false}));
writeFileSync(join(out, 'maskable-512.png'), draw(512, {maskable: true}));
writeFileSync(join(out, 'icon.svg'), svg);
console.log('icons written to ' + out);
