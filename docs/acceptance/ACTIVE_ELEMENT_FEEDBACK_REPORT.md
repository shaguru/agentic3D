# Active element viewport feedback

The viewport now distinguishes the active source component from the rest of the
selected set without changing the persisted `Selection` schema. The native
mesh cache keeps a session-local selection delta per visible object:

- a uniquely added component becomes the active representative, even when its
  stable ID sorts before existing selections;
- the active representative remains active while it stays selected;
- removing it falls back deterministically to the remaining selection;
- ambiguous bulk replacements use the final canonical member;
- clearing or changing projects clears the session tracker.

Faces use gold for the active representative and orange for other selected
faces. Edges use gold for the active representative and cyan for other selected
edges. The parent viewport marker path uses the same inferred state for vertex
markers. Material preview keeps selected faces untextured so the highlight is
legible; Solid and Wireframe retain the same active/selected distinction.

This is session-local visual feedback. The core scene still stores selected
component sets without a persisted active-component field, so commands,
serialization, undo, and agent APIs remain unchanged.

## Verification

- `cargo fmt --all -- --check` — passed.
- `cargo check --locked -p ezee-app --bin ezee-app -j 1` — passed (one
  pre-existing `allocate_ui_at_rect` deprecation warning).
- `cargo test --locked -p ezee-app --bin ezee-app active_ -- --nocapture` —
  **9 passed, 0 failed** (including lower-ID delta tracking, retention,
  fallback, draw-cache invalidation, and existing active-selection tests).
