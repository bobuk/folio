folio keeps a plan or a Draft with its discussion: a person reads it, asks about words in it,
and the agent that opened it answers in the same place. SPEC.md is the design; read the part
you change first.

## Layout

- `crates/folio-core`: the model, `apply` (pure ops with preconditions), readiness by a
  `Policy`, the result, and `markdown` (feature, on by default): the file format parsed and
  printed span by span, ordinary Markdown (`plain`, SPEC §3.1) and the clean copy (`export`, §9.1);
  `lookup`: where a thread's words are now (SPEC §2); `tasks`: the tasks of a finished document
  (SPEC §9). No GUI, no async runtime, no IO; it reads no environment and never prints.
- `crates/folio-cm`: CM's Draft on folio-core: CM's JSON (`wire`), the conversion, CM's op
  kinds and its own parts (Request, planned Ticket, auto-accept), op-log replay, and
  the compatibility suite with fixtures copied from CM's snapshots.
- `crates/folio-look`: CM's look (themes, theme files, mode, text size, the Kit of each, CM.app's
  saved look and where its prefs are), moved from CM.app so both draw the same; a CM rule of the
  look changes in both.
- `crates/folio-ui`: the Rune window; it talks to a `Host` and reads no files. It draws with
  `folio-look` and follows the look its host gives. `say.rs` draws
  every word (a readable one can be selected), `selection.rs` and `quotation.rs`: what a comment on selected words
  is about. `media/`: code, diagrams and images, made on other
  threads; the host opens the image files (`crates/folio/src/window/media.rs`). `motion.rs` and `motion/`: all that
  moves, by one policy (SPEC §7.2; the example `demo -- --motion` shows it). `notifications/`: what is news
  between two snapshots, the two-second batch and the panel (SPEC §7.1); the host's `NotificationDesk` sends it.
- `crates/folio`: the binary. `host/` is the file host as plain functions (load, apply,
  pending, events since, working: lock, base, three-way merge, event log, status; `home.rs`:
  where folio's own files are; `catalog.rs`: the list; `annotations.rs`: what is said about ordinary
  Markdown; `copy.rs`: a clean copy in a new file; `migration.rs`: the files of 0.1.0;
  `host/tasks/` keeps and creates the tasks, the only place that starts `cm` and `gh`; `share.rs`: which
  device may open what, and the helper process; `actions.rs`: an op that is done once);
  `relay/`: what a paired device may call (docs/relay.md), the only place with a network;
  `notifications/`: folio's `NotificationDesk`: the mode, what the windows tell each other, macOS (`folio.app`) and
  Linux (the session bus), behind traits that the tests replace;
  `window.rs` and `list_window.rs` are `folio_ui::Host` over it (feature `window`, on by
  default); `completion.rs`: the panel after Done, a process of its own (macOS); `commands/` the
  CLI; `agent.rs` the agent skill (`skills/folio/SKILL.md` at the root, built in) and where
  `folio agent install` puts it.
- `web/`: the page for a browser of a device (docs/phone.md): TypeScript and no framework, built by
  `web/scripts/build.mjs`. `queue.ts` has the rules of what waits (pure), `store.ts` what the browser keeps, `sync.ts` the
  delivery. Its unit tests are in `web/tests`; the whole way in real browsers is `crates/folio/tests/phone.rs`.
- `docs/`: the format, the commands, the README's pictures (CONTRIBUTING.md says how to make
  them). RELEASING.md: how a release is made.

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
- A test that reads `CHANGELOG.md` looks in the whole file or under a released version, never under
  `## Unreleased`: a release moves the text from there, and the test would go red with it.
- This repository is public: no secrets, private paths or people's data in files, tests,
  descriptions or commits. CM is the author's task board and is not public.
- Texts for agents and code are in simple English; the window talks to the person in their
  language (SPEC §3: no words of a language go into the file).

## Version control: spruce, by hand

- One task is one branch: `spruce start --worktree <name>` (or `spruce start <name>`).
- Checkpoint often with `spruce commit` (no message). Do not use git commit, checkout or push.
- Finish with `spruce finish --desc-file <file>`: an English description, first line a short
  summary, then What / Checked / Left. People merge; never run `spruce merge`.
- After the branch is merged, run `spruce worktree prune` in the main clone: it removes the folders of
  merged branches, so none stays next to the clone.
- Before `spruce finish`, all of these pass:
  ```sh
  cargo fmt --all
  cargo clippy --workspace --all-targets -- -D warnings
  python3 scripts/test_changed.py
  ```
- While you work run only the tests of what you changed, by name; never the whole suite. The
  script runs the tests closest to the change, at most a tenth of all (`--part 3`: a third,
  `--part 1`: every test); the CI on GitHub runs every test.
- `CARGO_TARGET_DIR` already set (CM sets it to a build folder it keeps in bounds): leave it, never
  set another. In a worktree of your own, with none set, use its own target folder and remove it when
  the branch is done: `export CARGO_TARGET_DIR=$PWD/target`. `RUSTC_WRAPPER=sccache` when you have it.
