folio keeps a plan or a Draft with its discussion: a person reads it, asks about words in it,
and the agent that opened it answers in the same place. SPEC.md is the design; read the part
you change first.

## Layout

- `crates/folio-core`: the model, `apply` (pure ops with preconditions), readiness by a
  `Policy`, the result. No GUI, no async runtime, no IO; it reads no environment and never
  prints.
- `crates/folio-cm`: CM's Draft on folio-core: CM's JSON (`wire`), the conversion, CM's op
  kinds and its own parts (Request, planned Ticket, auto-accept with Undo), op-log replay, and
  the compatibility suite with fixtures copied from CM's snapshots.
- Later stages (SPEC §8): the `markdown` module in folio-core, `crates/folio-ui`,
  `crates/folio` (the binary). Add them to the workspace members when they come.

## Rules

- The model holds no byte spans: the markdown module keeps its own, keyed by block, thread
  and message ids.
- A CM rule that changes must change in CM first; the compatibility suite must keep passing:
  every CM Draft goes through folio-core and back with the same JSON and the same readiness.
- Libraries first. Tests use insta, rstest and proptest where they save code. Each test builds
  its own state (in memory or its own temp folder), runs in parallel with every other test,
  changes no global environment and never sleeps for timing.
- Files under 600 lines; aim for 300.
- Name a test after the rule it checks.
- Texts for agents and code are in simple English; the window talks to the person in their
  language (SPEC §3: no words of a language go into the file).

## Version control: spruce, by hand

- One task is one branch: `spruce start --worktree <name>` (or `spruce start <name>`).
- Checkpoint often with `spruce commit` (no message). Do not use git commit, checkout or push.
- Finish with `spruce finish --desc-file <file>`: an English description, first line a short
  summary, then What / Checked / Left. People merge; never run `spruce merge`.
- Before `spruce finish`, all of these pass:
  ```sh
  cargo fmt --all
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  ```
- In a worktree use its own target folder and remove it when the branch is done:
  `export CARGO_TARGET_DIR=$PWD/target`; `RUSTC_WRAPPER=sccache` when you have it.
