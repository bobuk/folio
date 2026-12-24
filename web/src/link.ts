// The connection to one computer: blindrelay's session, opened again whenever it is lost. A lost
// one says nothing about the rights of this browser; only the computer itself does.
import { connect, keyPairOf, type DeviceSession } from 'blindrelay';
import type { Computer } from './store.ts';
import type { Reply } from './types.ts';

export const fromHex = (hex: string): Uint8Array => Uint8Array.from(hex.match(/../g) ?? [], (b) => parseInt(b, 16));

/** There was no answer: whether folio heard the call is not known. */
export class Lost extends Error {}

const FIRST = 500;
const LONGEST = 10_000;

export class Link {
  readonly computer: Computer;
  up = false;
  private session: DeviceSession | null = null;
  private opening = false;
  private closed = false;
  private wait = FIRST;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private readonly onUp: () => void;
  private readonly onDown: () => void;
  private readonly onRevoked: () => void;

  constructor(computer: Computer, on: { up: () => void; down: () => void; revoked: () => void }) {
    this.computer = computer;
    [this.onUp, this.onDown, this.onRevoked] = [on.up, on.down, on.revoked];
    addEventListener('online', this.now);
    document.addEventListener('visibilitychange', this.now);
    void this.open();
  }

  /** Tries at once: the network is back, or the person looks at the page. */
  private now = (): void => {
    if (this.session || this.closed || document.visibilityState === 'hidden') return;
    this.wait = FIRST;
    clearTimeout(this.timer);
    void this.open();
  };

  private async open(): Promise<void> {
    if (this.opening || this.session || this.closed) return;
    this.opening = true;
    const { relay, id, priv } = this.computer;
    try {
      const session = await connect(relay, fromHex(id), keyPairOf(priv));
      if (this.closed) {
        session.close();
        return;
      }
      this.session = session;
      session.onEnd = (revoked) => this.ended(session, revoked);
      // A computer that took the right away may say so before we listen.
      if (session.ended) {
        this.ended(session, session.revoked);
        return;
      }
      session.keepAlive();
      this.wait = FIRST;
      this.up = true;
      this.onUp();
    } catch {
      this.later();
    } finally {
      this.opening = false;
    }
  }

  private later(): void {
    if (this.closed) return;
    clearTimeout(this.timer);
    this.timer = setTimeout(() => void this.open(), this.wait * (0.8 + Math.random() * 0.4));
    this.wait = Math.min(LONGEST, this.wait * 2);
  }

  private ended(session: DeviceSession, revoked: boolean): void {
    if (this.session !== session) return;
    this.session = null;
    this.up = false;
    if (revoked) this.onRevoked();
    else {
      this.onDown();
      this.later();
    }
  }

  /** One call; throws [`Lost`] when no answer came. */
  async call(method: string, path: string, body?: unknown): Promise<Reply> {
    const session = this.session;
    if (!session) throw new Lost();
    try {
      const { status, body: said } = await session.request(method, path, body);
      if (status > 0) return { status, body: said };
    } catch {
      // The time is over, or the session went: the same to us.
      session.close();
    }
    throw new Lost();
  }

  close(): void {
    this.closed = true;
    clearTimeout(this.timer);
    removeEventListener('online', this.now);
    document.removeEventListener('visibilitychange', this.now);
    this.session?.close();
    this.session = null;
    this.up = false;
  }
}
