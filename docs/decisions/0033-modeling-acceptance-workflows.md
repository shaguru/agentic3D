# Decision 0033: shared modeling acceptance workflows

Date: 2026-10-28

## Decision

Use three canonical command arrays for the roadmap's modeling acceptance
exercises: cube to beveled recessed prop, cylinder to hard-surface handle,
and plane to chair. Keep explicit semantic checkpoints, source/evaluated
statistics, selection state, and content digests in adjacent metadata.

The same arrays are consumed by Rust, CLI, Python, MCP, and native tests.
This prevents examples and integration fixtures from describing different
models. Each client must reach the same checkpoints and final content,
preserve it through Save/reopen and journal replay, and produce matching CPU
render pixels using the same settings.

The native path maps supported modeling steps to the existing numeric
parameters, disposable preview, Apply, Cancel, history, and Save handlers.
Available profile bindings receive synthetic egui key events. Intentionally
unbound operations use the native catalog action handler. Primitive creation,
selection setup, materials, and component-transform setup remain scripted
unless the report explicitly proves input for them.

Synthetic egui events do not prove native OS input. Reports must preserve
that distinction, and the OS-input acceptance gate stays open until actual
pointer/keyboard automation succeeds. The Windows computer-use helper failed
to initialize during this milestone; no substitute input mechanism is used
to label that gate complete.

## Boundaries

The fixtures test actual supported modeling order and geometry. The prop
bevels before its inset/recess. A separate repro records the current numerical
failure when rounded outer-edge bevel follows the recess; editable and final
mesh validation are not relaxed to accept it. Additional solver work remains
separate. Input profiles retain their shipped defaults rather than adding
invented shortcuts to make a test pass.

Passing these fixtures is one part of the public-alpha gate. It does not prove
expert review, the complete ten-minute OS-driven exercise, or full keymap
compatibility.
