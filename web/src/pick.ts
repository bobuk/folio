// The words a person selected, as folio wants them: characters of the text of one block, or of
// one part of one decision.
import { charRange } from './anchor.ts';
import { sources } from './markdown.ts';
import type { Target } from './queue.ts';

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

export type Picked = Target | 'nothing' | 'across' | 'unclear';

/** The texts of `range` with the part of each that is in it, blank ones left out. */
function* texts(range: Range): Generator<[Text, number, number]> {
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

/** What the person selected on the page. */
export function picked(selection: Selection | null, page: HTMLElement): Picked {
  if (!selection || selection.isCollapsed || selection.rangeCount === 0) return 'nothing';
  const range = selection.getRangeAt(0);
  if (!page.contains(range.commonAncestorContainer)) return 'nothing';
  // Signs and buttons between the words are not words.
  const all = [...texts(range)].filter(([t]) => t.parentElement?.closest(WORDS) || !t.parentElement?.closest('button, .sign'));
  const [first, last] = [all[0], all.at(-1)];
  if (!first || !last) return 'nothing';
  const homes = new Set(all.map(([t]) => t.parentElement?.closest(WORDS) ?? null));
  const home = first[0].parentElement?.closest(WORDS);
  if (!home) return homes.size > 1 ? 'across' : 'nothing';
  if (homes.size > 1) return 'across';
  const what = shown.get(home)!;
  const start = sources.get(first[0])?.start[first[1]];
  const end = sources.get(last[0])?.end[last[2] - 1];
  if (start === undefined || end === undefined || start >= end) return 'unclear';
  return { ...what, range: charRange(what.seen, start, end) };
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
