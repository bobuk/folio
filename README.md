# folio

A Draft you discuss while you read it. folio keeps a plan or a Draft with its discussion: a
person reads it, selects words that trouble them and asks right there; the agent that opened
it answers in the same place. Decisions have options and a recommendation; only the ones that
cannot be undone, change the scope or have no recommendation wait for the person. At Done the
agent gets the result: chosen options, accepted and rejected suggestions, open threads.

Two hosts share one model: a Markdown file next to a coding agent, and CM's Draft.

**Status: in development.** Here: `folio-core` (model, operations, readiness, result, the
Markdown format), `folio-cm` (CM's Draft on it), `folio-ui` (the window) and `folio`, the
command line with the file host. See SPEC.md for the design.

## Install from source

```sh
git clone https://github.com/bobuk/folio && cd folio
cargo install --path crates/folio
# without the window (no Rune; `review` prints events only):
cargo install --path crates/folio --no-default-features
```

Then give the skill to your coding agent (see [Agents](#agents)).

## Agents

folio's agent skill is one file, `skills/folio/SKILL.md`, built into the binary: it tells
the agent when to show the person a plan in folio, how to write the file, listen and answer.
Install it where the agent reads skills:

```sh
folio agent install claude            # .claude/skills/folio/SKILL.md in this project
folio agent install codex             # .agents/skills/folio/SKILL.md (Codex and others)
folio agent install claude --global   # $CLAUDE_CONFIG_DIR or ~/.claude, skills/folio/SKILL.md
folio agent install codex --global    # ~/.agents/skills/folio/SKILL.md
```

The project is the nearest folder up with `.git` or `.jj`, else the current folder. Install
writes only when the file differs and prints its path; run it again after you update folio.
`folio agent uninstall claude|codex [--global]` removes the folder only when its SKILL.md is
folio's. Both take `--json`. `folio skill` prints the same text.

## The format in short

```markdown
---
folio: 1
title: Черновики отдельным инструментом
state: open
---

## Цель {#goal .goal}

A paragraph about it.

q> {#t7f2a.1 «A paragraph» ctx="|A paragraph| about it."}
q> а почему так?
a> {#t7f2a.2 re=t7f2a.1}
a> Потому что так им можно пользоваться и вне CM.

### р1. Имя {#r1 .decision waits=norec by=person@3fa9…}

Как назвать инструмент?

- [x] а) folio — лист с пометками
- [ ] б) quill — перо {rec}
- own:

Мне ближе б), но это вкус.
```

- A heading with `{#id}` starts a block; text before the first one is the preamble.
- Threads are `q>` (the person) and `a>` (the agent) lines; each message starts with its id
  line, which the window and `folio show` hide. The first one holds the anchor: the quote,
  its context and `at=` (characters into the block), and `closed`. `s>` lines are suggestions:
  `s> {#s0001 base=<version> status=proposed re=t7f2a.1}`.
- A decision is a block with `.decision`: options are task items (`[x]` chosen, `{rec}`
  recommended, the label before `)` when it is at most 3 characters, else `{label=…}` or the
  number), `- own: …` the person's own answer, the text after the list the reason.
- State lives in attributes, never in words: `.goal`/`.what`/`.bounds`/`.check`/`.finding_out`,
  `.product`, `.rewrite`, `waits=irreversible|scope|norec`, `by=person@<version>` or
  `by=agent`, `depends_on=a,b`, `author=person`. The TL;DR is `tldr:` in the front matter.
- Extensions are read only outside code; `\q>` at the start of a line is a literal `q>`.
- Lossless: folio rewrites only the lines of what changed; CRLF, a BOM, no final newline,
  YAML comments and attributes it does not know stay as they are.
- A question typed by hand (`q> why?` with no id line) is a question too; folio gives it an id
  and writes the id line at its next write (or at `folio fmt`).

Next to `plan.md` folio keeps `.folio/plan.base` (its last write, for the three-way merge
with a plain editor), `.folio/plan.events` (the event log), `.folio/plan.status.json` (the
agent's status) and conflict files; the lock is `plan.md.lock`.

## Commands

| Command | What it does |
|---|---|
| `folio new FILE [--title T] [BODY\|-]` | A new folio file; adds `.folio/` to the repository's `.gitignore` |
| `folio fmt FILE [--dry-run] [--ids]` | Makes the file folio (front matter, id lines); `--ids` gives headings ids; shows the diff |
| `folio check FILE` | Problems with line numbers; exit 6 not folio, 7 errors |
| `folio show FILE [--json]` | Blocks with versions, decisions, threads, what holds Done |
| `folio open FILE [--theme ID] [--mode light\|dark\|system] [--size N]` | Opens the window; it looks as CM.app (theme, mode, text size, followed live) unless the flags say otherwise |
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

Text arguments take `-` for stdin. `--as person|agent` changes who does an op.

Exit codes: 0 ok, 2 bad usage, 3 not found, 4 refused, 5 precondition failed (the message
names the current version), 6 not folio, 7 check errors.

MIT licensed.
