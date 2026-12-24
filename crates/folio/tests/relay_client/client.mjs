// The page of the relay tests: blindrelay's npm client and the calls of docs/relay.md, and just
// enough of a page to do them by hand. It is no device client of folio.
import { connect, generateKeyPair, pair } from 'blindrelay';

const PREFIX = 'folio1';

const fromHex = (hex) => Uint8Array.from(hex.match(/../g), (byte) => parseInt(byte, 16));

export class Device {
  key = generateKeyPair();
  paired = null;
  session = null;

  /** Lets this device in with a whole pairing code. */
  async enter(code) {
    this.paired = await pair(code, this.key, { prefix: PREFIX, name: 'Test page', kind: 'browser' });
  }

  async open() {
    this.session = await connect(this.paired.relay, fromHex(this.paired.daemon), this.key);
  }

  call(method, path, body) {
    return this.session.request(method, path, body);
  }

  act(document, action, op) {
    return this.call('POST', `/documents/${document}/actions`, { action, op });
  }
}

/** Everything the page shows is text: a document is not trusted to be HTML. */
function show(find, snapshot) {
  find('title').textContent = snapshot.title;
  const lines = snapshot.document.blocks.map((block) => {
    const p = document.createElement('p');
    p.textContent = JSON.stringify(block.content);
    return p;
  });
  find('text').replaceChildren(...lines);
  const messages = snapshot.document.threads.flatMap((thread) => thread.messages);
  find('messages').replaceChildren(...messages.map((message) => {
    const li = document.createElement('li');
    li.textContent = message.text;
    return li;
  }));
}

async function follow(find, device, id) {
  let after;
  for (;;) {
    const { status, body } = await device.call('GET', `/documents/${id}/changes`, { after });
    if (status !== 200) return body.rule;
    after = body.version;
    if (!body.unchanged) show(find, body);
  }
}

function page() {
  const find = (id) => document.getElementById(id);
  const device = new Device();
  let id;
  find('enter').onsubmit = async (event) => {
    event.preventDefault();
    try {
      await device.enter(find('code').value);
      await device.open();
      id = (await device.call('GET', '/documents')).body.documents[0].id;
      find('enter').hidden = true;
      find('ask').hidden = false;
      find('state').textContent = 'connected';
      find('state').textContent = await follow(find, device, id);
    } catch (error) {
      find('state').textContent = error.message;
    }
  };
  find('ask').onsubmit = async (event) => {
    event.preventDefault();
    const op = { do: 'ask', block: 'goal', text: find('question').value };
    const { status } = await device.act(id, crypto.randomUUID(), op);
    find('question').value = status === 200 ? '' : find('question').value;
  };
}

if (globalThis.document) page();
