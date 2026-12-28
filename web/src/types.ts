// What folio sends (docs/relay.md), as far as the page reads it, and what the page sends back.

export type MessageKind = 'question' | 'instruction';
export type PartKind = 'question' | 'option_label' | 'option_text' | 'own' | 'reason';

export interface Option {
  id?: string;
  label: string;
  text: string;
}

export interface Decision {
  kind: 'decision';
  question: string;
  options: Option[];
  chosen: number | null;
  own: string | null;
  recommended: number | null;
  reason: string;
  decided_by: string;
  waits: 'irreversible' | 'scope' | 'norec' | null;
}

export type Content = { kind: 'text'; text: string } | Decision;

export interface Block {
  id: string;
  section: string | null;
  heading: string | null;
  rewrite: boolean;
  content: Content;
}

export interface Anchor {
  block: string;
  quote: string;
  prefix: string;
  suffix: string;
  start: number;
  end: number;
  part?: { kind: PartKind; option?: string };
}

export interface Report {
  outcome: 'completed' | 'not_performed';
  text: string;
}

/** The words a message is about, when its place does not say them all. */
export interface Selected {
  text: string;
  /** The blocks they are in, in the order of the document. */
  blocks?: string[];
  /** The message they are of. */
  of?: string;
}

export interface Message {
  id: string;
  author: string;
  text: string;
  kind?: MessageKind;
  activations?: { report?: Report; withdrawn?: boolean }[];
  selected?: Selected;
}

export interface Thread {
  id: string;
  anchor: Anchor;
  state: 'open' | 'closed';
  messages: Message[];
  suggestions?: { id: string; text: string; status: string }[];
}

export interface Doc {
  meta: { title: string | null };
  tldr: { decided: string; from_you: string | null; risk: string | null };
  preamble?: string;
  blocks: Block[];
  threads: Thread[];
}

export interface Readiness {
  waiting: string[];
  rewriting: string[];
  open_threads: string[];
  empty: boolean;
}

export interface Snapshot {
  id: string;
  title: string | null;
  done: boolean;
  document: Doc;
  versions: Record<string, string>;
  readiness: Readiness;
  ready: boolean;
  pending: string[];
  agent: { listening: boolean; working: { message: string; note: string | null }[] };
  version: string;
}

/** Characters (not UTF-16 units) of a text. */
export interface CharRange {
  start: number;
  end: number;
}

export interface PartRange {
  part: PartKind;
  option?: Option;
  seen: string;
  range: CharRange;
}

export type Op =
  | { do: 'ask'; block: string; text: string; kind: MessageKind; range?: CharRange; base?: string; selected?: Selected }
  | { do: 'ask_part'; block: string; words: PartRange; text: string; kind: MessageKind; selected?: Selected }
  | { do: 'reply'; thread: string; text: string; kind: MessageKind; selected?: Selected }
  | { do: 'pick'; block: string; option: number; base: string }
  | { do: 'own'; block: string; text: string; base: string }
  | { do: 'done'; decisions: Record<string, string> };

export interface Reply {
  status: number;
  body: unknown;
}

export function decisionOf(block: Block | undefined): Decision | null {
  return block?.content.kind === 'decision' ? block.content : null;
}
