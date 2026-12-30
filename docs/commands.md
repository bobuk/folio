# Commands

`folio <command> --help` says more about each.

| Command | What it does |
|---|---|
| `folio` | The list of unfinished documents in a window: the other groups, a search by title, a press opens one |
| `folio list [--group open\|recent\|done] [--search TEXT] [--json]` | The same list here; `recent` when no group is given |
| `folio new [FILE] [--title T] [--force] [BODY\|-] [--stdin]` | A new folio file; prints its path. With no FILE, in the folder for documents, named by the title |
| `folio fmt FILE [--dry-run] [--ids]` | Makes the file folio (front matter, id lines); `--ids` gives headings ids; shows the diff |
| `folio check FILE` | Problems with line numbers; exit 6 not folio, 7 errors |
| `folio show FILE [--json]` | Blocks with versions, decisions, threads, what holds Done |
| `folio open FILE [--theme ID] [--mode light\|dark\|system] [--size N]` | Opens the window on a folio file or on [ordinary Markdown](#ordinary-markdown); theme, light or dark, text size (13, 15, 17 or 20) |
| `folio export FILE --output PATH [--include-options] [--include-discussion]` | A clean copy in a new file ([below](#a-clean-copy)) |
| `folio ask FILE BLOCK [--quote Q \| --range A..B] [--instruction] TEXT` | The person asks, or gives an instruction |
| `folio ask FILE BLOCK --part PART [--option O] --quote Q\|--range A..B [--instruction] TEXT` | The same about words of one part of a decision |
| `folio reply FILE --to THREAD [--instruction] TEXT` | The person goes on in a thread |
| `folio kind FILE MSG question\|instruction` | The person changes the kind of a message; `question` takes an instruction back |
| `folio answer FILE --to MSG TEXT` | The agent answers; the same answer again is a no-op |
| `folio report FILE --to MSG --activation N [--not-performed] TEXT` | The agent says what it did about an instruction, or why it did not |
| `folio suggest FILE --to MSG --base V TEXT` | The agent suggests new words for the quote |
| `folio revise FILE BLOCK --base V TEXT` | The agent rewrites a block (a decision's body as the file has it) |
| `folio remove FILE BLOCK --base V` | Takes a block out; refused while something points at it ([below](#what-the-agent-changed-and-why)) |
| `folio add FILE BLOCK [--after B] [--decision] [--waits W] TEXT` | Adds a block |
| `folio pick FILE BLOCK OPTION\|--own TEXT [--base V]` | Chooses an option (label or number) |
| `folio accept\|reject FILE SUGGESTION` | The person decides a suggestion |
| `folio close\|reopen FILE THREAD` | Closes or reopens a thread; `reopen FILE` reopens the document |
| `folio done FILE` | The person finishes, when nothing holds it |
| `folio result FILE [--json]` | Chosen options, suggestions, open threads, instructions and what remains of them |
| `folio tasks FILE [--json]` | The tasks of a finished document: the window where the person creates them, or what it shows as JSON |
| `folio pending FILE [--json]` | Every question that waits for an answer and every open instruction |
| `folio wait FILE [--since C] [--timeout 30] [--json]` | Events after the cursor, or waits for them; choices and open instructions before it that nobody works on come again |
| `folio review FILE [--no-window] [--resume C] [--context F]` | The window, and events as JSON lines until Done; the last line is the result. `--resume` starts with the unfinished choices and open instructions. It ends at Done, and so does the window, unless the person asked for the tasks |
| `folio working FILE --to MSG [--note N]` | The agent works on a question or an instruction; the window shows it |
| `folio working FILE --block ID --event N [--rewrite BLOCK]... [--complete] [--note TEXT]` | The agent saw a choice, rewrites blocks for it, or finished with it |
| `folio share address [ADDRESS]` | The service that your devices and this computer meet at |
| `folio share on FILE`, `folio share off FILE\|--all` | Lets devices be let in to the document, or ends the access of all of them |
| `folio share invite FILE [--json]`, `folio share cancel ID` | A code for one device, as a QR code and as text; makes it void |
| `folio share devices [--json]`, `folio share revoke DEVICE` | Who was let in; takes all access from one |
| `folio share status [--json]`, `folio share stop` | The service, the helper and the shared documents; ends all of it |
| `folio skill` | The agent skill (`skills/folio/SKILL.md`, built in) |
| `folio agent install\|uninstall claude\|codex [--global] [--json]` | Puts the skill where the agent reads it, or removes it |
| `folio agent bind FILE claude\|codex\|other --access read\|edit [--conversation ID] [--program PATH] [--directory DIR] [--name N] [--deny RULE]... [--pass-env NAME]...` | The agent says how folio can call it back to this document |
| `folio agent unbind FILE` | Forgets that, and what the person allowed |
| `folio agent binding FILE [--json]` | Who is bound to the document, and with what limits |
| `folio completions SHELL` | Completions for bash, zsh, fish, elvish or powershell |

## Where a new document goes

```sh
folio new --title "Offline mode" --stdin < body.md     # prints /work/app/.folio/offline-mode.md
folio new docs/plan.md --title "Offline mode" -        # exactly this file, body on stdin
```

- With no FILE: `.folio/` at the root of the project, the nearest folder up with `.git` or `.jj`;
  outside of a project `~/folio/`. The name is the title in lower case with `-` for everything but
  letters and digits, or `plan.md`; when it is taken, `offline-mode-2.md` and so on.
- A FILE you give is that file, `plan.md` too. One that exists is refused (exit 4) without
  `--force`. The body is BODY, `-` or `--stdin`; with no FILE only `--stdin`.
- Folio changes no `.gitignore`: whether documents go into git is up to you. Its own files (lock, events,
  status, versions, tasks, conflict copies) are outside of the project: see [the format](format.md#folios-own-files).

## The list of documents

```sh
folio list --group open --search offline --json
```

`open`: not done, changed last first. `recent`: every one, opened last first. `done`. The search is
a part of the title, or of the file's name when there is none, in any case. The JSON is an array:

```json
[
  {
    "path": "/work/app/.folio/offline-mode.md",
    "title": "Offline mode",
    "done": false,
    "modified": 1767348000,
    "opened": 1767348060,
    "waiting": 1,
    "listening": true,
    "missing": false,
    "problem": null
  }
]
```

- `modified` and `opened` are seconds since 1970; `opened` is null for a document folio only found.
- `waiting`: decisions that wait for the person. `listening`: a `wait` or `review` reads its events
  and gave a sign in the last two minutes.
- `missing`: the file was moved or deleted; the title, the state and the time are the last known.
  In the window one press takes it off the list; the file and its history stay.
- `problem`: why the document does not read as it should.

A document comes into the list when a command works on it, and stays on this computer. Documents in
the project's `.folio/` and in `~/folio/` come in by themselves; folio does not search the disk.
Only `new`, `open`, `review` with its window and a `fmt` that converts a file move it up in `recent`.

## Ordinary Markdown

```sh
folio open notes.md                             # any Markdown, as it is
folio show notes.md --json                      # its blocks and their ids
folio ask notes.md storage --quote "SQLite" "Why this one?"
folio wait notes.md --json                      # the agent, on the same path
folio answer notes.md --to t0001.1 "It is one file."
folio close notes.md t0001
```

- Every command takes the path of the file itself: `show`, `ask`, `reply`, `answer`, `pending`, `wait`, `review`,
  `pick`, `close`, `reopen`, `done`, `result`. No `folio fmt` is needed, and nothing else has to be opened.
- Folio never changes the text. `revise`, `add`, `remove`, `suggest` and `accept` are refused (exit 4). Edit
  the file in an editor: threads find their words again.
- What is said is in `.folio/notes.md.annotations.json` beside the file, from the first thing said. When it cannot
  be written, the command fails (exit 1) and nothing counts as said.
- `show --json` has `ordinary`: `annotations` (that path), `checklists` (lists the person may make decisions) and
  `lost_choices` (decisions whose list is not in the text any more, or is there more than once: `ambiguous`).
- A list of 2 to 6 boxes becomes a decision only when the person presses «Make it a decision» in the window and
  agrees. Then `pick` works on it. No command does it for them.
- `folio check` still says that it is not a folio file (exit 6), and `folio fmt` still makes it one. The annotations
  do not go into the new folio file; `fmt` says where they stay.
- A renamed or moved file begins with no annotations, and folio does not sync them between computers.

## A clean copy

```sh
folio export plan.md --output plan.clean.md
folio export plan.md --output full.md --include-options --include-discussion
```

- The document with no folio markup: the text, your front matter, the questions of the decisions and the answers. It
  works on folio files and on ordinary Markdown; the window has it as «Save a clean copy».
- `--include-options` keeps the options that were not chosen. `--include-discussion` puts the discussion of each block
  after it, and what has no place in the text under «Detached discussions» at the end. A decision with no answer has
  all its options in any case.
- PATH must be new, in a folder that is there: an existing file, the document itself and a link to it are refused
  (exit 4). A copy that cannot be written is exit 1. The document and its annotations are only read.

## Files of folio 0.1.0

It kept its lock and `.folio/<stem>.*` next to the document, later builds also `.folio/<file>.*`: what was
typed and not sent, the changes, the tasks. They move out of the project when no older folio uses them; until
then a command says on stderr why they stay ([how](format.md#folios-own-files)).

## Questions on a part of a decision

```sh
folio ask plan.md store --part option_text --option b --quote "one per note" "How many is that?"
folio ask plan.md store --part reason --range 0..5 "Why?"
```

- `PART` is `question`, `option_label`, `option_text`, `own` or `reason`; `--option` (an id, a label or
  a number) goes with the two of an option and with no other.
- Refused, with nothing written: a quote that is not in that part (exit 3), or is there more than
  once (exit 4; give `--range`, characters of that part).
- `pending --json` and the events about its messages then also have `part`, `option` (the id)
  and `part_text`, the text of that part, also of an option nobody chose:

```json
{"message": "t0002.1", "thread": "t0002", "block": "store", "quote": "one per note",
 "part": "option_text", "option": "o0001", "part_text": "Files, one per note",
 "text": "How many is that?"}
```

- The answer goes to the message, as always: `folio answer plan.md --to t0002.1 "..."`.

## Comments on any words

In the window the person can comment on words of several blocks, of several parts of a decision, or of a message. The
thread is on the first of these places, `quote` is what they selected there, and `selected` has all of it:

```json
{"id": 3, "event": "question", "block": "goal", "thread": "t0002", "message": "t0002.1", "quote": "in one place.",
 "selected": {"text": "in one place.\n\nSteps\nMake a table", "blocks": ["goal", "steps"]}, "text": "Is one enough?"}
{"id": 4, "event": "question", "block": "goal", "thread": "t0001", "message": "t0001.3",
 "selected": {"text": "a row for each note", "of": "t0001.2"}, "text": "And for a tag?"}
```

- `selected` is in the events of `wait` and `review`, in `pending --json`, in the messages of `show --json` and in
  `result --json`; it is there only when `quote` does not say it all. `text` is Markdown as in the source, `blocks` are
  the blocks it is in, `of` is the message the words are of.
- Without `--json` the line has `selected in goal, steps «…»`.
- Answer about all these words, to the message as always.

## Threads whose words moved

- `show`, `pending` and the events name the block where the words of a thread are now, also when the file still
  has the thread's lines under the old one; the next save moves them. `check` and `show` only read.
- `check` warns about a quote that fits several places or none
  ([how folio looks](format.md#where-a-threads-words-are-found)).
- `accept` puts the words exactly at the quote. It is refused, with nothing written, when the block changed or
  the thread went to another block after the suggestion (exit 5), and when the quote has no certain place
  (exit 4).
- In the window the card of such a thread has «Choose its place»: select the right words in any block or
  part of a decision, then «Move». «Cancel» or Esc changes nothing.

## Keys of the window

| Key | What it does |
|---|---|
| ⇧⌘O | Shows or hides the outline, closed at first: beside the text in a wide window, over it in a narrow one |
| ⌘F | Searches the words of the document, also in threads and suggestions |
| Enter, ⇧Enter | In the search: the next or the previous match |
| ⇧⌘J | Goes to the next thing that holds Done, in the order of the document |
| ⌘Enter | Sends a question or a reply, saves your own text |
| ⌘C | Copies the selected words |
| A letter, Tab | With words selected: opens the comment on them |
| ⌘⇧I | Makes the message being written, or the selected one, an instruction and back |
| ⌘Z | Takes back the last thing you did in this window ([below](#versions-restore-and-undo)); in a text field, your typing |
| ⌘D | Done, and the window closes; while something holds it, goes to the first thing that does |
| ⌘W | Closes the window |
| Esc | Closes the top panel or field; stops choosing the place of a thread |
| ⌘/ | Shows these keys |

Tab and ⇧Tab move between the buttons and rows, Enter and Space press them.

### Done

While something holds Done, the strip at the bottom has **Remaining N** and **Next**. Remaining opens the list of what
holds it: a press on a row goes to its place, and the list stays open. A full circle waits for you, a hollow one for the
agent. With nothing left, Done gets its colour.

Done saves and closes the window. When it cannot be saved the window stays and says why. On macOS a small panel in the
corner then shows the title and **Open again** for ten seconds; Open again takes Done back and opens the document. After
that, and on Linux at once, open the document from the list (`folio`): it opens to read, and **Open again** is in its
footer. **Done and tasks…** finishes too, and shows the [tasks](#tasks-from-a-finished-document) in the same window.

## Notifications

The bell in the bar of the window has three modes. The choice is for all documents, and it stays after folio closes.

| Mode | A notification comes for | The number on the icon |
|---|---|---|
| All | Waiting decisions, answers to your questions, finished edits | yes |
| Only when needed (the default) | Waiting decisions, answers to your questions | yes |
| Nothing | nothing | no |

- They come only while the window is not in front of you: another one has the focus, or it is minimized. What
  happens within two seconds is one notification. When you come back before it, it does not come.
- It says the title of the document and how many answers, decisions and edits there are. No quotes, no notes of
  the agent, no paths.
- A press brings the window to the front, or opens the document again, and goes to the first decision that waits, else
  to a new answer, else to an edit. What you typed and did not send stays.
- The number (the badge) counts the decisions that wait and the open threads with an answer you did not
  look at, in all open documents. Edits do not count. Looking at the window takes nothing off: read the
  answer, close its thread or choose.
- folio listens while a window of the document is open. A document that is closed sends nothing.
- `folio review --no-window` and every command that opens no window neither notify nor ask the system for anything.

**macOS.** The first notification asks for your permission; later it is in System Settings → Notifications → folio.
macOS notifies only for an app, so the first window makes `app/folio.app` in
[folio's own folder](format.md#folios-own-files) out of the folio you run, and again after an update. Without `codesign`,
or when the folder cannot be written, the window works and has no notifications. The number on the Dock icon
needs no notifications, but you can switch it off for folio in the same settings.

**Linux.** What your desktop does not have is left out, and everything else works:

- Notifications need a service on the session bus (`org.freedesktop.Notifications`). GNOME, KDE Plasma and most
  desktops have one; a bare window manager needs one such as `dunst` or `mako`. The panel says when there is none.
- A press works when the service knows actions, and while the folio that sent the notification runs. A
  notification of a closed window opens nothing.
- On Wayland a window comes to the front only when the service gives a token with the press. Without it the
  page goes to the place, and the desktop may only mark the window.
- The number is a signal (`com.canonical.Unity.LauncherEntry`) that some docks show: Ubuntu's dock, Dash to Dock, KDE's
  task bar. Plain GNOME shows none, and folio cannot tell.
- The name, the icon and the number belong to a desktop entry, and folio installs none. Put this into
  `~/.local/share/applications/io.github.bobuk.folio.desktop`:

  ```ini
  [Desktop Entry]
  Type=Application
  Name=folio
  Exec=folio
  Icon=text-x-generic
  StartupWMClass=io.github.bobuk.folio
  X-GNOME-UsesNotifications=true
  ```

To try it: `cargo run -p folio --example background_notification`, then minimize its window.

## What the agent changed, and why

```sh
folio revise plan.md steps --base <version> "1. Export the notes." --reason "The import comes later"
folio revise plan.md steps --base <version> - --reason-decision store --reason-choice b
folio add plan.md risks --after steps "Large files are slow." --reason-message t0002.1
folio remove plan.md old --base <version> --reason-decision store --reason-choice b
```

- `folio remove` is refused, with nothing written, while the block has a thread, also a closed one, or while
  another block has it in `depends_on` (exit 4, the message names them), when the version is not the current
  one (exit 5), and to the agent when the person made that decision (exit 4). It looks at the file as
  it is now, with what was edited by hand.
- `revise`, `add` and `remove` take reasons. Each is what the agent says; folio never guesses one:

| Flag | The reason | Refused when |
|---|---|---|
| `--reason-decision BLOCK --reason-choice OPTION\|own` | the answer of a decision: an option by its label, id or number, or the own answer | it is not the answer now (exit 5) |
| `--reason-message MSG` | an instruction of the person | the message is not one (exit 4) |
| `--reason TEXT` | a few words, 300 characters at most | it is blank or longer (exit 2) |

- They may stand together. A block edited again keeps the different reasons it has, until the person
  reads the change. `--as person` takes none.
- The window marks what the agent changed since the person read it, also while it was closed: changed,
  added and removed blocks, their number in the bar, and «Next» to go through them. An edit of the
  person, a choice, an accepted suggestion and an edit by hand are no such changes.
- A press on the mark shows the old words against the new ones with the reasons, and the change is read. It is
  read also when its place was on the screen for a second in the active window, after the person pressed,
  typed or scrolled. «Mark all read» reads all that the page shows.
- folio keeps this in its own files ([format.md](format.md#what-the-agent-changed)). When it cannot, the edit
  is made all the same, and the command says on stderr that the window will not mark it.
- No command prints the changes, and reading them changes nothing the agent sees.

## Versions, restore and undo

These are in the window; no command does them. folio keeps the versions of each block in its own files
([format.md](format.md#the-history-of-the-blocks)), 10 MiB at most for one document. When it cannot, the
change is made all the same, and the command says so on stderr.

- «History» on a block lists its versions, the newest first: when, who and why. A press on one compares it
  with the text now and writes nothing. An edit made outside folio has an unknown author, and its time is when
  folio found it.
- «Restore this version» puts back the heading and the text, of a decision also its options and answer, as a
  new edit of yours. Threads, dependencies and other blocks stay. A decision whose words change waits for your
  confirmation again.
- ⌘Z takes back what you did in this window, one action after another: a choice, an own answer, an edit, a
  restored version, a closed thread, an accepted suggestion. Not a sent message and not Done. There is no redo,
  and a window opened again starts with nothing to undo.
- When the agent has already reacted, the window shows the result and what stays of the agent's work, and asks. When
  the same place was changed again later, nothing is undone, and the window compares the two texts.

The agent gets one event for each, in `wait` and `review`:

```json
{"id": 9, "event": "undo", "at": 1767225600, "block": "store", "action": "pick", "undoes": 7,
 "block_text": "In the database.", "version": "<version>", "rewrite": ["steps"]}
{"id": 12, "event": "restore", "at": 1767225900, "block": "goal", "action": "restore", "entry": 4,
 "block_text": "Keep every note in one place.", "version": "<version>"}
```

| Field | What it says |
|---|---|
| `action` | `restore`, or of an `undo` what was taken back: `pick`, `own`, `edit`, `restore`, `close`, `accept` |
| `block`, `thread`, `suggestion` | what it is about; the last two of a closed thread and an accepted suggestion |
| `block_text`, `version` | the block as it is after it: the base of the next `revise` |
| `undoes` | of an `undo`: the id of the event of that action |
| `entry` | of a `restore`, and of the undo of one: the saved version |
| `rewrite` | the blocks that must be rewritten for it |
| `superseded` | on any event that is void when it is printed: the id of the later one. Do nothing for it |

- On a decision a `restore`, and the `undo` of a choice, an edit or a restore, is the current choice, like a `pick`: it
  is acknowledged and completed (below), and comes again until it is.
- With no `--since`, `wait` gives only the current ones. After a cursor every event comes, the void ones with
  `superseded`.
- Work on an event that is void is refused with exit 5 and the id of the newer one, and so is a text made on
  the words from before.

## What the agent says about a choice

Each choice of the person is a `pick` event with an `id`: another option, an own answer
(`--own`), or the proposed option confirmed. A `restore` or an `undo` that changes the answer is one too. `rewrite` in the event lists the blocks that must
follow it. Nothing but these calls tells the person that the agent saw it:

```sh
folio working plan.md --block store --event 7
folio working plan.md --block store --event 7 --rewrite steps --rewrite risks --note "new schema"
folio working plan.md --block store --event 7 --complete
```

- The window shows on the decision: waiting, seen, rewriting with the blocks, complete. A new
  choice starts from waiting.
- `--rewrite` counts for two minutes; say it again when the work takes longer. A new list
  replaces the old one, and a call without it keeps the list. `folio revise` takes its block off.
- `--complete` needs no edit: a block marked `rewrite` for this choice alone loses the mark;
  one that another choice or change still asks for keeps it.
- Refused, with nothing written: an event or block that does not exist (exit 3), an event that
  is not a choice of this decision or a block that does not depend on it (exit 4), an event the
  person has since replaced by a newer choice (exit 5, names the newer one).
- A repeat is safe; after `--complete` a late call changes nothing.

An unfinished choice comes again after a restart, marked `"again": true`: once when `review`
starts, and from `wait` when nobody acknowledged it or worked on it for two minutes.

## Instructions

The person gives an instruction in the window (the kind under the field, or ⌘⇧I), or with
`--instruction`. It waits for work, not for an answer:

```sh
folio ask plan.md steps --instruction "Add a test for the old format."
folio kind plan.md t0002.1 instruction
folio working plan.md --to t0002.1 --note "writes the test"
folio report plan.md --to t0002.1 --activation 1 "Added tests/old.rs; it passes."
folio report plan.md --to t0002.1 --activation 1 --not-performed "The old format has no version to test."
folio kind plan.md t0002.1 question
```

| State | How it gets there |
|---|---|
| `open` | the person gives it, or gives it again: a new `activation`, counted from 1 |
| `completed` | `folio report` |
| `not_performed` | `folio report --not-performed`, the text says why |
| `withdrawn` | `folio kind … question`; a report made before it stays |

- Only a report completes one. An answer, `folio working`, a suggestion, its acceptance and a closed
  thread leave it open. A report works in a closed thread and does not open it.
- The events are `instruction` (a new one), `kind_changed` (a message became one, or one with no kind got
  a kind) and `withdrawn`. Each has `kind`, `activation` and `state` as they are when it is printed.
- An open one is in `folio pending` also when its thread is closed. It comes again marked `"again": true`,
  even from before the cursor: once when `review` starts, and from `wait` when the agent said nothing
  about it or its last word is two minutes old. One that is over does not come again.
- Refused, with nothing written: a blank report (exit 2); a kind changed by the agent, a report by the
  person, on a question, or another report on a finished one (exit 4); a report on an activation that was
  withdrawn or is not the current one (exit 5); anything after Done (exit 4). The same report again
  changes nothing.
- They do not hold Done. `folio result --json`, the `done` event and the last line of `review` have the
  same two lists: `instructions`, each with `state`, `activation`, `report`, the `history` of earlier
  activations and `remaining` (`true`: work still to do); and `inherited`, messages with no kind from
  older files that nobody answered, all of them `remaining`. In the text they are the lines
  `remaining instruction …`, `instruction …` and `remaining inherited …`.

## Calling the agent

When the agent of a document is silent or gone, the person can call it from the window: «Call the
agent» stands on the line above Done and at each question that waits. folio then starts the agent
again in the very conversation it had, on what waits in the document. macOS and Linux.

### Binding

Claude Code and Codex need do nothing: `folio open`, `review` and `wait` see the id of the conversation
that runs them (`CLAUDE_CODE_SESSION_ID`, `CODEX_THREAD_ID`) and bind it to a document that has no agent,
Claude Code with `--access read` in the folder the conversation began in, Codex with `--access edit` in the
project (its read-only sandbox cannot write an answer). The person still allows the first start. Such a binding goes over to the next
conversation that works with the document; one that an agent asked for stays. With both variables set
folio binds nobody. An agent binds the document itself when it needs other rights or limits:

```sh
folio agent bind plan.md claude --conversation "$CLAUDE_CODE_SESSION_ID" --access edit --deny "Read(private/**)"
folio agent bind plan.md codex --conversation "$CODEX_THREAD_ID" --access edit
folio agent bind plan.md other --program /opt/acme/bin/acme-agent --name Acme --conversation c-42 --access read --pass-env ACME_KEY
folio agent binding plan.md
folio agent unbind plan.md
```

- `--conversation` is the exact id. folio never looks for the latest conversation. Without it the
  person is asked to begin a new one; its id is kept once the agent has it.
- `--access read|edit` is what the called agent may do, never more than the conversation may now. The
  same conversation cannot be bound again with more rights: `unbind` first, and the person allows it anew.
  A binding that folio made by itself is no such limit: the conversation may ask for more over it.
- `--program` and `--directory` are kept as absolute paths. `claude` and `codex` are found in `PATH`; the
  folder is the current one by default.
- `--deny` is a rule in Claude Code's form. `--pass-env` names a variable the agent needs over the usual
  ones; its value is never kept.
- Refused with exit 4: a limit folio cannot keep (below), a folder with folio's own records in it when the
  agent may edit, and any bind or unbind by a called agent or while one runs.

### What the person allows

Before the first start the window shows the program, the folder and what the agent may do. «Do not
start» starts nothing. The consent is for this document and these conditions alone: folio asks again when
the program (also its file), the folder, the rights or the variables change. A new conversation is a
question of its own, with the same rights. Nothing in the Markdown, in `.folio/` or beside the file can
name a program or allow one.

| Agent | What it may do | Who keeps the limits |
|---|---|---|
| `claude` | Read the folder; with `edit`, change its files; folio's commands, and commands Claude Code takes as only reading | Claude Code: started with `--restricted`, `dontAsk` and a closed list of tools, with no hooks and no servers. The `deny` and `ask` rules of the user's and the project's settings go with it, and it never reads `.env`, `.env.*`, `*.pem`, `*.key`, `id_rsa*`, `id_ed25519*` and `.netrc` |
| `codex` | **Read any file the person can read**; write in the folder, in temporary folders and in what folio keeps of this document (`documents/`, [below](#what-folio-keeps)); any command, with no network | Codex's sandbox (`workspace-write`, approval `never`); no servers and no rules of the user's config |
| `other` | What `--access` says | The program itself: it must confirm the limits before it gets the request. folio cannot check that it keeps them |

folio refuses to call when a limit of the agent's own settings would be lost: for Claude Code the plan
mode with `edit`, `sandbox.filesystem.denyRead`, a `PreToolUse` hook on a tool it gets, a rule against
all of Bash; for Codex a permission profile, the read-only sandbox, a sandbox without temporary folders,
command rules that forbid or ask, `--access read` and `--deny`; for `other`, `--deny`. An agent that says
it has other rights than it was given is stopped.

**Secrets.** Everything the agent reads goes to the service it works with, as in any of its
conversations. The rules for secret files are by name, and only for Claude Code: a password in another
file of the folder is read like any text. Codex can read every such file, also outside the folder. The agent gets a closed list of variables (the home, the language, proxies, the
keys of its own service and those of `--pass-env`), not the whole environment. Allow a call only where
the agent may read what the table says.

### A run

- The agent starts with no shell, no terminal and no second window. On stdin it gets the document's path
  and the way through the queue; it reads the questions with folio's commands. Neither the start nor the
  reading acknowledges anything.
- The document is checked under its lock right before: of two windows one starts the agent, and nobody is
  called while an agent answers. From then on the run owns the document. `wait` and `review` of another agent
  end with exit 4, `review` with a last line `{"event":"taken","cursor":N,"text":"…"}`; its answers are
  refused (exit 4) until the run is over and it has read the queue anew. A question that has its answer
  gets no second one.
- The line says: starting, working, waiting for new questions, stopping; «Stop» ends this run and nothing
  else (after 5 seconds by force). What was answered stays, and what waits still waits.
- Closing the window lets the answer finish, and a window opened again shows the same run. With no window
  the run ends when nothing waits; with one, after two minutes with nothing new. Meanwhile no agent runs:
  folio watches and starts it for a new question. An agent that says nothing for 30 minutes is ended. After
  Done nothing is started.
- A command of the called agent has the run's id in `FOLIO_RUN`. With it folio refuses everything only the
  person does, `folio open`, `bind` and `unbind`; `wait` and `review` print what waits and end.

| When it fails | What to do |
|---|---|
| `program` | the program is not there: install it, or bind again |
| `login` | sign in to the agent in a terminal, then call again |
| `quota` | wait until the limit resets, then call again |
| `conversation` | call again: the window asks about a new conversation |
| `limits` | the agent did not confirm its limits: update it, or go back to it by hand |
| `changed` | the conditions are others: look and allow |
| `unanswered`, `lost`, `other` | call again; the questions and the answers are in place |

When folio cannot call (nobody is bound, or it cannot keep the limits), the window says why and has
the way by hand: copy the request and send it in the agent's conversation.

### A program of your own

`folio agent bind FILE other --name NAME --program PATH --access read` takes a program that speaks this protocol:

1. folio starts `PATH folio-agent --protocol=1 --access=read --conversation=c-42` in the folder, or
   `--access=edit`, or `--new` in place of the conversation.
2. The program prints `{"folio_agent":1,"conversation":"c-42","access":"read"}` as a line of stdout once it
   keeps exactly these limits. Only then the request comes on stdin, to its end.
3. It works with folio's commands and exits with 0. Or it prints `{"error":"login"}` (also `quota`,
   `conversation`, `limits`) and exits with another code.

folio's commands write the document and what folio keeps of it (`documents/`, below): a sandbox of the program has to
allow both.

### What folio keeps

In the folder of [folio's own files](format.md#folios-own-files) each document has two: one under `documents/`, with
what that page says, and one under `calls/`, for the call alone, that only the user can read. Codex's sandbox cannot
write under `calls/`. No words of the agent, no values of variables, no conversation and no error text are in it:

| File | Keys |
|---|---|
| `binding.json` | `folio_binding` (the version, `1`), `document`, `agent`, `name`, `program`, `directory`, `conversation`, `access`, `denied`, `pass_env` (names), `bound_at`, `by_itself` (`true`: folio made the binding itself; absent when an agent asked for it) |
| `consent.json` | `folio_consent`, `document`, `program`, `directory`, `access`, `conditions` (a mark of all of them), `at` |
| `run.json` | the last run: `folio_run`, `document`, `id`, `phase`, `new_conversation`, `since`, `at`, `starts`, `failure`, `code` (the exit code) |
| `log.jsonl` | when a run changed, 200 lines at most: `at`, `run`, `phase`, `failure`, `code` |
| `stop.json` | the run to stop: `folio_stop`, `document`, `run` |
| `run.lock`, `window.lock` | empty: held while a run lives, and while a window is open |

A record with a key folio does not know, of another document, of another user, or that others can write, is
not used. After the document moves it has to be bound again.

## Tasks from a finished document

**Done and tasks…**, beside Done when nothing holds it, finishes the document and shows its tasks. In a finished document
**Tasks** in the footer shows them again, and `folio tasks FILE` does too. Done alone does not.

A task is an item of the list in a step block, or the whole block when it has no list. A step block is one of
the section `.what`, or one with the id `steps` or `step` (`#steps`, `#step-2`) or the class `.steps` or `.step`.
A task comes after others only when its block says so with `depends_on`: the order of a list is no dependency.

In the window you can change the title, the text, the decisions and the dependencies of a task, leave it out,
merge it into another one or remove it. Then choose where to create the tasks and press **Create**. Nothing is
created before that press: not by opening or closing the window, not by a key, and not by any command, option,
input or variable.

| Where | How | Dependencies |
|---|---|---|
| CM | `cm request new --json` in the project you choose | `--after`; in the text when your `cm` has none |
| GitHub | `gh issue create` in the repository you choose | `--blocked-by`; in the text when your `gh` or the repository has none |
| Markdown | entries of the `.md` file you choose; the rest of it stays as it is | in the text |

folio looks at the place first and says when a command, a project or a repository is not there; the other
places stay open. In a public repository, or one whose readers are not known, it shows the exact titles, texts
and links once more and asks. The question ends when any of them changes.

The document is not published. The tasks name its blocks, and link to it only when you give an address others
can open. Paths of this computer do not go out, also not with the title of the document.

When something goes wrong, open the tasks again: what was created has its link, what failed says why, and the
next press sends only the rest. When an answer was lost, folio does not know whether a task is there. It looks
at the place before it sends anything, and waits a minute before it takes "not there" for an answer. An edit of
a task that is created already stays with you.

```sh
folio tasks plan.md --json
```

prints what the window shows. It starts no command and changes neither the document nor the tasks:

| Key | What it says |
|---|---|
| `tasks[]` | in the order they are created: `id`, `version`, `title`, `description`, `selected`, `sources` (`block`, `heading`, `item`, `message`, `text`), `decisions` (by block), `instructions`, `depends_on` (task ids), `state` |
| `tasks[].state.is` | `new`; `blocked` (`by`: a task before it is not there); `sending`; `created` (`id`, `name`, `link`, `changed` since); `failed` (`error`); `unresolved` (it may be there) |
| `decisions`, `unmatched_decisions` | every decision with its `answer`; the ones no task follows |
| `unmatched_instructions` | instructions that belong to no task |
| `removed`, `earlier` | tasks the person removed; tasks created from words that left the document |
| `title`, `link` | the title of the document as it goes out, with no path of this computer; its address for others |
| `destination`, `report` | where the tasks go, and what the last look found: `unavailable`, `relations`, `visibility` |
| `problems` | `cycle`, `dangling`, `unselected`: what holds the creation |
| `outgoing`, `words` | the exact titles and texts the next press sends, and their version |

A document that is not done has no tasks: exit 4, and `{"error":{"code":"unfinished","message":…,"readiness":…}}`
says what holds it. A build with no window prints the JSON too.

## Documents on your other devices

```sh
folio share address relay.example.org    # a blindrelay service; once for all documents
folio share on plan.md                   # starts the helper
folio share invite plan.md               # a QR code and the same code as text
folio share status
```

- Off until you turn it on: with nothing shared folio starts no process and makes no connection.
- ADDRESS is a host name, `wss://HOST`, or `ws://…` for a trial on one computer. With no ADDRESS the
  command prints the one in use. A new one voids the open invitations.
- `invite` gives a code for one device and this document, for five minutes. Whoever has the code can
  use it. `--json`: `{"id", "code", "expires"}`. `cancel ID` voids it.
- `devices` lists all that were let in, also those with no access any more: the id, the state, when,
  and the name each device gave itself. DEVICE is the id.
- `revoke`, `off` and `stop` take the access at once and wait up to five seconds until open sessions
  are over. A document that is shared again needs new invitations.
- `stop` ends the access to all documents and then the helper, and nothing starts it again by itself.
- `status` says `stopped`, `starting`, `connecting`, `connected` or `connection lost, trying again`.
  `--json` has `address`, `helper`, `pid`, `link_since`, `breaks`, `problem`, `documents` (with
  their `invitations` and `devices`) and `devices`.
- Exit 3: no address yet, no such invitation or device. Exit 4: the document is not shared, or an agent you
  called asks.

The window has the same behind the button in its bar, «Access from other devices». What a device can do, what the service
sees and what is kept: [relay.md](relay.md).

## What was typed and not sent

`folio open` and `folio review` keep what the person types in the window at each edit, in
folio's own files ([format.md](format.md#folios-own-files)): it is there after Esc, after the window closed or folio was
killed. It is only for the window: `show`, `pending`, `wait`, `review` and `result` never print
it, and the agent gets the words when the person sends them.

Text arguments take `-` for stdin. `--as person|agent` changes who does an op.

Exit codes: 0 ok, 2 bad usage, 3 not found, 4 refused, 5 precondition failed (the message
names the current version), 6 not folio, 7 check errors.
