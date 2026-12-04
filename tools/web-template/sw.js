// The service worker of an app built with Rustryx (tools/web-template; cargo xtask web
// --app <name> fills the {{...}} fields). It keeps the app's files for an offline start, moves
// to a new version when the page loads one, and shows the server's Web Push messages, which
// rustryx_primitives::web_push subscribed this browser to.

const VERSION = '{{VERSION}}';
const PREFIX = '{{CACHE_PREFIX}}-';
const CACHE = PREFIX + VERSION;
// The app shell: what the app needs to start, but for its module and the module's script.
// An app can have two modules (one draws with WebGPU only), and the page knows which this
// browser runs: it adds that one to this cache when it registers the worker (index.html).
// Anything else the app asks for joins the cache the first time it is served (the fetch
// handler below): fonts fetched later, and the parts of a split build
// (<module>.<part>.wasm), which the app fetches when it first opens a page that needs one.
// What is not the app's files never does (NETWORK_ONLY, and a response its server marks
// `no-store` or `private`).
const SHELL = [
  './',
  './index.html',
  './manifest.webmanifest',
  './icons/icon.svg',
  './icons/icon-192.png',
  './icons/icon-512.png',
  './icons/maskable-512.png',
];

// The app's server, not its files: paths under the app's base (web/app.json's
// "network_only", such as an API, sign-in, sockets, downloads) that the worker leaves to the
// network. It never answers them from its cache nor keeps a copy, so a GET of an account's
// data is never served stale, and a page there gets no offline fallback: a download that
// fails must fail, not be the app's page saved as a file. Each entry takes the path itself
// and everything under it ('/api' takes /api and /api/..., not /apiary).
const NETWORK_ONLY = {{NETWORK_ONLY}};
const BASE = new URL(self.registration.scope).pathname;
const networkOnly = (path) =>
  NETWORK_ONLY.some((entry) => {
    const prefix = BASE + entry.slice(1);
    return path === prefix || path.startsWith(prefix + '/');
  });
// A response its server says is not to be stored, or is for this visitor alone, is not kept,
// whatever its path.
const keepable = (response) => !/\b(no-store|private)\b/i.test(response.headers.get('Cache-Control') || '');

self.addEventListener('install', (event) => {
  event.waitUntil(
    caches
      .open(CACHE)
      .then((cache) => cache.addAll(SHELL))
      .then(() => self.skipWaiting()),
  );
});

self.addEventListener('activate', (event) => {
  // Older versions' files go; this worker takes the open pages.
  event.waitUntil(
    caches
      .keys()
      .then((keys) => Promise.all(keys.filter((key) => key.startsWith(PREFIX) && key !== CACHE).map((key) => caches.delete(key))))
      .then(() => self.clients.claim()),
  );
});

self.addEventListener('fetch', (event) => {
  const request = event.request;
  if (request.method !== 'GET') return;
  const url = new URL(request.url);
  // Other sites (a bot check, the app's server) are the network's.
  if (url.origin !== self.location.origin) return;
  // So is the app's own server on this site, a page there or not.
  if (networkOnly(url.pathname)) return;
  if (request.mode === 'navigate') {
    // The page: the network first, for a new version; the cached one offline.
    event.respondWith(fetch(request).catch(() => caches.match('./index.html')));
    return;
  }
  // The app's files: this version's from the cache; anything else from the network, kept
  // for the next time (fonts and other files an app loads after it starts) unless its
  // server says otherwise.
  event.respondWith(
    caches.open(CACHE).then(async (cache) => {
      const hit = await cache.match(request);
      if (hit) return hit;
      const response = await fetch(request);
      if (response.ok && response.type === 'basic' && keepable(response)) cache.put(request, response.clone()).catch(() => {});
      return response;
    }),
  );
});

// A push from the app's server: JSON with a title, a body, a tag (a newer push with the same
// tag replaces the older), the URL to open (a route such as ./#/mt-stats) and whether it is
// urgent (it stays until dismissed). Plain text is shown as the body.
self.addEventListener('push', (event) => {
  let data = {};
  if (event.data) {
    try {
      data = event.data.json();
    } catch {
      data = {body: event.data.text()};
    }
  }
  const options = {
    body: data.body || '',
    icon: './icons/icon-192.png',
    badge: './icons/icon-192.png',
    data: {url: data.url || './'},
    requireInteraction: Boolean(data.urgent),
  };
  if (data.tag) {
    options.tag = data.tag;
    options.renotify = true;
  }
  event.waitUntil(self.registration.showNotification(data.title || '{{NAME}}', options));
});

// A click on a notification: the app's open window goes to its URL and comes forward, or a
// new one opens there.
self.addEventListener('notificationclick', (event) => {
  event.notification.close();
  const target = new URL((event.notification.data && event.notification.data.url) || './', self.registration.scope).href;
  event.waitUntil(
    self.clients.matchAll({type: 'window', includeUncontrolled: true}).then((windows) => {
      for (const client of windows) {
        if (client.url.startsWith(self.registration.scope) && 'focus' in client) {
          if (client.url !== target && 'navigate' in client) client.navigate(target);
          return client.focus();
        }
      }
      return self.clients.openWindow(target);
    }),
  );
});
