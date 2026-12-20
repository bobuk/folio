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
