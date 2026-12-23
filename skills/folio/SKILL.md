---
name: folio
description: Show the person a plan, a design or a set of decisions as a folio file in folio's window, and answer their questions there while they read. Use it when you have a plan or decisions the person should read and decide on, or when the person asks to open a plan, show a draft, or discuss and write a document together. Not for a yes/no or two-way question, not for code review, and never where no person is (CI, unattended runs).
---

# folio: discuss a plan with the person while they read it

folio keeps a plan as a Markdown file. The person reads it in folio's window, selects words
and asks; you answer in the same file. At Done you get their choices.

## When to use folio

Use it, and open the window at once, when:

- you have a plan, a design or a set of decisions the person should read and decide on;
- the person asks to open a plan, to show a draft, or says «let's discuss a document, write
  it»: write the document as a folio file and open it.

Do not use it:

- for a yes/no question or a choice of two: ask in the chat;
- for code review or notes on other files;
- where no person is (CI, an unattended run): there use only `--no-window`, or no folio
  at all. Never open a window there.

## 1. Write the file

```sh
folio new plan.md --title "Short title" - <<'EOF'
## Goal {#goal}

What we want and why, in two or three sentences.

## Storage {#store .decision waits=scope}

Where do drafts live?

- [ ] a) In the database. {rec}
- [ ] b) In files.
- own:

The database keeps one store; files are easier to diff.

## Steps {#steps depends_on=store}

1. ...
EOF
folio check plan.md
```

- Every block starts at a heading with `{#id}`. Keep ids short and stable (`goal`, `p1`, `r1`).
- A decision is a heading with `.decision` and a task list of 2 to 6 options. Mark your
  recommendation with `{rec}`.
- Decide yourself what can be undone and stays in the task's scope:
  `folio pick plan.md store a` (it is written as `by=agent`; the person can change it).
- Add `waits=` only when the decision must wait for the person: `waits=irreversible` (it
  cannot be undone), `waits=scope` (it changes what the task is) or `waits=norec` (you have
  no recommendation).
- `depends_on=store` marks a block to rewrite when that choice changes.
- Run `folio check plan.md` after you write; fix every error.
- Write in the person's language. folio itself writes no words of any language.
- Never put secrets, keys or the contents of `.env` files into the file.
- Do not commit or publish the file yourself: where it lives is the project's decision.

## 2. Open the window and listen

Keep the window and the events apart.

1. Open the window as a background command: `folio open plan.md`.
2. Read the events until `done`. The window tells the person whether you listen and what you
   do about each choice and question, so what you do not say, they see as silence.
3. While the window is open, run every long command (a build, tests, a search) in the
   background too: you must be free to take the next event.

**Claude Code** (has the Monitor tool): watch the events under Monitor.

```
Monitor: folio review plan.md --no-window --json
```

It prints one JSON line per event (`question`, `reply`, `pick`, `accepted`, `rejected`,
`closed`, `edited`, `done`); the last line is the result. Each event has an `id`; the highest
id you saw is your cursor. When the Monitor ends before `done`, start it again at once from
that cursor:

```
Monitor: folio review plan.md --no-window --json --resume <last id>
```

It first prints again (`"again": true`) each choice you have not completed, then goes on after
the cursor. It never opens a second window; do not run `folio open` again while the window is
open. If you lost the cursor, start with no `--resume`: every open question and unfinished
choice comes.

**An agent with no Monitor** (Codex and others): loop on `folio wait`.

```sh
folio wait plan.md --json                      # pending questions now, or wait up to 30 s
folio wait plan.md --since <cursor> --json     # what came after the cursor
```

Each call returns `{"cursor": N, "events": [...]}`. Handle what came, then call it again with
the new cursor, also when nothing came. Stop at `done`. A choice you did not acknowledge, or
left for two minutes, comes again (`"again": true`). `folio pending plan.md --json` lists every
question that still waits.

## 3. Answer each question

For every `question` event, in this order:

```sh
folio working plan.md --to t0001.1 --note "reads src/store.rs"   # at once: the window shows it
# read the code you need
folio answer plan.md --to t0001.1 "Short answer, in the person's language."
```

- Answer briefly, in the person's language; they read on while you work.
- When the text of the plan should change, change it, do not only explain:
  - `folio suggest plan.md --to t0001.1 --base <version> "new words for the quote"`: the
    person accepts or rejects it;
  - or rewrite a block you wrote: `folio revise plan.md steps --base <version> -` with the
    new body on stdin.
  - The version is in the event (`version`) or in `folio show plan.md --json` (`versions`).
- Exit 5: the block changed meanwhile. Read it again (`folio show`) and redo on the new
  version. Exit 4 after Done: the result stands; `folio result plan.md --json` has it.

## 4. Take each choice

Every choice of the person is a `pick` event of its own: another option, their own words, or
your option confirmed. `block` is the decision, `text` the answer, `rewrite` the blocks that
must follow it. For every `pick`, in this order:

```sh
folio working plan.md --block store --event 7                    # at once, for every pick
folio working plan.md --block store --event 7 --rewrite steps    # only what you really rewrite
folio revise plan.md steps --base <version> -                    # each block, body on stdin
folio working plan.md --block store --event 7 --complete         # always, also with no edits
```

- Acknowledge first, before you think: reading the event does not tell the person that you
  saw it, only this call does. Acknowledge several picks one by one, each with its own event.
- `--rewrite` names a block that depends on the decision; repeat it for more. Say it again
  (with a `--note`) when the work takes over two minutes. `folio revise` takes the block off.
- Always finish with `--complete`. When the text already fits the choice, complete without
  edits: it frees the blocks marked `rewrite` for this choice. A block another choice still
  asks for stays marked. Until every mark is gone the person cannot press Done.
- Exit 5: the person chose again. Drop this event and take the newer one; it is in the
  message and comes as its own `pick`.
- After a restart, or when you are asked to go on: read the events again (section 2) and take
  every choice and question that comes, those with `"again": true` too.

## 5. Never

- Never decide a decision that waits for the person (`waits=...`).
- Never press Done (`folio done`): only the person finishes.
- Never write `q>` for the person, and never close their questions.
- Never edit the file by hand while the window is open: use folio's commands only (they
  lock the file and check versions).

## 6. At Done

The person presses «Done»; you get the `done` event. Read the result:

```sh
folio result plan.md --json
```

It has the chosen options, the accepted and rejected suggestions and the open threads. Go on
with the work by it. Decisions about how the product behaves may be proposed for the
project's memory.
