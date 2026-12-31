# folio: a Draft you discuss while you read it

folio keeps a plan or a Draft with its discussion. A person reads it in folio's native window (Rune),
selects words that trouble them and asks right there; the agent that opened it answers in the same place
while the person reads on. Decisions have options and a recommendation; only the ones that cannot be
undone, change the scope or have no recommendation wait for the person. On «Done» the agent gets the
result: chosen options, accepted and rejected suggestions, open threads, and what came of every
instruction the person gave.

Two hosts use one model: a Markdown file (standalone: a chat with a coding agent instead of Plannotator)
and CM (its Draft, kept in SQLite with an operation log). Sources: CM's Draft (decisions 44, 45, 157,
165–167, 257), the discussion of 2026-12-20 (CM `drafts/drafts-01-standalone.md`), Codex's review of v1.

**Done means:** every existing CM Draft goes through `folio-core` with no change of behaviour, and a
person can open a standalone file in a plain editor and lose nothing at the agent's next action.

## 1. Crates and modules

- `folio-core`, no GUI, no async runtime, no file needed:
  - `model`: Document, Block, Decision, Thread, Message, Suggestion, Anchor, ids, versions.
  - `ops`: `apply(&Document, Op, &Policy) -> Result<Changes>`. Pure. Every op carries its preconditions.
  - `readiness`: what still holds the document (waiting decisions, rewrites, open threads); the rule is a
    `Policy` the host gives (standalone allows open threads at Done; CM does not, decisions 157/166).
  - `markdown`: parse and print the file format (§3), span-based and lossless.
  - `result`: the immutable outcome (CM's Spec is built from it), and the history of a done document that the
    person changed (§2, «After Done»).
  - `lookup`: where the words of a thread are now (§2, «Lookup»): one answer for all who ask.
  - `tasks`: the tasks of a finished document (§9): the rules, the person's edits, the preview and the
    exact words that go out. It sends nothing.
- `folio-look`: CM's look as a library (moved from CM.app: decisions 149, 297, 300): 13 built-in themes
  as tokens, light and dark, theme files (CM tokens, VS Code, base16), the mode, the text size, the
  rune-kit Kit of each, and CM.app's saved look (its prefs keys and file). CM.app and folio-ui both draw
  with it.
- `folio-ui`: the Rune view. It gets a snapshot and sends typed actions through a `Host` trait; it never
  reads files. Two hosts: `FileHost` (in `folio`) and CM.app's daemon client. The host also gives CM's
  look (`Host::look`), which the window follows live, and may restyle the page in it (`Host::restyle`:
  text styles, surfaces, spacing, the colours of a choice and of the main button); the defaults are
  folio's own (`folio_look::Page::of`). A host may keep what the person typed and did not send
  (`Host::unfinished`, `keep_unfinished`, `discard_unfinished`; §7): the defaults keep none. A host may
  follow what the agent changed since the person read it (`Host::changes`, `read_changes`; §4, §7): by
  default it does not, and a block is new while its `seen` is false. A host may keep the versions of
  every block and take back what the person did (`Host::history`, `block_history`, `act`, `preview`,
  `revert`; §4, §7): by default it does neither, and the window has no «История» and leaves ⌘Z alone. A host may
  call the agent of the document (`Host::calling`, `call_agent`, `stop_agent`; §5.1): the defaults call
  nobody, and the window of such a host, CM's too, has no part of it. A host may make tasks of a finished
  document (`Host::tasks`, a `TaskDesk`; §9): by default there is none, and the window is as it was. A host
  may turn on code, diagrams and images (`Host::code_media`) and give the image files of its document
  (`Host::image_files`, an `ImageFiles`; §7): by default neither, and the window is as it was, to the pixel.
  A host may say how much the window moves (`Host::motion`; §7.2): by default everything does.
  A host may keep a text that is not folio's to write (`Host::text_edits`, `checklists`, `make_decision`,
  `lost_choices`; §3.1) and save clean copies (`Host::clean_copy`, `save_clean_copy`; §9.1): by default the text
  is edited in the window as ever, and none of these parts is there.
  A host may let the person's other devices in to its document (`Host::sharing`, a `ShareDesk`; §10): by
  default there is none, and the window shows nothing of it.
  A host may let the person change a done document (`Host::edits_done`, `done_history`; §2 «After Done», §7): by
  default it does not, and a done document is read, or opened again.
  A host may tell the person what happened while they were elsewhere (`Host::notifications`, a
  `NotificationDesk`; §7.1): by default there is none, and the window has no button for it and asks the
  system for nothing.
- `folio`: the binary: CLI and the window, the file host, the list of documents, the question queue (§5),
  and the computer's end of a document on another device (§10).

CM keeps its own: `RequestId`, the TicketPlan, Tickets and Runs, SQLite history, auto-accept,
the Analyst's rights. CM stores `CmDraft { document, request, plan, lifecycle, done_history }` and its op log in one
transaction as today (`cm-store/src/drafts.rs`).

MIT, Rust 2024. Spruce's rules: libraries first, tests with insta/rstest/proptest, each test in its own
temp folder, no sleeps for timing, files under 600 lines (aim for 300).

## 2. The model

- **Document**: front matter (title, state open|done, done_at, unknown keys kept), TL;DR
  (`decided`, `from_you?`, `risk?`), ordered blocks, threads.
- **Block**: id, section (`goal`, `what`, `bounds`, `check`, `finding_out`, or none for standalone), heading,
  attributes, author (`person`, `agent`, `daemon`; CM names its agent the Analyst), `depends_on`,
  `rewrite` flag, `seen` flag, content = text or Decision.
- **Two versions.** `content_version`: the first 128 bits (32 hex) of SHA-256 over the heading, the
  meaningful attributes (class, `waits`, `by`, `product`, section, `depends_on`) and the body; computed,
  never stored in the file; every op that changes a block names it as `base`. `revision`: a number that grows
  with every applied op, for the op log of a host that keeps one (CM). Neither replaces the other.
- **Decision**: question text, 2–6 options with unique labels, at most one `recommended`, at most one
  `chosen`, `own` (the person's own answer, kept apart from the options; while it is set it is the
  answer, and the option it replaced is not chosen), `reason`, `decided_by` `decided_by`
  (`person`, `agent`), `confirmed_at` (the content_version the person's choice was made on: a later change of
  the question or the options voids it), `waits` (`irreversible`, `scope`, `norec`), `product`.
  It waits while `waits` is set and there is no valid person confirmation, or while nothing is chosen.
  The agent's choice by its recommendation is an explicit `chosen` with `decided_by = agent`: `recommended`
  alone never counts as a choice. A changed choice marks blocks whose `depends_on` names it `rewrite`;
  confirming the same option again changes nothing (keeps CM's plan). The agent may settle a choice
  (op `Settle`, standalone): the blocks it names lose `rewrite`, their words and author stay.
- **Parts of a decision**: `question`, `option_label`, `option_text`, `own`, `reason`. An option has a
  persistent id (`o` + 4 base32 chars) from the first question on its label or text; until then it has none,
  and nothing asks for one. The id is the option's identity: not its place, not its label. It is no words, so
  it is in neither `content_version` nor the version of `by=person@…`. A `revise` that leaves an id
  out keeps it on the option whose label and text stay the same; any other option with no id is a new one, and
  never gets an id that a thread names.
- **Thread**: a stable id (`t` + 4 base32 chars), its block, an Anchor, state (`open`, `closed`), messages.
  **Message**: id (`<thread>.<n>`), author, text, `in_reply_to` (for an answer: the question it answers);
  the person's also have a `kind` (`question`, `instruction`, or none) and `activations` (below).
  **Suggestion** (inside a thread): id (`s` + 4 chars), base content_version, the new text, status
  (`proposed`, `accepted`, `rejected`, `stale`), kept after it is decided so the result can list it.
- **Selected words.** A comment holds to one place. When the person selected more than that place says, the message has
  them too (`Message.selected`, optional): the whole `text` as it is in the source, the `blocks` it is in, and for
  words of a message its id, `of`. Words over several blocks or parts of a decision hold to the first of them; words of
  a message are a reply in its thread, and a new question on the block when that thread is closed. They come by the op
  `Quoting { selected, say }` around an `Ask`, `AskPart` or `Reply`; blocks that are not there are left out.
- **Kind and instructions.** A question wants an answer, an instruction wants work. A new message is a
  question unless the person says otherwise, and its kind is always stored. An **activation** is one time
  the message became an instruction, numbered from 1; it is `open`, `completed`, `not_performed` (each of
  these two with the agent's report, never blank) or `withdrawn`.

  | From | Op | To |
  |---|---|---|
  | — | the person writes an instruction | activation 1, `open` |
  | question, or a message with no kind | the person: `SetKind` instruction | a new activation, `open` |
  | `open` | the agent: `Report` completed, on the current activation | `completed` |
  | `open` | the agent: `Report` not performed, on the current activation | `not_performed` |
  | `open`, `completed`, `not_performed` | the person: `SetKind` question | `withdrawn`; the report stays |

  Nothing else changes a state: not an answer, `working`, a suggestion, its acceptance, or the end of the
  thread. Both ops work in a closed thread and do not open it. Only the person changes a kind; only the
  agent reports. A report names the message and the activation it is about: the same report again is a
  no-op, another one on a decided activation is refused, and one on an activation that was withdrawn or
  is not the current one is stale. Earlier activations stay with the message. An instruction is no
  question: it does not hold Done under any policy. A withdrawn one in an open thread waits for an answer
  as any question does.
- **Messages with no kind** (files older than the kinds, or typed by hand): folio does not guess. The
  person's messages after the last message of the agent, or all of them when it wrote none, are
  **inherited** unfinished work, in open and closed threads. An explicit question or instruction is
  never inherited, and an unrelated edit never gives a kind to an old message.
- **Outcome**: beside decisions, suggestions and open threads, `instructions` (every message that was one:
  message, thread, block, quote, part of a decision, text, state, `remaining`, activation, report, `history`
  of the earlier activations) and `inherited`. `remaining: true` is work still to do. Done freezes it: no kind, report or
  withdrawal after it until the document is opened again.
- **Anchor**: block, quote, a short prefix and suffix (up to 24 chars each), character offsets at the time.
- **Lookup** (`Document::find`): the block, part and characters where an anchor's words are now, or `whole_block` (no
  quote), `ambiguous` (they fit several places) or `orphaned` (none is good enough). First the exact words with their
  whole context in the anchor's block; then the same or almost the same words there; only then the text of other
  blocks, by stricter rules. A place needs enough agreement of words and context and a clear lead over every other
  one; the offsets never choose. The limits are constants of `folio_core::lookup`, listed in docs/format.md («Where a
  thread's words are found»). No thread moves into a decision by itself.
- **One place for all**: the window, `folio check` and `pending`, the preview of a suggestion and `accept` ask the
  lookup. `accept` puts the new words at that place alone, never over the whole block; it is refused, with nothing
  changed, when the place is uncertain (`suggestion.anchor`) or the suggestion is stale. A thread that goes to another
  block, by itself or by hand, makes its open suggestions `stale` for good, also at an equal version.
- **Ops `Reanchor` and `ReanchorPart`** move a thread by hand, in its block or to `block`; `Reanchor` with `base` is
  refused when that block changed since the words were picked. All else of the thread stays, its ids too.
- **Anchor on a part**: also the part and, for a label or a text, the option's id; the quote, its context and the
  offsets are of that part's text. The lookup stays in that part of that option: when the part, the option or the
  quote is gone it is `orphaned`, when the quote fits more than once `ambiguous`; it never falls back to another part
  or to the whole decision. An anchor with no part means what it meant: the words of the answer (the chosen option's
  text or the own answer), or the whole decision.
- **Op `AskPart`** (and `ReanchorPart`) brings the words as the person saw them: the part, its text, the range
  and, for an option, the option. They are looked for in the document as it is now, so a change after the
  words were picked moves the question with them or refuses it (`part.text`, `part.option`, `part.gone`,
  `part.moved`); coordinates of an old text never land on other words. `Ask` and its meaning are unchanged.
- **Op `Remove`** takes a block out on its content_version. It is refused while the block has a thread, open or
  closed (`remove.thread`), while another block names it in `depends_on` (`remove.depends_on`), and to the
  agent when the person made the decision. Nothing that points at the block is left behind.
- **What a reader sees of a block** (`Passage`: the heading, the text or the parts of the decision) and how
  two of them differ (`BlockChange`, with the agent's `Reason`s) are types of the model, not a part of the
  document: a document keeps no history. A saved version (`Version`, with its `Writer` and `Cause`) and a
  `BlockHistory` are such types too; the host keeps them (§4).
- **Ops `Restore` and `Undo`** are the person's alone, and each is a new change, never a step back in time.
  - `Restore` puts the heading and the content of a version into its block, on the block's `content_version`; of
    a decision the question, the options, the recommendation, the answer and the reason. The id, the place, the
    section, the other attributes, `depends_on`, the other blocks and every thread and message stay. Quotes and
    parts of a decision are looked up in the new words by the rules above: one with no sure place is
    `orphaned` or `ambiguous`, never wider than it was.
  - A confirmation is never restored. When the words of the decision change, the decision has none after it, also
    when the person had confirmed these very words before; the same words with the same answer keep theirs.
  - `Undo` takes an `Action`, what one op of the person changed: an answer, the words of a block, an accepted
    suggestion or a closed thread. Only that goes back. The earlier answer, or none, comes back with its
    confirmation only when the question and the options are word for word the same; else it is refused
    (`undo.wording`). Words go back line by line around what others wrote since; an overlap is refused
    (`undo.over`). A thread opens with all its messages. An accepted suggestion is proposed again with its text
    and anchor, or is `stale` when its place in the words is not sure any more.
  - Both set `rewrite` anew: on the blocks that depend on a changed answer and do not say what it needs; off
    those marked for the change alone that is taken back, unless another decision still asks for it.
  - `preview` gives the document after the op and all it would change, and writes nothing. The same `Preview` is
    the guard of the op: when it would do something else by then, nothing is written (`Stopped::Moved`).
- **Readiness** (Done for standalone, Accept for CM): no waiting decision, no `rewrite` block, a document
  with at least one block, and (CM policy) no thread whose last message is a question.
- **After Done** a document takes only `Seen` and `Reopen`. A host may give the person more
  (`Policy::person_edits_done`, false in both policies; `Policy::with_done_edits`): `Edit`, `Pick`, `Own`, `Ask`
  (`AskPart` too) and `Reply`, at any time after Done. There is no deadline: the model has no clock.
  - `apply` decides, whatever a window shows. Every other op, and every op of the agent or the daemon, is refused
    (`done`). The preconditions are those of an open document: a stale `base`, a missing block, option or thread
    and a closed thread refuse the op.
  - The state and `done_at` stay. The rest is as before Done: the revision grows, and a changed choice marks the
    blocks that depend on it `rewrite`, which holds nothing any more.
  - The same words, or the same choice of the person again, are a no-op: nothing changes, the revision neither.
    A choice of the agent that the person confirms is a change.
  - Each op that changed something gives one record, `Changes::done_edit` (`DoneEdit`): `revision` (of the document
    after it), `by`, `op` (`edit`, `pick`, `own`, `ask`, `reply`), `block`, `old` and `new` words; of a decision
    `old_choice` and `new_choice` (the option's index and label, its id when it has one, or `own`, and who decided);
    of a message `thread` and `message`, and no `old`. A refused op and a no-op give none.
  - `DoneHistory` is the outcome as it was at Done and the records in order. `DoneHistory::after` makes the next one
    from the last and the `Changes` of an op; the host saves it with the document, in one step, so a save that
    fails leaves both as they were. It has no limit and nothing is taken out of it: every earlier text is in it.
    It is not the history of the blocks (§4), which is bounded and is about work before Done.
  - The history belongs to one Done. `Reopen` ends it (a host that wants it longer keeps its last saved one), and
    the next Done starts another. A document done before its host kept one gets it at its next op, from what it says then.

## 3. The file format

```markdown
---
folio: 1
title: Черновики отдельным инструментом
state: open
---

## Цель {#goal .goal}

A paragraph about it.

q> {#t7f2.1 «отдельным инструментом» ctx="…ми: |отдельным инструментом| вне…"}
q> а почему не внутри CM?
a> {#t7f2.2 re=t7f2.1}
a> Потому что так им можно пользоваться и вне CM.

### р1. Имя {#r1 .decision waits=norec by=person@3fa9…}

Как назвать инструмент?

- [x] а) folio — лист с пометками
- [ ] б) quill — перо {rec #o0001}
  - коротко
- [ ] в) margin — поля
- own:

Мне ближе б), но это вкус.
```

- **Extensions only outside code**: folio reads its lines only where Markdown has a paragraph (pulldown-cmark
  events with offsets): inside fenced or indented code they are plain text. `\q>` at the start of a line is
  a literal `q>`.
- **Blocks**: a heading with `{#id}` starts a block, up to the next heading with an id. Attributes are
  Pandoc-style `{#id .class key=value}`. Text before the first block is the preamble. Headings without an id
  are text of their block. `folio fmt` adds missing ids only when asked, shows the change first
  (`--dry-run`), and refuses when it would move threads to another block.
- **Threads**: lines starting with `q>` (person) or `a>` (agent) inside a block. The first line of every
  message is its id line in braces; the window and `folio show` hide it. The first message's id line holds
  the anchor (`«quote»`, `ctx`) and `closed` when the thread is closed; the thread id is the part before the
  dot. A message's text is the following lines with the same prefix (one space after `>` dropped; `q>`
  alone is an empty line). A thread ends at a blank line or a line that is not a thread line. Two questions
  in a row are two messages because each has its id line.
- **Kinds**: on the id line of a person's message `kind=question` or `kind=instruction`; for each
  activation N `state.N=open|completed|not_performed|withdrawn` and `report.N="…"`. A withdrawal after a
  report is `state.N=completed,withdrawn` (or `not_performed,withdrawn`). `kind=instruction` alone, typed
  by hand, is open. The prefixes stay `q>` and `a>`. No kind stays no kind until the person gives one.
- **Selected words**: on the id line of a person's message `selected="…"`, `blocks="goal steps"` and `of=t0001.2`. They
  say all the words of a comment that its anchor does not. A folio that does not know them reads the thread as before.
- **Suggestions**: `s>` lines inside a thread, the first is `s> {#s1a2 base=<version> status=proposed}`.
- **Decisions**: a block with class `.decision`. Options are the task list items; the label is the text
  before the first `)` when that is at most 3 characters, else the item's number; `{rec}` marks the
  recommended one; `[x]` the chosen one. `- own: text` (with `[x]` when chosen) is the own answer and is not
  an option. A decision has one `[x]`: an own answer takes it from the option, a later option takes it back
  and leaves `- own:` empty; `{rec}` stays where it is. folio 0.1.0 left `[x]` at the replaced option too:
  such a file reads with the own answer, and the next choice takes the old mark away. Attributes: `waits=…`, `by=person@<content_version>` or `by=agent`, `.product`.
- **Parts of more than one line**: what is indented under an option or `own:` is its text (nested lists,
  paragraphs after a blank line, tables, code); a nested task item is no option. The question is what stands
  before the first option, the reason what stands after the list. Blank lines (or a thread) between the options
  end no list: it goes on to the next box while it is loose (a blank line inside or between its items), has one
  item, or has its `- own:` still ahead, and always ends at `- own:`. A list of plain
  bullets before the first box is the question's. After a tight list with no `- own:` a task
  list is the reason, as in older files; a write that puts such a reason after a list with no own line adds
  `- own:` before it. `{rec}`, `{label=…}` and the option's id
  stand in one brace at the end of the option's first line: `{rec #o0001}`.
- **Part anchors**: the first id line of a thread has `part=` (`question`, `option_label`, `option_text`,
  `own`, `reason`) and, for the two of an option, `option=o0001`; `ctx` and `at` count in that part. A question
  that needs an id adds it to that option's first line and touches no other line. Checks: two options with one
  id (`option.duplicate`) and a part that does not name itself whole (`anchor.part`: an unknown name, an
  option missing or not wanted) are errors; an id that is none (`option.id`), and quotes that are gone or
  doubled in their part, are warnings. A file with no ids and no parts opens as it is and is not rewritten.
- **Anchors that moved**: reading a file writes nothing. The file host shows each thread where its words are now, and
  the next save of any op writes the certain places down (quote, `ctx`, `at`, the thread's lines under their new
  block). An uncertain anchor stays as it was written. Done documents stay as they are.
- **No guessing**: folio writes no words of a language into the file. States are attributes; the window
  draws «принято», «закрыто» and the like in the person's language from its settings.
- **Lossless**: the parser keeps byte spans; an op rewrites only the lines it owns, so CRLF, a BOM, a file
  with no final newline, YAML comments, unknown attributes and any Unicode survive. Tests: proptest
  `print(parse(s)) == s`, and for every op a locality test (bytes outside its lines unchanged) over that
  matrix.
- **`folio check FILE`**: diagnostics with line numbers (duplicate ids, bad attributes, a decision with one
  option or two `[x]`, orphaned anchors, broken `re=`). Exit 6 when the file is not folio, 7 on errors.

### 3.1. Ordinary Markdown

A UTF-8 file whose front matter has no `folio` key is ordinary Markdown. Every command and the window open it as it
is, with no `fmt`. A file that has the key is a folio file, also a broken one or one of another version: it gives
its errors and is never read as ordinary text. `check` still says that ordinary Markdown is not folio (exit 6), and
`fmt` makes a folio file of it, only when somebody runs it.

- **Its text belongs to whoever writes the file.** folio reads it and never changes a byte of it. Ops that write the
  text (`edit`, `revise`, `add`, `remove`, `suggest`, `accept`, restore and undo) are refused (exit 4), the window
  opens no editor on it, and it has no «История».
- **Blocks** are made in memory: one for each heading of any level (not inside a list or a quote), one (`top`) for the text before
  the first. A file with no heading is one block, an empty one has none. The id is the heading in lower case with
  `-` for what is no letter or digit; the same heading again gets `-2`, `-3`. A section that keeps its heading or its
  words after an edit keeps its id.
- **Nothing in it is folio's markup.** `q>`, `a>`, `s>`, `{#id}`, `.decision` and `{rec}` are words. The YAML is the
  person's: its `title` is the title, `state` in it says nothing. With no title the window shows the file's name.
- **What is said about it** is kept beside the file (§4), and is found again by the anchors of §2. An edit past folio
  moves a thread to its words when their place is certain. A thread whose words are gone or stand in several places
  keeps its words and says which of the two it is; one whose section is gone stands at the end of the page.
- **A list becomes a decision only with the person's consent.** The window offers «Сделать решением» under each task
  list of 2 to 6 items, all with boxes, outside code. The question shows the options and marks as the file has them.
  Until the person agrees, and after «Отмена», the list is text: it holds nothing, the agent hears nothing, and
  nothing is written.
  - One marked option is the choice. With none marked the decision waits. Of several the person chooses one first.
  - Consent and choice are one write. From then on the choice is in the annotations and the marks in the file are not
    read again; the file keeps them as they are.
  - When the list is gone, or is there twice with nothing to tell which, the decision stands at the end of the page
    with its options and its choice. It comes back with the list.
- Limits: a renamed or moved file starts with no annotations, and nothing carries them over. They are not synced
  between computers: the file beside the document goes only where the person takes it.

## 4. Writes and conflicts

- **Where a document goes.** Exactly where FILE says; `folio new` with no FILE makes it in `.folio/` at the
  root of the project (the nearest folder up with `.git`, a folder or a worktree's file, or `.jj`), outside of
  a project in `~/folio/`, and prints the path. The name comes from the title: letters and digits of any
  language in lower case, the rest as `-`; `plan.md` with no title; the first free number when it is taken
  (`plan-2.md`). Nothing is overwritten without `--force`.
- **Folio's own files** (its state) are in one folder of the person's: `~/Library/Application Support/folio/`
  on macOS, else `$XDG_STATE_HOME/folio/` or `~/.local/state/folio/`. Never in the project: there only the
  Markdown stays, and folio changes no ignore file, index or history. Never in the current folder: with no
  `HOME` a command that needs them is an error. A folder that a repository holds is passed over for the other
  of these; with none left it is an error before any write, and `XDG_STATE_HOME` names a safe one. In it:
  - `catalog.json` and `catalog.lock`: the list of documents (below);
  - `documents/<key>/` for each document, the key being a hash of its normalized full path with the
    extension: `lock`, `base`, `events`, `status.json`, `unfinished.json` (§7), `changes.json` and `history`
    (below), `tasks.json` and `tasks.lock` (§9), `actions/` (§10), `conflict-<time>.md`, and `record.json` (which document it is,
    and which files are in use);
  - `calls/<key>/` for a document with an agent the person can call (§5.1): what may be started, and its runs;
  - `share/`: who may open what from another device, and the helper (§10);
  - `running/<pid>`: locked by each running folio of this version.
- **What is said about ordinary Markdown** (§3.1) is in `.folio/<file name with its extension>.annotations.json`
  beside the file: the threads, the decisions the person agreed to, the state, and what finds the sections again.
  `plan.md` and `plan.markdown` have one each. It is made at the first thing somebody says; to open, read, search or
  close makes nothing, also no `.folio/`. A link leads to the file it points to.
  - It is written like a document: under the same lock, preconditions checked on what the disk has then, whole or not
    at all. A write that fails is an error, no event, and nothing that shows as said. An op that says nothing new
    writes nothing.
  - One of another version, or that does not read, is never written over: every command says so.
  - The events, the status, unsent input and the rest are in the state above, by the same rules. There is no `base`,
    no history of blocks and no three-way merge: folio does not write the text.
- **The list** stays on this computer. A document comes in when `new`, `fmt`, `open` or any other command
  worked on it, once for a path; each use of a project also finds the documents in its `.folio/` and in
  `~/folio/`. Nothing searches the disk. Three groups: unfinished and done (changed last first), recent (all,
  opened last first; ones nobody opened come last). Only `new`, a conversion by `fmt`, `open`, `review` with
  its window and a choice in the list count as opening; reading, polling and status do not. Search is a part
  of the title (of the file's name when it has none) in any case. A row is read from the document: `state`,
  the decisions of readiness that wait, the time of the Markdown, and the watcher of §5. A document that is
  gone keeps its last title, state and path until the person forgets it, which removes only the row; one that
  does not read says why and hides no other.
- **Cooperating writers** (the window, the CLI, CM): an exclusive lock (`lock` of the state, flock), read, check
  the op's preconditions, apply, write a temp file, fsync, rename. Every op carries preconditions:
  `revise`/`suggest`/`remove` the block's content_version; `pick` the decision's content_version; `accept` the
  suggestion's id and base; `answer` the question message id it answers (`re=`); a repeated answer to
  the same message with the same text is a no-op (idempotent); `report` the message id and the activation.
  A failed precondition is exit 5 with the
  current version, and nothing is written.
- **A plain editor** ignores the lock. folio keeps the last version it wrote or read (`base` of the state). When
  the file on disk differs from it, the next op first merges three ways (base, disk, the op's result) by blocks
  and thread messages; a clash keeps both versions (the disk one wins, folio's lands in `conflict-<time>.md`
  of the state) and the window says so. A thread's place merges apart from its messages
  and state, so a move and a reply made at the same time both stay. Kinds and states merge with their message: two
  different changes of one message are a clash, and a file whose state lost what folio's last version said is one too,
  so a report never goes in silence. Limit, said plainly: an editor that saves an old copy over a newer file can lose
  what was written in between; folio sees it and keeps the lost part in the conflict file, but cannot stop it.
- **`remove`** is checked on the file as it is on the disk, edits by hand included: a question or a
  `depends_on` that somebody wrote there meanwhile refuses it. A thread counts at the block its words are in now.
- **What the agent changed and the person has not read** (§7) is in `changes.json` of the state, apart from
  the merge base. It is written under the document's lock, after the document, and only for what was really
  written: a refused op, a stale one, a repeat and a clash that kept the disk's version leave nothing; of a
  merge that took a part, that part.
  - Each block stands there once, against the words the person read last. More edits keep these words; an edit
    back to them, or the removal of an added block nobody read, takes the block off. A removed block keeps its
    words and its place.
  - Only an op of the agent makes a change. An op of the person (in the window or with `--as person`), a
    choice, an own answer, an accepted suggestion and an edit of the file by hand make none: they go into
    the words the person has read. In a block both changed, only the agent's words are left as changes, also
    where the two edits overlap.
  - **Reasons** are said by the agent, never guessed from `depends_on` or from the time: the answer of a
    decision, an instruction, a short text. A block keeps each different one until it is read.
  - Each state of a change has a version. «Read» names the version the person saw; a newer edit stays.
    Reading writes this file alone: the Markdown, the result, readiness, the questions, the events and what
    the agent acknowledged stay as they were.
  - A document with no such file has no changes. A file this folio cannot read is never written over: the
    agent's edit goes through, the command warns, and the window says so. No history of reading is kept.
- **The history of a block** is in `history` of the state, apart from what is read and unread: reading a change
  never takes a version away, and looking at a version reads no change.
  - JSON lines, one whole version each: its number, block, time, writer, cause, the agent's reasons, and the words
    (`Passage`). No version needs another one to be read or restored.
  - A block has none until it changes. Then its words before the change are saved first, then each version that was
    really written: by the window, a command, the agent, the part of a merge that got in, `folio fmt`. A refused
    op, a repeat, one that changes no words, a failed write and the side of a clash that went to the conflict file
    leave nothing.
  - An edit past folio is found by the next op or the next look at the history. Its writer is unknown and its time
    is when it was found; the cause says both. Looking again adds nothing. The old words put back past folio are
    found in the same way.
  - It is written after the document, under the same lock. When it cannot be, the op stands, the command warns and
    the window says so; the next op or look saves the words that are there then, as saved late.
  - **At most 10 MiB** for one document (`host::history::MOST`), all of the file counted. The oldest versions go,
    each whole. One that is too long alone stays in the list without its words, and says so.
  - A line that does not read is kept as it is, counted and shown as a warning; the others work. A file with another
    header is never written over. A document with no such file has no versions, and nothing in it changes.
  - The limit is of this file alone: the event log and the status have none, and lose nothing to it.
- **Restore and undo** (§2) are previewed with no write, then done under the lock: the preview is made again on
  the file as it is, and when it differs from the one the person saw, nothing is written and they see the new
  one. The op then goes the way of all ops, with the three-way merge and the conflict file above.
- **Files of folio 0.1.0** are next to the document: `<file>.lock` and `.folio/<stem>.base`, `.events`,
  `.status.json`, `.conflict-*.md`; builds after it add `.folio/<stem>.history` and `.folio/<file>.unfinished.json`,
  `.changes.json`, `.tasks.json`, `.tasks.lock`. An older window or agent knows only these, and holds the lock
  only while it writes, so a free lock does not say that it is gone. The first writer of this version takes both
  locks and moves the files when no older folio runs on the document (the list of processes: a `folio` that was
  started on this very file, less those in `running/`) and none left a sign for two minutes (an agent's `wait`
  loop has gaps with no process). It looks for these signs only when it has both locks, also after the move. Else, or when this cannot be told, the old files stay the only ones in use for
  everyone, the command says why on stderr, and later writers try again: a reader with each heartbeat, an open
  window every 30 seconds.
  - The move copies the files, reads the copies again, switches by one write of `record.json`, then removes
    what it copied. Broken off anywhere it goes on at the next write with nothing twice. The Markdown is not
    touched; event ids, cursors, choices, status and every conflict copy stay as they were.
  - Two sets that went different ways are never mixed: the log that goes on from the other stays in use, else
    the own one; the other set goes into `divergent-<time>/` of the state, and the command and the window say so.
    What only one set has is in use, whichever log is. Unfinished input follows no log: the words of both sets
    come together, place by place; only when both have other words for one place, the own ones stay in use and
    the other set is kept aside as above. Of two histories the one that goes on from the other stays in use. Two
    versions of `changes.json` or `tasks.json` do not mix: one that both sets had gives way to the other, else the
    other set is kept aside; a task it sent is found at the destination by its mark (§9).
  - Documents that shared a stem (`plan.md`, `plan.txt`) each take a copy; the last one removes the files.
  - Limits: a window idle for over two minutes on another computer or in another container is not seen; a
    folio of 0.1.0 started after the move begins files of its own, which are taken over when it ends.
- **A new kind of file about a document** is one more name in `Service`; `Paths::place` alone says where it is,
  and the move above takes it with the others.
- **Unfinished input** (§7) is `unfinished.json` of the state. It is the window's own note: no command reads
  it, no event says it, and typing changes neither the document nor
  the event log. Each change is made under the document's lock on what the file holds now, and written
  whole as above. A file that this folio cannot read, or that has a part it does not know, is never
  written over: the window says so, and the words stay in the window alone. A record goes after its op is
  written; a kill between the two leaves words that were already sent, and nothing sends them again.
- **Notifications** (§7.1) are of the person, not of a document: `notifications.json` in folio's own folder
  has the mode, and `notifications/` there has what the windows tell each other. Neither goes near a
  document, its state, its event log or CM's settings, and with both gone folio starts from the defaults.
- **Tasks** (§9) are in `tasks.json` of the state: the person's edits, the destination and what came of
  every send. The same rules hold: under the document's lock, whole or not at all, never over a file this
  folio does not know. `tasks.lock` there is held by the window that creates.

## 5. The agent's side: a question queue

The calling agent answers (decision of 2026-12-20), so questions must survive a busy agent, a restart and
several questions at once. The source of truth is the document itself: a **pending question** is a
question message with no answer that has `re=` to it, in an open thread. An **open instruction** is
pending too, in an open or a closed thread, until a report, a withdrawal or Done.

- `folio pending FILE [--json]` — every pending question and open instruction with its id, `kind`, `state`,
  `activation`, block, anchor text and the block's text; `closed: true` when its thread is closed.
  One on a part of a decision also has `part`, `option` (its id, when it is of one) and `part_text`: the text
  of that part, also of an option nobody chose. The same is in every event about its messages.
- `folio wait FILE [--since CURSOR] [--timeout 30] [--json]` — returns at once with the events after CURSOR
  (or all pending questions with no cursor), else waits up to the timeout; prints a new cursor. It works in
  any tool loop: the agent calls it, answers, calls it again.
- `folio review FILE [--context FILE] [--no-window]` — opens the window and prints the same events as JSON
  lines as they happen, until Done; the last line is the result. For Claude Code's Monitor; after a Monitor
  ends (5 to 30 minutes), `folio review --resume CURSOR` goes on without opening a second window.
  The window is a process of its own. At Done `review` prints the result and ends at once, and so does the window; it
  stays only with the tasks (§9), when the person asked for them. A window closed before Done ends `review`, a signal to
  `review` closes the window, and a stream that ended by itself (nobody reads it, `taken`) leaves it open.
- `folio tasks FILE --json` — the tasks of a finished document as the window shows them (§9). It only reads.
- Events: `question`, `reply` (the person added to a thread), `instruction` (a new message that is one),
  `kind_changed` (a message became an instruction, or one with no kind got a kind), `withdrawn` (an
  instruction became a question), `pick`,
  `accepted`, `rejected`, `closed`, `edited` (a block changed, or the person took it out), `restore`, `undo`
  (below), `done`. Each has an id; the cursor is the last id seen. Events come from the
  document (for questions) and an append-only event log (`events` of its state, §4, written by the
  cooperating writers), not from diffs of saves.
- Every choice of the person is its own `pick` event, logged when it is made: another option, an own
  answer, or the option the agent proposed, confirmed. `rewrite` in it lists the blocks it asks to rewrite
  (none for a confirmation that changes nothing). Nothing is collected or held back.
- **`restore` and `undo`** are one event each, with nothing beside them. Both have `action` (`restore`; of an undo
  the action it takes back: `pick`, `own`, `edit`, `restore`, `close` or `accept`), the `block` or the `thread`,
  `block_text` and `version` as they are after it, and `rewrite` (none of a `close`). An undo names
  the event of its action in `undoes`; a restore, and the undo of one, the saved version in `entry`.
- A reader with a cursor gets every event after it, also one that is void by then: it has `superseded`, the id
  of the event that took its place. With no cursor, and after a restart, only the current ones come. `superseded` and
  `again` are said when an event is printed and are not in the log.
- The current choice of a decision is its last `pick`, or the `restore` or `undo` after it that says what the answer is
  now. It is unfinished until the agent completes it (below).
  So that an agent that restarted loses none, `review` prints the unfinished ones once at its start, also
  those before the cursor (`"again": true`), then only new events; `wait` with a cursor returns again, at
  once, those the agent did not acknowledge, and those it left for 2 minutes; with no cursor both start
  with every pending question and unfinished choice.
- An event of a message has its `kind`, `activation` and `state` as they are when it is printed. An open
  instruction comes again like an unfinished choice, by the event that opened its current activation:
  `review` prints it once at its start, `wait` until the agent says a word about it and again when that word is
  2 minutes old, also when it is before the cursor and its thread is closed. Reading it, `working` and an
  answer leave it open. One reported on or withdrawn does not come again. A log older than the kinds
  reads as it did, and its cursors stay good.
- `folio kind FILE MSG question|instruction` — the person changes the kind. `folio report FILE --to MSG
  --activation N [--not-performed] TEXT|-` — the agent reports, after the work.
- `folio answer FILE --to MSG TEXT|-`, `folio suggest FILE --to MSG --base V TEXT|-`, `folio revise`,
  `folio add`, `folio remove`, `folio pick`, `folio accept|reject|close|reopen`, `folio done` — each with its precondition.
- **Live status, not fake streaming.** It is in `status.json` of the document's state (§4), never in the
  Markdown file: the window watches it, and every writer changes it under the document's lock. Its parts say
  different things, and none stands for another:
  - `watcher` (`since`, `at`, `stopped`): a `wait` or `review` runs; a heartbeat every 10 seconds. An
    orderly end of `review` before Done (its window closed, SIGTERM, SIGINT, SIGHUP, its reader gone) sets
    `stopped`; a heartbeat older than 2 minutes means the same.
  - `delivered`: the highest event id printed.
  - `acked`, `working` (questions, by message id) and `picks` (by decision: `event`, `acked`, `work` with
    `blocks`, `note`, `at`, and `completed`): the agent's own word about that very event.
  - `rewrites`: for each block marked `rewrite`, the blocks whose change asked for it.
  - `active`: the agent's last call about one event or block.
  - `owner`: the last run of an agent the person called (§5.1).

  A file of folio 0.1.0 has `last_seen`: it is read as a heartbeat, never as an acknowledgement.
- **Only the agent's word acknowledges.** Opening the window, polling, printing an event and moving the
  cursor do not. A question: `folio working FILE --to MSG [--note "reads src/store.rs"]`, or its `answer` or
  `suggest`; the window shows «агент отвечает · reads …» on that thread, and «в очереди» again when the
  call is older than 2 minutes with no answer. The answer is written to the file once, whole.
- A choice: `folio working FILE --block ID --event N [--rewrite BLOCK]... [--complete] [--note TEXT]`.
  Before anything is written it checks that the document is open, N is the current choice of decision ID
  (exit 5 names the newer one), and every BLOCK depends on ID (exit 3 or 4). A repeat keeps the first time
  of acknowledgement and, with no `--rewrite`, the blocks named before; after completion a late call
  changes nothing. States on the decision:

  | State | From |
  |---|---|
  | waiting | the choice is made; a new choice starts here again |
  | seen | `working` for this event; also when the named work is over or older than 2 minutes |
  | rewriting, with the blocks | `--rewrite`, fresh; `revise` takes its block off the list |
  | complete | `--complete` |

- **`rewrite` stays a requirement for Done.** `revise` meets it for its block. `--complete` meets it for the
  choice, with no edit: a block loses the mark when no other choice or change asks for it (`rewrites`), its
  words and author stay. A block marked by hand loses it only by `revise`. With no mark left Done needs no
  acknowledgement.
- The window's one line, by the clock (§7): the agent has not connected (the window's first 2 minutes);
  watches; watches, events wait for its word; works, or rewrites blocks; busy with another event; silent (an
  event waited 2 minutes, although a reader polls); stopped. A reader that came back and any call of the
  agent about an event start the 2 minutes again; other events stay unacknowledged.
- After Done the result is a snapshot; an answer that comes later is refused (exit 4) with the result, and
  so is a report. The same `instructions` and `inherited` are in `folio result`, the `done` event and the
  last line of `review`; the agent takes what remains from there as its work, and the document stays as it is.
- The agent skill is one file, `skills/folio/SKILL.md` (Claude Code's skill format: front matter
  `name: folio` and a description of when to use it), built into the binary; its examples use the path that
  `folio new` printed; `folio skill` prints
  exactly it. It says when to take folio (a plan or decisions the person should read, or when the person
  asks to open or discuss a document; not for a yes/no or a two-way choice, not for code review, never
  where no person is), how to write the file, the window and the events apart (`folio open` in the
  background, `review --no-window --json` under Monitor or a `wait` loop), `working` then `answer` for
  each question, `working`, the work, then `report` for each instruction, `working` at once, then
  `--complete` for each choice, also one that was restored or undone, long commands in the background,
  `suggest` or `revise` when the text should change, what the agent never does, and the result at Done.
- `folio agent install claude|codex [--global] [--json]` writes the skill where the agent reads it:
  Claude Code `<project>/.claude/skills/folio/SKILL.md`, or `$CLAUDE_CONFIG_DIR` (else `~/.claude`) +
  `/skills/folio/SKILL.md`; Codex and other agents of `.agents/skills`: `<project>/.agents/skills/folio/
  SKILL.md`, or `~/.agents/skills/folio/SKILL.md`. The project is the nearest folder up with `.git` or
  `.jj`, else the current folder. It writes only when the file differs and prints the path. `folio agent
  uninstall` removes the folder only when its SKILL.md is folio's. The user's own copies stay those of this
  folio: `open`, `review` and `wait` write one again when it is the text of an earlier folio that nobody
  changed (`agent/refresh.rs`); a project's copy is a file of its repository and stays.

Exit codes: 0 ok, 2 bad usage, 3 not found, 4 refused, 5 precondition failed, 6 not folio, 7 check errors.

### 5.1. Calling the agent

The person can start the agent again from the window, when the line of §5 says silent or stopped. macOS
and Linux; `docs/commands.md` has the commands, the call protocol, the limits of each agent and the records.

- **The host calls, the window asks.** `Host::calling` gives what can be started (`Offer`: nobody known,
  not fit with the reason, or ready with its `Terms`), the live `Run` and the last `Failure`; the window
  sends `call_agent` with the very terms the person saw, and `stop_agent`. The window knows no agent and
  starts nothing.
- **Binding.** Only the agent knows its conversation. `open`, `review` and `wait` take its id from the
  environment that Claude Code or Codex gives them and bind it by themselves (`host/speaker.rs`), only
  where no agent asked for a binding: Claude Code to read and answer, Codex to edit, as its read-only sandbox
  cannot write an answer. The person's consent is asked as for any other. Any other binding the agent says itself:
  `folio agent bind`. The binding is the
  kind of agent, an absolute program, a folder, the exact id of the
  conversation, the rights (`read` or `edit`) with what is denied, and names of variables. The same
  conversation never gets more rights by a new bind, except over a binding folio made by itself: nobody chose
  its rights, and the consent is asked anew.
- **Consent** is to a mark of the document, the agent, the program with its file, the folder, the rights and
  the variables. Any other mark asks again. It is checked at the call and before every start of the
  program. The conversation is not in it: a new one has the same rights, and is a question of its own.
- **Where it is.** In `calls/<key>/` among folio's own files (§4), 0700, files 0600, apart from what else folio
  keeps of the document. Neither the Markdown nor `.folio/` has a part in it: files that travel with a document cannot name a
  program or allow one. A record of another document, user or version, with unknown keys, or a link, is not
  used. No output of the agent and no value of a variable is written anywhere.
- **Limits** are arguments of every start, not words to the agent (`host/limits.rs`, `host/launch.rs`). A
  limit with no such argument, or one of the agent's own settings that the start would lose, refuses the
  call. The settings of the agent and the project are read only to take rights away. An agent whose first
  words show other rights is ended. A sandbox that keeps the agent in its folder also lets it write
  `documents/<key>/` of this one document, or its answers could not be kept; never `calls/`. The list of
  documents is not for it: its commands leave it alone.
- **The run** is a process of its own, `folio agent serve` (hidden), so it outlives the window. It holds
  `run.lock` while it lives: no process id is trusted, and a run whose lock is free is over. It starts the
  agent on what waits, sees it to its end, and between two starts watches the document itself. A window
  holds `window.lock`; with one open the run ends after 2 idle minutes, with none when nothing waits. A run is
  over after Done, except that an agent at work then may end its turn.
- **One agent answers.** `call_agent` decides under the document's lock: the document is not done, no run
  lives, and the line of §5 still says silent or stopped. It then writes `owner` into the status. Every write of
  an agent is checked against it under the same lock: the called agent has the run's id in `FOLIO_RUN`; any
  other one is refused (`taken`, exit 4) until the run is over and it has started a new `wait` or `review`.
  A reader that ran when the person called is over for good. Once a document has had a run, a question with an
  answer takes no other one.
- **Nothing is lost.** The queue is the document: a run that was stopped, failed or cut off leaves what waits
  waiting and what is written written, and the next call goes on from there. Only the agent's word acknowledges
  (§5), also here.
- An agent that ends and leaves everything as it was is a failure, so folio never starts it in a circle. What it
  left is read from the document after its end; one that cannot be read then is read again at the next look.

## 6. CM

- CM moves its Draft model onto `folio-core`: `cm-model/src/draft*.rs` becomes an adapter. First a
  compatibility suite: every Draft snapshot CM has in its tests (and a dump of the person's real Drafts)
  goes through folio-core and back with the same JSON and the same readiness. CM's comments are questions; an
  instruction has no form in CM's JSON and is refused there. CM's op kinds map one to one:
  `Write`, `Add`, `Edit`, `Revise`, `Tldr`, `Seen`, `Plan` (Plan stays CM's), comments → threads.
- The first slice runs one scenario both ways, Markdown file and CM SQLite: a question, an answer, a pick,
  a rewrite of a dependent block, Accept; the states must match after every step.
- CM.app's Draft window becomes `folio-ui` with CM's host.
- CM's Draft has no parts of a decision in its anchors: the conversion refuses a document with such a thread
  and names it; it never drops the part. An option's id, which only such threads use, stays behind. CM's JSON,
  readiness and op log are unchanged, and its window keeps its page: `Host::decision_parts` is off by default.
- `Restore` and `Undo` have no form in CM's op log and are refused there. CM keeps its SQLite history;
  `Host::history` is off by default.
- **An accepted Draft** does not go back to a Draft on a deadline: folio-cm sets none, looks at none, and has no op for
  it. Only the Analyst's question before Tickets opens it (`reopen_for_question`). Old data stays readable:
  - `undo_until` of a stored Draft goes through both JSON forms as it was, and no rule reads it. A new accept, also
    in a replay of an old log, writes `null`.
  - The steps `undo` and `back` of a stored op log replay whatever their time is; an `undo` only of an auto-accept.
- **Changes after Accept** (§2, «After Done»): `CmDraft::apply_person_on` with `DONE_EDITS_POLICY`, and the version of
  the block the window had. `apply_person` and `replay` do not allow them; `replay_by` takes the host's policy. The
  history is `CmDraft::done_history`, and `done_history` in CM's JSON, a field that is there only once it began. `at`,
  `auto` and `undo_until` stay. A changed text drops the planned Ticket, as before Accept; Tickets and Runs are CM's.
- The live Analyst is a separate change in CM: comments stop being `Comment` tasks in the Analyst queue
  (`task_prompt.rs`); a warm Analyst session per open Draft takes questions from the same queue (§5)
  and answers with `working` then `answer`.

## 7. The window (folio-ui)

- **The list.** `folio` with no command opens a window with the documents of §4, the unfinished ones first; the
  other groups, and a search by title. A row has the title (or the file's name), the full path, when the
  Markdown changed, how many decisions wait and whether an agent listens. A press opens the document in its
  own window; a document that is gone says so and leaves the list with one press. The window asks its host
  again each second. The host gives the list: `Host::documents` (rows for a group and a search, in order),
  `open_document`, `forget_document`; `folio_ui::run_list` draws it. A host that gives none (CM) has no list,
  and its window is as before. `folio list [--group open|recent|done] [--search TEXT] [--json]` prints the same
  rows, also in a build with no window, where `folio` alone prints the unfinished ones.
- One window per document: the list and the panel after Done bring the open one to the front. Rendered Markdown block by
  block, in a column in the middle of the window; threads under their block, closed ones folded.
- **A decision** is its question and a plain row for each option: the label in a circle, the words, and for the
  recommended one «рекомендую» in words. The rows have no frame and no common background; only the chosen row,
  the one under the pointer and the one with the focus are lit. Long words break inside their row. A dot at the
  heading says that the decision waits. Both renderers draw the same rows (`option_row.rs`).
- **Threads beside their words** (`Host::threads_beside`, off by default, on in the file host). In a wide page an open
  thread is a card on the right, at the first line of its quote or under the card before it; in a narrow one it stands
  after the paragraph (or the list, table, part of a decision) of its quote. The order is that of the quotes; a thread
  on the whole block comes after them. The pointer on a card lights its words and the pointer on words lights their
  cards. Closed threads are one count at the block, with the instructions open in them; a press opens them, to read
  and to reopen. A thread with no certain place stays at its block with its quote and the reason. «Указать место» lets
  the person select words in any block or part of a decision; «Перенести» moves the thread, «Отмена» or Esc changes
  nothing; when the text changed after the selection, the thread stays and they select again.
- **Everything that is read can be selected**: the title, the blocks, options and answers, tables, code, words of images,
  messages, suggestions, the history and the comparison, errors, the state of the agent. Names of buttons cannot.
  `say.rs` draws every word, also the Markdown; `tests/readable.rs` drags over each with the pointer and fails on a text
  with no selection that is not in its list with a reason. Nothing to read stands in a disabled element: the right
  button has no menu of ours there.
  ⌘C copies in the order of reading, over blocks too. A thread, a history and a comparison have a selection of their own.
- Select words → a bar under them with «Прокомментировать» and «Копировать»; the right button gives the same two, about
  the words under it (on macOS it selects them first); with no comment possible there it gives only the copy. The bar
  takes neither the selection nor the focus. The first typed letter, Tab or «Прокомментировать» opens the composer at the
  words, with the quote; ⌘Enter sends, and the quote stays painted. A click elsewhere or Esc closes one nobody typed in;
  typed words stay when other words are selected.
- A selection over several blocks or parts is commented too, as is one in a message (§2, selected words). A host that
  says nothing for `Host::wide_quotes` (CM) gets the words as a Markdown quote before the text of the message.
- The right button on a link: «Открыть» and «Скопировать ссылку»; on a place in a file «Скопировать путь».
- What the agent writes meanwhile neither clears the selection nor moves the selected words on the screen.
- «Спросить» on a block opens a question on all of it, with the focus in its field.
- **Decisions as Markdown** (`Host::decision_parts`, off by default, on in the file host): the question, the
  labels and texts of the options, the own answer and the reason are Markdown in the page's body text, and
  words of each can be asked about.
  - One click on an option chooses it, when the time of a double click is over (its row is lit meanwhile);
    a drag or a double click selects words and chooses nothing. A link opens and chooses nothing. The saved
    own answer opens by its button «Изменить»; its words only select.
  - A selection over two parts of a decision holds to the first part and has the words of all.
  - The question, or the instruction, goes as `AskPart`. Refused (the words changed meanwhile), its text
    stays in the field with the reason, and other words selected then take it over.
  - The quote is painted in its own part. The thread names the part, or says that the words are gone or
    doubled.
  - What was typed and not sent (below) is kept with the part and the option as they were seen, so it opens
    again on the same part. The search finds the words of a part as they are drawn, without the marks.
  - Long words break; a wide table or code scrolls inside its own box.
- **Code, diagrams and images** (`Host::code_media` and `Host::image_files`, off by default, on in the file
  host): in the text of a block, the preamble and the parts of a decision alike (`folio_ui::media`). What the
  person may write and every limit are in docs/format.md; `folio_ui::limits` has the numbers.
  - Code: colours by lexers in the program, as kinds of words; the colours come from the theme at each
    drawing. The box scrolls sideways. Its Copy says so for a moment, and gives the source, `\r\n` too.
  - Diagrams: `mermaid-rs-renderer` lays them out and Rune paints its SVG, in the palette of the theme and
    in folio's own font: no script, no browser, no file, no network. One that cannot be drawn is its source with
    the reason. A label with letters the font lacks is such a one, so nothing is drawn wrong.
  - Images: the window hands the address to `ImageFiles` on another thread. The file host follows it part by
    part from the document's folder, links too, inside `Host::files_root`, and stops at the first part outside
    before it asks the disk anything about it. An address of the network or with a scheme never gets that far.
    An SVG gets nothing it refers to. An image that is not shown says why and stays a link, which opens only
    by a press.
  - A press on a diagram or an image opens it over the window: the wheel, a pinch and the buttons make it larger,
    Esc takes the size back and then closes, «Закрыть» closes; the page is where it was.
  - Asking: words picked in code are quoted from the very characters picked, also when the same words stand there
    twice. «Спросить» on a diagram quotes its fence, on an image its reference. In a decision they go as
    `AskPart` with the part and the option, and choose nothing. The anchor, the queue and the file know
    nothing new.
  - With threads beside their words a card stands at the top of the diagram or the image it quotes, in a narrow page
    right after it. The pointer on the picture lights its cards; the pointer on a card makes the border of the
    picture stronger. A diagram or an image the agent changed carries the mark of the change at its top, and one
    open over the window covers the page: nothing under it counts as read.
  - The work (`media::schedule`): the page shows with its words and a place for each picture at once; colours,
    diagrams, files and pictures are made on other threads, never on the window's. First the open picture, then
    what is on the page from its top, then what is within 600 pt of it, the nearest first. A new order drops
    what waited. The limits: 3 jobs at once, 48 that wait, 256 results, 128 MiB; the result used longest ago
    goes first. A result of an older source, file, theme or width is not shown over a newer one, and one of a
    theme or width the person left goes away, in whatever order the results come.
  - It is made again only when what it depends on changed: code with its source; a diagram with its source, the
    theme and the width (in steps of 64 pixels); an image with its address, the width and its file, whose stamp is
    asked for every 2 seconds while it is near the page or open over the window. The open picture changes with
    its file and the theme too; when its file is gone or damaged it closes, also when its block is no longer
    near the page, and the page says why.
  - What is done shows when the page stood still for 0.15 s: scrolling is never interrupted. The first words
    on the page stay where they are when a picture above them takes more room; at the very top of the page the
    picture comes into view. A place keeps the size its picture had. The selection and what is typed stay.
- **Kinds** (only where `Host::instructions` says true; by default false, and the window is as before):
  «Вопрос ⌘⇧I» under a new message and beside a reply changes the kind of what is being written; under each
  sent message of the person stand its kind and state, the button of the other kind, and the agent's
  reports, also in a closed thread. ⌘⇧I changes the field with the focus, the question open at a selection
  while nothing has the focus, or the selected message (a press or Tab selects it), and nothing else; the
  typed words and the focus stay. A folded closed thread says how many instructions are open in it. The
  exact number for the document stands at the left of the footer until Done, and at zero it is not there; it does not
  hold «Готово», and nothing asks to confirm.
- Thread status from §5 (в очереди, агент отвечает · note, агент не слушает). The state of a choice
  stands beside who chose; a block marked `rewrite` says «ждёт переписывания», and «переписывается»
  only while the agent's word about it is fresh.
- One line about the agent (§5) at the left of the footer, also with decisions alone. When the agent is silent or
  stopped, a button copies a request to it with the document's path (go on, check what is open, keep
  watching); it sends nothing. The line follows the clock with no write. A host that watches its agent
  itself (CM) gives no `Host::document_path` and has no line.
- «Позвать агента» (only where `Host::calling` gives something, §5.1) stands beside that button and at each
  thread that waits for the agent, only while the agent is silent or stopped. A press starts it when the person
  allowed these conditions before; else a panel over the line shows the program, the folder, each right, and
  that what the agent reads goes to its service, with «Разрешить и позвать» and «Не запускать» (Esc). A new
  conversation is asked apart. When nothing can be started the panel says why and copies the request. While
  the run lives, also after Done, the line says how far it is, with «Остановить»; after a failure it says
  what happened and what to do, and the button is «Позвать ещё раз».
- A suggestion shows as a diff with «Принять» and «Отклонить»; «Принять» is disabled with the reason when `accept`
  would refuse it (§2).
- Marks on the margin for answers and block changes since the person last looked.
- **What the agent changed since the person read it**, where the host follows it (`Host::changes`; the file
  host does), also what it changed while the window was closed:
  - A changed, an added and a removed block have signs and colours of their own, on the margin and in the
    outline. A removed block has a row in the place it had, with its heading or its first words.
  - The bar has the number of such blocks and leads to the next one, in the order of the page and round; at
    zero it is not there. In a block longer than the page it leads to the changed line. New answers are not
    in this number and are looked at as before.
  - A press on the sign opens the comparison under the block, and another one closes it: the words that went
    are struck, the words that came are highlighted, the rest stands between them (`suggest::diff`). An added
    or a removed block is shown whole. The heading, the text, and of a decision the question, the labels and
    texts of the options, the recommendation, the choice and the reason are compared each with its own. A
    table is compared cell by cell, a row or a column that went or came is marked as one.
  - On top stand the reasons the agent gave; one whose decision or message is still in the document leads
    there. Old words are only words: an old option cannot be pressed. The live words under the sign stay as
    they were: they are selected, asked about and followed as before.
  - **Read** is a change that was opened, at once; or one whose changed place was on the screen for a whole
    second without a break, in the active window, after the person did something (a press, a key, a scroll)
    with that version before them. One changed line on the screen is enough for a long block. Opening or
    reloading the window, a window behind others, a page under a panel or behind the preview of the
    tasks (§9) and scrolling past read nothing.
    «Всё прочитано» reads every version the page shows.
  - An open comparison stays until the person closes it, also when it is read and of a removed block. A newer
    change of its block is marked anew.
  - A host that does not follow the changes has the marks, `Seen` and the page it had.
- **The history of a block** (only where `Host::history` says true; the file host does): «История» on each block
  opens its versions under it, the newest first, with the time, who made each and why. One that came from a
  decision, an instruction or a thread that is still there leads to it. An edit past folio says that nobody knows
  whose it is and that the time is when it was found.
  - A press on a version compares it with the words now, as the comparison above. That, and opening the panel,
    writes nothing to the document and reads no change. One without words says why it cannot be shown or restored.
  - «Вернуть эту версию» stands under the comparison, with what else it would do: the confirmation that goes, the
    blocks to rewrite, the threads whose words lose their place. When the block changed meanwhile nothing is
    written: the new comparison comes, and the person presses again.
- **⌘Z** (the same hosts) takes back the last thing the person did in this window, then the one before: a choice, an
  own answer, an edit, a restored version, a closed thread, an accepted suggestion. A text field with the focus
  keeps its own ⌘Z, and under a picture open over the window ⌘Z does nothing.
  - The list is this window's alone: it starts empty, also when the document is opened again, and has only what
    was written and changed something. An undo is a new change and does not go into it. There is no redo, no way
    back of the whole document, and a sent message and «Готово» are not undone.
  - It is done at once while the agent did nothing about it; that the agent's reader took the event is not a
    reaction. After its word about the choice, a started or finished work, a reply or an edit that follows from
    it, the window first shows the action, what the agent did, the exact result and the edits of the agent that
    stay. «Не отменять» or Esc writes nothing.
  - Where a later change is in the same place, nothing is written: the window says so and shows what the action
    left against what is there now. «Оставить как есть…» takes the action off the list and goes to the one before.
- **The footer** is one strip under the page. Left: the agent, and the number of open instructions. Right: «Осталось N»,
  «Дальше» and «Готово ⌘D». In a narrow window the left part stands above the buttons.
  - What holds «Готово» comes from the host's policy (`Snapshot::readiness`), in the order of the document. While
    something does, «Готово» is grey and writes nothing: disabled, or with `Host::attention` it leads to the first
    thing. An empty document says that it has nothing yet, leads nowhere and is not finished.
  - «Осталось N» opens the list of these things over the button: each with its place and why it holds, a full circle
    for what waits for the person, a hollow one for what waits for the agent. The list scrolls, and stays open while
    the person goes from one to another. A new snapshot keeps its scroll and its focus; when the thing with the focus
    is gone, the focus is on no other row.
  - With nothing left, «Осталось» and «Дальше» go away and «Готово» is in the colour of the theme. That alone
    finishes nothing. A press in the first 0.4 s after the change is taken as meant for «Дальше», which stood there.
- **Done closes the window**, by the button and by ⌘D, in an ordinary window and in a review alike.
  First what was typed and not sent is kept, then Done is written, then the window ends. When one of the two fails
  the window stays with the reason, and nothing says that the document is done. A document that was done as the window
  opened is there to read: the window stays, and nothing opens it to work again but «Открыть снова». Done that came
  from elsewhere ends only a review.
  - After it the host may show a panel apart from the window (`Host::completion`, `CompletionDesk`; none by default):
    «Готово.», the title and «Открыть снова», for 10 s (`completion::STAY`), longer under the pointer. When it goes
    the document stays done. «Открыть снова» is the op `Reopen`, and the document's window. When that fails the
    panel says why, and stays until the person closes it. The panel never ends the app it is in: `run_completion` runs it
    in a process of its own, and `completion::show_in` in an overlay of a host's app, which goes on after it.
  - folio shows it on macOS from a process of its own (`crates/folio/src/completion.rs`). On Linux there is no panel:
    the done document opens from the list, with «Открыть снова» in its footer, as on macOS when the panel is gone.
  - «Готово и задачи…» beside «Готово», when the document gives tasks (§9): Done is written, and their
    preview opens in this window, which then stays until the person closes it. There is no panel then.
  - A host with its own way to finish (CM: `Parts::done`) has the same strip with its own word on the button. The
    button and ⌘D call it; the window ends when it went through, and an error stays in the window.
- **A done document the person may change** (`Host::edits_done`, off by default; folio's file host leaves it off):
  the fields and options work as before Done, through the same `Host::apply`; the host's policy decides (§2).
  - The footer says «Готово» and has no «Открыть снова»; a host's own `Parts::action` and the button of the tasks stay.
  - Its panel after Done says «Открыть документ»: the window opens again, and the document stays done.
  - A question there shows no «в очереди»: the agent writes nothing in a done document.
  - ⌘Z in a field takes back typing. ⌘Z in the window does not take back a change made after Done; it is in
    `Host::done_history`, which a host's own parts read with `Window::done_history`.
- Reloads on change without losing scroll or the composer's text; shows a conflict file when §4 made one.
- CM.app's look (`folio-look`): its theme, mode and text size, and its Draft window's styling (the bar
  under the traffic lights, accent edges on new blocks, thread boxes, CM's pill and list rows for
  decisions). The standalone window follows CM's settings, read only from CM's prefs
  (`io.bobuk.cm/prefs.json` in rune's config folder: `look.theme`, `look.mode`, `look.text_size`,
  `look.files`, `look.lang`), and restyles live when they change; with no CM: CM's default theme, the
  system's mode, 13 pt. `folio open --theme ID --mode light|dark|system --size N` override.
- ⌘Enter sends, ⌘⇧I changes the kind of a message, ⌘Z takes back the last action, ⌘W closes, ⌘D Done.
- Ways through a long document, each turned on by a method of `Host` that is `false` by default:
  `outline`, `search`, `attention`. The file host turns all of them on; with none the window is as it
  was. They write nothing, and only going to an answer marks its thread as looked at.
  - The outline (⇧⌘O): the section titles and the blocks as the page has them, a section that comes
    again as its own row; a block with no heading by its first words, else by its id. It marks the
    place being read, what waits, what is new and what the agent changed. It is closed in every new window; its button
    in the bar and ⇧⌘O open and close it. From 1140 pt of width it stands in the free margin left of the text, which
    does not move for it; below that it opens over the text. A choice takes the page and the focus there, and
    closes it where it is over the text. Another width of the window never opens it.
  - The search (⌘F): the words as they are, in any case, in the title, the TL;DR, the preamble, the
    blocks, the questions and options, own answers and reasons, the messages, reports and suggestions of
    every thread; not in ids, attributes or the window's own words. A block's words come before its
    threads. Enter and ⇧Enter go to the next and the previous match and round; the focus stays in
    the search, and Enter there never sends. A match in a closed thread unfolds it, and it stays closed.
    So does a reload that brings the person to another match or closes the thread of theirs; a thread
    they folded over the same match stays folded. A reload moves neither the page nor the focus.
  - The next thing that holds Done (⇧⌘J, «Дальше»): the list of «Осталось N» in its order. From the place the person
    came to, or after they scrolled, from what the page shows; round at the end. When nothing holds it, a line says so.
    New answers and suggestions that do not hold Done are marked on the margin and in the outline.
  - What holds Done: each row leads to its place (a decision, a block to rewrite, an open thread).
  - The keys (⌘/): a list of all of the above. Esc closes the top panel and gives the focus back; a
    question at a selection floats over the panels and closes first.
  - Places are ids, never positions: a reload keeps the query, the match and the place; when the place
    itself is gone, the person goes on from the next one after it that is still there.
- The person's own words in place: a double click on a text block's words opens its editor, «Свой
  вариант…» under a decision's options opens the field of an own answer; ⌘Enter saves (Edit or Own on
  the version the field opened on), Esc closes. A block changed meanwhile keeps the typed words and
  shows its new ones; a second save writes over them.
- **What was typed and not sent stays**, where the host keeps it (the file host does): a question, a reply,
  an own answer, an edit of a block. One place keeps one input: the quote of a question, a thread, a
  decision, a block. Questions on other selected words that hold to one place (its heading, «Спросить», a
  selection over two blocks) are apart: `Place::AskWide` has the place and all the words.
  - The window hands it to the host in the frame of each edit, as typed: spaces, empty lines, also words
    that were all taken out. With it go the block's version, and what the place said (its words, the
    question with its options, or the thread) when the field opened.
  - Esc, «Скрыть» and another field close a field and keep its words. A row under the block says what is
    not sent; «Продолжить» opens it, and so does what opened it first. A reply is in its field again.
  - It goes only when it was sent or by «Удалить набранное», and only that one. A refused op keeps it.
    The window never sends it by itself.
  - A question and a reply keep their kind too, so an unsent instruction opens again as one.
  - An edit and an own answer open on the version they were typed on, so on a block changed since the
    first save is refused, also in a new window. As soon as the block changes, the field shows what the
    block (the question with its options, and the own answer) said when it opened. A question finds its
    quote by the anchor (§2); on a quote that is gone or stands in several places, or a whole block that
    changed, it shows what the block said, and it never goes to other words.
  - When the block or the thread is gone, or the thread closed, the words stand on top of the page with
    what the place said, to read, copy and drop.
  - The window says when the host could not keep the words or read them, and tries again.
  - Where the host keeps none, nothing of this shows; Esc then closes only a field with nothing typed.
- Links in the words: written links, `path:line` (`src/x.rs:12`, `a/b.md:3-9`, also in backticks;
  CM's files#04 rule: the last part has an extension that starts with a letter) and a path in
  backticks (`crates/x/y.rs`). A press goes to the host's `Parts::open_link`; else a written link
  opens in the browser and a place opens with the system's opener from `Host::files_root` (the file
  host: the nearest folder up with `.git` or `.jj`, else the document's folder).
- A host adds its own parts without touching folio's tree: `Window::with_parts(impl Parts)`
  (`run_with_parts`). `Parts` has a default for each of: `header` (above the title), `after_tldr`
  (after the TL;DR and preamble), `side` (a column right of the text; `scroll_to(tx, block)` takes
  the page to a block), `under_block` (under a block's words, before its threads), `action` and
  `done_line` (the footer's main action in place of «Готово» / «Открыть снова», and the words after
  Done), `overlay` (over the page), `on_key` (before folio's keys), `open_link`, `start` (the
  window's waker) and `poll` (after folio's). With no parts the window is folio's own.
- Ported from `crates/cm-app/src/draft/` (selection comments, anchors, blocks, pick, rail).

### 7.1. Notifications and the badge

A host with a `NotificationDesk` lets the window tell what the agent did while the person was
elsewhere. `folio` has one on macOS and Linux; CM's host has none and its window is as it was.

- **What is news.** The window compares each snapshot it reads with the last one it could read. The first
  is silent. A file that cannot be read for a while changes nothing: the next good snapshot is compared
  with the last good one. News is:
  - a decision that waits now and did not, or a waiting one whose question or options the agent changed;
  - an answer or a suggestion of the agent to a question of the person;
  - a block that waited for a rewrite and has the agent's new words, and work on a choice that the agent
    finished, also with no edit. A rewrite and the end of the same work are one thing.
  - Whose a change of a block is, the text does not say: the file host numbers the agent's edits in
    `changes.json` (§4), and the window asks for the numbers (`NotificationDesk::agent_edits`). folio writes the
    document first, so a change with no number yet waits for it. Without such a count a block is the agent's
    while its `seen` is false.
  - Not news: the same snapshot again, what the person did, also in a plain editor, «works on it», a sign of life that ran out.
  - Nothing of this goes to the agent: its event stream (§5) is the same with and without notifications.
- **Modes**: All; Only when needed (the default: waiting decisions and answers to the person's
  questions); Nothing (no notifications and no number). One choice for all documents, kept in
  `notifications.json`; a file that is missing or does not read means the default.
- **When.** Never while the window has the focus and is not minimized. The first event starts two
  seconds; all events of the document until then go in one notification. Coming back to the window drops
  them. At the end the window, the mode and every place are looked at again: what the person did
  meanwhile is not told. When the document cannot be read at that moment, the batch waits until it can.
- **What the system gets**: the title of the document, or its file name, and how many of each kind, in the
  person's language: «New answers: 2 · Waiting decisions: 1». Never a quote, a work note or a path; the id of
  a notification is a number, and what it stands for is in folio's own files.
- **A press** brings the window that sent it to the front, else another window of the document, else opens
  the document. It leads to a decision that waits, else an answer that was not read, else an edit; the first
  in the document of its kind. Places that are gone are passed over; with none left the document just
  opens. What was typed and not sent stays as it was.
- **The badge** counts places in all open documents: decisions that wait, and open threads with a new
  answer. One document in two windows counts once; edits do not count. Whatever changes the count sets it
  again: open, reload, close, a read answer, a closed thread, a choice, another mode. Zero takes it off. The
  focus alone reads nothing.
- **Across processes.** Every `folio open` is a process. Each window holds a lock and a small file with what
  waits in it; a file whose lock is free belongs to nobody and goes. A window that cannot write there counts its
  own places alone.
- **The system may say no.** Notifications and the badge are asked for apart, and neither stops reading,
  editing or saving. Without the permission or a service the panel says so, and the badge still works.
- **macOS** notifies only for an app in a signed bundle. A command that opens a window makes `app/folio.app` in
  folio's own folder from the running binary (signed on this computer, with no account), and goes on as the program
  in it. When that fails the window opens as before, without notifications. The system asks for the
  permission at the first notification, not before.
- **Linux** goes through `org.freedesktop.Notifications`, and the badge through the `LauncherEntry` signal. Its limits
  are in docs/commands.md.

### 7.2. What moves

- **One policy.** `Host::motion` says how much the window moves (`folio_ui::Motion`): `Lively` (the default) moves
  everything; `Soft` lets things appear in their places, and nothing travels or changes its size on the way; `Still`
  shows at once how everything ends. The system's Reduce Motion is `Still` whatever the host says. The window reads both
  at every draw, so a change counts at once, also in the middle of a transition. The big view of a picture and a host's
  own parts (`Window::motion`) follow the same policy. The file host says nothing: `Lively`.
- **Transitions** have no bounce and end within 320 ms, with their delays. A new action counts at once, and what moves
  goes on from where it is on the screen. While something moves the window asks for the next frame; at rest for none.
- **A block the agent rewrote** gets its new height in 200 ms and is lit once. What the person reads, or the words they
  selected, stay at their place on the screen meanwhile: it is the anchor of the page that holds them, there is no
  second one. A person who scrolls is not held.
- **A choice**: a press lights its row at once, and the rules of a click, a double click and a drag stay. Then the box
  goes to the row in 150 ms, the circle fills and the dot of what waited fades.
- **A question, an answer or a field** comes in 170 ms from the side of its words. It takes the focus and letters from its
  first frame; a reload does not play it again.
- **An accepted suggestion**: the old words go and the new ones take their place in 180 ms, only after the host has
  accepted. Refused, the words stay, with the reason.
- **The outline** opens in 180 ms, in the margin or over the page. The way to a block takes 220 ms, and the block is
  lit for a moment. The wheel, a finger or the bar of the page ends the way at once.
- **Done** fills in 240 ms when nothing holds it any more (the readiness of the host's policy); the guard of the first
  0.4 s stays. After a saved Done the window goes in 160 ms; a refused one moves nothing. Of «Осталось N» only the digits
  that changed roll, in 150 ms, down when less is left; never when the document opens.
- **The agent at work.** While a word of the agent about its work is fresh (§5), a pen writes a line and begins again: at
  the question or instruction, at the heading of the block it rewrites, and at the state in the footer, where the host has
  one. Its note changes in 150 ms. The old words of the block are pale, and a light goes along its edge. The label at the
  heading says «агент пишет» only then; a block that only waits to be rewritten says so and does not move. A question that
  waits, a choice the agent saw or a listening program moves nothing either. With `Still` the pen stands.
- **Finished words**, of a block or an answer, come in one wave of 500 ms, as long for a line as for a page. The whole text
  has its place, and can be selected and copied, from the first frame. The same snapshot again, and a document that opens,
  play nothing.
- **It stops** when the work is done or not fresh any more, when the window is hidden, and for what is off the screen. A
  window that is shown again draws what is true then and does not play what it missed.

## 8. Order of work

1. `folio-core` model, ops, readiness, result, and the CM compatibility suite.
2. `markdown` with the lossless and locality tests, `folio check`, the CLI ops, `pending`/`wait`/`review`,
   the event log, locks and three-way merge.
3. `folio-ui` and the window, `working` status.
4. CM: the adapter, the Draft window on `folio-ui`, then the live Analyst.

## 9. Tasks from a finished document

After Done the person may turn the document into tasks: Requests in a CM project, issues of a GitHub
repository, or entries of a Markdown file. folio proposes, the person corrects, and only their press creates.
Done, the result and the document do not change for it. CM's own planning of its Drafts is not part of this:
its host has no `TaskDesk`.

**What a step is.** The structure says it, never the words (`folio_core::tasks::extract`):

- a text block of the section `.what`; or
- a text block of no section whose id is `steps` or `step`, alone or followed by `-`, `_` or a digit
  (`#steps`, `#step-2`), or that has the class `.steps` or `.step`.

A decision is no step, and neither is a block of another section. Each item of the top list of a step is one
task; its nested lists stay in it. A step with no list is one task with the block's heading as its title. An
item ticked in the document (`[x]`) is shown and not selected. The words around a list go with each of its
tasks as context.

**What goes with a task.** Its decisions are those its block depends on, with the answer (the option, or the
own words). Its instructions are those of the result (`Document::outcome`) that stand on its block or in its
item, of open and closed threads. An open one is part of the work; a finished one is shown for reference. What
matches no task is shown apart, and the person may make an open instruction there a task. Withdrawn
instructions, questions, options nobody chose, suggestions nobody accepted and messages of no kind never
become work.

**Edges** come from `depends_on` alone: a task of a block comes after every task of the step blocks it depends
on. Two items of one list have no edge, whatever their order. Tasks with no edge between them keep the order of
the document. A circle, an edge to nothing and an edge to a task that is not created hold the creation.

**Identity.** A task has an id made of its block and its words, so another item above it does not change it.
Edits, merges and what was sent are kept by it. A merged task keeps the ids, the sources and the edges of
both, and has no edge to itself. A removal shows the links it takes first, and can be undone.

**The preview** opens in the window by «Готово и задачи…», which stands beside «Готово» when the document is ready and
gives tasks, and later from the footer of a finished document. «Готово» alone does not open it. It shows the
order, the sources, the whole text, decisions, instructions and dependencies. To open, close or cancel it
creates nothing, and no key creates.

**Destinations.** The person chooses one; folio looks at it, which only reads, and says what it found beside it.
A destination that is not there leaves the others open.

- CM: `cm request new --json`, with `--after` for an edge. A `cm` with no `--json` is too old.
- GitHub: `gh issue create`, with `--blocked-by` when the command has it and the repository answers about it.
- Markdown: `- [ ] **Title**` with the words under it, after the last entry of the same document, else at the
  end. Every other byte of the file stays.

Where a destination has no edges, they are in the words (`After`). Tasks before others are created first.

**What goes out** is shown to the letter before. A path under the project's folder goes out relative; another
absolute path of this computer goes out as its last part: in titles, texts, and the title of the document, which
a Markdown file has as a heading. The document itself is never published: a task names
its block (`#steps, item 2`) and links to the document only when the person gave an address (or the front
matter has `url: https://…`). For a repository that is public, or whose readers `gh` does not tell, a second
question shows the repository and every title, body and link. The approval is for those very words, that place
and those readers: when any of them changes, it is over, also between the press and the send.

**Only a person.** An approval (`tasks::Approval`) is made by the press in the window. It has no form in a
file: no option, stdin, variable or record gives one, and `folio tasks --json` starts no command.

**No task twice.** Each task has a mark in its text, `<!-- folio-task: DOCUMENT/TASK -->`. A send is written down
before it starts and again when it ended, with the id and the link. One window creates at a time. Before each
creation folio reads the destination: a task whose mark is there is taken as made, also when the record was
lost; when the destination does not answer, nothing is sent. A send with no known end is *unresolved*: it goes
again only when the destination shows all it has, the mark is not there, and a minute has passed. Until then it
holds the tasks after it. A task that failed goes again with the next press, a made one never does. An edit
after the creation is shown and not sent.

### 9.1. A clean copy

`folio export` and «Сохранить чистую копию» in the window write the document as Markdown for people and tools that
do not know folio. One pure function makes it for both formats and for both ways (`markdown::clean_copy`).

- **It keeps** the text, the person's front matter, plain lists, code, the questions of decisions and their answers:
  the chosen option with `[x]`, an own answer as one more item. A decision with no answer keeps all its options.
- **It leaves out** what only folio reads, and only where it has that meaning: `folio`, `state` and the other keys of
  folio, ids and classes of blocks, attributes of decisions, `{rec}`, ids of options, threads. The same signs in code
  and in ordinary Markdown are words and stay.
- **On request**, each alone or together: `--include-options` (the options that were not chosen) and
  `--include-discussion` (each thread as a quote after its block; threads and choices with no place in the text under
  «Detached discussions» at the end).
- **Only a new file.** The document, a link to it, and anything else that is there is refused (exit 4), also a link
  to nothing and a file that comes at the last moment. The copy is there whole or not at all. The document and its
  annotations stay as they are, whatever happens.
- The window asks for the file with the system's dialog. The host gives the folder and a free name to start with
  (`plan.clean.md`) and writes the copy. A cancelled dialog writes nothing; a failure says why.

## 10. A document on another device

The person opens one of their documents on a phone or another computer: reads it, asks, chooses, finishes. The
document stays here. The device calls folio through a blindrelay service, which passes sealed messages on.
[docs/relay.md](docs/relay.md) has the calls, the files, what each side can see, and what the library lacks.

**Whose what is.** The protocol, the pairing, the device keys and the encryption are the library blindrelay's, of
one exact revision; folio has no copy of them and runs no relay. The rights are `host::share`, the calls
`relay`, the document the file host. folio-core knows nothing of a network, and a test reads its code and its
dependencies for that.

**Off until asked.** With nothing shared there is no process, no key and no connection. The person names the
service; folio knows none. Only the person shares: an agent they called is refused (§5.1).

**One document, one right.** A shared document has a random id, which is all a device ever says of it.

- An invitation is for one document and one device, for five minutes. It is found again by its id, never by the
  order of the pairings or by a name, and is used up by the first pairing in one write of the access file.
- The right belongs to the proved key of the device. Names and kinds are words to show.
- The right is asked at every call, and again inside of a change under the document's lock; a waiting call asks
  while it waits. An id that is unknown, of another document or not shared any more gets one and the same answer.
- `revoke` takes all of a device, `off` one document from everybody, `stop` everything. The right goes first, in
  the file; then the sessions end. What was turned off comes back only with a new id and new invitations.

**The helper** is one process for one person, started by the first shared document, whoever asks and however many at
once: a lock it holds while it lives says that it is there. It connects out, listens on nothing, serves all shared
documents and stays when the window closes. It ends itself when nothing is shared. `stop` takes the rights
before it ends the process, so nothing starts it again. No window, command or agent waits for the service.

**What a device may do** is a closed list (`relay::calls::Act`): each is an act of the person that the window
has, and becomes the same op. It names no author. What only an agent does, words not sent, tasks, the call of an
agent, paths and folio's own files have no name there. An op goes through the same lock, preconditions, merge,
readiness and events, so the file, the queue and `wait` do not tell a device from the window.

**Ordinary Markdown** (§3.1) is shared like any other document, and a device writes no more of it than the window:
only what is said about it, in the annotations beside it. Acts on its text are refused, and the snapshot says so
beforehand (`text_edits`). To make a list a decision is done on the computer alone.

**No action twice.** The device gives each action an id. The op is made on copies, and one write, the manifest in
`actions/stage`, makes it done together with its events and its answer; the files are put in their places after it.
Whoever takes the document's lock next finishes what was broken off. The same id with the same request gets the
first answer and changes nothing; with another request it is refused. An edit by hand that came between is
merged as in §4 and never lost. For ordinary Markdown the annotations are the file that changes; an edit of the
text in between is no matter, and other annotations put in their place stay. A document's state is always asked apart: a saved answer tells what came of the
action then, not what the document is now.

**Following** is a call that waits for a version other than the one the device has, and brings the whole state. A
device that was away needs no list of what it missed.

### 10.1. The page

`web/` is a page for the browser of a device: one narrow column with the controls at the bottom, or the text with
the controls beside it. [docs/phone.md](docs/phone.md) tells the person how to build, serve and use it. It is static files with
blindrelay's npm client of folio's own revision inside, and it uses the calls of docs/relay.md and no others.

**folio decides.** Readiness, the model, the anchors and the queue of the agent are folio's; the page shows them
and has no rules of its own beside them. It offers choosing, an own answer, a question, an instruction, a
reply and Done. The language of the page never goes into a document.

**Kept before it is done.** The last snapshot, unfinished input and the queue of each document are in the
browser's store, each written and on the disk before the page says so. What could not be kept stays on the screen, is
told, and is not sent.

- An act has an id and its words for good from its first sending, and is written down as sent before it leaves.
- It goes out of the queue only when folio's answer is written down. No answer, 408, 429 and 5xx are no answer to it.
- One queue for a document, whatever the number of tabs; one tab sends, in the order of the person.
- After every connection the rights come first, then the lost answers, the state of now, then the rest.

**Nothing lands on words the person did not see.** `base` is never made newer for them:

- A choice or an own answer on a decision that has another version waits, with the decision of now and the saved
  answer both on the page. A new choice is a new act. Only their own earlier act may have changed the version.
- Words of a question are followed by the rule of folio's own lookup (§2). A place that is not certain waits
  for words selected anew; it never becomes the whole block.
- What comes later in the queue waits behind it and stays.

**Done** goes when all before it is answered and nothing waits. It names the versions of all decisions the person saw
(`done.decisions`); folio compares them under the document's lock and once more with an edit by hand that
came in between, and leaves the document open when one is another. Without the field Done is as before.

Done is the last word of the person: whatever they do after it takes it back, and they press it again. Done that
has left cannot be taken back; when folio says that it did not get it and something came after it, it is not sent
once more. So nothing waits behind a Done, and no Done finishes a choice that the person has changed since.

**A right that is gone** takes the document, its input and its queue out of the store before anything is sent; with the
last right of a computer the browser's key for it goes too. A line that is lost is no lost right: a device that was
revoked gets a session that says so. A copy with no connection cannot be erased from afar, and the page says it.

**A document is text.** No HTML of it is made, nothing is loaded for it, only links to the web can be pressed.
Whoever serves the page is trusted with everything the person can read there.
