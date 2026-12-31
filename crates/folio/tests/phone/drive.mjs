// Uses the page as a person does, in a real browser. One JSON command a line on stdin, one JSON
// answer a line on stdout. Every browser has a network route of its own, which a test can cut or
// hold at a side.
//   node drive.mjs PACKAGES '{"engine": "chromium" | "webkit", "launch": {…}}'
import { createRequire } from 'node:module';
import { createInterface } from 'node:readline';
import { Route, gate } from './route.mjs';
import { seen, system, watch, worker } from './worker.mjs';

const engines = createRequire(`${process.argv[2]}/`)('playwright-core');
const { engine, launch } = JSON.parse(process.argv[3]);
const LONG = 20_000;
const SIZES = { narrow: { width: 390, height: 780 }, wide: { width: 1280, height: 860 } };

const browser = await engines[engine].launch({ timeout: 30_000, ...launch });
/** Each has its context, its route, its tabs and what it asked the network for. */
const people = new Map();
const tab = ({ who, tab: name = 'first' }) => people.get(who).tabs.get(name);

async function open(person, name, url) {
  const page = await person.context.newPage();
  page.setDefaultTimeout(LONG);
  page.on('pageerror', (e) => person.errors.push(String(e)));
  person.tabs.set(name, page);
  if (url) await page.goto(url);
}

/** Where the words `from` … `to` are on the screen: the first letter and the last one. */
const ends = ([root, from, to]) => {
  const walk = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const texts = [];
  for (let n = walk.nextNode(); n; n = walk.nextNode()) if (n.data.trim()) texts.push(n);
  const find = (words, last) => {
    const t = texts.find((x) => x.data.includes(words));
    if (!t) return null;
    const at = last ? t.data.lastIndexOf(words) + words.length : t.data.indexOf(words);
    const range = document.createRange();
    range.setStart(t, last ? at - 1 : at);
    range.setEnd(t, last ? at : at + 1);
    return range;
  };
  const [a, b] = [find(from, false), find(to, true)];
  if (!a || !b) return null;
  a.startContainer.parentElement.scrollIntoView({ block: 'center' });
  const [first, last] = [a.getBoundingClientRect(), b.getBoundingClientRect()];
  return [first.left + 0.5, first.top + first.height / 2, last.right - 0.5, last.top + last.height / 2];
};

const measure = () => {
  const shown = (e) => e.getClientRects().length > 0;
  const small = [...document.querySelectorAll('button, textarea, input:not([hidden])')].filter(shown).flatMap((e) => {
    const { width, height } = e.getBoundingClientRect();
    return width >= 44 && height >= 44 ? [] : [`${e.dataset.key}: ${Math.round(width)}×${Math.round(height)}`];
  });
  const [reading, bar] = ['.reading', '.bar'].map((s) => document.querySelector(s)?.getBoundingClientRect().toJSON());
  return {
    small, reading, bar, scroll: scrollY, height: innerHeight, width: innerWidth,
    overflow: document.documentElement.scrollWidth - document.documentElement.clientWidth,
    background: getComputedStyle(document.body).backgroundColor, color: getComputedStyle(document.body).color,
    focus: document.activeElement?.dataset?.key ?? '',
  };
};

/** All this origin keeps in the browser. */
const kept = async () => {
  const over = (r) => new Promise((ok, no) => {
    r.onsuccess = () => ok(r.result);
    r.onerror = () => no(r.error);
  });
  const out = { local: { ...localStorage }, session: { ...sessionStorage }, databases: {} };
  for (const { name } of await indexedDB.databases()) {
    const db = await over(indexedDB.open(name));
    for (const store of db.objectStoreNames) {
      const all = await over(db.transaction(store).objectStore(store).getAll());
      out.databases[store] = all.map((x) => (x.priv ? { ...x, priv: [...x.priv] } : x));
    }
    db.close();
  }
  return out;
};

/** `done`, or an error with `what` when it takes longer than `limit`: an evaluation has no limit of its own. */
const within = (limit, what, done) => {
  let timer;
  const late = new Promise((_, no) => {
    timer = setTimeout(() => no(new Error(`${what} in ${limit} ms`)), limit);
  });
  return Promise.race([done, late]).finally(() => clearTimeout(timer));
};

const commands = {
  /** `proxied` and `gated` are false only for the tests of this driver: a browser that leaves the proxy
   * out, and one whose WebSockets go past the route. */
  async open({ who, size, scheme = 'light', url, locale = 'en-US', proxied = true, gated = true }) {
    const route = await Route.open();
    const context = await browser.newContext({
      viewport: SIZES[size], colorScheme: scheme, locale, hasTouch: size === 'narrow', isMobile: size === 'narrow',
      deviceScaleFactor: size === 'narrow' ? 2 : 1,
      ...(proxied ? { proxy: { server: `http://127.0.0.1:${route.port}` } } : {}),
    });
    const past = Promise.withResolvers();
    // Nobody may be waiting for it just now.
    past.promise.catch(() => {});
    const goesPast = (url) => past.reject(new Error(`the WebSocket ${url} went past the route of the test: nothing the test cuts or holds touches it`));
    const became = new Map();
    await context.exposeFunction('tellRoute', (id, what, url) => {
      became.set(id, [...(became.get(id) ?? []), `${route.now()} ${what}`]);
      if (what === 'open' && !route.came.has(id)) goesPast(url);
    });
    if (gated) await context.addInitScript(gate, route.port);
    await context.addInitScript(watch);
    // A disk that is full, when the test says so.
    await context.addInitScript(() => {
      const put = IDBObjectStore.prototype.put;
      IDBObjectStore.prototype.put = function (...args) {
        if (globalThis.fullDisk) throw new DOMException('no room', 'QuotaExceededError');
        if (args[0]?.state === 'sent') globalThis.leaves = true;
        return put.apply(this, args);
      };
      // The act that is on the disk as sent goes out only when it, or its answer, has a wall before it.
      const { send } = WebSocket.prototype;
      let before = Promise.resolve();
      let queued = 0;
      WebSocket.prototype.send = function (data) {
        if (!globalThis.holds && queued === 0) return send.call(this, data);
        const same = typeof data === 'string' ? data : new Uint8Array(data.buffer ?? data, data.byteOffset ?? 0, data.byteLength).slice();
        queued++;
        before = before.then(async () => {
          if (globalThis.holds && globalThis.leaves) {
            await globalThis.wall(globalThis.holds);
            globalThis.holds = null;
          }
          queued--;
          if (this.readyState === WebSocket.OPEN) send.call(this, same);
        });
      };
    });
    await context.exposeFunction('wall', (side) => route.set(`hold-${side}`));
    const person = { context, route, past: past.promise, became, tabs: new Map(), asked: [], errors: [] };
    context.on('request', (r) => person.asked.push(`${r.method()} ${r.url()}`));
    context.on('page', (p) => p.on('websocket', (w) => {
      const to = route.meant(w.url());
      person.asked.push(`WS ${to?.url ?? w.url()}`);
      if (!to) goesPast(w.url());
    }));
    people.set(who, person);
    await open(person, 'first', url);
  },
  /** Until the page itself is kept for a day with no connection: a worker is at work, and it has all the
   * files by then. Whether it took over this open page too (`controller`) changes nothing for that. */
  installed: (c) => within(LONG, 'no worker is at work', tab(c).evaluate(async () => {
    const { active } = await navigator.serviceWorker.ready;
    await new Promise((ok) => {
      const look = () => active.state === 'activated' && ok();
      active.addEventListener('statechange', look);
      look();
    });
  })),
  tab: ({ who, tab: name, url }) => open(people.get(who), name, url),
  close: async (c) => {
    await tab(c).close();
    people.get(c.who).tabs.delete(c.tab ?? 'first');
  },
  reload: (c) => tab(c).reload().then(() => null),
  route: ({ who, how }) => people.get(who).route.set(how),
  unanswered: ({ who, nth }) => {
    people.get(who).route.unanswered = nth;
  },
  /** From now on the act that leaves next is held: `answers`, folio has it and the page cannot know;
   * `calls`, folio does not get it. */
  hold_next: (c) => tab(c).evaluate((side) => {
    globalThis.leaves = false;
    globalThis.holds = side;
  }, c.side),
  /** Until something is held at the side the test holds. */
  held: ({ who }) => people.get(who).route.held(LONG),
  press: (c) => (c.touch ? tab(c).locator(c.at).tap() : tab(c).locator(c.at).click()),
  fill: (c) => tab(c).locator(c.at).fill(c.text),
  /** Key by key, where the cursor is. */
  type: (c) => tab(c).keyboard.type(c.text),
  async select(c) {
    const page = tab(c);
    const root = await page.locator(c.at).first().elementHandle();
    let at = await page.evaluate(ends, [root, c.from, c.to]);
    if (!at) throw new Error(`no «${c.from}» … «${c.to}» in ${c.at}`);
    // The page may have moved to show it.
    at = await page.evaluate(ends, [root, c.from, c.to]);
    await page.mouse.move(at[0], at[1]);
    await page.mouse.down();
    await page.mouse.move((at[0] + at[2]) / 2, (at[1] + at[3]) / 2, { steps: 4 });
    await page.mouse.move(at[2], at[3], { steps: 4 });
    await page.mouse.up();
    return page.evaluate(() => getSelection().toString());
  },
  wait: async (c) => {
    const found = tab(c).locator(c.at).filter(c.text === undefined ? {} : { hasText: c.text });
    await (c.state === 'detached' ? found.first() : found.first()).waitFor({ state: c.state ?? 'visible', timeout: c.limit ?? LONG });
  },
  count: (c) => tab(c).locator(c.at).count(),
  text: (c) => tab(c).locator(c.at).first().innerText(),
  value: (c) => tab(c).locator(c.at).first().inputValue(),
  attribute: (c) => tab(c).locator(c.at).first().getAttribute(c.name),
  enabled: (c) => tab(c).locator(c.at).first().isEnabled(),
  top: (c) => tab(c).locator(c.at).first().evaluate((e) => e.getBoundingClientRect().top),
  scroll: (c) => tab(c).evaluate((y) => new Promise((ok) => {
    scrollTo(0, y);
    // A frame later the page has heard of it.
    requestAnimationFrame(() => requestAnimationFrame(() => ok(scrollY)));
  }), c.to),
  /** What can be opened from the document. */
  links: (c) => tab(c).evaluate(() => [...document.querySelectorAll('main a')].map((a) => a.href)),
  title: (c) => tab(c).title(),
  /** Until the keyboard is there. */
  focused: (c) => tab(c).waitForFunction((at) => document.activeElement === document.querySelector(at), c.at).then(() => null),
  selected: (c) => tab(c).evaluate(() => getSelection().toString().trim()),
  measure: (c) => tab(c).evaluate(measure),
  kept: (c) => tab(c).evaluate(kept),
  html: (c) => tab(c).content(),
  disk: (c) => tab(c).evaluate((full) => { globalThis.fullDisk = full; }, c.full),
  upload: (c) => tab(c).locator(c.at).setInputFiles({ name: 'code.bmp', mimeType: 'image/bmp', buffer: Buffer.from(c.hex, 'hex') }),
  asked: ({ who }) => people.get(who).asked,
  errors: ({ who }) => people.get(who).errors,
  /** What a failed test says. */
  about: async (c) => {
    const { asked, errors, route, became } = people.get(c.who);
    const sockets = asked.filter((a) => a.startsWith('WS '));
    // A browser that does not say even that is told in words, before the driver itself is given up.
    const said = (what, f, given) => within(LONG / 4, `the browser does not say ${what}`, tab(c).evaluate(f, given)).catch(String);
    const how = await said('how its worker is', worker);
    const install = await said('what it answered the page', seen, route.begun);
    // Only macOS keeps it, and it takes seconds.
    const wanted = engine === 'webkit' && process.platform === 'darwin' && !how.registration?.active;
    const steps = wanted ? await system(route.begun, LONG).catch((e) => [`macOS does not say: ${e.message}`]) : null;
    return { errors, sockets, route: route.saw(), page: Object.fromEntries(became), worker: how, install, system: steps, text: await tab(c).locator('body').innerText().catch(String) };
  },
  shot: (c) => tab(c).screenshot({ path: c.to, fullPage: c.whole ?? false }).then(() => null),
};

/** A WebSocket that went past the route breaks what is done now and all after it, but not what is said about it. */
const run = (command, rest) => {
  const done = commands[command](rest);
  const past = people.get(rest.who)?.past;
  return past && !['about', 'shot'].includes(command) ? Promise.race([past, done]) : done;
};

const say = (value) => process.stdout.write(`${JSON.stringify(value)}\n`);
say({ ready: engine, version: browser.version() });
for await (const line of createInterface({ input: process.stdin })) {
  if (line === '"end"') break;
  const { command, ...rest } = JSON.parse(line);
  try {
    say({ ok: (await run(command, rest)) ?? null });
  } catch (e) {
    say({ error: String(e.message ?? e) });
  }
}
await browser.close();
process.exit(0);
