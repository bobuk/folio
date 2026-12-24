// The way of one browser to the network: a proxy the test can cut, or make hold what goes one
// way. What is held comes later whole, in its order, or never when the way is cut.
import http from 'node:http';
import net from 'node:net';

export class Route {
  how = 'open';
  sockets = new Set();
  waiting = [];
  heldNow = [];

  static async open() {
    const route = new Route();
    route.server = http.createServer((q, a) => route.plain(q, a));
    route.server.on('connection', (s) => {
      if (route.how === 'cut') s.destroy();
      else route.keep(s);
    });
    route.server.on('connect', (q, s) => {
      const [host, port] = q.url.split(':');
      const far = route.reach(Number(port), host, s);
      s.write('HTTP/1.1 200 OK\r\n\r\n');
      route.join(s, far);
    });
    // WebKit asks the proxy for a WebSocket as for a page.
    route.server.on('upgrade', (q, s, head) => {
      // Not of this browser: a helper of another test looks for a service that had this port.
      if (!/^(http|ws):/.test(q.url)) return s.destroy();
      const to = new URL(q.url);
      const far = route.reach(Number(to.port), to.hostname, s);
      const lines = [`GET ${to.pathname}${to.search} HTTP/1.1`];
      for (let i = 0; i < q.rawHeaders.length; i += 2) lines.push(`${q.rawHeaders[i]}: ${q.rawHeaders[i + 1]}`);
      far.write(`${lines.join('\r\n')}\r\n\r\n`);
      far.write(head);
      route.join(s, far);
    });
    await new Promise((ok) => route.server.listen(0, '127.0.0.1', ok));
    route.port = route.server.address().port;
    return route;
  }

  keep(s) {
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
    const to = new URL(q.url);
    const far = http.request({ host: to.hostname, port: to.port, path: to.pathname + to.search, method: q.method, headers: q.headers });
    far.on('response', (r) => {
      a.writeHead(r.statusCode, r.headers);
      r.pipe(a);
    });
    far.on('error', () => a.destroy());
    q.pipe(far);
  }

  join(near, far) {
    near.on('data', (bytes) => this.pass('calls', far, bytes));
    far.on('data', (bytes) => this.pass('answers', near, bytes));
  }

  pass(side, to, bytes) {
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

  held() {
    return this.waiting.length > 0 ? null : new Promise((ok) => this.heldNow.push(ok));
  }
}
