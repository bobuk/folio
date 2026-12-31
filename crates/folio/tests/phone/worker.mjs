// How the worker of the page came to be, for the words of a failed test. The page itself says nothing
// about it to the person and swallows what `register()` answers, so this watches from outside.
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';

/** Runs in the page before its own code: when it was drawn, what each `register()` answered and when,
 * and whether the page stood still. It looks as often as the page itself does, so it keeps no page awake
 * that would sleep without it. */
export const watch = () => {
  const tries = [];
  const still = [];
  const seen = { began: Date.now(), drawn: null, tries, still };
  let last = Date.now();
  const look = () => {
    const now = Date.now();
    if (now - last > 3000) still.push({ from: last, ms: now - last });
    last = now;
  };
  setInterval(look, 1000);
  globalThis.workerSeen = () => {
    look();
    return seen;
  };
  new MutationObserver((_, me) => {
    if (!document.querySelector('main')) return;
    seen.drawn = Date.now();
    me.disconnect();
  }).observe(document, { childList: true, subtree: true });
  const its = globalThis.ServiceWorkerContainer?.prototype;
  if (!its) return;
  const { register } = its;
  its.register = function (...args) {
    const one = { at: Date.now(), answer: 'none yet' };
    tries.push(one);
    const said = (answer) => Object.assign(one, { answer, after: Date.now() - one.at });
    const answer = register.apply(this, args);
    answer.then(() => said('a registration'), (e) => said(String(e)));
    return answer;
  };
};

/** Runs in the page: how far its worker is; null in `registration`: the browser has none. */
export const worker = async () => {
  const workers = navigator.serviceWorker;
  if (!workers) return 'the browser has no navigator.serviceWorker here';
  const at = await workers.getRegistration();
  const state = (w) => w?.state ?? null;
  return {
    registration: at ? { installing: state(at.installing), waiting: state(at.waiting), active: state(at.active) } : null,
    controller: state(workers.controller),
  };
};

/** Runs in the page: what `watch` saw, with the times counted from `begun`. */
export const seen = (begun) => {
  const { began, drawn, tries, still } = globalThis.workerSeen();
  return {
    began: began - begun, drawn: drawn && drawn - begun,
    register: tries.map((t) => ({ ...t, at: t.at - begun })),
    still: still.map((s) => ({ ...s, from: s.from - begun })),
  };
};

const MOST = 60;

/** What macOS wrote down of this driver's WebKit since `begun`: each step of an install and who did it,
 * and whether App Nap was off. The page and the network are processes that macOS starts, not the browser, so they
 * are found by what the browser says of them. */
export async function system(begun, limit) {
  const run = promisify(execFile);
  const { stdout: listed } = await run('/bin/ps', ['-A', '-o', 'pid=,ppid=,comm=']);
  const all = new Map(listed.split('\n').map((l) => l.trim().match(/^(\d+)\s+(\d+)\s+(.*)$/)).filter(Boolean).map(([, id, parent, name]) => [+id, { parent: +parent, name }]));
  // A script may stand between the driver and its browser.
  const ours = (id) => id === process.pid || (all.has(id) && ours(all.get(id).parent));
  const mine = [...all.keys()].find((id) => all.get(id).name.endsWith('/Playwright') && ours(id));
  if (!mine) return ['no browser of this driver'];
  const { stdout } = await run('/usr/bin/log', [
    'show', '--style', 'ndjson', '--start', `@${Math.floor(begun / 1000)}`, '--predicate',
    'subsystem == "com.apple.WebKit" AND (process == "Playwright" OR process ENDSWITH ".Development") AND category IN {"ServiceWorker", "ActivityState", "ProcessSuspension", "Process"}',
  ], { timeout: limit, maxBuffer: 1 << 27 });
  const said = stdout.split('\n').filter((l) => l.startsWith('{"')).map((l) => JSON.parse(l)).filter((l) => l.eventMessage);
  const own = said.filter((l) => l.processID === mine);
  const ids = new Set([mine, ...own.flatMap((l) => [...l.eventMessage.matchAll(/\bPID=(\d+)/g)].map((m) => +m[1]))]);
  const lines = said.filter((l) => ids.has(l.processID) && (l.category === 'ServiceWorker' || /\bnap\b|Suppression/i.test(l.eventMessage)))
    .map((l) => `${Date.parse(l.timestamp) - begun} ${l.processImagePath.split('/').at(-1).replace(/^com\.apple\.WebKit\./, '')}: ${l.eventMessage}`);
  return lines.length > MOST ? [...lines.slice(0, MOST), `and ${lines.length - MOST} more`] : lines;
}
