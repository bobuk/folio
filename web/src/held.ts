// What the person did and folio did not take: it says why, shows what they said, and waits.
import { el } from './markdown.ts';
import { wantsWords, wordsOf, type Action } from './queue.ts';
import { quote } from './threads.ts';
import { t, type Key } from './texts.ts';
import { button } from './words.ts';

export interface HeldActs {
  drop: (a: Action) => void;
  again: (a: Action) => void;
  /** The held own answer, said anew on the decision as it is now. */
  ownAgain: (a: Action) => void;
}

const saidIn = ({ op, said }: Action): string => said ?? ('text' in op ? op.text : '');

/** The words the question was about, as they were. */
function about(a: Action): Node[] {
  const { op } = a;
  if (op.do === 'reply' && op.selected) return [quote(op.selected.text)];
  if (op.do !== 'ask' && op.do !== 'ask_part') return [];
  return [quote(wordsOf(a), op.do === 'ask_part' && !op.selected ? op.words.part : undefined)];
}

/** `lost`: its block or thread is not in the document any more. */
export function heldCard(a: Action, acts: HeldActs, lost: boolean): HTMLElement {
  const { op, why } = a;
  const choice = op.do === 'pick' || op.do === 'own';
  const refused = why?.rule === 'refused' ? why.name || String(why.status) : '';
  const [say, how]: [string, Key | null] = lost ? [t('held_gone'), wantsWords(a) ? 'held_words_do' : null]
    : why?.rule === 'refused' ? [t('held_refused', { why: refused }), null]
      : choice ? [t('held_choice'), 'held_choice_do'] : [t('held_words'), 'held_words_do'];
  const row = el('div', 'row');
  if (!lost && why?.rule === 'refused') row.append(button('again', t('held_again'), () => acts.again(a)));
  else if (!lost && op.do === 'own') row.append(button('own-again', t('held_own_do'), () => acts.ownAgain(a)));
  row.append(button('drop', t('held_drop'), () => acts.drop(a), 'quiet'));
  const card = el('div', 'held', el('p', '', say), ...about(a), el('p', 'said', saidIn(a)), ...(how ? [el('p', 'small', t(how))] : []), row);
  card.dataset['held'] = op.do;
  card.setAttribute('role', 'status');
  return card;
}

/** Input whose block or thread is gone: to read, copy and drop. */
export function lostDraft(text: string, words: string, drop: () => void): HTMLElement {
  const card = el('div', 'held', el('p', '', t('lost_draft')), ...(words ? [quote(words)] : []),
    el('p', 'said', text), button('drop', t('delete'), drop, 'quiet'));
  card.dataset['held'] = 'draft';
  return card;
}
