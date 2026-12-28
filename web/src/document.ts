// A document on the screen. All it shows comes from the store, so every tab, a reload and a
// return with no connection show the same: the last snapshot, the input and what is on its way.
import { Bar } from './bar.ts';
import { BlockView, isHeld, type BlockActs } from './block.ts';
import { Field, fieldKey, type FieldActs, type FieldKind } from './field.ts';
import { heldCard, lostDraft } from './held.ts';
import { el, markdown } from './markdown.ts';
import { isReply, picked, type Picked, type ReplyTarget } from './pick.ts';
import * as q from './queue.ts';
import type { All, Draft, Storage } from './store.ts';
import type { Sync } from './sync.ts';
import { t } from './texts.ts';
import type { MessageKind, Snapshot, Thread } from './types.ts';
import { button } from './words.ts';

/** How long the page stands still before its place is written down. */
const STILL = 150;

export class DocumentView {
  readonly root = el('div', 'page document');
  readonly doc: string;
  private readonly store: Storage;
  private readonly sync: () => Sync | undefined;
  private readonly page = el('main', 'reading');
  private readonly head = el('div');
  private readonly notice = el('div');
  private readonly top = el('div');
  private readonly body = el('div');
  private readonly lost = el('div');
  private readonly bar: Bar;
  private readonly blocks = new Map<string, BlockView>();
  private readonly fields = new Map<string, Field>();
  private readonly off = new AbortController();
  private all: All | null = null;
  /** What this browser could not keep. */
  private unkept: Snapshot | null = null;
  private selection: Picked = null;
  /** The decision the person was taken to last. */
  private at: string | null = null;
  private restored = false;
  private reading: Promise<void> | null = null;
  private once = false;
  private still: ReturnType<typeof setTimeout> | undefined;

  constructor(store: Storage, sync: () => Sync | undefined, doc: string, home: () => void) {
    [this.store, this.sync, this.doc] = [store, sync, doc];
    this.bar = new Bar({
      next: () => this.next(),
      done: () => this.change((queue, snap) => q.finish(snap, queue, doc)),
      ask: (target, kind) => this.askAbout(target, kind),
      put: (target) => void this.put(target),
      reply: (target) => this.replyAbout(target),
      copy: () => void this.copy(),
      clear: () => this.clear(),
      dropDone: (a) => this.drop(a),
    });
    this.page.append(button('home', `‹ ${t('back')}`, home, 'quiet'), this.notice, this.head, this.top, this.body, this.lost);
    this.root.append(this.page, this.bar.root);
    const { signal } = this.off;
    document.addEventListener('selectionchange', () => this.selected(), { signal });
    addEventListener('scroll', () => this.scrolled(), { signal, passive: true });
    document.addEventListener('visibilitychange', () => this.keepPlace(), { signal });
  }

  close(): void {
    this.off.abort();
    clearTimeout(this.still);
    CSS.highlights?.clear();
    this.root.remove();
  }

  private get snap(): Snapshot | null {
    return this.unkept ?? this.all?.kept.snapshot ?? null;
  }

  /** The version on the screen. */
  get version(): string | undefined {
    return this.snap?.version;
  }

  private get queue(): q.Action[] {
    return this.all?.queue ?? [];
  }

  show(snap: Snapshot): void {
    this.unkept = snap;
    this.draw();
  }

  /** Reads the store again and shows what is new; calls that come meanwhile are one. */
  refresh(): Promise<void> {
    this.once = true;
    this.reading ??= (async () => {
      try {
        while (this.once && !this.off.signal.aborted) {
          this.once = false;
          const all = await this.store.all(this.doc);
          if (!all || this.off.signal.aborted) return;
          this.all = all;
          if (this.unkept?.version === all.kept.snapshot?.version) this.unkept = null;
          this.draw();
        }
      } finally {
        this.reading = null;
      }
    })();
    return this.reading;
  }

  failed(): void {
    const e = el('p', 'notice bad', t('storage'));
    e.dataset['key'] = 'storage';
    this.notice.replaceChildren(e);
  }

  private async guard(f: () => Promise<unknown>): Promise<boolean> {
    try {
      await f();
      this.notice.replaceChildren();
      return true;
    } catch {
      this.failed();
      return false;
    }
  }

  /** What the person did: on the disk first, then on its way. */
  private async act(f: (queue: q.Action[]) => q.Change | null, draft?: string): Promise<void> {
    await this.store.change(this.doc, (queue) => {
      const change = f(queue);
      return change && q.reopened(queue, change);
    }, draft);
    this.sync()?.deliver(this.doc);
  }

  /** A held action is given up: what waited behind it goes on. */
  private drop(a: q.Action): void {
    void this.guard(async () => {
      await this.store.discard(a);
      this.sync()?.deliver(this.doc);
    });
  }

  private change(f: (queue: q.Action[], snap: Snapshot) => q.Change | null): void {
    const { snap } = this;
    if (snap) void this.guard(() => this.act((queue) => f(queue, snap)));
  }

  private readonly acts: BlockActs = {
    choose: (block, option) => this.change((queue, snap) =>
      q.choose(snap, queue, { do: 'pick', block, option, base: snap.versions[block]! }, this.doc)),
    own: (block) => this.open('own', block, 'question'),
    ask: (block) => this.open('ask', block, 'question', { block }),
    reply: (thread) => this.open('reply', thread, 'question'),
    drop: (a) => this.drop(a),
    again: (a) => this.change((queue) => (queue.some((x) => x.id === a.id) ? { drop: [], put: q.again(a) } : null)),
    ownAgain: (a) => this.ownAgain(a),
  };

  /** The held own answer once more: the person has the decision of now before them. */
  private ownAgain(a: q.Action): void {
    if (a.op.do !== 'own') return;
    const { block, text } = a.op;
    this.change((queue, snap) => q.choose(snap, queue, { do: 'own', block, text, base: snap.versions[block]! }, this.doc));
  }

  // ---- drawing

  private draw(): void {
    const { snap, all } = this;
    if (!all) return;
    const hold = this.hold();
    if (!snap) {
      this.top.replaceChildren(el('p', 'notice', t(this.sync()?.up ? 'loading' : 'never_loaded')));
      this.drawBar();
      return;
    }
    this.drawTop(snap);
    const seen = new Set(snap.document.blocks.map((b) => b.id));
    for (const [id, view] of this.blocks) {
      if (seen.has(id)) continue;
      view.root.remove();
      this.blocks.delete(id);
    }
    const threads = new Map<string, Thread[]>();
    for (const th of snap.document.threads) threads.set(th.anchor.block, [...(threads.get(th.anchor.block) ?? []), th]);
    snap.document.blocks.forEach((b, i) => {
      let view = this.blocks.get(b.id);
      if (!view) {
        view = new BlockView(b.id);
        this.blocks.set(b.id, view);
      }
      view.update(snap, b, threads.get(b.id) ?? [], this.queue, this.acts);
      if (this.body.children[i] !== view.root) this.body.insertBefore(view.root, this.body.children[i] ?? null);
    });
    this.drawFields(snap, all.drafts);
    this.drawLost(snap, all.drafts, threads);
    this.reselect(snap);
    this.mark(threads);
    this.drawBar();
    if (this.restored) hold();
    else this.restore();
  }

  private drawTop(snap: Snapshot): void {
    const key = JSON.stringify([snap.title, snap.document.tldr, snap.document.preamble]);
    if (this.head.dataset['drawn'] === key) return;
    this.head.dataset['drawn'] = key;
    const { tldr, preamble } = snap.document;
    document.title = snap.title ?? t('untitled');
    this.head.replaceChildren(el('h1', '', snap.title ?? t('untitled')));
    const lines = ([['decided', tldr.decided], ['from_you', tldr.from_you], ['risk', tldr.risk]] as const).filter(([, words]) => words);
    const box = el('div', 'tldr', ...lines.map(([name, words]) => el('p', '', el('strong', '', `${t(name)} `), words!)));
    box.dataset['key'] = 'tldr';
    this.top.replaceChildren(...(lines.length ? [box] : []), ...(preamble ? markdown(preamble) : []));
  }

  private drawFields(snap: Snapshot, drafts: Draft[]): void {
    for (const d of drafts) if (!this.fields.has(d.field) && d.text) this.make(d, true);
    for (const f of this.fields.values()) {
      if (!f.heard(drafts.find((d) => d.field === f.key))) {
        f.root.remove();
        this.fields.delete(f.key);
        continue;
      }
      const slot = this.slotOf(f, snap);
      if (!slot) {
        f.root.remove();
        continue;
      }
      if (f.root.parentElement !== slot) slot.append(f.root);
      const block = snap.document.blocks.find((b) => b.id === f.at);
      if (f.what === 'own' && f.seen && block) {
        const now = q.see(block, this.queue);
        f.hold(now.words === f.seen.words && now.answer === f.seen.answer ? null : 'draft_changed');
      }
      if (f.what === 'ask' && f.target) {
        const target = q.retarget(f.target, snap);
        f.hold(target ? null : 'draft_words');
        if (target && target !== f.target) {
          f.target = target;
          if (f.input.value) f.save();
        }
      }
    }
  }

  private slotOf(f: Field, snap: Snapshot): HTMLElement | null {
    if (snap.done) return null;
    if (f.what !== 'reply') return this.blocks.get(f.at)?.slot ?? null;
    const thread = snap.document.threads.find((th) => th.id === f.at && th.state === 'open');
    return thread ? this.blocks.get(thread.anchor.block)?.threads.get(f.at)?.slot ?? null : null;
  }

  /** What has no place in the document any more: discussions, held actions and input. */
  private drawLost(snap: Snapshot, drafts: Draft[], threads: Map<string, Thread[]>): void {
    const known = new Set(snap.document.threads.map((th) => th.id));
    const held = this.queue.filter((a) => isHeld(a) && (('block' in a.op && !this.blocks.has(a.op.block))
      || (a.op.do === 'reply' && !known.has(a.op.thread))));
    const input = drafts.filter((d) => d.text && !this.fields.get(d.field)?.root.isConnected);
    const loose = [...threads].filter(([block]) => !this.blocks.has(block)).flatMap(([, all]) => all);
    const cards = [
      ...held.map((a) => heldCard(a, this.acts, true)),
      ...input.map((d) => lostDraft(d.text, d.about?.text ?? (d.target ? q.quoteOf(d.target) : ''), () => void this.guard(async () => {
        await this.store.dropDraft(this.doc, d.field);
        this.fields.delete(d.field);
      }))),
      ...(loose.length ? [el('h2', '', t('more_blocks'))] : []),
      ...loose.map((th) => {
        const e = el('div', 'thread', el('p', 'quote', `«${th.anchor.quote}»`), ...th.messages.flatMap((m) => markdown(m.text)));
        e.dataset['thread'] = th.id;
        return e;
      }),
    ];
    this.lost.replaceChildren(...cards);
  }

  private mark(threads: Map<string, Thread[]>): void {
    if (!globalThis.CSS?.highlights) return;
    const quotes = [...this.blocks].flatMap(([id, view]) => view.quotes(threads.get(id) ?? []));
    CSS.highlights.set('folio-quote', new Highlight(...quotes));
    const open = [...this.fields.values()].filter((f) => f.what === 'ask' && f.target?.range && f.root.isConnected);
    const words = open.flatMap((f) => this.blocks.get(f.at)?.picked(f.target!.part, f.target!.range!) ?? []);
    CSS.highlights.set('folio-picked', new Highlight(...words));
  }

  drawBar(): void {
    this.bar.update({
      snap: this.snap, queue: this.queue, up: this.sync()?.up ?? false,
      selection: this.snap?.done ? null : this.selection, waitsForWords: this.homeless() !== null,
    });
  }

  // ---- the fields

  private make(d: Draft, stored: boolean): Field {
    const acts: FieldActs = {
      send: (f) => this.send(f),
      closed: (f) => {
        this.fields.delete(f.key);
        this.draw();
      },
      confirm: (f) => {
        const block = this.snap?.document.blocks.find((b) => b.id === f.at);
        if (block) f.seen = q.see(block, this.queue);
        f.hold(null);
        f.save();
      },
    };
    const f = new Field(this.store, d, stored, acts);
    this.fields.set(f.key, f);
    return f;
  }

  private open(what: FieldKind, at: string, kind: MessageKind, target?: q.Target): Field | null {
    const { snap } = this;
    if (!snap) return null;
    const key = fieldKey(what, at);
    let f = this.fields.get(key);
    if (!f) {
      const block = snap.document.blocks.find((b) => b.id === at);
      const seen = what === 'own' && block ? q.see(block, this.queue) : undefined;
      const now = what === 'own' && block ? q.answerOf(block, this.queue).own ?? '' : '';
      f = this.make({ doc: this.doc, field: key, text: now, kind, ...(target ? { target } : {}), ...(seen ? { seen } : {}) }, false);
    }
    this.draw();
    f.input.focus({ preventScroll: true });
    f.root.scrollIntoView({ block: 'nearest' });
    return f;
  }

  private askAbout(target: q.Target, kind: MessageKind): void {
    const had = this.fields.get(fieldKey('ask', target.block));
    if (had) {
      // What is typed there goes on about the words picked now.
      had.target = target;
      had.turn(kind);
      if (had.input.value) had.save();
    }
    this.clear();
    const f = this.open('ask', target.block, kind, target);
    f?.showTarget();
    f?.hold(null);
  }

  /** What is typed in the reply goes on about the words picked now. */
  private replyAbout({ thread, selected }: ReplyTarget): void {
    this.clear();
    const f = this.open('reply', thread, 'question');
    if (!f) return;
    f.about = selected;
    f.showTarget();
    if (f.input.value) f.save();
  }

  private async copy(): Promise<void> {
    const words = document.getSelection()?.toString();
    if (words) await navigator.clipboard?.writeText(words).catch(() => {});
  }

  private async send(f: Field): Promise<void> {
    const text = f.input.value.trim();
    const snap = this.snap!;
    await this.act((queue) => {
      if (f.what === 'own') return q.choose(snap, queue, { do: 'own', block: f.at, text, base: snap.versions[f.at]! }, this.doc);
      if (f.what === 'ask') return { drop: [], put: q.ask(f.target!, text, f.kind, this.doc) };
      const about = f.about ? { selected: f.about } : {};
      return { drop: [], put: { doc: this.doc, id: crypto.randomUUID(), op: { do: 'reply', thread: f.at, text, kind: f.kind, ...about }, state: 'new' } };
    }, f.key);
  }

  /** A question of the person that needs other words. */
  private homeless(): q.Action | Draft | null {
    const { snap, all } = this;
    if (!snap || !all) return null;
    return this.queue.find(q.wantsWords)
      ?? all.drafts.find((d) => d.text && d.field.startsWith('ask:') && d.target && !q.retarget(d.target, snap)) ?? null;
  }

  private async put(target: q.Target): Promise<void> {
    const what = this.homeless();
    if (!what) return;
    this.clear();
    if ('op' in what) {
      this.change((queue) => (queue.some((a) => a.id === what.id && a.state === 'stuck') ? { drop: [], put: q.reaim(what, target) } : null));
      return;
    }
    const key = fieldKey('ask', target.block);
    const there = key === what.field ? '' : this.fields.get(key)?.input.value ?? '';
    const moved: Draft = { ...what, field: key, target, text: there ? `${there}\n${what.text}` : what.text };
    await this.guard(async () => {
      await this.store.saveDraft(moved);
      if (key !== what.field) await this.store.dropDraft(this.doc, what.field);
      for (const k of [key, what.field]) {
        this.fields.get(k)?.root.remove();
        this.fields.delete(k);
      }
      await this.refresh();
    });
  }

  // ---- the selection

  private selected(): void {
    const sel = document.getSelection();
    const next = picked(sel, this.page);
    if (JSON.stringify(next) === JSON.stringify(this.selection)) return;
    this.selection = next;
    this.drawBar();
  }

  private clear(): void {
    this.selection = null;
    document.getSelection()?.removeAllRanges();
    this.drawBar();
  }

  /** The words changed under the selection: only a certain place of them is still picked. */
  private reselect(snap: Snapshot): void {
    const { selection } = this;
    if (!selection) return;
    if (isReply(selection) || selection.selected) {
      if (document.getSelection()?.isCollapsed !== false) this.selection = null;
      return;
    }
    const now = q.retarget(selection, snap);
    this.selection = now;
    // Words drawn anew took the selection with them.
    const sel = document.getSelection();
    if (!now?.range || !sel?.isCollapsed) return;
    const [range] = this.blocks.get(selection.block)?.picked(now.part, now.range) ?? [];
    if (range) sel.addRange(range);
    else this.selection = null;
  }

  // ---- where the person is

  /**
   * Keeps what the person looks at where it is, whatever changes above it: the field they write
   * in, the words they select, or the first line on the screen that is there afterwards too.
   */
  private hold(): () => void {
    const writing = document.activeElement;
    const sel = document.getSelection();
    const from = sel && !sel.isCollapsed && this.page.contains(sel.anchorNode) ? sel.anchorNode?.parentElement : null;
    const lines = [
      ...(writing instanceof HTMLTextAreaElement && this.root.contains(writing) ? [writing] : []),
      ...(from ? [from] : []), ...this.visible(),
    ];
    const was = lines.map((e) => ({
      e, top: e.getBoundingClientRect().top, block: e.closest<HTMLElement>('.block')?.dataset['block'] ?? '', words: e.textContent,
    }));
    return () => {
      for (const { e, top, block, words } of was) {
        // A changed block is drawn anew: the same words in it are the same line.
        const now = e.isConnected ? e
          : [...this.blocks.get(block)?.root.querySelectorAll<HTMLElement>(e.tagName) ?? []].find((x) => x.textContent === words);
        if (!now) continue;
        const moved = now.getBoundingClientRect().top - top;
        if (Math.abs(moved) >= 1) scrollBy(0, moved);
        return;
      }
    };
  }

  /** The lines on the screen from its top down; then those that begin above it. */
  private visible(): HTMLElement[] {
    const on: HTMLElement[] = [];
    const above: HTMLElement[] = [];
    const roots = [this.head, this.top, ...[...this.blocks.values()].map((b) => b.root)];
    for (const root of roots) {
      const { top, bottom } = root.getBoundingClientRect();
      if (bottom <= 0 || top >= innerHeight) continue;
      for (const e of root.querySelectorAll<HTMLElement>('h1, h2, h3, p, li, tr, pre, .field')) {
        const at = e.getBoundingClientRect();
        if (at.bottom > 0 && at.top < innerHeight) (at.top >= 0 ? on : above).push(e);
      }
      (top >= 0 ? on : above).push(root);
    }
    return [...on, ...above.reverse()];
  }

  private scrolled(): void {
    clearTimeout(this.still);
    this.still = setTimeout(() => this.keepPlace(), STILL);
  }

  private keepPlace(): void {
    if (!this.restored) return;
    const first = [...this.blocks].find(([, b]) => b.root.getBoundingClientRect().bottom > 0);
    const past = first ? -first[1].root.getBoundingClientRect().top : scrollY;
    this.store.savePlace({ doc: this.doc, block: first?.[0] ?? '', past }).catch(() => {});
  }

  private restore(): void {
    this.restored = true;
    const place = this.all?.place;
    const root = place && this.blocks.get(place.block)?.root;
    if (place && (root || !place.block)) scrollTo(0, (root ? root.getBoundingClientRect().top + scrollY : 0) + place.past);
  }

  private next(): void {
    const { snap } = this;
    if (!snap) return;
    const visible = (e: HTMLElement) => e.getBoundingClientRect().bottom > 0 && e.getBoundingClientRect().top < innerHeight;
    const at = this.at ? this.blocks.get(this.at)?.root : undefined;
    const above = [...this.blocks].findLast(([, b]) => b.root.getBoundingClientRect().top < 0)?.[0] ?? null;
    const from = at && visible(at) ? this.at : above;
    const to = q.nextOf(q.unresolved(snap, this.queue), snap.document.blocks.map((b) => b.id), from);
    const view = to === null ? undefined : this.blocks.get(to);
    if (!view) return;
    this.at = to;
    view.root.scrollIntoView({ block: 'start' });
    view.focus();
  }
}
