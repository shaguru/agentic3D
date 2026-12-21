# Viewport display modes acceptance

The native viewport now exposes four session-local display modes:

- **Wireframe** draws the editable topology and guides without filled surfaces.
- **Solid** draws the evaluated geometry with a neutral clay material and the
  existing viewport lighting/shadow path.
- **Material preview** keeps the existing PBR material, texture, and lighting
  preview as the default.
- **Rendered preview** snapshots the committed scene through the deterministic
  CPU path tracer. It uses the viewport camera, saved materials/lights,
  animation frame, and render modifiers without changing the scene or history.
  The work is asynchronous and cached; while the view is moving, Material
  preview remains visible. Perspective and orthographic viewport projections
  are both supported through a transient projection override. Active source
  cage or transform drafts and X-ray/cavity effects keep Material preview
  visible until they settle or are disabled.

The setting is held by the native viewport session. It does not enter the
scene, command history, project serialization, or agent command surfaces.
Each mode has an explicit accessible radio label and a short description.

## Verification

- `cargo fmt --all -- --check` — passed.
- `cargo check --locked -p ezee-app --bin ezee-app -j 1` — passed (one
  pre-existing `allocate_ui_at_rect` deprecation warning).
- `cargo test -p ezee-app viewport_display --no-default-features`
  — **2 passed, 0 failed** for mode defaults/session state and accessible labels.
- `cargo test -p ezee-app rendered_preview --no-default-features`
  — **4 passed, 0 failed** for preview bounds, key invalidation, async cache
  reuse, and stale cancellation. The complete native target passes
  **247 tests with 10 GPU tests ignored**.

GPU rendering continues to use the existing PBR pipeline for Material preview;
Solid adds a dedicated neutral-clay fragment entry point, and Wireframe skips
the filled draw pass while retaining topology and guide lines. Rendered preview
uploads the completed CPU image to the same viewport texture and presents it
without GPU topology overlays, preventing a depth mismatch between the traced
surfaces and editable source cage.
