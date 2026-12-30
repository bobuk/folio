// Keeps the page itself in the browser, so that it opens with no connection.

/** Between two tries, in milliseconds: the first, then twice as long each time, up to the last. */
const FIRST = 1000;
const LAST = 300_000;

const pause = (ms: number) => new Promise<void>((ok) => setTimeout(ok, ms));

/** Until the worker is at work, or the browser gave it up. */
function settled(worker: ServiceWorker): Promise<boolean> {
  return new Promise((ok) => {
    const look = () => {
      if (worker.state === 'activated' || worker.state === 'redundant') ok(worker.state === 'activated');
    };
    worker.addEventListener('statechange', look);
    look();
  });
}

/** True when a worker has the page: this build, or an earlier one while the new one did not come. */
async function kept(workers: ServiceWorkerContainer): Promise<boolean> {
  const at = await workers.register('/sw.js', { updateViaCache: 'none' });
  if (at.active) return true;
  const next = at.installing ?? at.waiting;
  return next !== null && settled(next);
}

/** Installs the worker. One file that does not come ends an install, and the browser does not try
 * again by itself: the page would look well and not open with no connection. */
export async function keepPage(workers: ServiceWorkerContainer, wait: (ms: number) => Promise<void> = pause): Promise<void> {
  for (let ms = FIRST; !await kept(workers).catch(() => false); ms = Math.min(2 * ms, LAST)) await wait(ms);
}
