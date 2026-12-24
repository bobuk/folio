// Words in characters, and where they are in a text that changed. The cases are those of folio's
// own `Anchor::follow` (crates/folio-core/src/model/anchor.rs).
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { capture, charRange, follow, slice } from '../src/anchor.ts';

const words = (text: string, quote: string) => {
  const start = text.indexOf(quote);
  return capture(text, charRange(text, start, start + quote.length));
};

test('a range counts characters, not UTF-16 units', () => {
  const text = 'a🧺b李雷';
  assert.deepEqual(charRange(text, 3, 5), { start: 2, end: 4 });
  assert.equal(slice(text, { start: 1, end: 3 }), '🧺b');
});

test('words that moved are found by what is around them', () => {
  const text = 'One cat sleeps. Another cat eats the fish.';
  const w = words(text, 'cat eats');
  assert.deepEqual(follow(w, `First. ${text}`), { start: 31, end: 39 });
});

test('words with one side changed are found when only one place fits', () => {
  const text = 'Everybody brings one dish for the table, and nobody pays for the others.';
  assert.deepEqual(follow(words(text, 'one dish'), text.replace('for the table', 'and a cup, too')), { start: 17, end: 25 });
});

test('words that are gone have no place', () => {
  assert.equal(follow(words('Keep every note.', 'every'), 'Keep some notes.'), 'gone');
});

test('the same words elsewhere are not the words', () => {
  assert.equal(follow(words('The first list has salt in it, and it is long.', 'salt'), 'Another text. Here is salt as well, for other reasons.'), 'gone');
});

test('words that are there twice with nothing to tell them apart are ambiguous', () => {
  const w = words('go now', 'go');
  assert.equal(follow(w, 'x go y go z'), 'ambiguous');
});
