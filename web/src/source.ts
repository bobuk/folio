// Where each shown character stands in the Markdown it came from. A reader of Markdown drops
// backslashes, marks of quotes and indents and turns `&amp;` into `&`, so the two are walked
// side by side. A text that does not fit its source has no map: words of it cannot be picked.
import { decodeNamedCharacterReference } from 'decode-named-character-reference';

/** For each UTF-16 unit shown: from where to where in the source it stands. */
export interface Map16 {
  start: number[];
  end: number[];
}

const ENTITY = /^&(?:#x([0-9a-f]{1,6})|#(\d{1,7})|([a-z][a-z0-9]{0,40}));/i;
const PUNCTUATION = /[!-/:-@[-`{-~]/;

function entity(src: string, at: number): { text: string; size: number } | null {
  const m = ENTITY.exec(src.slice(at, at + 44));
  if (!m) return null;
  const code = m[1] ? parseInt(m[1], 16) : m[2] ? parseInt(m[2], 10) : null;
  const named = m[3] ? decodeNamedCharacterReference(m[3]) : false;
  const text = code === null ? named : code > 0x10ffff || code === 0 ? '\ufffd' : String.fromCodePoint(code);
  return text === false ? null : { text, size: m[0].length };
}

/** The map of `shown`, which stands in `src` from `from` to `to`. `code`: every sign is itself. */
export function align(src: string, from: number, to: number, shown: string, code = false): Map16 | null {
  const map: Map16 = { start: [], end: [] };
  const put = (start: number, end: number) => {
    map.start.push(start);
    map.end.push(end);
  };
  let at = from;
  let i = 0;
  while (i < shown.length) {
    const c = shown[i]!;
    if (c === '\n') {
      // Spaces before the line end are not shown.
      while (at < to && src[at] !== '\n' && src[at] !== '\r' && /[ \t\\]/.test(src[at]!)) at++;
      const size = src.startsWith('\r\n', at) ? 2 : 1;
      if (at >= to || !/[\r\n]/.test(src[at]!)) return null;
      put(at, at + size);
      at += size;
      i++;
      // The indent and the marks of a quote or a list before the next line.
      while (at < to && src[at] !== shown[i] && /[ \t>]/.test(src[at]!)) at++;
      continue;
    }
    if (!code && src[at] === '\\' && PUNCTUATION.test(src[at + 1] ?? '') && src[at + 1] === c) {
      put(at, at + 2);
      at += 2;
      i++;
      continue;
    }
    const e = !code && src[at] === '&' ? entity(src, at) : null;
    if (e && shown.startsWith(e.text, i)) {
      for (let n = 0; n < e.text.length; n++) put(at, at + e.size);
      at += e.size;
      i += e.text.length;
      continue;
    }
    // A line end inside of inline code is shown as a space.
    if (at < to && (src[at] === c || (c === ' ' && /[\r\n]/.test(src[at]!)))) {
      put(at, at + 1);
      at++;
      i++;
      continue;
    }
    return null;
  }
  return map;
}

/** The map of the code inside of a fence, or of an indented block. */
export function alignCode(src: string, from: number, to: number, shown: string): Map16 | null {
  const fence = /^[ \t]*(`{3,}|~{3,})/.exec(src.slice(from, to));
  let at = from;
  if (fence) {
    const line = src.indexOf('\n', from);
    if (line < 0) return null;
    at = line + 1;
  }
  while (at < to && src[at] !== shown[0] && /[ \t>]/.test(src[at]!)) at++;
  return align(src, at, to, shown, true);
}

/** The map of inline code between its backticks. */
export function alignInline(src: string, from: number, to: number, shown: string): Map16 | null {
  const ticks = /^`+/.exec(src.slice(from, to))?.[0].length ?? 0;
  for (const pad of [0, 1]) {
    const map = align(src, from + ticks + pad, to - ticks, shown, true);
    if (map) return map;
  }
  return null;
}
