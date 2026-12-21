# Workspace layout accessibility acceptance

The native Workspace layout manager now follows the same keyboard and
AccessKit contract as the other focused dialogs. Its panel visibility toggles,
bounded dimension controls, Reset, Save, and Close actions have stable semantic
names, roles, values, and visible focus outlines. Opening the manager focuses
the Outliner toggle; Tab skips no enabled workspace control, and Enter/Space
activate the focused control.

Escape is consumed only when focus belongs to the Workspace window. A popup or
an unrelated background control keeps its existing first Escape behavior. While
the Workspace manager owns focus, global modeling shortcuts and draft-reset
handling are suppressed. Closing the manager does not save or reset implicitly;
Save and Reset retain their explicit meanings.

## Verification

- `cargo fmt --all` — passed.
- `cargo test -p ezee-app --no-default-features --target-dir
  E:\Codex\EZEE_3D_target_workspace_accessibility` — **253 passed, 10 GPU
  tests ignored**.
- New focused regressions in `crates/ezee-app/src/main.rs` verify:
  - AccessKit names, roles, slider values, and focus outline.
  - Tab traversal to Reset, Save, and Close with keyboard activation.
  - Escape ownership, unrelated-focus behavior, and session-layout
    preservation.

This is synthetic egui/AccessKit evidence. It does not establish real Windows
keyboard delivery or observed NVDA/Narrator speech; those native acceptance
gates remain open in `docs/acceptance/V15_STATUS.md`.
