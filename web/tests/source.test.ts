// Where shown words stand in their Markdown.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { align, alignCode, alignInline, type Map16 } from '../src/source.ts';

/** The source under the shown words `quote`. */
function under(src: string, shown: string, map: Map16 | null, quote: string): string {
  assert.ok(map, 'it has a map');
  assert.equal(map.start.length, shown.length);
  const at = shown.indexOf(quote);
  return src.slice(map.start[at]!, map.end[at + quote.length - 1]!);
}

test('a backslash and an entity belong to their sign', () => {
  const src = String.raw`a \* b &amp; c &#x1F9FA; d`;
  const shown = 'a * b & c 🧺 d';
  const map = align(src, 0, src.length, shown);
  assert.equal(under(src, shown, map, '* b &'), String.raw`\* b &amp;`);
  assert.equal(under(src, shown, map, '🧺'), '&#x1F9FA;');
});

test('indents and marks of a quote after a line end are not shown', () => {
  const src = 'one  \r\n  > two';
  const shown = 'one\ntwo';
  assert.equal(under(src, shown, align(src, 0, src.length, shown), 'one\ntwo'), src);
  assert.equal(under(src, shown, align(src, 0, src.length, shown), 'two'), 'two');
});

test('code is itself, in backticks and in a fence', () => {
  const inline = '`` a\\*`b ``';
  assert.equal(under(inline, 'a\\*`b', alignInline(inline, 0, inline.length, 'a\\*`b'), '\\*'), '\\*');
  const fence = '```js\nlet a = "&amp;";\n```';
  const shown = 'let a = "&amp;";';
  assert.equal(under(fence, shown, alignCode(fence, 0, fence.length, shown), '&amp;'), '&amp;');
});

test('a text that does not fit its source has no map', () => {
  assert.equal(align('one two', 0, 7, 'one three'), null);
});
