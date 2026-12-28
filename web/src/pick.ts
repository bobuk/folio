// The words a person selected, as folio wants them: characters of the text of one block, or of
// one part of one decision; for words of several, or of a message, all of them too.
import { charRange } from './anchor.ts';
import { sources } from './markdown.ts';
import type { Target } from './queue.ts';
import type { Selected } from './types.ts';

/** What an element with words shows. The text is the whole one, in Markdown. */
export type Shown = Required<Pick<Target, 'block' | 'seen' | 'base'>> & Pick<Target, 'part'>;

const shown = new WeakMap<Element, Shown>();
const WORDS = '[data-words]';

export function showing(element: HTMLElement, what: Shown): void {
  element.dataset['words'] = '';
  shown.set(element, what);
}

/** `old` shows what `fresh` does, in the same words. */
export function showsAs(old: Element, fresh: Element): void {
  const what = shown.get(fresh);
  if (what) shown.set(old, what);
}

/** The whole text an element shows, in Markdown. */
export const seenIn = (element: Element): string => shown.get(element)?.seen ?? '';

/** Where a message is, and what it says in Markdown. */
export interface Said {
  block: string;
  thread: string;
  open: boolean;
  /** The message; a suggestion is none. */
  of?: string;
  text: string;
}

const said = new WeakMap<Element, Said>();
const SAID = '[data-said]';

export function saying(element: HTMLElement, what: Said): void {
  // In the attribute, so that a message that says something else is another element.
  element.dataset['said'] = `${what.of ?? ''}${what.open ? '' : ' closed'}`;
  said.set(element, what);
}

/** Words of a message of an open discussion: a reply in it is about them. */
export interface ReplyTarget {
  thread: string;
  selected: Selected;
}

export type Picked = Target | ReplyTarget | null;
export const isReply = (at: Target | ReplyTarget): at is ReplyTarget => 'thread' in at;

type Part = [Text, number, number];

/** The texts of `range` with the part of each that is in it, blank ones left out. */
function* texts(range: Range): Generator<Part> {
  const root = range.commonAncestorContainer;
  const walk = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  let node = root.nodeType === Node.TEXT_NODE ? (root as Text) : (walk.nextNode() as Text | null);
  for (; node; node = walk.nextNode() as Text | null) {
    if (!range.intersectsNode(node)) continue;
    let from = node === range.startContainer ? range.startOffset : 0;
    let to = node === range.endContainer ? range.endOffset : node.data.length;
    while (from < to && /\s/.test(node.data[from]!)) from++;
    while (from < to && /\s/.test(node.data[to - 1]!)) to--;
    if (from < to) yield [node, from, to];
  }
}

/** From where to where the words of `parts` stand in the Markdown of the element they are in. */
function placeOf(parts: Part[]): { start: number; end: number } | null {
  const [first, last] = [parts[0]!, parts.at(-1)!];
  const start = sources.get(first[0])?.start[first[1]];
  const end = sources.get(last[0])?.end[last[2] - 1];
  return start === undefined || end === undefined || start >= end ? null : { start, end };
}

/** The words of `parts`: from their Markdown, or as they are shown when their place is not clear. */
function wordsIn(parts: Part[], source: string): string {
  const at = placeOf(parts);
  if (at) return source.slice(at.start, at.end);
  const block = ([t]: Part) => t.parentElement?.closest('p, li, td, th, pre, h1, h2, h3, h4, h5, h6');
  return parts.map((p, i) => (i > 0 && block(p) !== block(parts[i - 1]!) ? '\n' : '') + p[0].data.slice(p[1], p[2])).join('');
}

/** `parts` next to each other in the same element. */
function byHome(parts: Part[], homeOf: (t: Text) => Element | null | undefined): [Element, Part[]][] {
  const out: [Element, Part[]][] = [];
  for (const p of parts) {
    const home = homeOf(p[0]);
    if (!home) continue;
    if (out.at(-1)?.[0] === home) out.at(-1)![1].push(p);
    else out.push([home, [p]]);
  }
  return out;
}

const blockOf = (e: Element) => e.closest<HTMLElement>('.block')?.dataset['block'];

/** How two pieces stand together: blocks apart, a label before its text, parts on lines. */
function between(a: Element, b: Element): string {
  if (blockOf(a) === undefined || blockOf(a) !== blockOf(b)) return '\n\n';
  const label = shown.get(a)?.part?.kind === 'option_label' && shown.get(b)?.part?.kind === 'option_text';
  return label ? ' ' : '\n';
}

const OUTSIDE = '.threads, .thread, .field, .held, .notice';

/** What the person selected on the page: a comment can be about any of the words they read. */
export function picked(selection: Selection | null, page: HTMLElement): Picked {
  if (!selection || selection.isCollapsed || selection.rangeCount === 0) return null;
  const range = selection.getRangeAt(0);
  if (!page.contains(range.commonAncestorContainer)) return null;
  // Signs and buttons between the words are not words.
  const all = [...texts(range)].filter(([t]) => t.parentElement?.closest(WORDS) || !t.parentElement?.closest('button, .sign'));
  const inside = all[0]?.[0].parentElement?.closest('.thread');
  return inside ? ofThread(all, inside) : ofText(all, page);
}

/** Words of a discussion: of its messages, with nothing around it. */
function ofThread(all: Part[], thread: Element): Picked {
  const pieces = byHome(all.filter(([t]) => thread.contains(t)), (t) => t.parentElement?.closest(SAID));
  if (pieces.length === 0) return null;
  const what = said.get(pieces[0]![0])!;
  const text = pieces.map(([home, parts]) => wordsIn(parts, said.get(home)!.text)).join('\n\n');
  const selected = { text, ...(what.of ? { of: what.of } : {}) };
  if (what.open) return { thread: what.thread, selected };
  return { block: what.block, selected: { ...selected, blocks: [what.block] } };
}

/** Words of the document. Those of one block or part have a place; those of several hold to the
 * first one, and all of them go with the question. */
function ofText(all: Part[], page: HTMLElement): Picked {
  const mine = all.filter(([t]) => !t.parentElement?.closest(OUTSIDE));
  const pieces = byHome(mine, (t) => t.parentElement?.closest(WORDS) ?? t.parentElement?.closest('h1, h2, p, li, pre, td'));
  if (pieces.length === 0) return null;
  const blocks = [...new Set(pieces.flatMap(([home]) => blockOf(home) ?? []))];
  // The title and the words before the blocks hold to the first block.
  const block = blocks[0] ?? page.querySelector<HTMLElement>('.block')?.dataset['block'];
  if (!block) return null;
  const targets = pieces.map(([home, parts]): Target | null => {
    const what = shown.get(home);
    const at = what && placeOf(parts);
    return at ? { ...what, range: charRange(what.seen, at.start, at.end) } : null;
  });
  if (pieces.length === 1 && targets[0]) return targets[0];
  let text = '';
  pieces.forEach(([home, parts], i) => {
    const before = pieces[i - 1]?.[0];
    if (before) text += between(before, home);
    text += wordsIn(parts, seenIn(home));
  });
  const first = targets.find((x) => x?.block === block);
  return { ...(first ?? { block }), selected: { text, blocks } };
}

/** The place on the page of characters `range` of what `home` shows. */
export function place(home: HTMLElement, range: { start: number; end: number }): Range | null {
  const all = Array.from(seenIn(home));
  const from = all.slice(0, range.start).join('').length;
  const to = from + all.slice(range.start, range.end).join('').length;
  const out = document.createRange();
  let begun = false;
  const walk = document.createTreeWalker(home, NodeFilter.SHOW_TEXT);
  for (let t = walk.nextNode() as Text | null; t; t = walk.nextNode() as Text | null) {
    const map = sources.get(t);
    if (!map) continue;
    const i = map.end.findIndex((e) => e > from);
    if (!begun && i >= 0 && map.start[i]! < to) {
      out.setStart(t, i);
      begun = true;
    }
    const j = map.start.findLastIndex((s) => s < to);
    if (begun && j >= 0) out.setEnd(t, j + 1);
  }
  return begun && !out.collapsed ? out : null;
}
