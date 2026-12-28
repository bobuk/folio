// A field the person writes in. Every change is written down at once, and the field says so when
// it could not be: then the text is on the screen and nowhere else.
import { el } from './markdown.ts';
import { quoteOf, type Seen, type Target } from './queue.ts';
import { Gone, type Draft, type Storage } from './store.ts';
import { quote } from './threads.ts';
import { t } from './texts.ts';
import type { MessageKind, Selected } from './types.ts';
import { button } from './words.ts';

export const TEXT = 64 * 1024;

export type FieldKind = 'ask' | 'own' | 'reply';
export const fieldKey = (kind: FieldKind, at: string): string => `${kind}:${at}`;

export interface FieldActs {
  /** Makes an action of it; it is kept when this does not throw. */
  send: (f: Field) => Promise<void>;
  closed: (f: Field) => void;
  /** The person says that the own answer fits the decision as it is now. */
  confirm: (f: Field) => void;
}

export class Field {
  readonly root = el('div', 'field');
  readonly input = el('textarea');
  readonly key: string;
  readonly what: FieldKind;
  /** The block or the thread. */
  readonly at: string;
  kind: MessageKind;
  target: Target | undefined;
  seen: Seen | undefined;
  /** A reply: the words of the discussion it is about. */
  about: Selected | undefined;
  /** It is in the store. */
  private stored: boolean;
  private dirty = false;
  private saving: Promise<void> | null = null;
  private over = false;
  private blocked = false;
  private readonly doc: string;
  private readonly store: Storage;
  private readonly head = el('div');
  private readonly note = el('div');
  private readonly state = el('span', 'soft small');
  private readonly kinds = el('span', 'kinds');
  private readonly go: HTMLButtonElement;

  constructor(store: Storage, draft: Draft, stored: boolean, acts: FieldActs) {
    this.store = store;
    this.doc = draft.doc;
    this.key = draft.field;
    const colon = draft.field.indexOf(':');
    this.what = draft.field.slice(0, colon) as FieldKind;
    this.at = draft.field.slice(colon + 1);
    [this.kind, this.target, this.seen, this.about, this.stored] = [draft.kind, draft.target, draft.seen, draft.about, stored];
    this.root.dataset['field'] = this.key;
    this.input.value = draft.text;
    this.input.dataset['key'] = 'input';
    this.input.oninput = () => {
      this.ready();
      this.save();
    };
    for (const kind of ['question', 'instruction'] as const) {
      this.kinds.append(button(`kind-${kind}`, t(`kind_${kind}`), () => {
        this.turn(kind);
        if (this.input.value) this.save();
      }));
    }
    this.go = button('send', t(this.what === 'own' ? 'save' : 'send'), () => void this.send(acts), 'main');
    const drop = button('delete', t('delete'), () => void this.remove(acts), 'quiet');
    this.root.append(this.head, this.note, this.input,
      el('div', 'row', ...(this.what === 'own' ? [] : [this.kinds]), this.go, drop, this.state));
    this.confirm = () => acts.confirm(this);
    this.showKind();
    this.showTarget();
    this.ready();
  }

  private readonly confirm: () => void;

  /** A question or an instruction from now on. */
  turn(kind: MessageKind): void {
    this.kind = kind;
    this.showKind();
  }

  private showKind(): void {
    this.input.setAttribute('aria-label', t(this.what === 'own' ? 'own' : `kind_${this.kind}`));
    for (const b of this.kinds.children) {
      b.setAttribute('aria-pressed', String((b as HTMLElement).dataset['key'] === `kind-${this.kind}`));
    }
  }

  showTarget(): void {
    const { target, about } = this;
    const whole = about && el('div', 'row about', quote(about.text), button('drop-quote', t('drop_quote'), () => {
      this.about = undefined;
      this.showTarget();
      if (this.input.value) this.save();
    }, 'quiet'));
    this.head.replaceChildren(...(this.what === 'ask' && target
      ? [quote(quoteOf(target), target.selected ? undefined : target.part?.kind)] : whole ? [whole] : []));
  }

  private ready(): void {
    this.go.disabled = this.blocked || !this.input.value.trim();
  }

  /** Why it cannot go now: it stays until the person did something about it. */
  hold(why: 'draft_changed' | 'draft_words' | null): void {
    if (this.note.dataset['why'] === (why ?? '')) return;
    this.note.dataset['why'] = why ?? '';
    this.blocked = why !== null;
    const say = why ? [el('p', '', t(why))] : [];
    const act = why === 'draft_changed' ? [button('confirm', t('draft_changed_do'), this.confirm)] : [];
    this.note.className = why ? 'notice bad' : '';
    this.note.replaceChildren(...say, ...act);
    this.ready();
  }

  draft(): Draft {
    return {
      doc: this.doc, field: this.key, text: this.input.value, kind: this.kind,
      ...(this.target ? { target: this.target } : {}), ...(this.seen ? { seen: this.seen } : {}),
      ...(this.about ? { about: this.about } : {}),
    };
  }

  private failed(e: unknown): void {
    if (e instanceof Gone) return;
    this.state.dataset['state'] = 'failed';
    this.state.className = 'notice bad';
    this.state.textContent = t('storage');
  }

  save(): void {
    this.dirty = true;
    if (this.saving) return;
    delete this.state.dataset['state'];
    this.saving = (async () => {
      try {
        while (this.dirty && !this.over) {
          this.dirty = false;
          if (this.input.value) await this.store.saveDraft(this.draft());
          else if (this.stored) await this.store.dropDraft(this.doc, this.key);
          this.stored = this.input.value !== '';
        }
        this.state.className = 'soft small';
        this.state.dataset['state'] = 'kept';
        this.state.textContent = this.stored ? t('kept') : '';
      } catch (e) {
        this.dirty = true;
        this.failed(e);
      } finally {
        this.saving = null;
      }
    })();
  }

  /** What another tab wrote here; false when it is not there any more. */
  heard(draft: Draft | undefined): boolean {
    if (this.dirty || this.saving) return true;
    if (!draft) return !this.stored;
    this.stored = true;
    if (this.input.value !== draft.text) this.input.value = draft.text;
    if (JSON.stringify([draft.kind, draft.target, draft.seen, draft.about])
      !== JSON.stringify([this.kind, this.target, this.seen, this.about])) {
      [this.kind, this.target, this.seen, this.about] = [draft.kind, draft.target, draft.seen, draft.about];
      this.showKind();
      this.showTarget();
    }
    this.ready();
    return true;
  }

  private async send(acts: FieldActs): Promise<void> {
    if (new TextEncoder().encode(this.input.value.trim()).length > TEXT) {
      this.state.className = 'notice bad';
      this.state.textContent = t('too_long');
      return;
    }
    this.go.disabled = true;
    await this.end(acts, () => acts.send(this));
  }

  private remove(acts: FieldActs): Promise<void> {
    return this.end(acts, async () => {
      if (this.stored) await this.store.dropDraft(this.doc, this.key);
    });
  }

  /** The last thing done with it: no late write may bring the text back. */
  private async end(acts: FieldActs, f: () => Promise<void>): Promise<void> {
    this.over = true;
    await this.saving;
    try {
      await f();
      this.root.remove();
      acts.closed(this);
    } catch (e) {
      this.over = false;
      this.failed(e);
      this.ready();
    }
  }
}
