// The page: which computers this browser knows, the list of the documents they opened to it, and
// one document. The address after `#` is the document's id for devices, which says nothing.
import { DocumentView } from './document.ts';
import { keepPage } from './keep.ts';
import { el } from './markdown.ts';
import { pairingForm } from './pairing.ts';
import { Storage, type Computer, type Kept, type News } from './store.ts';
import { Sync } from './sync.ts';
import { lang, t } from './texts.ts';
import { button } from './words.ts';

/** How long a document that was just let in may take to come, in milliseconds. */
const ENTERING = 60_000;

class App {
  private readonly root: HTMLElement;
  private readonly store: Storage;
  private readonly syncs = new Map<string, Sync>();
  private documents: Kept[] = [];
  private view: DocumentView | null = null;
  /** The access to the document that was on the screen went. */
  private gone = false;
  private listing = 0;

  constructor(root: HTMLElement, store: Storage) {
    [this.root, this.store] = [root, store];
    store.onNews = (news) => void this.hear(news);
    addEventListener('hashchange', () => {
      this.gone = false;
      void this.route();
    });
  }

  async start(): Promise<void> {
    await this.connect();
    await this.route();
  }

  /** A connection for each computer, where it is now, and for none that is not there any more. */
  private async connect(): Promise<Computer[]> {
    const computers = await this.store.computers();
    for (const [id, sync] of this.syncs) {
      if (computers.some((c) => c.id === id && c.relay === sync.link.computer.relay)) continue;
      sync.close();
      this.syncs.delete(id);
    }
    for (const c of computers) {
      if (this.syncs.has(c.id)) continue;
      const sync = new Sync(this.store, c, {
        link: () => this.view?.drawBar(),
        unkept: (snap) => {
          if (this.view?.doc === snap.id) this.view.show(snap);
        },
        failed: () => this.view?.failed(),
      });
      this.syncs.set(c.id, sync);
      // The document on the screen goes on over the new connection.
      if (this.view && this.syncOf(this.view.doc) === sync) {
        sync.watch(this.view.doc, this.view.version);
        this.view.drawBar();
      }
    }
    return computers;
  }

  private async hear(news: News): Promise<void> {
    if ('doc' in news) {
      if (this.view?.doc === news.doc) await this.view.refresh();
    } else if ('gone' in news) {
      if (this.view?.doc !== news.gone) return;
      this.leave();
      this.gone = true;
      history.replaceState(null, '', '#');
      await this.route();
    } else {
      await this.connect();
      if (!this.view) await this.route();
    }
  }

  private leave(): void {
    this.view?.close();
    this.view = null;
    for (const s of this.syncs.values()) s.watch(null);
  }

  private syncOf(doc: string): Sync | undefined {
    const computer = this.documents.find((d) => d.id === doc)?.computer;
    return computer === undefined ? undefined : this.syncs.get(computer);
  }

  private async route(): Promise<void> {
    const turn = ++this.listing;
    const doc = location.hash.slice(1);
    const documents = await this.store.documents();
    if (turn !== this.listing) return;
    this.documents = documents;
    if (this.view && this.view.doc === doc) return;
    this.leave();
    const kept = documents.find((d) => d.id === doc);
    if (!kept) {
      await this.list(turn);
      return;
    }
    const view = new DocumentView(this.store, () => this.syncOf(doc), doc, () => {
      location.hash = '';
    });
    this.view = view;
    this.root.replaceChildren(view.root);
    await view.refresh();
    if (this.view === view) this.syncOf(doc)?.watch(doc, kept.snapshot?.version);
  }

  /** The documents, and the form for one more; with no computer only the form. */
  private async list(turn: number): Promise<void> {
    const waiting = await this.store.waiting();
    if (turn !== this.listing) return;
    document.title = 'folio';
    const page = el('main', 'page simple stack');
    if (this.gone) {
      const notice = el('p', 'notice bad', t('gone'));
      notice.dataset['key'] = 'gone';
      page.append(notice);
    }
    const form = this.form ??= pairingForm(this.store, (c) => this.entered(c));
    if (this.syncs.size === 0) {
      page.append(el('h1', '', t('pair_title')), form);
    } else {
      const list = el('ul', 'list', ...this.documents.map((d) => {
        const n = waiting.get(d.id);
        const about = [...(d.done ? [t('done_state')] : []), ...(d.unreadable ? [t('unreadable')] : []), ...(n ? [t('undelivered', { n })] : [])];
        const open = button(`open-${d.id}`, '', () => {
          location.hash = d.id;
        });
        open.append(el('strong', '', d.title ?? t('untitled')), el('span', 'soft small', about.join(' · ')));
        open.dataset['document'] = d.id;
        return el('li', '', open);
      }));
      list.dataset['key'] = 'documents';
      page.append(el('h1', '', t('documents')), ...(this.documents.length ? [list] : [el('p', '', t('no_documents'))]),
        el('h2', '', t('pair_more')), form);
    }
    page.append(el('p', 'soft small', t('copy_note')));
    // The form stays the same one, with what is typed in it and its focus.
    const typing = document.activeElement;
    this.root.replaceChildren(page);
    if (typing instanceof HTMLElement && form.contains(typing)) typing.focus();
  }

  private form: HTMLElement | null = null;

  /** After a pairing: the document of the code opens by itself. False: the computer said no. */
  private async entered(c: Computer): Promise<boolean> {
    const had = new Set(this.documents.map((d) => d.id));
    await this.connect();
    const first = this.syncs.get(c.id);
    if (first?.up) await first.rights().catch(() => false);
    // Else the first thing of the new connection is the list. One that gets no answer is given up
    // after 10 seconds and tried again, so only the time with a connection counts, up to a minute.
    const last = Date.now() + ENTERING;
    for (let up = 0; up < 100 && Date.now() < last;) {
      const sync = this.syncs.get(c.id);
      if (!sync) return false;
      // The person went on to another document meanwhile.
      if (this.view) return true;
      const mine = (await this.store.documents()).filter((d) => d.computer === c.id);
      const fresh = mine.find((d) => !had.has(d.id)) ?? (sync.up && up > 10 ? mine[0] : undefined);
      if (fresh) {
        location.hash = fresh.id;
        return true;
      }
      if (sync.up) up++;
      await new Promise((ok) => setTimeout(ok, 100));
    }
    return true;
  }
}

async function main(): Promise<void> {
  const root = document.getElementById('app')!;
  document.documentElement.lang = lang;
  const say = (words: string) => root.replaceChildren(el('main', 'page simple', el('h1', '', 'folio'), el('p', 'notice bad', words)));
  if (!isSecureContext) return say(t('insecure'));
  let store: Storage;
  try {
    store = await Storage.open();
  } catch {
    return say(t('storage_none'));
  }
  await new App(root, store).start();
  // The page itself for a day with no connection.
  if (navigator.serviceWorker) await keepPage(navigator.serviceWorker);
}

void main();
