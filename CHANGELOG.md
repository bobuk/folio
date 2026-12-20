# Changelog

## Unreleased

- folio-core: the model (document, blocks, decisions with a person's confirmation, threads,
  messages, suggestions, anchors that resolve to whole block, resolved, ambiguous or
  orphaned), ids (`t` + 4 base32, `<thread>.<n>`, `s` + 4), content versions (128-bit
  SHA-256 prefix) and the revision counter.
- folio-core: `apply(&Document, Op, &Policy) -> Result<Changes>`, pure, with preconditions on
  every op; errors with the exit codes of SPEC §5.
- folio-core: readiness by policy (standalone allows open threads at Done, CM does not) and
  the immutable outcome.
- folio-cm: CM's Draft JSON ↔ folio-core losslessly, CM's op kinds, Accept, Undo, Back,
  the question reopen and the repair, the Spec from the outcome, op-log replay, and the
  compatibility suite.
- folio-ui: the window of one document on Rune (SPEC §7): Markdown block by block, decisions as
  option rows, threads under their blocks (closed ones folded), a question on a selection anchored
  on the block's source characters, a reply field per thread, suggestions as a word diff with
  Accept/Reject (disabled with the reason), the agent's live status per thread, margin marks for
  what is new, Done with what holds it; ⌘Enter, ⌘W, ⌘D; light and dark (rune-theme-opencode);
  Russian words in one table. The `Host` trait (snapshot, apply, watch), `MemoryHost`, and
  `examples/demo.rs`.
- folio-core `markdown`: the file format of SPEC §3 parsed into the document and a span map,
  printed back by rewriting only the lines of the parts that changed (`print(parse(s)) == s`
  for any input; CRLF, a BOM, no final newline, YAML comments, unknown attributes and Unicode
  stay). Blocks from headings with `{#id}`, threads in `q>`/`a>`/`s>` lines with id lines
  (anchors as `«quote» ctx="…|…|…" at=N`, `closed`, `re=`), suggestions with base and status,
  decisions as task lists (`[x]`, `{rec}`, short labels before `)` or `{label=…}`,
  `- own:`), heading attributes for state (`.goal`…, `.decision`, `.product`, `.rewrite`,
  `waits=`, `by=person@<version>`/`by=agent`, `depends_on=`, `author=`), the TL;DR in front
  matter; `\q>` escapes; extensions only outside code. Messages typed with no id line get
  the next id and have it written at the next write. Diagnostics with line numbers. A write
  checks that the file reads back as the document. The anchor fallback: a quote not in the
  source is looked for as drawn, markup skipped.
- folio (the binary): `new`, `fmt [--dry-run] [--ids]`, `show [--json]`, `check`, `open`,
  `ask`, `reply`, `answer`, `suggest`, `revise`, `add`, `pick`, `accept`, `reject`, `close`,
  `reopen`, `done`, `result [--json]`, `pending [--json]`, `wait`, `review`, `working`,
  `skill`; exit codes of SPEC §5.
- folio: the file host: a lock on `<file>.lock`, preconditions on every op, temp file, fsync
  and rename; `.folio/<name>.base` and a three-way merge with a plain editor's changes by
  blocks, threads and messages (a clash keeps the file's part and puts folio's version into
  `.folio/<name>.conflict-<time>.md`; an old copy saved over the file is noticed and the lost
  part kept there); the event log `.folio/<name>.events`; the agent's status in
  `.folio/<name>.status.json`; `new` adds `.folio/` to the repository's `.gitignore`.
- folio: the window over a file (`folio open`, `folio review`): `folio_ui::Host` on the file
  host, watching the file and its `.folio/` folder.
- The two-way scenario of SPEC §6 (question, answer, pick, rewrite, Accept) on a file and on
  CM's Draft, equal after every step.
