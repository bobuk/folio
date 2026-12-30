// Keeps the page itself in the browser, so that it opens with no connection.

/** Between two tries, in milliseconds: the first, then twice as long each time, up to the last. */
const FIRST = 1000;
const LAST = 300_000;
/** How often a try looks at what the browser has. */
const LOOK = 1000;
/** How long the browser may say nothing and have nothing. To ask it again breaks nothing: while it still
 * waits for `sw.js` it asks the network no second time, and it answers all the questions at once. */
const SILENT = 10_000;
/** How long one install may go on. Browsers end one that hangs about then, and this does not end it. */
const INSTALL = 300_000;

const pause = (ms: number) => new Promise<void>((ok) => setTimeout(ok, ms));

/** One try. True when a worker has the page: this build, or an earlier one while the new one did not
 * come. It looks at what the browser has and waits for no word of it: an answer or an event that never
 * comes would end all tries. An install that goes on is left alone, however slow it is. */
async function kept(workers: ServiceWorkerContainer): Promise<boolean> {
  let answered = false;
  const answer = () => void (answered = true);
  workers.register('/sw.js', { updateViaCache: 'none' }).then(answer, answer);
  for (let ms = LOOK; ms <= INSTALL; ms += LOOK) {
    await pause(LOOK);
    const at = await Promise.race([workers.getRegistration().catch(() => undefined), pause(LOOK)]);
    if (at?.active) return true;
    const comes = [at?.installing, at?.waiting].some((w) => w && w.state !== 'redundant');
    if (!comes && (answered || ms >= SILENT)) return false;
  }
  return false;
}

/** Installs the worker. One file that does not come ends an install, and the browser does not try
 * again by itself: the page would look well and not open with no connection. */
export async function keepPage(workers: ServiceWorkerContainer): Promise<void> {
  for (let ms = FIRST; !await kept(workers); ms = Math.min(2 * ms, LAST)) await pause(ms);
}
