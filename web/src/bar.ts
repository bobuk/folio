// The controls under the thumb: what holds the document, the next decision, and Done; while words
// are selected, what can be done with them. On a wide window the same stands beside the text.
import { el } from './markdown.ts';
import { finishing, mayFinish, quoteOf, undelivered, unresolved, type Action, type Target } from './queue.ts';
import { isReply, type Picked, type ReplyTarget } from './pick.ts';
import { t } from './texts.ts';
import type { MessageKind, Snapshot } from './types.ts';
import { button, nameOf } from './words.ts';

export interface BarActs {
  next: () => void;
  done: () => void;
  ask: (t: Target, kind: MessageKind) => void;
  /** A reply about words of its discussion. */
  reply: (t: ReplyTarget) => void;
  put: (t: Target) => void;
  copy: () => void;
  clear: () => void;
  dropDone: (a: Action) => void;
}

export interface BarState {
  snap: Snapshot | null;
  queue: Action[];
  up: boolean;
  selection: Picked;
  /** A question waits for other words. */
  waitsForWords: boolean;
}

/** Why folio does not take Done now, in its own order. */
function reasons(snap: Snapshot, queue: Action[]): string[] {
  const name = (id: string) => nameOf(snap.document.blocks.find((b) => b.id === id), id);
  const r = snap.readiness;
  const open = new Set(unresolved(snap, queue));
  const words = (id: string) => {
    const th = snap.document.threads.find((x) => x.id === id);
    return th?.messages.findLast((m) => m.author === 'person')?.text.slice(0, 60) ?? id;
  };
  return [
    ...(r.empty ? [t('holds_empty')] : []),
    ...r.waiting.filter((id) => open.has(id)).map((id) => t('holds_waiting', { what: name(id) })),
    ...r.rewriting.map((id) => t('holds_rewriting', { what: name(id) })),
    ...r.open_threads.map((id) => t('holds_thread', { what: words(id) })),
    ...(queue.some((a) => a.state === 'stuck' && a.op.do !== 'done') ? [t('holds_conflict')] : []),
  ];
}

export class Bar {
  readonly root = el('aside', 'bar');
  private readonly acts: BarActs;
  private drawn = '';

  constructor(acts: BarActs) {
    this.acts = acts;
    this.root.dataset['key'] = 'bar';
    // The press must not take the selection away before it is used.
    this.root.addEventListener('mousedown', (e) => e.preventDefault());
    new ResizeObserver(() => {
      document.documentElement.style.setProperty('--bar', `${this.root.offsetHeight}px`);
    }).observe(this.root);
  }

  update(s: BarState): void {
    const key = JSON.stringify([s.snap?.version, s.up, s.selection, s.waitsForWords, s.queue.map((a) => [a.id, a.state])]);
    if (key === this.drawn) return;
    this.drawn = key;
    const status = this.status(s);
    if (s.selection) this.root.replaceChildren(...status, ...this.forWords(s.selection, s.waitsForWords));
    else if (s.snap) this.root.replaceChildren(...status, ...this.forDocument(s.snap, s.queue, s.up));
    else this.root.replaceChildren(...status);
  }

  private status({ up, queue }: BarState): Node[] {
    const n = undelivered(queue).length;
    const said = [...(up ? [] : [t('offline')]), ...(n ? [t('undelivered', { n })] : [])];
    const e = el('p', 'why', said.join(' '));
    e.dataset['key'] = 'link';
    e.dataset['state'] = up ? 'online' : 'offline';
    e.dataset['waiting'] = String(n);
    e.setAttribute('role', 'status');
    e.hidden = said.length === 0;
    return [e];
  }

  private forWords(at: Target | ReplyTarget, put: boolean): Node[] {
    const { ask, reply, put: move, copy, clear } = this.acts;
    const buttons = el('div', 'buttons');
    const rest = el('div', 'buttons', button('copy', t('copy'), copy, 'quiet'), button('clear', t('clear'), clear, 'quiet'));
    if (isReply(at)) buttons.append(button('reply-words', t('reply'), () => reply(at), 'main full'));
    else {
      if (put) buttons.append(button('put', t('put_here'), () => move(at), 'main full'));
      buttons.append(button('ask', t('ask'), () => ask(at, 'question'), put ? '' : 'main'),
        button('instruct', t('instruct'), () => ask(at, 'instruction')));
    }
    const words = isReply(at) ? at.selected.text : quoteOf(at);
    const chosen = el('p', 'why', t('chosen_words', { quote: words.length > 80 ? `${words.slice(0, 77)}…` : words }));
    chosen.dataset['key'] = 'chosen';
    return [chosen, buttons, rest];
  }

  private forDocument(snap: Snapshot, queue: Action[], up: boolean): Node[] {
    const why = el('div', 'why');
    why.dataset['key'] = 'holds';
    const buttons = el('div', 'buttons');
    if (snap.done) {
      why.append(el('p', '', t('done_state')));
      why.dataset['state'] = 'done';
      return [why];
    }
    const refused = queue.find((a) => a.op.do === 'done' && a.state === 'stuck');
    const all = reasons(snap, queue);
    if (finishing(queue)) {
      why.append(el('p', '', t(up ? 'finishing' : 'finishing_offline')));
      why.dataset['state'] = 'finishing';
    } else if (all.length > 0) {
      why.append(el('span', '', `${t('holds')} `), el('ul', '', ...all.map((r) => el('li', '', r))));
      why.dataset['state'] = 'holds';
    } else {
      why.append(t('ready'));
      why.dataset['state'] = 'ready';
    }
    const held: Node[] = [];
    if (refused) {
      const { why: reason } = refused;
      const say = reason?.rule === 'changed' ? t('held_done_changed')
        : reason?.rule === 'refused' ? t('held_refused', { why: reason.name || String(reason.status) }) : t('held_done_ready');
      const card = el('div', 'held', el('p', '', say), button('drop', t('hide'), () => this.acts.dropDone(refused), 'quiet'));
      card.dataset['held'] = 'done';
      held.push(card);
    }
    const n = unresolved(snap, queue).length;
    const next = button('next', n ? t('next', { n }) : t('next_none'), this.acts.next);
    next.disabled = n === 0;
    const finish = button('done', t('done'), this.acts.done, 'main');
    finish.disabled = !mayFinish(snap, queue);
    buttons.append(next, finish);
    return [why, ...held, buttons];
  }
}
