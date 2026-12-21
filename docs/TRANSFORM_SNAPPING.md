# Native transform snapping

EZEE's native viewport handles support incremental snapping for Move, Rotate,
and Scale. The **Snap** toolbar control and numeric settings persist in
[device preferences](SNAP_PREFERENCES.md), separately from the `.ezee` scene.

## Semantics

- Move snaps the drag delta in the active axis to the **Move** increment in
  meters. The default is `0.1 m`.
- Rotate snaps the drag delta in the active axis to the **Rotate** increment in
  degrees. The default is `5°`.
- Scale snaps the change in the scale factor to the **Scale** increment. The
  default is `10%`, so a one-step positive drag multiplies the starting channel
  by `1.1`. The existing `0.01` minimum scale factor still applies at the lower
  limit, even when that factor is between snap steps.
- Snapping is evaluated from the fixed drag origin on every pointer update.
  Preview frames therefore cannot accumulate rounding error.
- Settings are captured when the drag starts. A setting change cannot jump a
  gesture that is already in progress.
- Object handles and component handles use the same increments. Component
  handles retain their World or Local orientation and shape-target handles use
  the same transactional command path. Local move units follow the object's
  coordinate scale, so scaling the object also scales a local unit in world
  space.
- Escape, focus loss, or a zero-net snapped drag restores the exact original
  draft without changing scene history. A stale scene revision cancels the
  gesture and discards its outdated draft. A completed drag creates one undoable
  command and keeps the existing auto-key behavior for Object mode.
- Numeric position, rotation, and scale fields remain exact. The UI labels
  snapping as a viewport-handle feature rather than silently modifying typed
  values.

Invalid or non-finite increments are replaced with their defaults before a
gesture is evaluated. Preferences loading and saving instead reject malformed
values explicitly, preserving the previous file.
[Absolute world-grid snapping](GRID_SNAPPING.md) and
[source-vertex snapping](VERTEX_SNAPPING.md) and
[source-edge snapping](EDGE_SNAPPING.md) are independent Move options.
An acquired vertex wins, followed by an acquired edge, an available grid
solution, then the increment/free-movement fallback. Surface snapping remains
future work.

## Verification

The native interaction tests dispatch real egui pointer and key events through
the production drag function. They check all four keymap presets, fixed-origin
rounding over multiple pointer frames, repeated drags from exact values,
World/Local vertex, edge, and face edits, cancellation, one-command undo/redo,
auto-key from the evaluated pose, captured settings, and the positive scale
floor. Snapping adds no scene commands or native actions.

Run `cargo test -p ezee-app snapped` and `cargo test -p ezee-app snapping` for the
focused checks, or `cargo test -p ezee-app` for the complete native suite.
