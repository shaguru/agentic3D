# Live Booleans, edge snapping and saved snap preferences release gate

Date: 2026-11-11. Source, debug/release runtime, fresh portable verification and
workspace binary promotion pass.
The overall roadmap remains active.

- [x] Live Boolean Union/Intersection/Difference with editable operand and
  target material, native drafts/stack controls and shared Python/CLI/MCP access.
- [x] Scene dependency evaluation/cache invalidation, hidden animated operands,
  graph guards, consistent render/export/snapshot and disposable transform
  previews matching Apply/Save, including multiselection and Auto-key.
- [x] Freeze preserves Boolean surface, UVs/materials and editable sources using
  affine compensation; unsafe downstream suffixes reject atomically, including
  authored transitive consumers. Independent coverage tests allow retriangulation.
- [x] Perspective-correct source-edge Move snapping with clipping, occlusion,
  fixed-start guards, bounded queries and vertex/edge/grid/increment priority.
- [x] Snap preference persistence with legacy defaults, strict validation, atomic
  saves, visible errors, restart restoration and disabled-control focus guards.
- [x] Broad core verification: **315 passed across 20 suites**. Final overlapping
  verification: **144 library / 10 transform-channel / 16 Freeze** tests passed.
- [x] Full native **449 passed / 24 ignored**. Full Python **409 passed / two
  skipped**, independently against final debug and release executables.
- [x] Both workspace builds, generated API parity and formatting pass.
- [x] Eight native workflows per configuration, including two successive starts
  with the same snap settings and twelve Boolean profile/operation combinations.
- [x] Actual shared-native-document Python bridge verifies three analytic
  operations, UVs/closed incidence, hidden cutter edits, dependency invalidation,
  undo/redo, atomic errors, source/history preservation, render, save/reopen and
  source-independent journal replay. Debug and release pass.
- [x] Twelve exact legacy comparisons pass independently against debug/release:
  glTF/GLB/PNG bytes, complete render metadata, scene inspect/digest/history,
  frame evaluations and read-only source/history checkpoints.
- [x] Release Boolean, edge, preference-restart and live-bridge captures inspected.
- [x] Create one portable candidate, extract once and verify all package bytes,
  binary/sample hashes, eighteen journals, SDK/examples, launchers and snapshots.
- [x] Run shipped native and live bridge verifiers; inspect extracted captures.
- [x] Record final ZIP/hash and promote verified workspace executables.

Build: `artifacts/ezee-3d-0.1.0-dev-20261111-boolean-edge-prefs.zip`,
**37,200,452 bytes**, SHA-256
`8ba722d9b83913d3b36f54c78e5f736ab90d356ba7d46e306a267b79f217b149`.
CLI SHA-256: `a10787c845730ad04620619d44e16e78d924998d013aa5da766e896cd91ce3e2`.
Editor SHA-256: `4ef3e5a8df914a69526a64a0de1612720532ab5eb86a7cdd97b7592d8144f73e`.
Schema **22**; registry **112 commands / 59 actions / 171 entries**.

Fresh extraction verifies **716 unchanged package files**, **26 sample hashes**
(nine new), **18 source-independent journals / 218 entries**, both SDK examples,
eight shipped Boolean SDK tests, both new CMD help launchers, SDK/CLI compact
snapshot parity and getting-started help. Shipped verifiers pass all eight native
workflows, preference restart restoration and actual live shared-document Python
edits. Extracted Boolean/edge/preference/bridge/guide captures were inspected.
After all runtime checks, every package file still matches the ZIP. Workspace
executables now match the verified package. The preceding verified build is kept.

The first packaged live-bridge invocation used `--kind packaged`, which argparse
rejected before editor launch; `--kind release` passes with the shipped verifier
and the same extraction. Packaged documents retain creation-time pending-package
status; this external source report and final validation record establish delivery.

The prior verified `20261111-export-grid-morph` build remains the fallback.
No intermediate package or extraction is required. Existing I: Cargo cache is
reused; Cargo runs serially. No source or build directory is deleted.

The first Boolean native failure was a harness error: the GLB importer splits
material primitives into objects, and the harness initially measured one part.
Independent decoding confirmed aggregate volume **1.0078125**. The corrected
harness sums world-space parts and checks opposing edge incidence across seams.
Final debug/release workflows pass; the failed evidence is retained.

Runtime geometry checks are distinct from the historical formal diagnostic
qualification contract. Recognized axis-aligned box pairs retain the legacy
backend; general coplanar overlap, tangency, empty or numerically unresolved
results reject explicitly. Evaluation is synchronous and bounded. Freeze rejects
topology-sensitive suffixes after a Boolean until they are applied. Edge snapping
rejects an occluded closest point without searching farther visible subsegments.

Native workflows use production controllers and synthetic input. Actual agent
bridge edits verify the shared document API. Neither establishes real Windows
pointer/keyboard, NVDA/Narrator or expert preset acceptance. Reference performance,
broader GPU/OS support and the remaining public-alpha roadmap gates stay open.

Evidence: `artifacts/core-edge-prefs-boolean-broad-repair-20261111.log`,
`artifacts/core-edge-prefs-boolean-final-20261111.log`,
`artifacts/native-edge-prefs-boolean-verified-20261111.log`,
`artifacts/python-edge-prefs-boolean-debug-final-20261111.log`,
`artifacts/python-edge-prefs-boolean-release-20261111.log`, both
`artifacts/workspace-edge-prefs-boolean-*-build-20261111.log`,
`I:/EZEE_3D_builds/runtime-edge-prefs-boolean/{debug,release}-runtime.json`,
`live-bridge-{debug,release}/report.json` and
`legacy-{debug,release}/legacy-parity.json` beneath the same runtime directory.
Final delivery evidence: `artifacts/validation-boolean-edge-prefs-20261111.json`,
`I:/EZEE_3D_builds/verified_boolean_edge_prefs/verification.json`,
`I:/EZEE_3D_builds/verified_boolean_edge_prefs_evidence/boolean-snapping-package-verification.json`
and `I:/EZEE_3D_builds/verified_boolean_edge_prefs_native/`.
