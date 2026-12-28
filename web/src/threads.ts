// The discussion of a block, as folio has it and with what is on its way.
import { el, markdown } from './markdown.ts';
import type { Action } from './queue.ts';
import { lang, t, type Key } from './texts.ts';
import type { Message, MessageKind, Snapshot, Thread } from './types.ts';
import { renew } from './renew.ts';
import { saying } from './pick.ts';
import { button } from './words.ts';

function whoWrote(author: string): string {
  return t(author === 'person' ? 'you' : author === 'daemon' ? 'daemon' : 'agent');
}

/** Words of a discussion, to be picked for a reply. */
function words(th: Thread, className: string, text: string, of?: string): HTMLElement {
  const e = el('div', className, ...markdown(text));
  saying(e, { block: th.anchor.block, thread: th.id, open: th.state === 'open', text, ...(of ? { of } : {}) });
  return e;
}

function instruction(th: Thread, m: Message): Node[] {
  const now = m.activations?.at(-1);
  if (!now) return [];
  const state = now.withdrawn ? 'withdrawn' : now.report?.outcome ?? 'open';
  const out: Node[] = [el('span', `badge sign${state === 'open' ? ' hot' : ''}`, t(`state_${state}` as Key))];
  if (now.report) out.push(words(th, 'report', now.report.text, m.id));
  return out;
}

function message(snap: Snapshot, th: Thread, m: Message): HTMLElement {
  const kind = m.kind ? ` · ${t(`kind_${m.kind}`)}` : '';
  // The words of several blocks, or of a message: the quote of the thread does not say them.
  const about = m.selected ? [quote(m.selected.text)] : [];
  const e = el('div', 'message', el('div', 'who', el('b', '', whoWrote(m.author)), kind), ...about,
    words(th, 'text', m.text, m.id), ...instruction(th, m));
  e.dataset['key'] = m.id;
  const work = snap.agent.working.find((w) => w.message === m.id);
  if (work) e.append(el('div', 'soft small', work.note ?? t('working')));
  else if (snap.pending.includes(m.id)) e.append(el('div', 'soft small', t('queued')));
  return e;
}

/** What the person wrote and folio has not confirmed. */
export function unsent(a: Action, text: string, kind: MessageKind): HTMLElement {
  const about = a.op.do === 'reply' && a.op.selected ? [quote(a.op.selected.text)] : [];
  const e = el('div', 'message unsent', el('div', 'who', el('b', '', t('you')), ` · ${t(`kind_${kind}`)}`), ...about, ...markdown(text));
  if (a.state !== 'applied') e.append(el('span', 'badge hot sign', t('not_sent')));
  e.dataset['key'] = 'unsent';
  return e;
}

export function quote(words: string, part?: string): HTMLElement {
  const where = part ? ` ${t(`part_${part}` as Key)}` : '';
  const e = el('p', 'quote', words ? `«${words}»${where}` : t('whole_block'));
  e.dataset['key'] = 'quote';
  return e;
}

/** One thread that stays on the page while its messages change: the field in it is not touched. */
export class ThreadView {
  readonly root = el('div', 'thread');
  readonly slot = el('div');
  private readonly said = el('div');
  private readonly foot = el('div');
  private drawn = '';

  constructor(id: string) {
    this.root.dataset['thread'] = id;
    this.root.append(this.said, this.slot, this.foot);
  }

  update(snap: Snapshot, th: Thread, queue: Action[], reply: (() => void) | null): void {
    const mine = queue.filter((a) => a.op.do === 'reply' && a.op.thread === th.id && a.state !== 'stuck');
    const messages = th.messages.map((m) => m.id);
    const agent = [snap.pending.filter((p) => messages.includes(p)), snap.agent.working.filter((w) => messages.includes(w.message))];
    const key = JSON.stringify([lang, th, mine.map((a) => [a.id, a.state]), agent, reply !== null]);
    if (key === this.drawn) return;
    this.drawn = key;
    this.root.classList.toggle('closed', th.state === 'closed');
    const suggestions = (th.suggestions ?? []).map((s) => el('div', 'message',
      el('div', 'who', el('b', '', t('suggestion')), ` · ${t(`suggestion_${s.status}` as Key)}`), words(th, 'text', s.text)));
    // A comment on more words than its place holds shows all of them with its first message.
    const whole = th.messages[0]?.selected !== undefined;
    // Words selected in a message stay selected when the agent answers under it.
    renew(this.said, [
      ...(whole ? [] : [quote(th.anchor.quote, th.anchor.part?.kind)]),
      ...(th.state === 'closed' ? [el('span', 'badge sign', t('closed'))] : []),
      ...th.messages.map((m) => message(snap, th, m)),
      ...suggestions,
      ...mine.map((a) => (a.op.do === 'reply' ? unsent(a, a.op.text, a.op.kind) : el('div')))]);
    this.foot.replaceChildren(...(reply ? [button('reply', t('reply'), reply, 'quiet')] : []));
  }
}
