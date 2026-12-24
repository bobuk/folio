// Between this browser and one computer: what it may open, the document that is on the screen, and
// the delivery of what the person did. The right to a document is asked before anything of the
// queue goes out, and one tab delivers for all.
import { Link, Lost } from './link.ts';
import { definite, noAction, noDocument, overtaken, prepare, settle, undelivered, type Action } from './queue.ts';
import { Gone, type Computer, type Storage } from './store.ts';
import type { Reply, Snapshot } from './types.ts';

export interface Watcher {
  /** The connection came or went. */
  link: () => void;
  /** A snapshot this browser could not keep: it is only on the screen. */
  unkept: (snap: Snapshot) => void;
  /** Something was not kept in this browser. */
  failed: (error: unknown) => void;
}

/** The answer to a snapshot call that is no snapshot. */
class Unusable extends Error {}

export class Sync {
  readonly link: Link;
  private readonly store: Storage;
  private readonly on: Watcher;
  /** The document on the screen, and the number of its follower. */
  private watched: string | null = null;
  private turn = 0;
  /** The version on the screen. */
  private version: string | undefined;
  private readonly again = new Set<string>();
  private readonly busy = new Set<string>();

  constructor(store: Storage, computer: Computer, on: Watcher) {
    this.store = store;
    this.on = on;
    this.link = new Link(computer, {
      up: () => {
        on.link();
        void this.begin();
      },
      down: on.link,
      revoked: () => void this.end(),
    });
  }

  get up(): boolean {
    return this.link.up;
  }

  /** The computer said that this browser may open nothing any more. */
  private async end(): Promise<void> {
    this.close();
    await this.store.forgetComputer(this.link.computer.id).catch(this.on.failed);
    this.on.link();
  }

  close(): void {
    this.turn++;
    this.watched = null;
    this.link.close();
  }

  /** After every connection: the rights first, then the queues, then the screen. */
  private async begin(): Promise<void> {
    try {
      if (!await this.rights()) return;
      const mine = (await this.store.documents()).filter((d) => d.computer === this.link.computer.id);
      const waiting = await this.store.waiting();
      for (const d of mine) if (waiting.has(d.id)) this.deliver(d.id);
      if (this.watched) void this.follow(this.watched, ++this.turn);
    } catch (e) {
      if (!(e instanceof Lost)) this.on.failed(e);
    }
  }

  /** Asks what this browser may open; false when it is nothing at all. */
  async rights(): Promise<boolean> {
    const r = await this.link.call('GET', '/documents');
    if (noDocument(r)) {
      await this.end();
      return false;
    }
    if (r.status !== 200) return true;
    await this.store.granted(this.link.computer.id, (r.body as { documents: never[] }).documents);
    return true;
  }

  watch(doc: string | null, version?: string): void {
    this.watched = doc;
    this.version = version;
    const turn = ++this.turn;
    if (doc && this.up) void this.follow(doc, turn);
  }

  /** What folio says of the document now, kept before anybody uses it. */
  private async take(doc: string, r: Reply): Promise<Snapshot> {
    if (noDocument(r)) {
      await this.store.forget(doc);
      throw new Gone();
    }
    if (r.status !== 200) throw new Unusable();
    const snap = r.body as Snapshot;
    if (this.watched === doc) this.version = snap.version;
    try {
      await this.store.saveSnapshot(doc, snap);
    } catch (e) {
      if (e instanceof Gone) throw e;
      this.on.failed(e);
      if (this.watched === doc) this.on.unkept(snap);
    }
    return snap;
  }

  private async follow(doc: string, turn: number): Promise<void> {
    while (this.turn === turn && this.up) {
      try {
        const r = await this.link.call('GET', `/documents/${doc}/changes`, this.version ? { after: this.version } : {});
        if (this.turn !== turn) return;
        if (r.status === 200 && (r.body as { unchanged?: boolean }).unchanged) continue;
        await this.take(doc, r);
      } catch (e) {
        if (e instanceof Lost || e instanceof Gone) return;
        if (!(e instanceof Unusable)) this.on.failed(e);
        // It cannot be read now, or too much is asked at once.
        await new Promise((ok) => setTimeout(ok, 2_000));
      }
    }
  }

  /** Sends what waits, in its order. Another call while it runs makes it look once more. */
  deliver(doc: string): void {
    this.again.add(doc);
    if (this.busy.has(doc)) return;
    this.busy.add(doc);
    void (async () => {
      try {
        while (this.up && this.again.delete(doc)) {
          // Another tab may be at it: then this one finds the queue as that one left it.
          await navigator.locks.request(`folio ${doc}`, () => this.queue(doc));
        }
      } catch (e) {
        // A busy computer or a file that does not read now: what is not sent stays, and goes later.
        if (e instanceof Unusable) setTimeout(() => this.deliver(doc), 2_000);
        else if (!(e instanceof Lost || e instanceof Gone)) this.on.failed(e);
      } finally {
        this.busy.delete(doc);
      }
      if (this.again.has(doc) && this.up) this.deliver(doc);
    })();
  }

  private async queue(doc: string): Promise<void> {
    const at = `/documents/${doc}`;
    const waiting = async (): Promise<Action[]> => undelivered((await this.store.all(doc))?.queue ?? []);
    for (let sent = false; ; sent = true) {
      if ((await waiting()).length === 0) {
        // What came of it all: also of an act that changed nothing now, or long ago, and for the
        // next time this document is read, maybe with no connection.
        if (sent) await this.take(doc, await this.link.call('GET', at));
        return;
      }
      // The right, and the document as it is, before each thing that goes out.
      const snap = await this.take(doc, await this.link.call('GET', at));
      let [a] = await waiting();
      if (!a) return;
      let answer: Reply | null = null;
      if (a.state === 'sent') {
        const saved = await this.link.call('GET', `${at}/actions/${a.id}`);
        if (noDocument(saved)) await this.take(doc, saved);
        if (!noAction(saved)) answer = saved;
      }
      // Neither for the first time nor once more: the person went on after this Done.
      if (!answer && overtaken(await waiting(), a)) {
        await this.store.discard(a, true);
        continue;
      }
      if (a.state === 'stuck') return;
      if (a.state === 'new') {
        const ready = prepare(a, snap);
        if (!ready) {
          await this.store.discard(a);
          continue;
        }
        // On the disk before it goes: from here on its id and its words are fixed.
        if (!await this.store.update(ready)) continue;
        if (ready.state === 'stuck') return;
        a = ready;
      }
      answer ??= await this.link.call('POST', `${at}/actions`, { action: a.id, op: a.op });
      if (noDocument(answer)) await this.take(doc, answer);
      if (!definite(answer)) throw new Unusable();
      await this.store.update(settle(a, answer));
      if (this.watched === doc && answer.status !== 200) await this.take(doc, await this.link.call('GET', at));
    }
  }
}
