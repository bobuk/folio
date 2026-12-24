# Commands

`folio <command> --help` says more about each.

| Command | What it does |
|---|---|
| `folio new FILE [--title T] [BODY\|-]` | A new folio file; adds `.folio/` to the repository's `.gitignore` |
| `folio fmt FILE [--dry-run] [--ids]` | Makes the file folio (front matter, id lines); `--ids` gives headings ids; shows the diff |
| `folio check FILE` | Problems with line numbers; exit 6 not folio, 7 errors |
| `folio show FILE [--json]` | Blocks with versions, decisions, threads, what holds Done |
| `folio open FILE [--theme ID] [--mode light\|dark\|system] [--size N]` | Opens the window; theme, light or dark, text size (13, 15, 17 or 20) |
| `folio ask FILE BLOCK [--quote Q \| --range A..B] TEXT` | The person asks |
| `folio reply FILE --to THREAD TEXT` | The person goes on in a thread |
| `folio answer FILE --to MSG TEXT` | The agent answers; the same answer again is a no-op |
| `folio suggest FILE --to MSG --base V TEXT` | The agent suggests new words for the quote |
| `folio revise FILE BLOCK --base V TEXT` | The agent rewrites a block (a decision's body as the file has it) |
| `folio add FILE BLOCK [--after B] [--decision] [--waits W] TEXT` | Adds a block |
| `folio pick FILE BLOCK OPTION\|--own TEXT [--base V]` | Chooses an option (label or number) |
| `folio accept\|reject FILE SUGGESTION` | The person decides a suggestion |
| `folio close\|reopen FILE THREAD` | Closes or reopens a thread; `reopen FILE` reopens the document |
| `folio done FILE` | The person finishes, when nothing holds it |
| `folio result FILE [--json]` | Chosen options, suggestions, open threads |
| `folio pending FILE [--json]` | Every question that waits for an answer |
| `folio wait FILE [--since C] [--timeout 30] [--json]` | Events after the cursor, or waits for them; choices before it that nobody works on come again |
| `folio review FILE [--no-window] [--resume C] [--context F]` | The window, and events as JSON lines until Done; the last line is the result. `--resume` starts with the unfinished choices |
| `folio working FILE --to MSG [--note N]` | The agent works on a question; the window shows it |
| `folio working FILE --block ID --event N [--rewrite BLOCK]... [--complete] [--note TEXT]` | The agent saw a choice, rewrites blocks for it, or finished with it |
| `folio skill` | The agent skill (`skills/folio/SKILL.md`, built in) |
| `folio agent install\|uninstall claude\|codex [--global] [--json]` | Puts the skill where the agent reads it, or removes it |
| `folio completions SHELL` | Completions for bash, zsh, fish, elvish or powershell |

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

## What was typed and not sent

`folio open` and `folio review` keep what the person types in the window at each edit, in
`.folio/` ([format.md](format.md)): it is there after Esc, after the window closed or folio was
killed. It is only for the window: `show`, `pending`, `wait`, `review` and `result` never print
it, and the agent gets the words when the person sends them.

Text arguments take `-` for stdin. `--as person|agent` changes who does an op.

Exit codes: 0 ok, 2 bad usage, 3 not found, 4 refused, 5 precondition failed (the message
names the current version), 6 not folio, 7 check errors.
