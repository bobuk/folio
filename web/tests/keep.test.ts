// The page stays in the browser also when its worker does not come at once.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { keepPage } from '../src/keep.ts';

type State = 'installing' | 'activated' | 'redundant';

/** A worker that becomes `end` after the page has it. */
function worker(end: State): ServiceWorker {
  const w = Object.assign(new EventTarget(), { state: 'installing' as State });
  setImmediate(() => {
    w.state = end;
    w.dispatchEvent(new Event('statechange'));
  });
  return w as unknown as ServiceWorker;
}

/** The pauses of a page whose tries end like `tries`, one after the other. */
async function pauses(tries: (() => object)[]): Promise<number[]> {
  const waited: number[] = [];
  const container = { register: async () => ({ installing: null, waiting: null, active: null, ...tries.shift()!() }) };
  await keepPage(container as unknown as ServiceWorkerContainer, async (ms) => void waited.push(ms));
  assert.equal(tries.length, 0, 'every try was needed');
  return waited;
}

const failed = () => ({ installing: worker('redundant') });
const refused = () => {
  throw new TypeError('no connection');
};
const done = () => ({ installing: worker('activated') });

test('an install that fails is tried again, later each time, until a worker is at work', async () => {
  assert.deepEqual(await pauses([done]), []);
  assert.deepEqual(await pauses([failed, refused, failed, done]), [1000, 2000, 4000]);
  assert.equal((await pauses([...Array(12).fill(refused), done])).at(-1), 300_000);
});

test('a page that an earlier worker keeps asks for the new one once', async () => {
  assert.deepEqual(await pauses([() => ({ active: worker('activated'), installing: worker('redundant') })]), []);
});
