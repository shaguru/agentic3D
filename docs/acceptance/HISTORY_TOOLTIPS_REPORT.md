# Operation history and retained control hints

The toolbar now offers **History** and **Hints** windows. Both are session-local
and read-only with respect to the scene.

History shows up to twelve undo labels and twelve redo labels, with the next
operation first. It reads borrowed labels directly from the core snapshot
stacks; it does not clone snapshots or serialize the command journal. Human
labels use readable command names, while accessible row labels and hover text
retain the exact command identifier. A grouped transaction remains one history
step using the core's stored label.

Undo and Redo toolbar controls now identify the next committed command in
their accessible names and hover help. They preserve the existing policy that
a pending preview is cancelled before committed history is traversed.

The retained Control hints window keeps the last Create, Undo, Redo, or History
hint after the pointer or keyboard focus leaves that control. It can be closed
independently of History. The hint is not serialized and does not affect the
scene digest, revision, or undo history.

## Verification

- Formatting of `history_panel.rs`, `tool_hints.rs`, and the read-only Scene
  history accessors passes.
- Core crate compiles with the accessors in an isolated target directory.
- Focused app tests are present for exact undo/redo labels, accessible History
  rows with digest preservation, and retaining a hint after focus movement.
- Integrated app compilation/test execution is deferred to the parent run
  after the parallel viewport and circle-selection edits settle. Initial app
  attempts reached unrelated in-progress viewport/selection errors.

Test filters (run separately):

```powershell
cargo test --locked -p ezee-app --bin ezee-app history_panel -- --nocapture
cargo test --locked -p ezee-app --bin ezee-app tool_hints -- --nocapture
```

This record does not claim external screen-reader or native Windows-input
acceptance.
