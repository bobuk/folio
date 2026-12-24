// The page with no connection: the worker keeps the files of one build and gives them from there.
// It never sees a document: those come over the sealed connection and stay in IndexedDB.
declare const __VERSION__: string;
declare const __ASSETS__: string[];

interface Later extends Event {
  waitUntil(p: Promise<unknown>): void;
}
interface Fetching extends Later {
  request: Request;
  respondWith(r: Promise<Response>): void;
}
interface Worker {
  clients: { claim(): Promise<void> };
  skipWaiting(): Promise<void>;
  addEventListener(type: 'install' | 'activate', f: (e: Later) => void): void;
  addEventListener(type: 'fetch', f: (e: Fetching) => void): void;
}

const worker = self as unknown as Worker;
const PREFIX = 'folio-page-';
const CACHE = PREFIX + __VERSION__;

/** All files, of this very build: half of the next one is no page. */
async function fill(): Promise<void> {
  const all = await Promise.all(__ASSETS__.map(async (path) => {
    const response = await fetch(new Request(path, { cache: 'reload' }));
    if (!response.ok) throw new Error(`${path}: ${response.status}`);
    return { path, response, bytes: new Uint8Array(await response.clone().arrayBuffer()) };
  }));
  const parts = all.flatMap(({ path, bytes }) => [new TextEncoder().encode(path === '/' ? 'index.html' : path.slice(1)), bytes]);
  const sum = new Uint8Array(await crypto.subtle.digest('SHA-256', await new Blob(parts).arrayBuffer()));
  const version = Array.from(sum.slice(0, 8), (b) => b.toString(16).padStart(2, '0')).join('');
  if (version !== __VERSION__) throw new Error('the files are of another build');
  const cache = await caches.open(CACHE);
  await Promise.all(all.map(({ path, response }) => cache.put(path, response)));
  await worker.skipWaiting();
}

worker.addEventListener('install', (e) => e.waitUntil(fill()));

worker.addEventListener('activate', (e) => e.waitUntil((async () => {
  const old = (await caches.keys()).filter((name) => name.startsWith(PREFIX) && name !== CACHE);
  await Promise.all(old.map((name) => caches.delete(name)));
  await worker.clients.claim();
})()));

worker.addEventListener('fetch', (e) => {
  const url = new URL(e.request.url);
  if (url.origin !== location.origin || e.request.method !== 'GET') return;
  const path = e.request.mode === 'navigate' ? '/' : url.pathname;
  if (!__ASSETS__.includes(path)) return;
  e.respondWith((async () => (await (await caches.open(CACHE)).match(path)) ?? fetch(e.request))());
});
