# Intersecting Knife, planar Move handles, and OBJ conversion

Date: 2026-11-11. Status: source, release and fresh package verification passed.
The overall roadmap remains active.

## Delivered scope

- Convex planar source-face Knife chords can intersect. Exact multiway
  certification shares a vertex; planar graph traversal produces oriented
  child regions and selects every cut subsegment. Original render-fan
  barycentrics supply interior UVs and normalized authored normals. Neighbor
  repair, face/edge lineage, deterministic allocation, and atomic failure
  remain intact. Noncrossing output takes the existing exact path.
- Move gizmos expose XY/XZ/YZ quads for objects and component/shape targets.
  Captured projected channel bases, independent snap deltas, World/Local
  component channels, Auto-key, cancellation, stale source/selection/frame
  guards, shaft hit priority, and one-step history share existing commands.
- OBJ import accepts an explicit positive meters-per-source-unit scale and
  X/Y/Z source up-axis. Proper rotations bake into positions/normals before
  atomic import. Reports expose the basis and referenced source/result bounds.
  Native, Python/async, CLI, JSON-RPC and MCP use the same core options.
  Defaults preserve the previous exact geometry/warnings; journals embed
  converted data and replay without their original files.

Schema remains **22**. Registry remains **109 commands / 57 actions /
166 public entries**. No new dependency or persistent planar-handle state.

## Source evidence

- Focused core: **196 passed / one ignored**, seven suites comprising 141
  unit checks plus Knife, intersecting Knife, OBJ options, topology, Connect
  and Quadrangulate. New geometry tests independently check area, incidence,
  orientation, graph connectivity, multiway concurrence, nonaffine fan UVs,
  normals, volume, lineage, precision/work limits and allocator rollback.
- Full native: **361 passed / 24 ignored**. Nine planar tests cover 48 object
  and 72 component pointer combinations, both projections, four profiles,
  shape targets, Auto-key, snap, draft restoration and stale guards.
- Seven debug native workflows pass: intersecting Knife lifecycle, planar
  handles, OBJ options, and neighboring Knife/component/shape/Auto-key cases.
  Captures were inspected. The crossing lifecycle checks all four profiles,
  preview/Cancel/Apply, failed/valid Save, history and replay.
- Focused Python initially **14/14**, then **37/37** after updating obsolete
  fake protocol descriptions and adding CLI/MCP crossed-grid checks. Full
  release-backed Python now passes **375 / two skipped**.
- Both SDK examples generate, save, reopen, undo/redo and replay successfully.
  OBJ replay explicitly removes its source file during verification.
- Generated APIs and formatting pass.

An old native rejection test expected crossings to fail; it now checks valid
crossings and continued duplicate rejection. Native focus tests exposed egui's
disabled DragValue registering itself in Tab traversal. The disabled units
field now uses a nonfocusable numeric display with its accessible name/value,
with five path/readiness regression cases and the original strict dialog tests.

Logs: `artifacts/test-knife-planar-obj-core-20261111.log`,
`artifacts/test-knife-planar-obj-native-20261111.log`, and
`artifacts/runtime-knife-planar-obj-debug-20261111.json`.

The optimized release also passes all seven executable workflows, both SDK
examples, generated parity and the complete Python suite. Release captures
were inspected. Exact executable SHA-256 values:

| Executable | SHA-256 |
|---|---|
| CLI | `a71b1f5ce128afa803f5afe1cf91265f9fff15759ddeb1b1c8d15627d3c4c5f5` |
| Editor | `cc375707f71eaa1a0c9cb36d045dd40c6d14cefda218b196f3256346f24c009f` |

## Remaining boundaries

Knife interior endpoints, concave faces and projected cut-through remain open.
Planes apply to Move; existing Rotate/Scale handles retain their contracts.
OBJ does not infer units/axes, import textures, or extend its mesh subset.
Synthetic egui input and executable GPU captures do not establish physical
OS-input, screen-reader, expert usability or public-alpha acceptance.

## Delivery gate

All delivery gates pass. The portable archive is
`artifacts/ezee-3d-0.1.0-dev-20261111-knife-planar-obj.zip`, **34,883,284 bytes**,
SHA-256 `59bd502cb4860468547ca37cb4faf67dff30e426ca79086414d9fbaae4cc04e4`.
Fresh extraction verifies both executable hashes, new samples and launchers,
both SDK examples, all thirteen journals (**154 entries**) and their saved
sample digests/assets, agent snapshot parity, the getting-started launcher,
and all three new native workflows. Extracted captures were inspected.
Workspace-root executables were then replaced with the verified extracted
binaries; their hashes match release and manifest exactly.

Final external evidence is `artifacts/validation-knife-planar-obj-20261111.json`
and the extraction reports under `artifacts/verify-20261111-knife-planar-obj/`.
Packaged documents retain their creation-time verification status; this external
report is updated after fresh extraction completes.
