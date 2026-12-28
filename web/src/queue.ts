// The rules of what the person did and folio has not confirmed: pure functions over the document
// as it is now. An action that would land on something the person did not see is held until they
// decide again; it is never aimed anew for them. An action that was sent once keeps its id and
// its words for good.
import { capture, follow, slice, type Words } from './anchor.ts';
import { decisionOf, type Block, type Op, type Option, type Readiness, type Reply, type Selected, type Snapshot } from './types.ts';

/** Why an action waits for the person. */
export type Why =
  | { rule: 'changed'; block: string }
  | { rule: 'words'; how: 'gone' | 'ambiguous' }
  | { rule: 'not_ready'; readiness: Readiness }
  | { rule: 'refused'; status: number; name: string };

/** A decision as the person saw it: its words, and its answer. */
export interface Seen {
  block: string;
  words: string;
  answer: string;
}

export type State = 'new' | 'sent' | 'applied' | 'stuck';

/** One thing the person did. */
export interface Action {
  /** The order; the store gives it. */
  seq?: number;
  doc: string;
  id: string;
  op: Op;
  state: State;
  why?: Why;
  /** The decision of a choice, all of them for Done, as they were with the person's own answers. */
  seen?: Seen[];
  /** An own action before it, not confirmed then, changes the version of the block. */
  follows?: boolean;
  /** The words of a question, to find them again. */
  aim?: Words;
  /** What the person chose, to show it when the options are others. */
  said?: string;
  /** The answer that was recorded. */
  answer?: Reply;
}

export type Choice = Extract<Op, { do: 'pick' | 'own' }>;
export const isChoice = (op: Op): op is Choice => op.do === 'pick' || op.do === 'own';

const newId = (): string => crypto.randomUUID();

const wording = (b: Block): string => {
  const d = decisionOf(b)!;
  const options = d.options.map((o) => [o.label, o.text]);
  return JSON.stringify([b.heading, d.question, options, d.recommended, d.reason, d.waits]);
};

interface Answer {
  chosen: number | null;
  own: string | null;
  by: string;
}

/** The answer of a decision with the person's own that are on their way. */
export function answerOf(block: Block, queue: Action[]): Answer {
  const d = decisionOf(block)!;
  let out: Answer = { chosen: d.chosen, own: d.own, by: d.decided_by };
  for (const { op, state } of queue) {
    if (state === 'stuck' || !isChoice(op) || op.block !== block.id) continue;
    out = op.do === 'pick' ? { chosen: op.option, own: null, by: 'person' } : { ...out, own: op.text, by: 'person' };
  }
  return out;
}

// An own answer hides the option under it, so that one says nothing.
const answerText = (a: Answer): string => JSON.stringify([a.own === null ? a.chosen : null, a.own, a.by]);

export function see(block: Block, queue: Action[]): Seen {
  return { block: block.id, words: wording(block), answer: answerText(answerOf(block, queue)) };
}

export function same(seen: Seen, now: Block | undefined): boolean {
  if (!decisionOf(now)) return false;
  const is = see(now!, []);
  return is.words === seen.words && is.answer === seen.answer;
}

export const undelivered = (queue: Action[]): Action[] => queue.filter((a) => a.state !== 'applied');

/** How the queue changes: what goes, and what comes, in the place of `at` or at the end. */
export interface Change {
  drop: number[];
  put: Action;
}

/**
 * `change` with the Done before it taken back. The person did something after they pressed Done, so
 * that Done is not about what they want now, and they press it again. One that left stays: only
 * folio knows what became of it (see `overtaken`).
 */
export function reopened(queue: Action[], change: Change): Change {
  if (change.put.op.do === 'done') return change;
  const done = queue.filter((a) => a.op.do === 'done' && (a.state === 'new' || a.state === 'stuck')).map((a) => a.seq!);
  return { ...change, drop: [...change.drop, ...done] };
}

/** Whether `a` is a Done with something of the person after it: folio must not get it any more. */
export const overtaken = (queue: Action[], a: Action): boolean =>
  a.op.do === 'done' && a.state !== 'applied' && undelivered(queue).some((b) => b.seq! > a.seq!);

/** The Done that is on its way, if it is the last thing the person did. */
export const finishing = (queue: Action[]): Action | undefined =>
  queue.find((a) => a.op.do === 'done' && a.state !== 'stuck' && !overtaken(queue, a));

/** The person's choice, on the decision as they see it now. */
export function choose(snap: Snapshot, queue: Action[], op: Choice, doc: string): Change {
  const block = snap.document.blocks.find((b) => b.id === op.block)!;
  const d = decisionOf(block)!;
  const mine = queue.filter((a) => isChoice(a.op) && a.op.block === op.block);
  // One that never left is not worth sending any more.
  const unsent = mine.filter((a) => a.state === 'new');
  const rest = queue.filter((a) => !unsent.includes(a));
  const option = op.do === 'pick' ? d.options[op.option]! : null;
  const said = op.do === 'own' ? op.text : `${option!.label}) ${option!.text}`;
  const put: Action = {
    doc, id: newId(), op, state: 'new', seen: [see(block, rest)], said,
    follows: mine.some((a) => a.state === 'sent' || a.state === 'applied'),
  };
  const drop = unsent.map((a) => a.seq!);
  // A choice that is held is decided by this one, in its place in the order.
  const held = mine.find((a) => a.state === 'stuck');
  return { drop, put: held ? { ...put, seq: held.seq! } : put };
}

/** «Done» on the document as the person sees it now, with their answers that are on their way. */
export function finish(snap: Snapshot, queue: Action[], doc: string): Change {
  const seen = snap.document.blocks.filter((b) => decisionOf(b)).map((b) => see(b, queue));
  const drop = queue.filter((a) => a.op.do === 'done' && a.state !== 'sent').map((a) => a.seq!);
  return { drop, put: { doc, id: newId(), op: { do: 'done', decisions: {} }, state: 'new', seen } };
}

/** What waits for the person and has no answer of theirs on its way, in the document's order. */
export function unresolved(snap: Snapshot, queue: Action[]): string[] {
  const open = undelivered(queue).filter((a) => isChoice(a.op)) as (Action & { op: Choice })[];
  const answered = new Set(queue.filter((a) => a.state !== 'stuck' && isChoice(a.op)).map((a) => (a.op as Choice).block));
  const held = new Set(open.filter((a) => a.state === 'stuck').map((a) => a.op.block));
  const waits = new Set(snap.readiness.waiting);
  const is = (id: string) => held.has(id) || (waits.has(id) && !answered.has(id));
  return snap.document.blocks.map((b) => b.id).filter(is);
}

/**
 * Whether Done can be asked for. folio's readiness decides; only decisions the person has answered
 * here, with the answer still on its way, do not hold it back. folio judges again when it gets it.
 */
export function mayFinish(snap: Snapshot, queue: Action[]): boolean {
  const r = snap.readiness;
  if (snap.done || queue.some((a) => a.state === 'stuck' && a.op.do !== 'done')) return false;
  if (finishing(queue)) return false;
  return snap.ready || (!r.empty && !r.rewriting.length && !r.open_threads.length && !unresolved(snap, queue).length);
}

/** The next of `ids` after `from` in `order`, going around. */
export function nextOf(ids: string[], order: string[], from: string | null): string | null {
  const at = from === null ? -1 : order.indexOf(from);
  return ids.find((id) => order.indexOf(id) > at) ?? ids[0] ?? null;
}

const stuck = (a: Action, why: Why): Action => ({ ...a, state: 'stuck', why });

function textOf(snap: Snapshot, block: string): string | null {
  const b = snap.document.blocks.find((x) => x.id === block);
  return b?.content.kind === 'text' ? b.content.text : null;
}

/** The first sending of an action that never left, on the document as it is now: with what goes
 * out, or held. Everything before it is confirmed. `null`: there is nothing to do any more. */
export function prepare(a: Action, snap: Snapshot): Action | null {
  const sent = (op: Op): Action => ({ ...a, op, state: 'sent' });
  const { op } = a;
  const block = 'block' in op ? snap.document.blocks.find((b) => b.id === op.block) : undefined;
  switch (op.do) {
    case 'pick':
    case 'own': {
      const now = snap.versions[op.block];
      if (now === op.base) return sent(op);
      // Only the person's own answer before this one came between.
      if (a.follows && now && same(a.seen![0]!, block)) return sent({ ...op, base: now });
      return stuck(a, { rule: 'changed', block: op.block });
    }
    case 'ask': {
      if (!op.range) return sent(op);
      if (snap.versions[op.block] === op.base) return sent(op);
      const text = textOf(snap, op.block);
      const place = text === null ? 'gone' : follow(a.aim!, text);
      if (typeof place === 'string') return stuck(a, { rule: 'words', how: place });
      return sent({ ...op, range: place, base: snap.versions[op.block]! });
    }
    case 'done': {
      if (snap.done) return null;
      const decisions = snap.document.blocks.filter((b) => decisionOf(b));
      const other = decisions.find((b) => !same(a.seen!.find((s) => s.block === b.id) ?? { block: b.id, words: '', answer: '' }, b));
      const gone = a.seen!.find((s) => !decisions.some((b) => b.id === s.block));
      if (other || gone) return stuck(a, { rule: 'changed', block: (other?.id ?? gone?.block)! });
      if (!snap.ready) return stuck(a, { rule: 'not_ready', readiness: snap.readiness });
      return sent({ do: 'done', decisions: Object.fromEntries(decisions.map((b) => [b.id, snap.versions[b.id]!])) });
    }
    default:
      return sent(op);
  }
}

/** An answer that stays the answer. Anything else says nothing about the action. */
export function definite({ status }: Reply): boolean {
  return status === 200 || (status >= 400 && status < 500 && status !== 408 && status !== 429);
}

const ruleOf = (r: Reply): string => String((r.body as { rule?: unknown } | null)?.rule ?? '');
export const noDocument = (r: Reply): boolean => r.status === 404 && ruleOf(r) === 'no_document';
export const noAction = (r: Reply): boolean => r.status === 404 && ruleOf(r) === 'no_action';

/** The action with folio's answer to it. */
export function settle(a: Action, r: Reply): Action {
  const { op } = a;
  const rule = ruleOf(r);
  // Finished already, by whomever: that is what Done asked for.
  if (r.status === 200 || (op.do === 'done' && (rule === 'done' || rule === 'done.already'))) return { ...a, state: 'applied', answer: r };
  const why: Why = (() => {
    if (r.status === 409 && rule !== 'action_reused' && 'block' in op && isChoice(op)) return { rule: 'changed', block: op.block };
    if (r.status === 409 && op.do === 'done') return { rule: 'changed', block: '' };
    if (r.status === 409 && op.do === 'ask' && op.range) return { rule: 'words', how: 'gone' };
    if (op.do === 'ask_part' && (rule.startsWith('part.') || r.status === 404)) return { rule: 'words', how: 'gone' };
    return { rule: 'refused', status: r.status, name: rule };
  })();
  return { ...stuck(a, why), answer: r };
}

/** Whether a held question can go on when the person picks words anew. */
export const wantsWords = (a: Action): boolean => a.state === 'stuck' && (a.op.do === 'ask' || a.op.do === 'ask_part');

/** Words the person picked: characters of a block's text, or of one part of a decision. */
export interface Target {
  block: string;
  /** Without: the whole block. */
  part?: { kind: 'question' | 'option_label' | 'option_text' | 'own' | 'reason'; option?: Option };
  seen?: string;
  range?: { start: number; end: number };
  base?: string;
  /** All the words, when they are not in one place: of several blocks or parts, or of a message. */
  selected?: Selected;
}

export const quoteOf = (t: Target): string => t.selected?.text ?? (t.range ? slice(t.seen!, t.range) : '');

/** The words an action is about, as they were. */
export const wordsOf = ({ op, aim }: Action): string =>
  ('selected' in op && op.selected?.text) || (aim?.quote ?? '');

/** A question or an instruction about the words of `t`. */
export function ask(t: Target, text: string, kind: 'question' | 'instruction', doc: string): Action {
  const fresh = { doc, id: newId(), state: 'new' as const };
  const all = t.selected ? { selected: t.selected } : {};
  if (!t.range) return { ...fresh, op: { do: 'ask', block: t.block, text, kind, ...all } };
  const aim = capture(t.seen!, t.range);
  if (!t.part) return { ...fresh, aim, op: { do: 'ask', block: t.block, range: t.range, base: t.base!, text, kind, ...all } };
  const words = { part: t.part.kind, ...(t.part.option ? { option: t.part.option } : {}), seen: t.seen!, range: t.range };
  return { ...fresh, aim, op: { do: 'ask_part', block: t.block, words, text, kind, ...all } };
}

/** The held question `a` about other words, as a new action in its place. */
export function reaim(a: Action, t: Target): Action {
  const { text, kind } = a.op as Extract<Op, { do: 'ask' }>;
  return { ...ask(t, text, kind, a.doc), seq: a.seq! };
}

/** The same action once more, when the person says so after a refusal. */
export function again(a: Action): Action {
  const { why: _why, answer: _answer, ...rest } = a;
  return { ...rest, id: newId(), state: 'new' };
}

/** Whether the words of an unsent question are still there: its target now, or null. */
export function retarget(t: Target, snap: Snapshot): Target | null {
  if (!snap.document.blocks.some((b) => b.id === t.block)) return null;
  if (!t.range || t.part || snap.versions[t.block] === t.base) return t;
  const text = textOf(snap, t.block);
  const place = text === null ? 'gone' : follow(capture(t.seen!, t.range), text);
  if (typeof place === 'string') return null;
  return { ...t, seen: text!, range: place, base: snap.versions[t.block]! };
}
