# Surface snapping, bounded deformation and modifier discovery release gate

Date: 2026-11-14. This milestone is delivered; the overall roadmap remains open.

## Delivered build

`artifacts/ezee-3d-0.1.0-dev-20261114-surface-bounded-modifiers.zip`

- Archive: 38,193,272 bytes.
- SHA-256: `9b376487e28d9aac167b674176d09a872fdebb1464c0c53e27262346044ea494`.
- CLI SHA-256: `f573dd5551baf8941918aa9c3afd991f532a143758754f8697d05ba5ce250eab`.
- App SHA-256: `ffc156f1c2a450451add171a54acb36d4a875706a9d59f5bd01242582d70121b`.
- Schema 22; registry 112 commands / 59 actions / 171 entries.

Final machine evidence is
`artifacts/validation-surface-bounded-modifiers-20261114.json`. The packaged
documents retain their creation-time pending-package status; this external
report establishes the completed extraction checks. Workspace executables match
the verified release and package binaries. The previous verified Boolean/edge/
preferences package is retained as fallback.

## Scope and source verification

Surface snapping acquires visible committed source faces for constrained axis
and plane Move, with clipping, occlusion, exclusions, perspective-correct witness
coordinates, captured settings, deterministic budgets and history safeguards.
Priority is vertex, edge, surface, world grid, then increments/free movement.

Simple Deform adds explicit local axial limits and smooth falloff. Native
settings remain correctable drafts until Update or Save. All four sync/async
Python helper paths expose the same fields, and legacy omitted defaults retain
their bytes and digests. The generated CLI and MCP contracts remain aligned.

Add Modifier groups nine types using core registry taxonomy, with familiar
aliases, search, keyboard selection/cancellation and accessible names. Choices
use the existing guarded editor commands; Boolean opens its operand workflow.
Categories do not reorder a stack or change modifier evaluation.

Verification passes 149 core library tests, 16 Freeze tests, 467 native tests
with 24 ignored, and 415 release-backed Python tests with two skipped. The final
optimized workspace build, formatting, generated API parity and strict taxonomy
audit pass; the audit's 17 self-tests also pass.

## Native and extracted-package verification

The final release and the freshly extracted application both pass all eleven
integrated native workflows. The new workflows exercise 16 surface gesture cases,
72 unbounded/bounded deformation cases and 36 modifier creation routes across
four profiles. Deformation covers all modes/axes, direct Save, Update then Save,
invalid draft/file preservation, cancel and one-step history. Modifier creation
checks native defaults, source preservation, Save/reopen, Undo/Redo and replay;
Boolean additionally checks independent overlapping-cube volume. Existing edge,
vertex, grid, Boolean, transform-channel and render-preview workflows pass, as
does the two-start preference persistence check.

One fresh extraction verifies every archived byte across 736 files, both binary
hashes, 37 sample hashes and 19 source-independent journals totaling 249 entries.
Shipped examples regenerate matching scenes/renders, the six bounded-deform and
eight Boolean SDK tests pass, five demo launchers forward `--help`, and snapshot
reads match CLI/SDK data without mutation. Strict packaged taxonomy discovery,
the actual live native Python bridge and the getting-started launcher pass.
Captures were inspected. After all execution, every package file still matches
the archive. Evidence is under `I:/EZEE_3D_builds/surface-deform-20261114`.

## Corrected verifier failure and acceptance boundaries

The first catalog smoke applied editable-source planarity validation to evaluated
Subdivision output. Headless isolation confirmed face 41 is nonplanar but valid
under the renderer's evaluated-mesh contract. The verifier now uses
`validate_renderable()` for evaluated output and retains strict unchanged-cage
validation for authored source geometry. The original failed log is retained;
the final release and extracted runtime pass.

Native runtime evidence uses synthetic egui events and production controller/
GPU paths. It does not establish real Windows input, NVDA/Narrator speech,
expert DCC usability, broad GPU compatibility or large-scene performance. Those
public-alpha requirements and remaining roadmap features stay open. Three
implementation agents used separate file ownership; the coordinator ran Cargo
serially with the existing I: cache. No old builds were automatically deleted.
