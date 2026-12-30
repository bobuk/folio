# folio

[![ci](https://github.com/bobuk/folio/actions/workflows/ci.yml/badge.svg)](https://github.com/bobuk/folio/actions/workflows/ci.yml)
[![license: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**Discuss a plan with your coding agent while you read it.**

Your agent writes a plan and opens it in a native window. You read, select the words that
trouble you and ask right there; the agent answers in the same place while you read on. When
you press Done, it gets your choices and goes to work.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/window-dark.png">
  <img src="docs/window-light.png" width="720" alt="A plan in folio's window: a question about some words with the agent's answer under them, and a decision that waits for the person, with a question about words of one option">
</picture>

- **Questions live next to the words.** No quoting paragraphs back into a chat.
- **Only real decisions wait for you.** The agent decides what can be undone. What cannot be
  undone, changes the scope, or has no recommendation holds the plan until you choose.
- **The agent can suggest new words**; you accept or reject them in place.
- **It is a Markdown file.** Read it in any editor, keep it in git. folio changes only the
  lines it has to, and merges what you edited by hand.
- **Any agent that runs commands can use it.** A skill for Claude Code and Codex is built in.

folio is young: the file format and the commands may still change.

## Install

macOS or Linux, arm64 or x86_64.

```sh
brew install bobuk-io/tap/folio
```

Or without Homebrew, into `~/.local/bin`:

```sh
curl -fsSL https://raw.githubusercontent.com/bobuk/folio/main/install.sh | sh
```

The script takes the latest [release](https://github.com/bobuk/folio/releases) and checks its
SHA-256. `PREFIX=/some/dir` installs elsewhere.

<details>
<summary>From source</summary>

With [Rust](https://rustup.rs) 1.99 or newer; on Linux also
`libxkbcommon-dev libwayland-dev`:

```sh
git clone https://github.com/bobuk/folio && cd folio
./install.sh --from-source
```

For a machine with no screen, a folio without the window:
`cargo install --path crates/folio --no-default-features`.

</details>

## Start

Teach your agent to use folio, once:

```sh
folio agent install claude --global     # Claude Code
folio agent install codex --global      # Codex, and others that read ~/.agents/skills
```

Leave `--global` out to do it for the current project only. After you update folio, run it
again. Then ask your agent for something worth a plan:

> Plan the move to the new API and show it to me in folio.

To look around without an agent, open the example from this repository:

```sh
folio open docs/example.md
```

In the window: select any words, also over several blocks or in an answer, and type to comment on them; or press
**Ask** on a block. ⌘Enter sends,
⌘D is Done and closes the window, ⌘W only closes it. Double-click a paragraph to edit it. ⌘⇧I turns a question into an
instruction: it stays open until the agent reports what it did, also after Done.

When the agent has gone silent, **Call the agent** starts it again in the same conversation, once
you have allowed its program, folder and rights: [what you allow](docs/commands.md#calling-the-agent).

**Done and tasks…** finishes and shows the steps as **tasks**. Correct them and create them in CM, on GitHub or in
a Markdown file; nothing is created before you press the button: [tasks](docs/commands.md#tasks-from-a-finished-document).

## How it works

The file is the whole state. The agent writes it, opens the window, and listens:

```sh
folio new plan.md --title "Offline mode" - < body.md
folio open plan.md                             # the window
folio review plan.md --no-window --json        # each question, choice and edit as a JSON line
folio answer plan.md --to t0001.1 "Only notes opened once."
folio report plan.md --to t0002.1 --activation 1 "Added the test."   # an instruction is done
folio result plan.md --json                    # after Done: choices, suggestions, what remains
folio tasks plan.md --json                     # after Done: the tasks of its steps, as the window shows them
```

Ordinary Markdown needs no preparation: `folio open notes.md` opens it as it is, folio never changes its text, and
what you and the agent say is kept in `.folio/` beside it
([more](docs/commands.md#ordinary-markdown)). `folio export plan.md --output copy.md` writes any document as plain
Markdown with your decisions in it.

Questions wait in the file, so they survive a busy or restarted agent. Every write takes a
lock and checks the version it was made on; an answer to words that changed meanwhile is
refused rather than misplaced.

- [Commands](docs/commands.md) and exit codes
- [Your documents on another device](docs/relay.md), and what the service in between can see
- [The page for a phone](docs/phone.md): how to build, serve and use it
- [The file format](docs/format.md), and [an example](docs/example.md)
- [The agent's skill](skills/folio/SKILL.md)
- [The design](SPEC.md)

## Settings

`folio open --theme nord --mode dark --size 15`. Themes: `cm` (the default), `mono`,
`colour`, `nord`, `rose_pine`, `dracula`, `catppuccin`, `solarized`, `gruvbox`, `tokyo_night`,
`everforest`, `github`, `one`, or a file: a VS Code `.json` or a base16 `.yaml`.

The window speaks English, Russian and Ukrainian, by your system's language.

You will meet **CM** in the code and the design: the author's task board, where folio began.
folio does not need it. If CM.app is installed, the window follows its theme and language.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md); for vulnerabilities, [SECURITY.md](SECURITY.md).

## Licence

[MIT](LICENSE). The window is drawn by [Rune](https://github.com/anomalyco/rune) with the
Inter and IBM Plex Mono fonts (SIL Open Font License). Release archives carry the licences of
everything inside them.
