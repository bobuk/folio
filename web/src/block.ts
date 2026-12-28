// One block on the page: its words, what is held of it, its fields and its discussion. An update
// changes only what is different, so a field, a selection and the reading place live on.
import { slice } from './anchor.ts';
import { heldCard, type HeldActs } from './held.ts';
import { el } from './markdown.ts';
import { place, seenIn, showsAs } from './pick.ts';
import { isChoice, wordsOf, type Action } from './queue.ts';
import { quote, ThreadView, unsent } from './threads.ts';
import { t } from './texts.ts';
import type { Block, Snapshot, Thread } from './types.ts';
import { button, drawWords, partKey, type Acts, type Homes } from './words.ts';

export interface BlockActs extends Acts, HeldActs {
  ask: (block: string) => void;
  reply: (thread: string) => void;
}

export const isHeld = (a: Action): boolean => a.state === 'stuck' && a.op.do !== 'done';

export class BlockView {
  readonly root = el('section', 'block');
  /** Where the fields about this block are. */
  readonly slot = el('div');
  readonly threads = new Map<string, ThreadView>();
  private readonly words = el('div');
  private readonly held = el('div');
  private readonly talk = el('div', 'threads');
  private readonly mine = el('div');
  private readonly foot = el('div');
  private homes: Homes = new Map();
  private drawn = '';
  private drawnHeld = '';
  private drawnMine = '';

  constructor(id: string) {
    this.root.dataset['block'] = id;
    this.root.append(this.words, this.held, this.slot, this.talk, this.mine, this.foot);
  }

  /** Puts the keyboard here with no jump of the page. */
  focus(): void {
    const at = this.words.querySelector<HTMLElement>('h2') ?? this.root;
    if (at === this.root) this.root.tabIndex = -1;
    at.focus({ preventScroll: true });
  }

  update(snap: Snapshot, block: Block, threads: Thread[], queue: Action[], acts: BlockActs): void {
    const own = queue.filter((a) => 'block' in a.op && a.op.block === block.id);
    const waits = snap.readiness.waiting.includes(block.id);
    const key = JSON.stringify([block, snap.versions[block.id], waits, snap.done, own.filter((a) => isChoice(a.op)).map((a) => [a.id, a.state])]);
    if (key !== this.drawn) {
      this.drawn = key;
      const { nodes, homes } = drawWords(snap, block, queue, acts);
      if (!this.stays(nodes, homes)) {
        this.words.replaceChildren(...nodes);
        this.homes = homes;
      }
      this.root.classList.toggle('decision', block.content.kind === 'decision');
      this.foot.replaceChildren(...(snap.done ? [] : [button('ask-block', t('ask_block'), () => acts.ask(block.id), 'quiet')]));
    }
    this.root.classList.toggle('waits', waits);
    const held = own.filter(isHeld);
    const keyHeld = JSON.stringify(held.map((a) => [a.id, a.why]));
    if (keyHeld !== this.drawnHeld) {
      this.drawnHeld = keyHeld;
      this.held.replaceChildren(...held.map((a) => heldCard(a, acts, false)));
    }
    this.updateThreads(snap, threads, queue, acts);
    const asked = own.filter((a) => a.state !== 'stuck' && (a.op.do === 'ask' || a.op.do === 'ask_part'));
    const keyMine = JSON.stringify(asked.map((a) => [a.id, a.state]));
    if (keyMine !== this.drawnMine) {
      this.drawnMine = keyMine;
      this.mine.replaceChildren(...asked.map((a) => {
        const op = a.op as { text: string; kind: 'question' | 'instruction'; words?: { part: string }; selected?: object };
        return el('div', 'thread', quote(wordsOf(a), op.selected ? undefined : op.words?.part), unsent(a, op.text, op.kind));
      }));
    }
  }

  /** The words on the page are these already: they stay, with a selection that is made in them. */
  private stays(nodes: Node[], homes: Homes): boolean {
    const now = [...this.words.childNodes];
    if (now.length === 0 || now.length !== nodes.length || !now.every((n, i) => n.isEqualNode(nodes[i]!))) return false;
    if (homes.size !== this.homes.size) return false;
    const pairs: [HTMLElement, HTMLElement][] = [];
    for (const [i, part] of [...this.homes.values()].entries()) pairs.push([part, [...homes.values()][i]!]);
    if (pairs.some(([old, fresh]) => seenIn(old) !== seenIn(fresh))) return false;
    // An option may have got its id, and the block another version.
    const kept = [...this.homes.values()];
    this.homes = new Map([...homes.keys()].map((k, i) => [k, kept[i]!]));
    for (const [old, fresh] of pairs) showsAs(old, fresh);
    return true;
  }

  private updateThreads(snap: Snapshot, threads: Thread[], queue: Action[], acts: BlockActs): void {
    for (const [id, view] of this.threads) {
      if (threads.some((th) => th.id === id)) continue;
      view.root.remove();
      this.threads.delete(id);
    }
    threads.forEach((th, i) => {
      let view = this.threads.get(th.id);
      if (!view) {
        view = new ThreadView(th.id);
        this.threads.set(th.id, view);
      }
      const open = !snap.done && th.state === 'open';
      view.update(snap, th, queue, open ? () => acts.reply(th.id) : null);
      for (const old of view.root.querySelectorAll(':scope > .held')) old.remove();
      const held = queue.filter((a) => isHeld(a) && a.op.do === 'reply' && a.op.thread === th.id);
      view.slot.before(...held.map((a) => heldCard(a, acts, false)));
      if (this.talk.children[i] !== view.root) this.talk.insertBefore(view.root, this.talk.children[i] ?? null);
    });
  }

  /** The places of the quotes of `threads` in the words. */
  quotes(threads: Thread[]): Range[] {
    return threads.flatMap(({ anchor, state }) => {
      if (state === 'closed' || !anchor.quote) return [];
      const home = this.homes.get(anchor.part ? partKey(anchor.part.kind, anchor.part.option) : partKey('text'));
      return this.range(home, anchor, anchor.quote);
    });
  }

  /** The place of picked words. */
  picked(part: { kind: string; option?: { id?: string; label: string } } | undefined, range: { start: number; end: number }): Range[] {
    return this.range(this.homes.get(part ? partKey(part.kind, part.option?.id ?? part.option?.label) : partKey('text')), range);
  }

  private range(home: HTMLElement | undefined, at: { start: number; end: number }, quoted?: string): Range[] {
    if (!home) return [];
    // The offsets may be of another time: words that are elsewhere now get no mark.
    if (quoted !== undefined && slice(seenIn(home), at) !== quoted) return [];
    const range = place(home, at);
    return range ? [range] : [];
  }
}
