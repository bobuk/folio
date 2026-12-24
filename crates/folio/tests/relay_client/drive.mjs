// Does with the page what a browser does: takes the page from the service, runs its script and
// uses it. One JSON command a line on stdin, one JSON answer a line on stdout.
//   node drive.mjs http://127.0.0.1:PORT/
import { createInterface } from 'node:readline';

const LONG = 30_000;

async function served(url) {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`${url}: ${response.status}`);
  return response.text();
}

const html = await served(process.argv[2]);
const [, src] = html.match(/<script type="module" src="([^"]+)">/);
const script = await served(new URL(src, process.argv[2]));
const { Device } = await import(`data:text/javascript;base64,${Buffer.from(script).toString('base64')}`);

const devices = new Map();
const hex = (bytes) => Buffer.from(bytes).toString('hex');

const commands = {
  async pair({ device, code }) {
    const d = new Device();
    await d.enter(code);
    devices.set(device, d);
    return { secret: hex(d.key.priv), id: d.paired.deviceId };
  },
  async open({ device }) {
    await devices.get(device).open();
    return {};
  },
  call: ({ device, method, path, body }) => devices.get(device).call(method, path, body),
};

function inTime(promise) {
  let timer;
  const late = new Promise((_, reject) => {
    timer = setTimeout(() => reject(new Error('no answer in time')), LONG);
  });
  return Promise.race([promise, late]).finally(() => clearTimeout(timer));
}

const say = (value) => process.stdout.write(`${JSON.stringify(value)}\n`);
say({ ready: html.includes('<title>') });
for await (const line of createInterface({ input: process.stdin })) {
  const { command, ...rest } = JSON.parse(line);
  try {
    say({ ok: await inTime(commands[command](rest)) });
  } catch (error) {
    say({ error: String(error.message ?? error) });
  }
}
process.exit(0);
