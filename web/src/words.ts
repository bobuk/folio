// What a block says: its text, or its decision with the options, the answer and the reason. Each
// part knows what it shows, so that words can be picked in it.
import { el, markdown, plain } from './markdown.ts';
import { showing, type Shown } from './pick.ts';
import { answerOf, undelivered, type Action, type Target } from './queue.ts';
import { t } from './texts.ts';
import type { Block, Decision, Snapshot } from './types.ts';

export interface Acts {
  choose: (block: string, option: number) => void;
  /** Opens the field for an own answer. */
  own: (block: string) => void;
}

/** What a block is called in the reasons and the buttons. */
export function nameOf(block: Block | undefined, id: string): string {
  const words = block?.heading ?? (block?.content.kind === 'decision' ? block.content.question : null) ?? id;
  const line = words.split('\n')[0]!;
  return line.length > 60 ? `${line.slice(0, 57)}…` : line;
}

export function button(key: string, words: string, press: () => void, className = ''): HTMLButtonElement {
  const b = el('button', className, words);
  b.type = 'button';
  b.dataset['key'] = key;
  b.onclick = press;
  return b;
}

const badge = (words: string, how = ''): HTMLElement => el('span', `badge sign ${how}`, words);

/** Elements that show `seen`, by the part they are. */
export type Homes = Map<string, HTMLElement>;
export const partKey = (kind: string, option = ''): string => `${kind}/${option}`;

export function drawWords(snap: Snapshot, block: Block, queue: Action[], acts: Acts): { nodes: Node[]; homes: Homes } {
  const homes: Homes = new Map();
  const base = snap.versions[block.id] ?? '';
  const shown = (tag: 'div' | 'span', className: string, seen: string, nodes: Node[], part?: Target['part']): HTMLElement => {
    const e = el(tag, className, ...nodes);
    showing(e, { block: block.id, seen, base, ...(part ? { part } : {}) } satisfies Shown);
    homes.set(part ? partKey(part.kind, part.option?.id ?? part.option?.label) : partKey('text'), e);
    return e;
  };
  const nodes: Node[] = [];
  if (block.heading) {
    const h = el('h2', '', block.heading);
    h.tabIndex = -1;
    nodes.push(h);
  }
  if (block.rewrite) nodes.push(badge(t('rewrite'), 'hot'));
  if (block.content.kind === 'text') {
    nodes.push(shown('div', 'text', block.content.text, markdown(block.content.text)));
  } else {
    nodes.push(...drawDecision(snap, block, block.content, queue, acts, shown));
  }
  return { nodes, homes };
}

type Show = (tag: 'div' | 'span', className: string, seen: string, nodes: Node[], part?: Target['part']) => HTMLElement;

function drawDecision(snap: Snapshot, block: Block, d: Decision, queue: Action[], acts: Acts, shown: Show): Node[] {
  const now = answerOf(block, queue);
  const mine = undelivered(queue).some((a) => a.state !== 'stuck' && (a.op.do === 'pick' || a.op.do === 'own') && a.op.block === block.id);
  const nodes: Node[] = [];
  if (snap.readiness.waiting.includes(block.id) && !mine) {
    nodes.push(badge(d.waits ? `${t('waits')}: ${t(`waits_${d.waits}`)}` : t('waits'), 'hot'));
  }
  const by = now.by === 'person' ? t('chosen_by_you') : t('chosen_by_agent');
  const state = (): Node[] => [badge(by, 'mine'), ...(mine ? [badge(t('not_sent'), 'hot')] : [])];
  nodes.push(shown('div', 'question', d.question, markdown(d.question), { kind: 'question' }));
  const group = el('div', 'options');
  group.setAttribute('role', 'radiogroup');
  d.options.forEach((o, i) => {
    const chosen = now.own === null && now.chosen === i;
    const pick = button(`pick-${i}`, '', () => acts.choose(block.id, i), 'choose');
    pick.setAttribute('role', 'radio');
    pick.setAttribute('aria-checked', String(chosen));
    pick.setAttribute('aria-label', t('choose', { what: o.label }));
    pick.disabled = snap.done;
    const words = el('div', 'words',
      shown('span', 'label', o.label, [plain(o.label)], { kind: 'option_label', option: o }),
      shown('div', 'text', o.text, markdown(o.text), { kind: 'option_text', option: o }),
      el('div', 'sign', ...(d.recommended === i ? [badge(t('recommended'))] : []), ...(chosen ? state() : [])));
    const row = el('div', 'option', pick, words);
    row.dataset['key'] = `option-${i}`;
    group.append(row);
  });
  nodes.push(group);
  const own = el('div', 'own');
  own.dataset['key'] = 'own';
  if (now.own !== null) {
    own.append(badge(t('own')), ...state());
    // Words that folio has not got yet cannot be asked about.
    if (now.own === d.own) own.append(shown('div', 'text', now.own, markdown(now.own), { kind: 'own' }));
    else own.append(el('div', 'text', ...markdown(now.own)));
  }
  if (!snap.done) own.append(button('write-own', now.own === null ? t('own_more') : t('own_edit'), () => acts.own(block.id), 'quiet'));
  nodes.push(own);
  if (d.reason) {
    nodes.push(el('div', 'reason', badge(t('reason')), shown('div', 'text', d.reason, markdown(d.reason), { kind: 'reason' })));
  }
  return nodes;
}
