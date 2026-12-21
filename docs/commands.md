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
| `folio wait FILE [--since C] [--timeout 30] [--json]` | Events after the cursor, or waits for them |
| `folio review FILE [--no-window] [--resume C] [--context F]` | The window, and events as JSON lines until Done; the last line is the result |
| `folio working FILE --to MSG [--note N]` | The agent works on a question; the window shows it |
| `folio skill` | The agent skill (`skills/folio/SKILL.md`, built in) |
| `folio agent install\|uninstall claude\|codex [--global] [--json]` | Puts the skill where the agent reads it, or removes it |
| `folio completions SHELL` | Completions for bash, zsh, fish, elvish or powershell |

Text arguments take `-` for stdin. `--as person|agent` changes who does an op.

Exit codes: 0 ok, 2 bad usage, 3 not found, 4 refused, 5 precondition failed (the message
names the current version), 6 not folio, 7 check errors.
