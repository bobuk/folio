# The file format

A folio file is Markdown. Any editor opens it, and any Markdown viewer shows it; folio adds
heading attributes, quoted threads and task lists with a meaning. [example.md](example.md) is
a whole one, and [SPEC.md](../SPEC.md) (§3, §4) has the exact rules.

```markdown
---
folio: 1
title: Offline mode
state: open
---

## Goal {#goal}

Notes should open without a network.

q> {#t0001.1 «without a network» ctx="should open |without a network|."}
q> On a new phone too?
a> {#t0001.2 re=t0001.1}
a> No, only notes opened once.

## Storage {#store .decision waits=irreversible}

Where does the app keep notes?

- [ ] a) SQLite {rec}
- [ ] b) Files
- own:

Files are easier to read by hand.
```

- A heading with `{#id}` starts a block; text before the first one is the preamble.
- Threads are `q>` (the person) and `a>` (the agent) lines; each message starts with its id
  line, which the window and `folio show` hide. The first one holds the anchor: the quote,
  its context and `at=` (characters into the block), and `closed`. `s>` lines are suggestions:
  `s> {#s0001 base=<version> status=proposed re=t7f2a.1}`.
- A decision is a block with `.decision`: options are task items (`[x]` chosen, `{rec}`
  recommended, the label before `)` when it is at most 3 characters, else `{label=…}` or the
  number), `- own: …` the person's own answer, the text after the list the reason.
- State lives in attributes, never in words: `.goal`/`.what`/`.bounds`/`.check`/`.finding_out`,
  `.product`, `.rewrite`, `waits=irreversible|scope|norec`, `by=person@<version>` or
  `by=agent`, `depends_on=a,b`, `author=person`. The TL;DR is `tldr:` in the front matter.
- Extensions are read only outside code; `\q>` at the start of a line is a literal `q>`.
- Lossless: folio rewrites only the lines of what changed; CRLF, a BOM, no final newline,
  YAML comments and attributes it does not know stay as they are.
- A question typed by hand (`q> why?` with no id line) is a question too; folio gives it an id
  and writes the id line at its next write (or at `folio fmt`).

Next to `plan.md` folio keeps `.folio/plan.base` (its last write, for the three-way merge
with a plain editor), `.folio/plan.events` (the event log), `.folio/plan.status.json` (the
agent's status) and conflict files; the lock is `plan.md.lock`.
