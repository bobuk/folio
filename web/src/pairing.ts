// Letting this browser in with an invitation of folio. The keys and the pairing are blindrelay's;
// the page keeps the key for one computer and shows no code to anybody.
import { generateKeyPair, keyPairOf, pair, parseCode } from 'blindrelay';
import { el } from './markdown.ts';
import { read } from './scan.ts';
import type { Computer, Storage } from './store.ts';
import { t, type Key } from './texts.ts';
import { button } from './words.ts';

const PREFIX = 'folio1';

const toHex = (bytes: Uint8Array): string => Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');

/** What the computer shows in its list of devices: only words. */
function me(): { prefix: string; name: string; kind: string } {
  const agent = navigator.userAgent;
  const device = ['iPhone', 'iPad', 'Android', 'Macintosh', 'Windows', 'Linux'].find((d) => agent.includes(d)) ?? '';
  const phone = ['iPhone', 'Android'].includes(device);
  return { prefix: PREFIX, name: `Browser${device ? `, ${device === 'Macintosh' ? 'Mac' : device}` : ''}`, kind: phone ? 'phone' : 'browser' };
}

/** Pairs with the code; the computer it is of. The same computer again keeps its key. */
export async function enter(store: Storage, code: string): Promise<Computer> {
  const id = toHex(parseCode(PREFIX, code).daemon);
  const known = (await store.computers()).find((c) => c.id === id);
  const key = known ? keyPairOf(known.priv) : generateKeyPair();
  const paired = await pair(code, key, me());
  const computer = { id, relay: paired.relay, device: paired.deviceId, priv: key.priv };
  await store.addComputer(computer);
  void navigator.storage?.persist?.().catch(() => false);
  return computer;
}

function why(e: unknown): Key {
  const said = e instanceof Error ? e.message : '';
  if (said.startsWith('code.')) return 'pair_wrong';
  if (said === 'relay.unreachable' || said === 'relay.timeout') return 'pair_unreachable';
  return 'pair_refused';
}

/** The form for a code; `entered` gets the computer when the browser is in. */
export function pairingForm(store: Storage, entered: (c: Computer) => Promise<boolean>): HTMLElement {
  const say = el('p');
  say.dataset['key'] = 'pair-state';
  say.setAttribute('role', 'status');
  const tell = (key: Key | null, bad = true) => {
    say.textContent = key ? t(key) : '';
    say.className = key ? `notice${bad ? ' bad' : ''}` : '';
    if (key) say.dataset['state'] = key;
    else delete say.dataset['state'];
  };
  const code = el('textarea');
  code.dataset['key'] = 'code';
  code.autocapitalize = 'off';
  code.autocomplete = 'off';
  code.spellcheck = false;
  const label = el('label', '', t('pair_text'), code);
  const go = button('enter', t('pair_enter'), () => void open(code.value), 'main');
  const open = async (text: string): Promise<void> => {
    if (!text.trim() || go.disabled) return;
    go.disabled = true;
    tell('pair_busy', false);
    try {
      const computer = await enter(store, text.trim());
      code.value = '';
      tell(await entered(computer) ? null : 'pair_refused');
    } catch (e) {
      tell(why(e));
    } finally {
      go.disabled = false;
    }
  };
  // The camera of the phone itself: no right to the camera is asked for.
  const photo = el('input');
  photo.type = 'file';
  photo.accept = 'image/*';
  photo.setAttribute('capture', 'environment');
  photo.hidden = true;
  photo.dataset['key'] = 'photo';
  photo.onchange = async () => {
    const file = photo.files?.[0];
    photo.value = '';
    if (!file) return;
    const text = await read(file);
    if (text) await open(text);
    else tell('pair_no_code');
  };
  const camera = button('camera', t('pair_photo'), () => photo.click());
  const form = el('div', 'stack', el('p', '', t('pair_how')), el('div', '', camera, photo), label, el('div', '', go), say);
  form.dataset['key'] = 'pairing';
  return form;
}
