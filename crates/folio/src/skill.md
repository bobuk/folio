# folio: discuss a plan with the person while they read it

Use folio when you have a plan, a design or a Draft the person should read and decide on.
They read it in folio's window, select words and ask; you answer in the same file.

## 1. Write the plan as a folio file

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

- A block starts at a heading with `{#id}`. Keep ids short and stable (`goal`, `p1`, `r1`).
- A decision is a heading with `.decision` and a task list of 2 to 6 options. Mark your
  recommendation with `{rec}`. Pick it yourself with `folio pick plan.md store a` when the
  choice can be undone and stays in scope; else add `waits=irreversible`, `waits=scope` or
  `waits=norec` (no recommendation): then only the person decides.
- `depends_on=store` marks a block to rewrite when that choice changes.
- Never write `q>` / `a>` / `s>` lines by hand: use the commands below.
- Write in the person's language. folio itself writes no words of any language.

## 2. Listen for questions

**Claude Code** (has the Monitor tool): start the review in the background and watch it.

```
Monitor: folio review plan.md --json
```

`folio review` opens the window and prints one JSON line per event (`question`, `reply`,
`pick`, `accepted`, `rejected`, `closed`, `edited`, `done`); the last line is the result.
Each event has an `id`: that is your cursor. When the Monitor ends before Done, go on with
`folio review plan.md --resume <last id>`: it does not open a second window.

**An agent with no Monitor** (Codex and others): loop on `wait`.

```sh
folio wait plan.md --json                     # pending questions now, or wait up to 30 s
folio wait plan.md --since <cursor> --json     # what came after
```

Each call returns `{"cursor": N, "events": [...]}`. Answer what came, then call it again with
the new cursor. Stop when you get `done`. `folio pending plan.md --json` lists every question
that still waits, whatever the cursor.

## 3. Answer each question

```sh
folio working plan.md --to t0001.1 --note "reads src/store.rs"   # the window shows it
folio answer plan.md --to t0001.1 "Short answer, in the person's language."
```

- Answer briefly; the person reads on while you work. The same answer again changes nothing.
- When the text should change, suggest instead of only explaining:
  `folio suggest plan.md --to t0001.1 --base <version> "new words for the quote"`.
  The block's version is in the event (`version`) or in `folio show plan.md --json`.
- To rewrite a whole block: `folio revise plan.md steps --base <version> -` with the new body
  on stdin. A block marked `rewrite` (a choice it depends on changed) must be revised before
  Done.
- Exit 5 means the block changed meanwhile: read it again (`folio show`) and redo on the new
  version. Exit 4 after Done: the result stands; `folio result plan.md --json` has it.

## 4. At Done

The person presses «Done». You get the `done` event with the result: chosen options,
accepted and rejected suggestions, open threads. Work from it.
