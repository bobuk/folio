// The page stays in the browser also when its worker does not come at once.
import assert from 'node:assert/strict';
import { test, type TestContext } from 'node:test';
import { keepPage } from '../src/keep.ts';

type State = 'installing' | 'activated' | 'redundant';

/** What one try meets: how its worker ends and after how many seconds; `silent`: with no event. */
interface Try {
  end: State | 'refused' | 'no answer';
  after?: number;
  silent?: boolean;
}

/** At which seconds a page asks for its worker when its tries end like `tries`, one after the other;
 * `older`: an earlier worker has the page already. */
async function asks(t: TestContext, tries: Try[], { older = false, seconds = 2000 } = {}): Promise<number[]> {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const at: number[] = [];
  let now = 0;
  const has = { installing: null as ServiceWorker | null, waiting: null, active: (older ? {} : null) as ServiceWorker | null };
  const register = async () => {
    const { end, after = 0, silent = false } = tries[at.length] ?? assert.fail('one try too many');
    at.push(now);
    if (end === 'refused') throw new TypeError('no connection');
    if (end === 'no answer') return new Promise(() => {});
    const w = Object.assign(new EventTarget(), { state: 'installing' as State });
    has.installing = w as unknown as ServiceWorker;
    setTimeout(() => {
      w.state = end;
      has.installing = null;
      if (end === 'activated') has.active = w as unknown as ServiceWorker;
      if (!silent) w.dispatchEvent(new Event('statechange'));
    }, after * 1000);
    return has;
  };
  let kept = false;
  const page = keepPage({ register, getRegistration: async () => has } as unknown as ServiceWorkerContainer).then(() => void (kept = true));
  while (now < seconds && !kept) {
    // What the page does with the answers it has, before the next second.
    await new Promise(setImmediate);
    now++;
    t.mock.timers.tick(1000);
    await new Promise(setImmediate);
  }
  assert.ok(kept, `not kept after ${seconds} s, asked at ${at}`);
  await page;
  assert.equal(at.length, tries.length, 'every try was needed');
  return at;
}

/** The seconds between them. */
const between = (at: number[]) => at.slice(1).map((s, i) => s - at[i]!);

test('an install that fails is tried again, later each time, until a worker is at work', async (t) => {
  const gaps = between(await asks(t, [...Array(12).fill({ end: 'refused' }), { end: 'activated' }], { seconds: 4000 }));
  assert.ok(gaps.every((s, i) => s >= Math.min(2 ** i, 300) && s <= Math.min(2 ** i, 300) + 2), `${gaps}`);
});

test('a browser that does not answer, or ends a worker with no event, is asked again', async (t) => {
  const [silence, ended] = between(await asks(t, [{ end: 'no answer' }, { end: 'redundant', silent: true }, { end: 'activated' }]));
  assert.ok(silence! > 5 && silence! < 15, `after ${silence} s`);
  assert.ok(ended! < 6, `after ${ended} s`);
});

test('an install that is slow and goes on is left alone', async (t) => {
  assert.deepEqual(await asks(t, [{ end: 'activated', after: 120 }]), [0]);
});

test('a page that an earlier worker keeps asks for the new one once', async (t) => {
  assert.deepEqual(await asks(t, [{ end: 'redundant' }], { older: true }), [0]);
});
