# Commands

`folio <command> --help` says more about each.

| Command | What it does |
|---|---|
| `folio new FILE [--title T] [BODY\|-]` | A new folio file; adds `.folio/` to the repository's `.gitignore` |
| `folio fmt FILE [--dry-run] [--ids]` | Makes the file folio (front matter, id lines); `--ids` gives headings ids; shows the diff |
| `folio check FILE` | Problems with line numbers; exit 6 not folio, 7 errors |
| `folio show FILE [--json]` | Blocks with versions, decisions, threads, what holds Done |
| `folio open FILE [--theme ID] [--mode light\|dark\|system] [--size N]` | Opens the window; theme, light or dark, text size (13, 15, 17 or 20) |
| `folio ask FILE BLOCK [--quote Q \| --range A..B] [--instruction] TEXT` | The person asks, or gives an instruction |
| `folio ask FILE BLOCK --part PART [--option O] --quote Q\|--range A..B [--instruction] TEXT` | The same about words of one part of a decision |
| `folio reply FILE --to THREAD [--instruction] TEXT` | The person goes on in a thread |
| `folio kind FILE MSG question\|instruction` | The person changes the kind of a message; `question` takes an instruction back |
| `folio answer FILE --to MSG TEXT` | The agent answers; the same answer again is a no-op |
| `folio report FILE --to MSG --activation N [--not-performed] TEXT` | The agent says what it did about an instruction, or why it did not |
| `folio suggest FILE --to MSG --base V TEXT` | The agent suggests new words for the quote |
| `folio revise FILE BLOCK --base V TEXT` | The agent rewrites a block (a decision's body as the file has it) |
| `folio add FILE BLOCK [--after B] [--decision] [--waits W] TEXT` | Adds a block |
| `folio pick FILE BLOCK OPTION\|--own TEXT [--base V]` | Chooses an option (label or number) |
| `folio accept\|reject FILE SUGGESTION` | The person decides a suggestion |
| `folio close\|reopen FILE THREAD` | Closes or reopens a thread; `reopen FILE` reopens the document |
| `folio done FILE` | The person finishes, when nothing holds it |
| `folio result FILE [--json]` | Chosen options, suggestions, open threads, instructions and what remains of them |
| `folio pending FILE [--json]` | Every question that waits for an answer and every open instruction |
| `folio wait FILE [--since C] [--timeout 30] [--json]` | Events after the cursor, or waits for them; choices and open instructions before it that nobody works on come again |
| `folio review FILE [--no-window] [--resume C] [--context F]` | The window, and events as JSON lines until Done; the last line is the result. `--resume` starts with the unfinished choices and open instructions |
| `folio working FILE --to MSG [--note N]` | The agent works on a question or an instruction; the window shows it |
| `folio working FILE --block ID --event N [--rewrite BLOCK]... [--complete] [--note TEXT]` | The agent saw a choice, rewrites blocks for it, or finished with it |
| `folio skill` | The agent skill (`skills/folio/SKILL.md`, built in) |
| `folio agent install\|uninstall claude\|codex [--global] [--json]` | Puts the skill where the agent reads it, or removes it |
| `folio completions SHELL` | Completions for bash, zsh, fish, elvish or powershell |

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

## Keys of the window

| Key | What it does |
|---|---|
| ⇧⌘O | Shows or hides the outline: beside the text in a wide window, over it in a narrow one |
| ⌘F | Searches the words of the document, also in threads and suggestions |
| Enter, ⇧Enter | In the search: the next or the previous match |
| ⇧⌘J | Goes to the next thing that waits for you: a decision, a new answer, a suggestion |
| ⌘Enter | Sends a question or a reply, saves your own text |
| ⌘⇧I | Makes the message being written, or the selected one, an instruction and back |
| ⌘D | Done; while something holds it, goes to the first thing that does |
| ⌘W | Closes the window |
| Esc | Closes the top panel or field |
| ⌘/ | Shows these keys |

Tab and ⇧Tab move between the buttons and rows, Enter and Space press them. A press on a line of
what holds Done goes to its place.

## What the agent says about a choice

Each choice of the person is a `pick` event with an `id`: another option, an own answer
(`--own`), or the proposed option confirmed. `rewrite` in the event lists the blocks that must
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
  is not a pick of this decision or a block that does not depend on it (exit 4), an event the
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

## What was typed and not sent

`folio open` and `folio review` keep what the person types in the window at each edit, in
`.folio/` ([format.md](format.md)): it is there after Esc, after the window closed or folio was
killed. It is only for the window: `show`, `pending`, `wait`, `review` and `result` never print
it, and the agent gets the words when the person sends them.

Text arguments take `-` for stdin. `--as person|agent` changes who does an op.

Exit codes: 0 ok, 2 bad usage, 3 not found, 4 refused, 5 precondition failed (the message
names the current version), 6 not folio, 7 check errors.
