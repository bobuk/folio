// What becomes of what the person did when the document is another one by then.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import * as q from '../src/queue.ts';
import type { Block, Snapshot } from '../src/types.ts';

const DOC = 'd'.repeat(32);

function decision(id: string, chosen: number | null = null, more: object = {}): Block {
  return {
    id, heading: id,
    content: {
      kind: 'decision', question: `Which ${id}?`, options: [{ label: 'a', text: 'One' }, { label: 'b', text: 'Two' }],
      recommended: 0, chosen, own: null, decided_by: chosen === null ? 'nobody' : 'person', reason: '', waits: null, ...more,
    },
  } as unknown as Block;
}

function snapshot(blocks: Block[], waiting: string[] = [], more: object = {}): Snapshot {
  const versions = Object.fromEntries(blocks.map((b) => [b.id, JSON.stringify(b.content)]));
  return {
    version: JSON.stringify(versions), title: 'T', done: false, ready: waiting.length === 0, versions, pending: [],
    readiness: { waiting, rewriting: [], open_threads: [], empty: false }, agent: { working: [] },
    document: { tldr: {}, blocks, threads: [] }, ...more,
  } as unknown as Snapshot;
}

/** The queue after `change`, with places given as the store does. */
function after(queue: q.Action[], change: q.Change): q.Action[] {
  const left = queue.filter((a) => !change.drop.includes(a.seq!) && a.seq !== change.put.seq);
  const seq = change.put.seq ?? Math.max(0, ...queue.map((a) => a.seq!)) + 1;
  return [...left, { ...change.put, seq }].sort((a, b) => a.seq! - b.seq!);
}

const pick = (snap: Snapshot, queue: q.Action[], block: string, option: number) =>
  after(queue, q.choose(snap, queue, { do: 'pick', block, option, base: snap.versions[block]! }, DOC));

test('a choice goes out on the version the person saw, and waits on any other', () => {
  const seen = snapshot([decision('store')], ['store']);
  const [a] = pick(seen, [], 'store', 1);
  assert.equal(q.prepare(a!, seen)!.state, 'sent');
  const now = q.prepare(a!, snapshot([decision('store', null, { question: 'Another?' })], ['store']))!;
  assert.deepEqual([now.state, now.why], ['stuck', { rule: 'changed', block: 'store' }]);
  assert.deepEqual(now.op, a!.op, 'never aimed anew');
});

test('a second choice after an own one goes on; after another person it waits', () => {
  const seen = snapshot([decision('store')], ['store']);
  const [one] = pick(seen, [], 'store', 1);
  const sent = [{ ...one!, state: 'sent' as const }];
  const two = pick(seen, sent, 'store', 0)[1]!;
  const mine = snapshot([decision('store', 1)]);
  const out = q.prepare(two, mine)!;
  assert.equal(out.state, 'sent');
  assert.equal((out.op as { base: string }).base, mine.versions['store']);
  const other = snapshot([decision('store', null, { own: 'Paper', decided_by: 'person' })]);
  assert.equal(q.prepare(two, other)!.state, 'stuck');
});

test('a new choice takes the place of one that never left, and of one that is held', () => {
  const seen = snapshot([decision('store'), decision('food')], ['store', 'food']);
  let queue = pick(seen, pick(seen, [], 'store', 1), 'food', 0);
  const first = queue[0]!;
  queue = queue.map((a) => (a.id === first.id ? { ...a, state: 'stuck' as const } : a));
  const next = pick(seen, queue, 'store', 0);
  assert.equal(next.length, 2);
  assert.equal(next[0]!.seq, first.seq, 'its place in the order stays');
  assert.notEqual(next[0]!.id, first.id);
  assert.equal(pick(seen, pick(seen, [], 'store', 1), 'store', 0).length, 1);
});

test('a question follows its words, and never becomes one about the whole block', () => {
  const text = (words: string): Block => ({ id: 'goal', heading: 'Goal', content: { kind: 'text', text: words } }) as unknown as Block;
  const seen = snapshot([text('Keep every note in one place.')]);
  const target = { block: 'goal', seen: 'Keep every note in one place.', range: { start: 5, end: 15 }, base: seen.versions['goal']! };
  const a = q.ask(target, 'All?', 'question', DOC);
  const moved = q.prepare(a, snapshot([text('Please. Keep every note in one place.')]))!;
  assert.deepEqual((moved.op as { range: object }).range, { start: 13, end: 23 });
  const gone = q.prepare(a, snapshot([text('Keep some notes.')]))!;
  assert.deepEqual([gone.state, gone.why], ['stuck', { rule: 'words', how: 'gone' }]);
  assert.ok((gone.op as { range?: object }).range, 'the words stay in it');
  assert.ok(q.wantsWords(gone));
});

test('Done goes with what the person saw, with their answers on the way', () => {
  const seen = snapshot([decision('store')], ['store']);
  let queue = pick(seen, [], 'store', 1);
  assert.ok(q.mayFinish(seen, queue));
  queue = after(queue, q.finish(seen, queue, DOC));
  const done = queue[1]!;
  const mine = snapshot([decision('store', 1)]);
  const out = q.prepare(done, mine)!;
  assert.equal(out.state, 'sent');
  assert.deepEqual(out.op, { do: 'done', decisions: mine.versions });
  for (const other of [snapshot([decision('store', 0)]), snapshot([decision('store', 1), decision('new', 0)]), snapshot([])]) {
    assert.equal(q.prepare(done, other)!.why!.rule, 'changed');
  }
  assert.equal(q.prepare(done, { ...mine, ready: false })!.why!.rule, 'not_ready');
  assert.equal(q.prepare(done, { ...mine, done: true }), null, 'there is nothing to do any more');
});

test('Done is not offered while something holds it', () => {
  const seen = snapshot([decision('store')], ['store']);
  assert.ok(!q.mayFinish(seen, []));
  const queue = pick(seen, [], 'store', 1);
  assert.ok(!q.mayFinish(seen, queue.map((a) => ({ ...a, state: 'stuck' as const }))));
  const rewriting = snapshot([decision('store', 1)], [], { ready: false, readiness: { waiting: [], rewriting: ['steps'], open_threads: [], empty: false } });
  assert.ok(!q.mayFinish(rewriting, []), 'the readiness is that of folio');
});

test('only an answer of folio settles an act', () => {
  for (const status of [0, 408, 429, 500, 502, 503]) assert.ok(!q.definite({ status, body: null }), String(status));
  for (const status of [200, 400, 404, 409, 422]) assert.ok(q.definite({ status, body: null }), String(status));
});

test('the next decision goes around', () => {
  const order = ['a', 'b', 'c', 'd'];
  assert.equal(q.nextOf(['b', 'd'], order, null), 'b');
  assert.equal(q.nextOf(['b', 'd'], order, 'b'), 'd');
  assert.equal(q.nextOf(['b', 'd'], order, 'd'), 'b');
  assert.equal(q.nextOf([], order, 'a'), null);
});
