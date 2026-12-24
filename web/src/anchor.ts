// Words of a text: folio counts characters (code points), a browser counts UTF-16 units. And
// where words are in a text that changed, by the rule of folio's `Anchor::follow`: a place that
// is not certain is no place.
import type { CharRange } from './types.ts';

/** How much of the text around the words goes with them. */
export const CONTEXT = 24;

export const chars = (text: string): string[] => Array.from(text);

/** UTF-16 units `start..end` of `text` as characters. */
export function charRange(text: string, start: number, end: number): CharRange {
  const before = chars(text.slice(0, start)).length;
  return { start: before, end: before + chars(text.slice(start, end)).length };
}

export const slice = (text: string, r: CharRange): string => chars(text).slice(r.start, r.end).join('');

export interface Words {
  quote: string;
  prefix: string;
  suffix: string;
  start: number;
}

export function capture(text: string, r: CharRange): Words {
  const all = chars(text);
  return {
    quote: all.slice(r.start, r.end).join(''),
    prefix: all.slice(Math.max(0, r.start - CONTEXT), r.start).join(''),
    suffix: all.slice(r.end, r.end + CONTEXT).join(''),
    start: r.start,
  };
}

export type Place = CharRange | 'gone' | 'ambiguous';

/** Where the words are in `text` now. */
export function follow(words: Words, text: string): Place {
  const [all, quote, prefix, suffix] = [text, words.quote, words.prefix, words.suffix].map(chars) as
    [string[], string[], string[], string[]];
  if (quote.length === 0) return 'gone';
  // A context cut by the edge of the text, not a short one.
  const fromStart = prefix.length < CONTEXT && words.start === prefix.length;
  const places: { start: number; before: boolean; after: boolean }[] = [];
  for (let start = 0; start + quote.length <= all.length; start++) {
    if (!quote.every((c, i) => all[start + i] === c)) continue;
    const end = start + quote.length;
    let before = 0;
    while (before < prefix.length && start - before > 0 && all[start - 1 - before] === prefix.at(-1 - before)) before++;
    let after = 0;
    while (after < suffix.length && end + after < all.length && all[end + after] === suffix[after]) after++;
    places.push({
      start,
      before: before === prefix.length && (!fromStart || start === before),
      after: after === suffix.length && (suffix.length >= CONTEXT || end + after === all.length),
    });
  }
  const at = (start: number): CharRange => ({ start, end: start + quote.length });
  if (prefix.length > 0 || suffix.length > 0) {
    const whole = places.filter((p) => p.before && p.after);
    if (whole.length === 1) return at(whole[0]!.start);
    const half = places.filter((p) => p.before || p.after);
    if (whole.length === 0 && half.length === 1) return at(half[0]!.start);
  }
  return places.length > 1 ? 'ambiguous' : 'gone';
}
