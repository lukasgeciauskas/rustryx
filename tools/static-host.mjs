// A static host for the headless tools (web-load, firefox-check, safari-check): a built app
// served as a static host serves it. Node's built-ins only.
//
// - brotli for every text and wasm file (quality 11 by default), compressed once per content
//   and kept in a cache folder beside the directory between runs, sent when the request
//   accepts it;
// - the right MIME types, revalidated caching (an ETag and `max-age=0, must-revalidate`);
// - a route of the app (/mt-stats, a path with no extension and no file) is the page, as a
//   host's single-page fallback serves it.
//
//   import { staticHost } from './static-host.mjs';
//   const host = await staticHost({ dir: 'target/web/lam-asm', port: 8090 });
//   host.origin; host.sizes; host.close();

import { createServer } from 'node:http';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import { basename, dirname, extname, join, relative, resolve } from 'node:path';
import zlib from 'node:zlib';

export const MIME = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.mjs': 'text/javascript; charset=utf-8',
  '.wasm': 'application/wasm', '.css': 'text/css; charset=utf-8', '.svg': 'image/svg+xml', '.ttf': 'font/ttf', '.otf': 'font/otf',
  '.woff2': 'font/woff2', '.json': 'application/json', '.png': 'image/png', '.webmanifest': 'application/manifest+json', '.map': 'application/json' };
// What a host compresses; woff2 and PNG already are.
export const COMPRESSED = new Set(['.html', '.js', '.mjs', '.wasm', '.css', '.svg', '.ttf', '.otf', '.json', '.webmanifest']);

function walk(dir, out = []) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = join(dir, entry.name);
    if (entry.isDirectory()) walk(full, out);
    else out.push(full);
  }
  return out;
}

/// Serves `dir` on 127.0.0.1:`port` (0: a free port). `extra(path, req, res)` may answer a
/// request first (it returns true when it did). Resolves { server, origin, port, root, sizes,
/// close }, where sizes lists each file's bytes and its brotli size.
export async function staticHost({ dir, port = 0, quality = 11, cacheDir, extra } = {}) {
  const root = resolve(dir);
  if (!existsSync(root)) throw new Error('static-host: no directory ' + root);
  const cache = cacheDir ?? join(dirname(root), '.web-load-cache', basename(root));
  mkdirSync(cache, { recursive: true });

  // A file's bytes and its brotli form, compressed once per content.
  const files = new Map();
  const load = (path) => {
    const stat = statSync(path);
    const key = path + ':' + stat.size + ':' + stat.mtimeMs;
    const hit = files.get(path);
    if (hit && hit.key === key) return hit;
    const body = readFileSync(path);
    const entry = { key, body, etag: '"' + createHash('sha1').update(body).digest('hex').slice(0, 16) + '"', br: null };
    if (COMPRESSED.has(extname(path)) && body.length > 256) {
      const cached = join(cache, createHash('sha1').update(body).update('q' + quality).digest('hex') + '.br');
      if (existsSync(cached)) entry.br = readFileSync(cached);
      else {
        entry.br = zlib.brotliCompressSync(body, { params: { [zlib.constants.BROTLI_PARAM_QUALITY]: quality, [zlib.constants.BROTLI_PARAM_LGWIN]: 24, [zlib.constants.BROTLI_PARAM_SIZE_HINT]: body.length } });
        writeFileSync(cached, entry.br);
      }
    }
    files.set(path, entry);
    return entry;
  };
  const sizes = [];
  for (const path of walk(root)) {
    const entry = load(path);
    sizes.push({ file: relative(root, path).replace(/\\/g, '/'), bytes: entry.body.length, brotli: entry.br ? entry.br.length : entry.body.length });
  }

  const server = createServer((req, res) => {
    let path;
    try {
      path = decodeURIComponent(req.url.split(/[?#]/)[0]).replace(/^\/+/, '') || 'index.html';
    } catch {
      res.writeHead(400).end();
      return;
    }
    if (extra && extra(path, req, res)) return;
    if (path.split('/').includes('..')) { res.writeHead(403).end(); return; }
    let file = join(root, path);
    // A route of the app (/mt-stats) is the page, as a host's single-page fallback serves it.
    if (!existsSync(file) && !extname(file)) file = join(root, 'index.html');
    let entry;
    try {
      entry = load(file);
    } catch {
      res.writeHead(404).end('not found');
      return;
    }
    const headers = { 'Content-Type': MIME[extname(file)] ?? 'application/octet-stream', 'Cache-Control': 'public, max-age=0, must-revalidate', ETag: entry.etag, Vary: 'Accept-Encoding' };
    if (req.headers['if-none-match'] === entry.etag) { res.writeHead(304, headers).end(); return; }
    const br = entry.br && /\bbr\b/.test(req.headers['accept-encoding'] ?? '');
    const body = br ? entry.br : entry.body;
    if (br) headers['Content-Encoding'] = 'br';
    headers['Content-Length'] = body.length;
    res.writeHead(200, headers);
    res.end(req.method === 'HEAD' ? undefined : body);
  });
  await new Promise((resolveListen, reject) => {
    server.once('error', reject);
    server.listen(port, '127.0.0.1', resolveListen);
  });
  const bound = server.address().port;
  return {
    server,
    root,
    sizes,
    port: bound,
    origin: 'http://127.0.0.1:' + bound,
    close: () => new Promise((r) => { server.closeAllConnections?.(); server.close(() => r()); }),
  };
}
