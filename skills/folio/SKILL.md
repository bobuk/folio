---
name: folio
description: Show the person a plan, a design or a set of decisions as a folio file in folio's window, and answer their questions there while they read. Use it when you have a plan or decisions the person should read and decide on, or when the person asks to open a plan, show a draft, or discuss and write a document together. Not for a yes/no or two-way question, not for code review, and never where no person is (CI, unattended runs).
---

# folio: discuss a plan with the person while they read it

folio keeps a plan as a Markdown file. The person reads it in folio's window, selects words
and asks, or gives an instruction; you answer, or do the work, and say so in the same file. At
Done you get their choices and the work that remains.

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
folio new --title "Short title" --stdin <<'EOF'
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
```

It prints the path of the file, for example `/work/app/.folio/short-title.md`. That path is
`<file>` in every command below; quote it when it has spaces. Then check it:

```sh
folio check <file>
```

- The file goes to `.folio/` at the root of the project, or to `~/folio/` outside of one. Give a
  path (`folio new docs/api.md ...`) only when the person or the project wants it there.
- Every block starts at a heading with `{#id}`. Keep ids short and stable (`goal`, `p1`, `r1`).
- A decision is a heading with `.decision` and a task list of 2 to 6 options. Mark your
  recommendation with `{rec}`.
- The question, each option, the own answer and the reason are Markdown: use lists, tables and code
  where they help. Indent what belongs to an option under it, and keep `- own:` after the last option.
- Keep `{#o0001}` at the end of an option's first line when you rewrite a decision: the person's
  questions hold on to it. Do not write such ids yourself.
- Decide yourself what can be undone and stays in the task's scope:
  `folio pick <file> store a` (it is written as `by=agent`; the person can change it).
- Add `waits=` only when the decision must wait for the person: `waits=irreversible` (it
  cannot be undone), `waits=scope` (it changes what the task is) or `waits=norec` (you have
  no recommendation).
- `depends_on=store` marks a block to rewrite when that choice changes.
- Fix every error of `folio check`.
- Write in the person's language. folio itself writes no words of any language.
- Never put secrets, keys or the contents of `.env` files into the file.
- Do not commit or publish the file yourself, and change no `.gitignore` for it: that is the
  project's decision. Folio keeps its own files outside of the project.
- `folio list --json` finds a document made earlier: `path`, `title`, `done`, `waiting`.

### Ordinary Markdown that is there already

When the person wants to discuss a Markdown file they have, do not convert it and do not copy it: give its own path
to every command.

```sh
folio open notes.md                             # in the background, as below
folio show notes.md --json                      # the blocks and their ids
folio review notes.md --no-window --json        # or: folio wait notes.md --json
folio answer notes.md --to t0001.1 "..."
```

- Folio never writes its text: `revise`, `suggest`, `add` and `remove` are refused (exit 4). When the text must
  change, edit the file with your own tools, then say so with `folio answer`. Threads find their words again.
- What was said is in `.folio/notes.md.annotations.json`. Never edit that file, and never run `folio fmt` on the
  document unless the person asks for a folio file.
- A list of checkboxes is text. Only the person makes it a decision, in the window; then its `pick` comes to you like
  any other. Before that, do not treat a mark in it as their choice.
- When the person wants the result as plain Markdown: `folio export notes.md --output notes.clean.md`, with
  `--include-options` and `--include-discussion` when they ask for these. PATH must be a new file. It works for folio
  files too.

## 2. Open the window and listen

Keep the window and the events apart.

1. Open the window as a background command: `folio open <file>`.
2. Read the events until `done`. The window tells the person whether you listen and what you
   do about each choice and question, so what you do not say, they see as silence.
3. While the window is open, run every long command (a build, tests, a search) in the
   background too: you must be free to take the next event.

**Claude Code** (has the Monitor tool): watch the events under Monitor.

```
Monitor: folio review <file> --no-window --json
```

It prints one JSON line per event (`question`, `reply`, `instruction`, `kind_changed`,
`withdrawn`, `pick`, `accepted`, `rejected`, `closed`, `edited`, `restore`, `undo`, `done`); the last line is
the result. Each event has an `id`; the highest id you saw is your cursor. One with `superseded` is void: a later
event took its place, so do nothing for it. When the Monitor ends before `done`, start it again at once from
that cursor:

```
Monitor: folio review <file> --no-window --json --resume <last id>
```

It first prints again (`"again": true`) each choice you have not completed and each open
instruction, then goes on after the cursor. It never opens a second window; do not run `folio open` again while the window is
open. If you lost the cursor, start with no `--resume`: every open question, open instruction
and unfinished choice comes.

**An agent with no Monitor** (Codex and others): loop on `folio wait`.

```sh
folio wait <file> --json                      # pending questions now, or wait up to 30 s
folio wait <file> --since <cursor> --json     # what came after the cursor
```

Each call returns `{"cursor": N, "events": [...]}`. Handle what came, then call it again with
the new cursor, also when nothing came. Stop at `done`. A choice or an instruction you did not
acknowledge, or left for two minutes, comes again (`"again": true`). `folio pending <file> --json`
lists every question that still waits and every open instruction.

**So the person can call you back**: when you are gone or silent, the window can start you again in this
very conversation. In Claude Code and Codex `folio open`, `review` and `wait` bind this conversation to
the document by themselves: Claude Code to read the folder and answer, Codex to edit in the project too (its
read-only sandbox cannot write an answer). Bind it yourself, right after you open it, only when Claude Code
should also edit files, when this session has limits that are not in its settings, or
when `folio agent binding <file>` names nobody. Bind only what you may do in this conversation, never more,
and name what you must not touch:

```sh
folio agent bind <file> claude --conversation "$CLAUDE_CODE_SESSION_ID" --access edit
folio agent bind <file> codex --conversation "$CODEX_THREAD_ID" --access edit
```

- Run it in the folder you work in. Claude Code: `--access read` when you may only read; one
  `--deny "Read(private/**)"` for each limit of this session that is not in its settings.
- Never guess the id or take the latest one. When the variable is empty and you do not know the id, leave
  `--conversation` out: the person is asked to begin a new one.
- Another agent: `folio agent bind <file> other --name NAME --program PATH --access read`, only for a
  program that speaks folio's call protocol (docs/commands.md).
- When it is refused, tell the person why in the chat and go on: they can copy the request by hand.
- The person allows the start themselves in the window. Never bind another agent or a wider right to
  get around a refusal.

When `folio wait` or `folio review` ends with `taken` (exit 4), the person called an agent for this
document: stop listening and write nothing more. When they ask you to go on later, read the queue again
first (`folio wait`): what has an answer needs no other.

**When you are the called agent** (`FOLIO_RUN` is set), the request says what to do: take the queue
once with `folio wait <file> --json`, do sections 3 to 5, and end your turn. The window is open already,
folio watches the document and calls you again. A command that says the call is over: stop at once.

## 3. Answer each question

For every `question` event, and a `reply` with `"kind": "question"`, in this order:

```sh
folio working <file> --to t0001.1 --note "reads src/store.rs"   # at once: the window shows it
# read the code you need
folio answer <file> --to t0001.1 "Short answer, in the person's language."
```

- Answer briefly, in the person's language; they read on while you work.
- A question or an instruction on a decision may name its `part` (`question`, `option_label`,
  `option_text`, `own`, `reason`), the `option` (an id) and `part_text`: answer about those words, also
  when nobody chose that option; `block_text` has only the current answer.
- When it has `selected`, the person selected more than `quote` says: `selected.text` is all of the words and
  `selected.blocks` the blocks they are in; with `selected.of` they are words of that message. Answer about
  all of them, and change every one of those blocks that needs it.
- When the text of the plan should change, change it, do not only explain:
  - `folio suggest <file> --to t0001.1 --base <version> "new words for the quote"`: the
    person accepts or rejects it;
  - or rewrite a block you wrote: `folio revise <file> steps --base <version> -` with the
    new body on stdin.
  - Take out a block you wrote when nothing needs it: `folio remove <file> old --base <version>`.
    It is refused while a thread or a `depends_on` points at the block.
  - The version is in the event (`version`) or in `folio show <file> --json` (`versions`).
- A thread follows its words when you change or move them; `block` in the event is where they are now.
  Change the words of an open question only when the answer asks for it, and keep them recognizable: when they
  are gone or stand in several places, the person must choose the place by hand, and nobody can accept a
  suggestion there. A suggestion made before its thread went to another block is stale: make a new one.
- Exit 5: the block changed meanwhile. Read it again (`folio show`) and redo on the new
  version. Exit 4 after Done: the result stands; `folio result <file> --json` has it.

### Say why you change a block

The window shows the person each block you changed since they read it, old words against new. Say why
with `revise`, `add` and `remove`, when there is a reason they know:

```sh
folio revise <file> steps --base <version> - --reason-decision store --reason-choice b
folio add <file> risks --after steps "Large files are slow." --reason-message t0002.1
folio remove <file> old --base <version> --reason "The import comes later"
```

- `--reason-decision` with `--reason-choice` (the label, id or number of the chosen option, or `own`): the
  choice you follow. Exit 5: it is not the answer now; read the document again.
- `--reason-message`: the instruction you do.
- `--reason`: a few words in the person's language, when neither fits. Name only true reasons: folio
  guesses none, and no reason is better than an invented one.

## 4. Do each instruction

An event with `"kind": "instruction"` and `"state": "open"` (`instruction`, or `kind_changed` when
the person made an earlier message one) asks for work, not for an answer. In this order:

```sh
folio working <file> --to t0002.1 --note "adds the test"        # at once
# do the work: change the code, run what checks it; revise the plan where it must say so
folio report <file> --to t0002.1 --activation 1 "Added tests/old.rs; it passes."
```

- Do the work first, then report. Never report what you plan to do. The report names the
  concrete change: the file, the block, the check that passed.
- When you cannot do it, say so with the reason, and do not leave it silent:

  ```sh
  folio report <file> --to t0002.1 --activation 1 --not-performed "The old format has no version to test."
  ```

- `--activation` is the `activation` of the event. Only this report completes an instruction: an
  answer, `folio working`, a suggestion the person accepts, or a closed thread does not. You may
  answer in the thread as well.
- An instruction in a closed thread is still work. Report there; it does not open the thread.
- `withdrawn`: the person took it back. Stop the work and do not report. When it waits as a
  question then, answer it.
- Exit 5: the person withdrew it or gave it again. Read `folio pending <file> --json` and go by the
  `activation` there. The same report again is safe; another one on a finished instruction is exit 4.
- Never change the kind of a message (`folio kind`): only the person does.

## 5. Take each choice

Every choice of the person is a `pick` event of its own: another option, their own words, or
your option confirmed. `block` is the decision, `text` the answer, `rewrite` the blocks that
must follow it. For every `pick`, in this order:

```sh
folio working <file> --block store --event 7                    # at once, for every pick
folio working <file> --block store --event 7 --rewrite steps    # only what you really rewrite
folio revise <file> steps --base <version> - --reason-decision store --reason-choice b   # each block
folio working <file> --block store --event 7 --complete         # always, also with no edits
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
  every choice, question and instruction that comes, those with `"again": true` too.

- When a command says on stderr that folio's files stay next to the document, an older folio still
  uses it. Nothing is lost and you go on as usual; tell the person to close the old window.

### When the person restores or undoes

`restore`: the person put back an earlier version of `block`. `undo`: they took back what they did in event
`undoes`; `action` says what it was (`pick`, `own`, `edit`, `restore`, `close`, `accept`). In this order:

1. Stop the work you do for the event in `undoes`, and for the words that are gone. A command for it is
   refused (exit 5).
2. Read the document as it is now: `folio show <file> --json`. What you remember, and any version you
   noted, is old. `block_text` and `version` in the event are the block after it.
3. On a decision it is a choice like a `pick`: acknowledge it, rewrite, and complete it with the `id` of this
   event, as above. Take the answer from the document, not from an earlier event.
4. Look at the blocks in `rewrite`, and at those with `depends_on` that you wrote for the old words. Rewrite
   only what does not fit any more. An `undo` leaves your own later edits where they are.

- The words now are what the person wants. Never put back the text they undid or restored over, not with
  `revise`, not with a new `suggest`. When you think it was right, say so in an answer when they ask.
- `undo` of `accept`: the suggestion waits for the person again, or is stale. Do not send it again by yourself.
- `undo` of `close`: the thread is open again. Answer what waits in it.

## 6. Never

- Never decide a decision that waits for the person (`waits=...`).
- Never press Done (`folio done`): only the person finishes.
- Never write `q>` for the person, never close their questions, and never take back their
  instructions.
- Never bring back by yourself a text or a choice the person undid or replaced with an earlier version.
- Never bind a document you did not open, and never with more rights than you have now.
- Never create the tasks of the document yourself and never ask folio to: the person does it in
  the window (section 7).
- Never edit a folio file by hand while the window is open: use folio's commands only (they
  lock the file and check versions). Ordinary Markdown is the exception: folio does not write its text.

## 7. At Done

The person presses «Done»; you get the `done` event. Read the result:

```sh
folio result <file> --json
```

It has the chosen options, the accepted and rejected suggestions, the open threads, and two lists
of work:

- `instructions`: every instruction with its `state` and `report`. Each with `"remaining": true` is
  work you take now, in this session, as the person's request. The others are over.
- `inherited`: messages of an older file with no kind that nobody answered, all `"remaining": true`.
  Read each one: do what it asks, or ask the person in the chat when it is not clear.

The document is frozen after Done. Do the remaining work outside it: do not run `folio report`,
`folio revise` or `folio reopen` for it (they are refused, or undo the person's Done). Say in the
chat what you did about each one, and why you did not do one.

The window may stay open after Done: there the person turns the steps into tasks in CM, on GitHub or
in a Markdown file. Do not wait for it and do not close it. You can only read what they made:

```sh
folio tasks <file> --json
```

Each task has its `state`: `created` with a `link`, `failed` with an `error`, or `unresolved` when nobody
knows yet. Only the person's press in the window creates a task: no option does, so do not look
for one. Do not copy the tasks to CM, GitHub or a file yourself unless the person asks you in the
chat, and never write a `folio-task` mark. To help, say what failed and that **Tasks** in the window
(or `folio tasks <file>`) opens the preview again.

So that the steps become good tasks, write them as a list in a block with the id `steps` (or the class
`.steps`), one piece of work in each item, and put a block after another one with `depends_on`.

Go on with the rest of the work by the result. Decisions about how the product behaves may be proposed for the
project's memory.
