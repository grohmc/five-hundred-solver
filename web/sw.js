// Network first, so updates show up straight away; cached copy when offline.
const CACHE = 'five-hundred';
const FILES = ['./', 'app.js', 'worker.js', 'style.css', 'engine.wasm', 'icon.svg', 'icon.png', 'manifest.webmanifest'];

self.addEventListener('install', (e) => e.waitUntil(caches.open(CACHE).then((c) => c.addAll(FILES))));
self.addEventListener('fetch', (e) => {
  if (e.request.method !== 'GET' || new URL(e.request.url).origin !== location.origin) return;
  e.respondWith((async () => {
    const cache = await caches.open(CACHE);
    try {
      const fresh = await fetch(e.request);
      if (fresh.ok) await cache.put(e.request, fresh.clone());
      return fresh;
    } catch {
      return (await cache.match(e.request)) ?? Response.error();
    }
  })());
});
