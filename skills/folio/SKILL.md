---
name: folio
description: Show the person a plan, a design or a set of decisions as a folio file in folio's window, and answer their questions there while they read. Use it when you have a plan or decisions the person should read and decide on, or when the person asks to open a plan, show a draft, or discuss and write a document together. Not for a yes/no or two-way question, not for code review, and never where no person is (CI, night runs, CM Runs).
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
- for code review or notes on other files: Plannotator stays for that;
- where no person is (CI, a night run, a CM Run): there use only `--no-window`, or no folio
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
2. Read the events.

**Claude Code** (has the Monitor tool): watch the events under Monitor.

```
Monitor: folio review plan.md --no-window --json
```

It prints one JSON line per event (`question`, `reply`, `pick`, `accepted`, `rejected`,
`closed`, `edited`, `done`); the last line is the result. Each event has an `id`: that is
your cursor. When the Monitor ends before `done`, start it again from the last id you saw:

```
Monitor: folio review plan.md --no-window --json --resume <last id>
```

It never opens a second window; do not run `folio open` again while the window is open.

**An agent with no Monitor** (Codex and others): loop on `folio wait`.

```sh
folio wait plan.md --json                      # pending questions now, or wait up to 30 s
folio wait plan.md --since <cursor> --json     # what came after the cursor
```

Each call returns `{"cursor": N, "events": [...]}`. Answer what came, then call it again with
the new cursor. Stop at `done`. `folio pending plan.md --json` lists every question that
still waits.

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
- A block marked `rewrite` (a choice it depends on changed) must be revised before Done.
- Exit 5: the block changed meanwhile. Read it again (`folio show`) and redo on the new
  version. Exit 4 after Done: the result stands; `folio result plan.md --json` has it.

## 4. Never

- Never decide a decision that waits for the person (`waits=...`).
- Never press Done (`folio done`): only the person finishes.
- Never write `q>` for the person, and never close their questions.
- Never edit the file by hand while the window is open: use folio's commands only (they
  lock the file and check versions).

## 5. At Done

The person presses «Done»; you get the `done` event. Read the result:

```sh
folio result plan.md --json
```

It has the chosen options, the accepted and rejected suggestions and the open threads. Go on
with the work by it. Decisions about how the product behaves may be proposed for the
project's memory.
