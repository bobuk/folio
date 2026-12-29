// The way of one browser to the network, which the test can cut, or make hold what goes one way. What
// is held comes later whole, in its order, or never when the way is cut. A `silent` way is lost with
// no word: nothing passes, and neither end is told.
//
// Files come through it as through a proxy. A WebSocket does not count on that: a browser may leave
// the proxy out and say nothing (by its logs WebKit on GitHub's Mac did, now and then), and then what
// the test cuts touches nothing. So the page opens each of them at the address of the route itself
// (`gate`), and the path says where it was meant to go.
import http from 'node:http';
import net from 'node:net';

/** `/ws/<which one>/<host:port><path>` */
const GATE = /^\/ws\/([^/]+)\/([^/]+)(\/.*)$/;

/** Runs in the page before its own code: every WebSocket goes to the route at `port`, and `tellRoute`
 * hears what becomes of it. */
export const gate = (port) => {
  const Usual = globalThis.WebSocket;
  globalThis.WebSocket = class WebSocket extends Usual {
    constructor(url, ...more) {
      const to = new URL(url, location.href);
      const id = Math.random().toString(36).slice(2);
      super(`ws://127.0.0.1:${port}/ws/${id}/${to.host}${to.pathname}${to.search}`, ...more);
      const tell = (what) => void globalThis.tellRoute(id, what, to.href).catch(() => {});
      this.addEventListener('open', () => tell('open'));
      this.addEventListener('close', (e) => tell(`closed ${e.code} ${e.reason}`.trim()));
    }
  };
};

export class Route {
  how = 'open';
  sockets = new Set();
  waiting = [];
  heldNow = [];
  /** Which WebSocket from now on gets no answer, not even a refusal; 0: none. */
  unanswered = 0;
  /** The WebSockets that came, by their ids. */
  came = new Map();
  /** What came that is no WebSocket of the page's gate, and how many files. */
  others = [];
  files = 0;
  begun = Date.now();
  /** The ways Chromium asked for. */
  proxied = new WeakSet();

  static async open() {
    const route = new Route();
    route.server = http.createServer((q, a) => route.plain(q, a));
    route.server.on('connection', (s) => {
      if (route.how === 'cut' || route.how === 'silent') s.destroy();
      else route.keep(s);
    });
    // Chromium asks its proxy for a way to a WebSocket, also when that is the proxy itself.
    route.server.on('connect', (q, s, head) => {
      if (q.url !== `127.0.0.1:${route.port}`) return route.stranger(q, s);
      s.write('HTTP/1.1 200 OK\r\n\r\n');
      route.proxied.add(s);
      if (head.length > 0) s.unshift(head);
      route.server.emit('connection', s);
    });
    route.server.on('upgrade', (q, s, head) => route.socket(q, s, head));
    await new Promise((ok) => route.server.listen(0, '127.0.0.1', ok));
    route.port = route.server.address().port;
    return route;
  }

  /** Where the WebSocket with the address `url` was meant to go; null when it does not go through here. */
  meant(url) {
    const at = new URL(url, `ws://127.0.0.1:${this.port}`);
    const [, id, host, path] = (at.host === `127.0.0.1:${this.port}` && GATE.exec(at.pathname)) || [];
    return id ? { id, host, path: path + at.search, url: `ws://${host}${path}${at.search}` } : null;
  }

  /** A WebSocket of the page. A browser that uses the proxy asks with the whole address, another one
   * with the path only: both are here. */
  socket(q, s, head) {
    const to = this.meant(q.url);
    // Not of this browser: a helper of another test looks for a service that had this port.
    if (!to) return this.stranger(q, s);
    const line = { url: to.url, by: q.url.startsWith('/') && !this.proxied.has(s) ? 'its address' : 'the proxy', at: this.now(), calls: 0, answers: 0, said: null, ended: null };
    this.came.set(to.id, line);
    // The first to go is the one that ended it.
    const ends = (who) => () => (line.ended ??= `${this.now()} by ${this.how === 'cut' ? 'the cut' : who}`);
    s.on('close', ends('the page'));
    if (this.leavesUnanswered()) {
      line.by += ', left with no answer';
      return;
    }
    const [host, port] = to.host.split(':');
    const far = this.reach(Number(port), host, s);
    far.on('close', ends('the service'));
    const lines = [`GET ${to.path} HTTP/1.1`];
    for (let i = 0; i < q.rawHeaders.length; i += 2) {
      const [name, value] = [q.rawHeaders[i], q.rawHeaders[i + 1]];
      lines.push(`${name}: ${name.toLowerCase() === 'host' ? to.host : value}`);
    }
    far.write(`${lines.join('\r\n')}\r\n\r\n`);
    this.join(s, far, line);
    if (head.length > 0) this.pass('calls', far, head);
  }

  stranger(q, s) {
    this.others.push(`${q.method} ${q.url}`);
    s.destroy();
  }

  now() {
    return Date.now() - this.begun;
  }

  /** What went through here, for the words of a failed test. */
  saw() {
    return { how: this.how, age: this.now(), websockets: this.came.size, files: this.files, held: this.waiting.length, others: this.others, each: [...this.came.values()] };
  }

  leavesUnanswered() {
    return this.unanswered > 0 && --this.unanswered === 0;
  }

  keep(s) {
    if (this.sockets.has(s)) return;
    this.sockets.add(s);
    s.on('error', () => {});
    s.on('close', () => this.sockets.delete(s));
  }

  reach(port, host, near) {
    const far = net.connect(port, host);
    this.keep(far);
    far.on('close', () => near.destroy());
    near.on('close', () => far.destroy());
    return far;
  }

  plain(q, a) {
    if (!q.url.startsWith('http')) return a.destroy();
    this.files++;
    const to = new URL(q.url);
    const far = http.request({ host: to.hostname, port: to.port, path: to.pathname + to.search, method: q.method, headers: q.headers });
    far.on('response', (r) => {
      a.writeHead(r.statusCode, r.headers);
      r.pipe(a);
    });
    far.on('error', () => a.destroy());
    q.pipe(far);
  }

  join(near, far, line) {
    for (const [side, from, to] of [['calls', near, far], ['answers', far, near]]) {
      from.on('data', (bytes) => {
        line[side] += bytes.length;
        // The status of the service: 101, or why not.
        if (side === 'answers') line.said ??= bytes.toString('latin1').split('\r\n')[0];
        this.pass(side, to, bytes);
      });
    }
  }

  pass(side, to, bytes) {
    if (this.how === 'silent') return;
    if (this.how !== `hold-${side}`) {
      to.write(bytes);
      return;
    }
    this.waiting.push(() => to.write(bytes));
    for (const tell of this.heldNow.splice(0)) tell();
  }

  set(how) {
    this.how = how;
    const waiting = this.waiting.splice(0);
    if (how === 'cut') for (const s of this.sockets) s.destroy();
    else for (const go of waiting) go();
  }

  held(limit) {
    if (this.waiting.length > 0) return null;
    return new Promise((ok, no) => {
      const timer = setTimeout(() => no(new Error(`nothing was held in ${limit} ms`)), limit);
      this.heldNow.push(() => {
        clearTimeout(timer);
        ok();
      });
    });
  }
}
