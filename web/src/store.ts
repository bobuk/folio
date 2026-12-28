// What this browser keeps, in IndexedDB: the computers it is paired with and its keys, and for
// each document the last snapshot, the unfinished input, the queue and the reading place. All
// about a document goes at once when the right to it is gone, and nothing is written for a
// document that is not there any more, whichever tab asks.
import type { Action, Change, Target } from './queue.ts';
import type { MessageKind, Selected, Snapshot } from './types.ts';

/** A computer this browser was let in to. Its key is for this computer alone. */
export interface Computer {
  /** The computer's public key, in hex. */
  id: string;
  relay: string;
  device: string;
  priv: Uint8Array;
}

export interface Kept {
  id: string;
  computer: string;
  title: string | null;
  done: boolean;
  unreadable?: boolean;
  snapshot?: Snapshot;
}

/** Input that was not sent. */
export interface Draft {
  doc: string;
  /** `ask`, `own` or `reply` with its block or thread. */
  field: string;
  text: string;
  kind: MessageKind;
  target?: Target;
  /** A reply: the words of the discussion it is about. */
  about?: Selected;
  /** An own answer: the decision when the person began, as `see` has it. */
  seen?: { block: string; words: string; answer: string };
}

export interface Place {
  doc: string;
  block: string;
  /** Pixels of the block above the edge of the window. */
  past: number;
}

/** Everything of one document. */
export interface All {
  kept: Kept;
  queue: Action[];
  drafts: Draft[];
  place: Place | undefined;
}

const DB = 'folio';
const OF_DOCUMENT = ['actions', 'drafts', 'places'] as const;
const STORES = ['computers', 'documents', ...OF_DOCUMENT] as const;
type Store = (typeof STORES)[number];

/** The document is not this browser's any more. */
export class Gone extends Error {}

const over = <T>(r: IDBRequest<T>): Promise<T> => new Promise((ok, no) => {
  r.onsuccess = () => ok(r.result);
  r.onerror = () => no(r.error);
});

export type News = { doc: string } | { gone: string } | { list: true };

export class Storage {
  private readonly db: IDBDatabase;
  private readonly others = new BroadcastChannel('folio');
  /** Called after every change, of this tab and of the others. */
  onNews: (news: News) => void = () => {};

  private constructor(db: IDBDatabase) {
    this.db = db;
    // Another version of the page wants the store: this one ends its use of it.
    db.onversionchange = () => db.close();
    this.others.onmessage = (e: MessageEvent<News>) => this.onNews(e.data);
  }

  static async open(): Promise<Storage> {
    const open = indexedDB.open(DB, 1);
    open.onupgradeneeded = () => {
      const db = open.result;
      db.createObjectStore('computers', { keyPath: 'id' });
      db.createObjectStore('documents', { keyPath: 'id' });
      db.createObjectStore('actions', { keyPath: 'seq', autoIncrement: true }).createIndex('doc', 'doc');
      db.createObjectStore('drafts', { keyPath: ['doc', 'field'] }).createIndex('doc', 'doc');
      db.createObjectStore('places', { keyPath: 'doc' });
    };
    return new Storage(await over(open));
  }

  private tell(news: News): void {
    this.others.postMessage(news);
    this.onNews(news);
  }

  /** Runs `f` in one transaction and waits until what it wrote is on the disk. */
  private async write<T>(stores: Store[], f: (tx: IDBTransaction) => Promise<T>): Promise<T> {
    const tx = this.db.transaction(stores, 'readwrite', { durability: 'strict' });
    const done = new Promise<void>((ok, no) => {
      tx.oncomplete = () => ok();
      tx.onabort = () => no(tx.error ?? new Error('aborted'));
    });
    done.catch(() => {});
    try {
      const out = await f(tx);
      await done;
      return out;
    } catch (e) {
      try {
        tx.abort();
      } catch {
        // It has ended already.
      }
      throw e;
    }
  }

  /** The same for a document this browser still has. */
  private of<T>(doc: string, stores: Store[], f: (tx: IDBTransaction, kept: Kept) => Promise<T>): Promise<T> {
    return this.write(['documents', ...stores], async (tx) => {
      const kept = await over<Kept | undefined>(tx.objectStore('documents').get(doc));
      if (!kept) throw new Gone();
      return f(tx, kept);
    });
  }

  computers(): Promise<Computer[]> {
    return over(this.db.transaction('computers').objectStore('computers').getAll());
  }

  async addComputer(c: Computer): Promise<void> {
    await this.write(['computers'], async (tx) => void await over(tx.objectStore('computers').put(c)));
    this.tell({ list: true });
  }

  documents(): Promise<Kept[]> {
    return over(this.db.transaction('documents').objectStore('documents').getAll());
  }

  /** The documents that have something to deliver. */
  async waiting(): Promise<Map<string, number>> {
    const all: Action[] = await over(this.db.transaction('actions').objectStore('actions').getAll());
    const out = new Map<string, number>();
    for (const a of all) if (a.state !== 'applied') out.set(a.doc, (out.get(a.doc) ?? 0) + 1);
    return out;
  }

  async all(doc: string): Promise<All | null> {
    const tx = this.db.transaction(['documents', ...OF_DOCUMENT]);
    const [kept, queue, drafts, place] = await Promise.all([
      over<Kept | undefined>(tx.objectStore('documents').get(doc)),
      over<Action[]>(tx.objectStore('actions').index('doc').getAll(doc)),
      over<Draft[]>(tx.objectStore('drafts').index('doc').getAll(doc)),
      over<Place | undefined>(tx.objectStore('places').get(doc)),
    ]);
    return kept ? { kept, queue, drafts, place } : null;
  }

  private drop(tx: IDBTransaction, doc: string): void {
    tx.objectStore('documents').delete(doc);
    tx.objectStore('places').delete(doc);
    for (const name of ['actions', 'drafts'] as const) {
      const cursor = tx.objectStore(name).index('doc').openKeyCursor(doc);
      cursor.onsuccess = () => {
        if (!cursor.result) return;
        tx.objectStore(name).delete(cursor.result.primaryKey);
        cursor.result.continue();
      };
    }
  }

  /** The documents `computer` lets this browser open now, and no others of it. */
  async granted(computer: string, list: Omit<Kept, 'computer'>[]): Promise<void> {
    const gone = await this.write([...STORES], async (tx) => {
      if (!await over(tx.objectStore('computers').get(computer))) return [];
      const documents = tx.objectStore('documents');
      const had = (await over<Kept[]>(documents.getAll())).filter((d) => d.computer === computer);
      const out = had.filter((d) => !list.some((g) => g.id === d.id)).map((d) => d.id);
      out.forEach((id) => this.drop(tx, id));
      for (const g of list) {
        const before = had.find((d) => d.id === g.id);
        // One that cannot be read now keeps the title it had.
        const title = g.unreadable ? before?.title ?? null : g.title;
        documents.put({ ...before, ...g, title, unreadable: g.unreadable ?? false, computer });
      }
      return out;
    });
    gone.forEach((id) => this.tell({ gone: id }));
    this.tell({ list: true });
  }

  /** The right to a document is gone. */
  async forget(doc: string): Promise<void> {
    await this.write([...STORES], async (tx) => this.drop(tx, doc));
    this.tell({ gone: doc });
    this.tell({ list: true });
  }

  /** The computer took everything from this browser: its key for that computer goes too. */
  async forgetComputer(computer: string): Promise<void> {
    const gone = await this.write([...STORES], async (tx) => {
      const all = await over<Kept[]>(tx.objectStore('documents').getAll());
      const out = all.filter((d) => d.computer === computer).map((d) => d.id);
      out.forEach((id) => this.drop(tx, id));
      tx.objectStore('computers').delete(computer);
      return out;
    });
    gone.forEach((id) => this.tell({ gone: id }));
    this.tell({ list: true });
  }

  /** Keeps what folio sent; the actions it has in it need no showing any more. */
  async saveSnapshot(doc: string, snapshot: Snapshot): Promise<void> {
    await this.of(doc, ['actions'], async (tx, kept) => {
      tx.objectStore('documents').put({ ...kept, title: snapshot.title, done: snapshot.done, unreadable: false, snapshot });
      const actions = tx.objectStore('actions');
      const queue = await over<Action[]>(actions.index('doc').getAll(doc));
      for (const a of queue) if (a.state === 'applied') actions.delete(a.seq!);
    });
    this.tell({ doc });
  }

  /** Changes the queue in one step, with the input that became an action taken away. */
  async change(doc: string, f: (queue: Action[]) => Change | null, draft?: string): Promise<void> {
    await this.of(doc, ['actions', 'drafts'], async (tx) => {
      const actions = tx.objectStore('actions');
      const change = f(await over<Action[]>(actions.index('doc').getAll(doc)));
      if (!change) return;
      change.drop.forEach((seq) => actions.delete(seq));
      actions.put(change.put);
      if (draft) tx.objectStore('drafts').delete([doc, draft]);
    });
    this.tell({ doc });
  }

  /** Writes the action as it is now, unless the person has changed it meanwhile. */
  async update(a: Action): Promise<boolean> {
    const done = await this.of(a.doc, ['actions'], async (tx) => {
      const actions = tx.objectStore('actions');
      const now = await over<Action | undefined>(actions.get(a.seq!));
      if (now?.id !== a.id) return false;
      actions.put(a);
      return true;
    });
    this.tell({ doc: a.doc });
    return done;
  }

  /** Takes an action out: the person gave it up, or there is nothing to do any more. `undone`:
   * folio said that it did not do it. */
  async discard(a: Action, undone = false): Promise<void> {
    await this.of(a.doc, ['actions'], async (tx) => {
      const actions = tx.objectStore('actions');
      const now = await over<Action | undefined>(actions.get(a.seq!));
      // One that left may be done already: only folio can say that it is not.
      if (now?.id === a.id && (undone || now.state !== 'sent')) actions.delete(a.seq!);
    });
    this.tell({ doc: a.doc });
  }

  async saveDraft(d: Draft): Promise<void> {
    await this.of(d.doc, ['drafts'], async (tx) => void tx.objectStore('drafts').put(d));
    // Only the other tabs: this one has it on the screen.
    this.others.postMessage({ doc: d.doc } satisfies News);
  }

  async dropDraft(doc: string, field: string): Promise<void> {
    await this.of(doc, ['drafts'], async (tx) => void tx.objectStore('drafts').delete([doc, field]));
    this.tell({ doc });
  }

  async savePlace(p: Place): Promise<void> {
    await this.of(p.doc, ['places'], async (tx) => void tx.objectStore('places').put(p));
  }
}
