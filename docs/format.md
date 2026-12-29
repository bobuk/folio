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

q> {#t0001.1 «without a network» ctx="should open |without a network|." kind=question}
q> On a new phone too?
a> {#t0001.2 re=t0001.1}
a> No, only notes opened once.
q> {#t0001.3 kind=instruction state.1=completed report.1="Added it to the steps."}
q> Then say so in the steps.

## Storage {#store .decision waits=irreversible}

Where does the app keep notes?

- [ ] a) SQLite {rec}
  - one file to back up
- [ ] b) Files, one per note {#o0001}
- own:

Files are easier to read by hand.

q> {#t0002.1 «one per note» ctx="Files, |one per note|" at=7 part=option_text option=o0001 kind=question}
q> How many is that?
```

- A heading with `{#id}` starts a block; text before the first one is the preamble.
- Threads are `q>` (the person) and `a>` (the agent) lines; each message starts with its id
  line, which the window and `folio show` hide. The first one holds the anchor: the quote,
  its context and `at=` (characters into the block), and `closed`. `s>` lines are suggestions:
  `s> {#s0001 base=<version> status=proposed re=t7f2a.1}`.
- A message of the person has a kind, `kind=question` or `kind=instruction`. See
  [Instructions](#instructions).
- A decision is a block with `.decision`: options are task items (`[x]` chosen, `{rec}`
  recommended, the label before `)` when it is at most 3 characters, else `{label=…}` or the
  number), `- own: …` the person's own answer, the text after the list the reason.
- The question, an option's text, the own answer and the reason are Markdown and may have many
  lines. What is indented under an option or `own:` is its text: nested lists, paragraphs after a
  blank line, tables, [code, diagrams and images](#code-diagrams-and-images). A nested task item is no
  option. Blank lines between the options are fine. The list ends at `- own:`: keep that line when the
  reason starts with a task item, or the item may be read as an option. The braces of an option stand at the
  end of its first line.
- A question on words of a decision names their part in its first id line: `part=question`,
  `option_label`, `option_text`, `own` or `reason`; `ctx` and `at` count in that part. The two parts
  of an option also have `option=`, the option's id: `o` and 4 characters (`0-9`, `a-z` without
  `i`, `l`, `o`, `u`). folio writes it to the option (`{#o0001}`, `{rec #o0001}`) with the first question on
  it; keep it when you move the option or change its words. With no `part=` a quote is of the
  answer, as before; old files need no change.
- `folio check` finds two options with one id, a part that has no such name, and an option that is
  missing or not wanted (errors); an id that is none, and a quote that is gone from its part or is
  there more than once (warnings). A quote is never looked for in another part.
- You may change and move the words of a question: folio finds them again
  ([below](#where-a-threads-words-are-found)).
- One `[x]` in a decision. An own answer takes it from the option (`- [x] own: On paper`); choosing
  an option takes it back and leaves `- own:` empty; `{rec}` does not move. A file with `[x]` at
  both, as folio 0.1.0 wrote it, means the own answer; the next choice takes the other mark away.
- State lives in attributes, never in words: `.goal`/`.what`/`.bounds`/`.check`/`.finding_out`,
  `.product`, `.rewrite`, `waits=irreversible|scope|norec`, `by=person@<version>` or
  `by=agent`, `depends_on=a,b`, `author=person`. The TL;DR is `tldr:` in the front matter.
- Extensions are read only outside code; `\q>` at the start of a line is a literal `q>`.
- Lossless: folio rewrites only the lines of what changed; CRLF, a BOM, no final newline,
  YAML comments and attributes it does not know stay as they are.
- A question typed by hand (`q> why?` with no id line) is a question too; folio gives it an id
  and writes the id line at its next write (or at `folio fmt`).

## Instructions

An instruction keeps what came of it on its own id line. The line starts with `q>` as any message of
the person does, and its id and text never change.

| Attribute | What it says |
|---|---|
| `kind=question\|instruction` | what the person asks for now |
| `state.1=open` | the work of activation 1 remains |
| `state.1=completed` | the agent did it; `report.1="…"` says what changed |
| `state.1=not_performed` | the agent did not; `report.1="…"` says why |
| `state.1=withdrawn` | the person took it back (the kind is `question` then) |
| `state.1=completed,withdrawn` | it was reported on, then taken back; the report stays (also `not_performed,withdrawn`) |

A comment on words that one place cannot say (of several blocks or parts of a decision, or of a message) keeps all of
them on its id line:

| Attribute | What it says |
|---|---|
| `selected="…"` | all the words, as they are in the source |
| `blocks="goal steps"` | the blocks they are in, in the order of the document |
| `of=t0001.2` | the message they are of |

The anchor of the thread is the first of these places. The attributes are optional: a file without them reads as before.

- An activation is one time the message became an instruction, from 1. Given again after a withdrawal, it
  gets the next number, and the earlier ones stay: `kind=instruction state.1=withdrawn state.2=open`.
- By hand, `kind=instruction` alone is enough: it is open.
- `folio check` names an unknown kind (`message.kind`), a state that does not fit the kind
  (`instruction.state`) and a report with no words or on no finished activation (`instruction.report`).
- **A message with no `kind`** is from an older file or typed by hand. folio does not guess and does not
  write a kind to it when something else changes. The person's messages with no kind after the last `a>`
  message of the thread, or all when there is none, are `inherited` in the result: unfinished work, also
  when the thread is `closed`.

## Steps

After Done a step block gives tasks ([commands.md](commands.md#tasks-from-a-finished-document)). It is a text
block of the section `.what`, or one with no section and the id `steps` or `step` (also `#steps-api`,
`#step_2`, `#step3`) or the class `.steps` or `.step`:

```markdown
## Release {#release .steps depends_on=steps,store}

1. Build it.
2. Ask two people to try it.
```

- Each item of the top list is a task; a block with no list is one. An item ticked `[x]` is not created.
- `depends_on` with a step block puts these tasks after those; with a decision it adds the answer to them.
  Nothing else makes a dependency.
- `url: https://…` in the front matter is the address of the document for others; the tasks link to it.

## Code, diagrams and images

Plain Markdown in the text of a block, and in the question, an option's label and text, the own answer
and the reason of a decision. The window shows them; folio writes nothing about how they look into the file.

````markdown
## Sync {#sync}

```rust
fn newest(a: Note, b: Note) -> Note {
    if a.at > b.at { a } else { b }
}
```

```mermaid
flowchart LR
  A[Phone] --> B{Newer?}
  B -->|yes| C[Keep it]
  B -->|no| D[Take the other]
```

```mermaid
sequenceDiagram
  participant P as Phone
  participant S as Server
  P->>S: My notes
  S-->>P: Newer ones
```

```mermaid
stateDiagram-v2
  [*] --> Draft
  Draft --> Saved: write
  Saved --> [*]
```

![The first screen](images/first%20screen.png)
````

- **Code** has the colours of the theme in these languages, by the word after the fence: `rust`, `python`,
  `javascript`, `typescript`, `go`, `json`, `yaml`, `toml`, `sql` and `sh` (also `rs`, `py`, `js`, `jsx`,
  `ts`, `tsx`, `golang`, `yml`, `bash`, `zsh`, `shell`). Code in another language, or in none, is plain.
  A long line scrolls inside the box. «Copy» takes the code as the file has it, without the fence.
- **Diagrams** are `mermaid` fences with `flowchart` or `graph`, `sequenceDiagram` or `stateDiagram-v2`.
  folio draws them itself, in the colours of the theme (colours in the source do not count), and runs
  nothing from them. Any other kind, a diagram with a mistake and one that is too large show their source
  with the reason. «Copy source» is there in each case.
- **Images** are files: PNG, JPEG, WebP, GIF (its first frame) and SVG. A path starts at the folder of the
  document, and the file must be in the project: the nearest folder up with `.git` or `.jj`, else the
  document's folder; links and `..` are followed first. An address on the network (`https://…`,
  `//server/…`), one with another scheme (`data:`, `file:`) and a file outside the project are not opened;
  the window says why and leaves a link. What an SVG refers to is not loaded. A press opens the image
  large; Esc or «Close» goes back.
- A question on a piece of code quotes the characters picked. «Ask» on a diagram quotes its whole fence,
  «Ask» on an image its whole reference, `![The first screen](images/first%20screen.png)`. These are quotes
  as any other: they move with the text and say when they are gone or doubled.

What is larger is not coloured, drawn or shown:

| Limit | Value |
|---|---|
| code with colours | 128 KiB in one block |
| source of a diagram | 16 KiB |
| boxes or participants of a diagram | 120 |
| arrows and notes of a diagram | 240 |
| image file | 20 MiB |
| side of an image | 16384 pixels |
| pixels of an image | 50 million |

The window makes them beside its own work, what is on the page first, then what is up to 600 points above or
below it. At most 3 are made at once and 48 wait; 256 results and 128 MiB of them are kept. A picture is
kept with at most 4096 pixels a side and 12 million pixels, and made larger from the file or the source
when it opens.

## Where a thread's words are found

Everything that asks where a thread is gets one answer: the window, `folio check`, `folio pending`,
a suggestion and its acceptance. The steps, the first certain one wins:

1. A question on a whole block stays at that block.
2. In its own block: the exact words with their whole context (`ctx`, up to 24 characters on each side),
   when that is one place.
3. There too: every place with the same words, also with other spaces or marks (`**`, `` ` ``), and every
   place where the words changed a little.
4. Only when step 3 finds nothing: the text of the other blocks. No thread goes into a decision by itself, and
   one on a part of a decision, or on its answer, never leaves it.

A place counts with enough agreement. All numbers are percents of letters, in whole numbers, so the
same file gives the same answer everywhere:

| Limit | Value | What it means |
|---|---|---|
| `SAME_CONTEXT` | 25 | The same words need this much of their context beside them, or less than this much of it is left in the whole text |
| `LONG_WORDS`, `LONG_LETTERS` | 3, 12 | A quote with this many words and letters is found in its block with any context |
| `SURE_LETTERS` | 30 | A shorter quote is refused where its old neighbours stand better in another place |
| `EDITED_WORDS` | 60 | Changed words agree at least this much with the quote, also when the ends of paragraphs in it are not counted |
| `EDITED_CONTEXT` | 75 | And their context this much, on both sides |
| `MOVED_CONTEXT` | 50 | In another block the context agrees this much, on both sides |
| `MOVED_LETTERS` | 20 | And the quote with that context has this many letters |
| `MOVED_EDITED` | 70 | Changed words in another block agree this much, with the context of `EDITED_CONTEXT` |
| `MOVED_EDITED_LETTERS` | 16 | And this many letters of that context agree |
| `LEAD` | 20 | The best place leads every other one by this much, words and context together (of 200) |

- `at=` never chooses between two places, and neither does a sign or the edge of a text beside them.
  The same words with the same text around them are `ambiguous`; nothing good enough is `orphaned`.
  folio does not guess: the person says where such a thread belongs.
- A quote with no `ctx` and an `at=` after the start of its text (an old file, a comment of CM) is found only
  where the same words are there once, in its own block. Nothing says it stood at the end of a text.
- Opening a file writes nothing. The next save, of any op, writes the certain places down: the quote, `ctx`
  and `at` as they are now, and the thread's lines under their new block. An uncertain quote stays as it was.
- A thread that went to another block makes its open suggestions `status=stale` for good. A
  suggestion of an uncertain thread cannot be accepted before the thread has a place again.
- Two copies of the file merge: a thread one side moved and a reply the other side wrote both stay.

## Ordinary Markdown

A file with no `folio` in its front matter needs none of the above: folio opens it as it is and never changes it.

- Each heading of any level is a block (not one inside a list or a quote); its id is the heading in lower case (`Next steps` is `next-steps`, the same
  heading again `next-steps-2`). Text before the first heading is the block `top`.
- `q>`, `a>`, `{#id}` and `{rec}` are plain words there.
- What people and agents say is in `.folio/<file name>.annotations.json` beside the file, the extension in the name:
  `.folio/plan.md.annotations.json` and `.folio/plan.markdown.annotations.json` are two documents. It is made with the
  first thing said. Keep it with the file, or leave it out of git: both are fine.

| Key | What it is |
|---|---|
| `folio_annotations` | the version of this file, `1`; folio never writes over another one |
| `file` | the name of the document |
| `state`, `done_at` | `open` or `done`, and when |
| `sections` | the ids of the blocks, to find them again after an edit |
| `decisions` | the lists the person made decisions: the options, the marks as they were, the choice |
| `threads` | the questions and answers with their quotes |

- A task list of 2 to 6 items is a decision only after the person agreed in the window. Then the choice is here; the
  marks in the file are not read again and not changed.
- Not covered: a renamed or moved document leaves this file behind, and folio does not sync it between computers.

## Folio's own files

Only the Markdown is in your project, and beside [ordinary Markdown](#ordinary-markdown) what was said about it.
What else folio keeps about it is in one folder of yours, the
document's state: `~/Library/Application Support/folio/documents/<key>/` on macOS, else
`$XDG_STATE_HOME/folio/documents/<key>/` or `~/.local/state/folio/documents/<key>/`. The key is a
hash of the full path with its extension; `record.json` there names the document.

| File | What it is |
|---|---|
| `lock` | the lock of writers |
| `base` | folio's last write, for the three-way merge with a plain editor |
| `events` | the event log |
| `status.json` | what the agent does now |
| `unfinished.json` | what the person typed in the window and did not send |
| `changes.json` | what the agent changed and the person has not read |
| `history` | the earlier versions of the blocks |
| `tasks.json` | what the person did with the tasks of the finished document |
| `tasks.lock` | empty: held while a window creates tasks |
| `actions/` | what your other devices did here, with the answers, so nothing is done twice ([relay.md](relay.md#lost-answers-and-recovery)) |
| `conflict-<time>.md` | folio's version of words that changed in the file too |
| `divergent-<time>/` | what an older folio wrote apart from these: events, versions, unsent words, changes or tasks |

Beside `documents/` are the few files that belong to no document. Of them [notifications](commands.md#notifications)
have `notifications.json` (the mode you chose), `notifications/` (what waits in each open window, and where a sent
notification leads) and, on macOS, `app/folio.app` (folio as an app, made again when it is gone). They can all be deleted
while folio is closed.

Folio never puts this folder into a repository: it takes the other of the places above, or
refuses before it writes; set `XDG_STATE_HOME` to a folder outside of any repository then. A
document you move, rename or delete leaves its state where it is, with earlier words of the
document in it; at a new path it starts a new one.

Folio 0.1.0 kept `plan.md.lock` and `.folio/plan.base`, `.folio/plan.events`,
`.folio/plan.status.json` and `.folio/plan.conflict-<time>.md` next to `plan.md`; later builds also
`.folio/plan.history`, `.folio/plan.md.unfinished.json`, `.folio/plan.md.changes.json`,
`.folio/plan.md.tasks.json` and `.folio/plan.md.tasks.lock`. They move into
the state at the first write that is safe: no older folio has the document open, and none used it
for two minutes. Until then every version works with the old files, and the command says why they
stay. When it cannot be told whether an older folio runs, they stay. The Markdown is not touched.
Close old windows, and restart old agents, to let the files move.

When an older folio wrote there again after the move, nothing of the two places is mixed blindly:

- Of two event logs, and of two files with the versions of the blocks, the one that goes on from the
  other stays in use. When neither does, both are kept, one of them in `divergent-<time>/`.
- Unsent words are taken from both places, whichever log is in use: when both have words for one place
  of the document, one stays in the window and the other is in `divergent-<time>/`.
- Two different files of changes, or of tasks, are not put together: one stays in use and the other is in
  `divergent-<time>/`. A task it sent is not made again: its mark at the destination tells.

Nothing of the agent's status, and no words of the window, go into the Markdown. The status file
has:

| Key | What it says |
|---|---|
| `watcher` | a `wait` or `review` runs: `since`, the last heartbeat `at`, `stopped` after an orderly end |
| `delivered` | the highest event id printed |
| `acked`, `working` | questions and instructions the agent said it saw, and works on, by message id |
| `picks` | choices, by decision: `event` (its `pick`, or the `restore` or `undo` that changed the answer), `acked`, `work` (`blocks`, `note`, `at`), `completed` |
| `past` | the same of the last earlier choices, a list: what the agent did about one still counts when a later one is undone |
| `rewrites` | for a block marked `.rewrite`: the blocks whose change asked for it |
| `active` | the agent's last call about one event or block |
| `owner` | the last run of an agent the person called: `run`, `since`, `over` when it ended, `returned` when another agent has read the queue since. It gives no right to start anything ([commands.md](commands.md#calling-the-agent)) |

A heartbeat or a printed event is no acknowledgement; `last_seen` of folio 0.1.0 is read as a
heartbeat. The file may be deleted: the document and the events stay whole.

`unfinished.json` has what the person typed in the window and did not send. Only
the window reads it; no command prints it. It goes from the file when it is sent or dropped.

| Key | What it says |
|---|---|
| `folio_unfinished` | the version of the file, `1` |
| `items[].place` | `ask` (the block, the quote with its context), `ask_part` (the block, and the part of its decision with the option and the words as they were seen), `reply` (a thread), `own` (a decision) or `edit` (a block) |
| `items[].text` | the words exactly as typed |
| `items[].base` | the version of the block when the field opened |
| `items[].name`, `source`, `start` | the block's heading, what the place said then, and the words the field opened with |
| `items[].kind` | `instruction` when a question or a reply is one; not there for any other input |
| `items[].selected` | all the words selected for a question or a reply, when the place does not say them (`text`, `blocks` and `of`, as on the id line). Two questions with one `place` and other `selected` are two inputs |

`tasks.json` has what the person did with the tasks of the finished document. The window
writes it; `folio tasks` reads it. The document has no word of it.

| Key | What it says |
|---|---|
| `folio_tasks` | the version of the file, `1` |
| `document` | the document in the marks of its tasks (`<!-- folio-task: DOCUMENT/TASK -->`); it stays when the title changes |
| `edits` | the changed words, decisions and dependencies by task; what was merged, removed and taken; the `link` |
| `destination`, `report` | where the tasks go, and what the last look at it found |
| `sent` | by destination and task: `state` (`sending`, `created` with `id`, `name` and `link`, `failed`), `at`, `title`, `words` (their version) |

`sending` is written before a send. When nobody sends and it is still there, the task may exist: folio asks the
destination before it goes on. When the file is lost, the marks at the destination still tell which tasks are
there.

folio never writes over a file it cannot read or that has keys it does not know: move it away
and folio starts a new one. These are words the person has not sent to anybody: they are never in
the project, except while an older folio still uses the files next to the document.

### What the agent changed

`changes.json` has the blocks the agent changed and the person has not read. **It holds
earlier words of the document**: what the block said when the person read it last, also of a removed
block. A block goes from the file when its change is read, or when it says again what it said.

| Key | What it says |
|---|---|
| `folio_changes` | the version of the file, `1` |
| `edits` | the number of the agent's last edit; it only grows |
| `order` | the ids of the blocks with the removed ones in their places; there only while a removed one is not read |
| `items[].block`, `kind` | the block; `changed`, `added` or `removed` |
| `items[].before` | the words the person read last, with their own changes since: `section`, `heading`, and `body` with a `text` or a `decision` (`question`, `options`, `recommended`, `choice`, `reason`) |
| `items[].now` | the words the agent left; not there for a removed block |
| `items[].reasons` | what the agent said: `decision` (`block`, `option`, `choice`), `instruction` (a message id) or `text` |
| `items[].edit` | the number of the agent's last edit of this block |

Only the window shows it, and no command prints it. The file may be deleted: then nothing is marked until
the agent's next edit. As with the unfinished words, folio never writes over a file it cannot read. A
document that has no such file starts with no changes.

### The history of the blocks

`history` has the versions of each block that ever changed. **It holds earlier words of the
document**, also those you took out: who gets the Markdown does not get them. Nothing of it is in the
Markdown, and reading a change (above) takes nothing from it.

The first line is `{"folio_history":1}`, the version of the file. Each other line is one whole version, the
oldest first:

```json
{"id": 2, "block": "goal", "at": 1767225600, "by": "agent", "cause": "written",
 "reasons": [{"text": "Shorter"}],
 "words": {"heading": "Goal", "body": {"text": "One place for notes."}}}
```

| Key | What it says |
|---|---|
| `id` | the number of the version in this document; it only grows |
| `block`, `at` | the block, and when the version was written, in seconds |
| `by` | `person`, `agent`, `daemon`, or `unknown`: somebody changed the file past folio |
| `cause` | `first` (the words before the first change), `written`, `edited`, `picked`, `accepted` (with `thread` and `suggestion`), `restored` (with `version`), `undone` (with `action` and `event`), `replaced` (the whole document), `found` (an edit past folio; `at` is when folio found it), `late` (folio wrote it and could save it only later) |
| `reasons` | what the agent said, as in the changes above |
| `words` | the heading and the text or the decision |
| `digest` | instead of `words`, when one version is longer than the whole limit: it cannot be shown or restored |

- The file is 10 MiB at most for one document. When a new version does not fit, the oldest ones go, each
  whole; every version that stays can be shown and restored without the others. The limit is not of the event log
  or the status.
- A document with no such file has no versions yet: the first change of a block saves its words before the
  change and after it. Opening an old document writes nothing into it.
- Only what was written gets a version. A refused, repeated or failed op leaves none, and neither does the
  text that went to a conflict file.
- When the file cannot be written, the change of the document stands: the command says so on stderr, the window
  under the document. Lines that do not read stay where they are, and the window says how many there are. folio
  never writes over a file with another first line: move it away and folio starts a new one. The file may be
  deleted; then the versions are gone.
