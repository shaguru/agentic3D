# Development build: Knife, key time scaling, and depth of field — 2026-11-11

Three parallel agents delivered separate source, acceptance, and documentation
work with no overlapping writes. The coordinator integrated the shared native
editor, schemas, agent API, examples, and release/package checks. The overall
roadmap remains active.

## Source validation

- Focused core: **244 passed / one ignored**. This comprises 141 core unit,
  17 render, five lens, three texture-alpha, 10 Knife, 32 neighboring topology,
  and 36 animation/asset/history/digest/modeling/schema checks. This is a focused
  qualification, not a new full-core run. Historical full-core evidence remains
  **771 passed / five ignored** in its original report.
- Full native: **332 passed / 24 ignored**;
  `artifacts/native-knife-scale-dof-final-20261111.log`.
  Includes 33 animation tests, three Knife controller tests, panel lifecycle,
  keyboard focus, named lens controls, and preview lens preservation.
- Full Python against the release CLI: **363 passed / two skipped**;
  `artifacts/python-knife-scale-dof-release-20261111.stdout.log`.
  Plugin autoload was disabled to avoid unrelated globally installed plugins.
- Real GPU: **11/11** on **NVIDIA GeForce RTX 3090 Ti / Vulkan**;
  `artifacts/gpu-knife-scale-dof-20261111.log`. Covers direct material/CPU
  agreement, alpha visibility/shadows/budget,
  blend ordering, normals, face orientation, and render-state replacement.
- Generated API parity and `cargo fmt --all -- --check` pass.
- Registry: **108 scene commands / 57 native actions / 165 entries**.
  Native schema **22** reads schemas 1–22. Schema21 cameras migrate to zero
  aperture and focus distance10 without rewriting the source file.
- All 28 canonical modeling checkpoints retain identical source objects and
  viewport/render evaluated meshes against the preceding schema21 binary.
  Fixture command files and topology statistics remain unchanged; only
  schema-dependent reference digests were refreshed.
- A captured schema21 release pinhole render retains exact pixels with zero
  aperture. See `artifacts/verify-depth-of-field-20261111/` and
  `artifacts/core-depth-of-field-20261111.log`.

## Release and package boundary

Release build succeeded. The initial Knife smoke exposed a test-fixture setup
error: egui needed an initial layout before the first synthetic pointer press.
The fixture now registers that viewport first and verifies a picked start
before Save. Empty and invalid drafts preserve source, journal, existing
destination bytes, complete draft state, and the picked start. This repair
changes smoke setup only; production Save routing already rejected these
drafts atomically.

Final release runtime passes Knife paths across four profiles, pivot time
scaling, and lens settings/CPU preview. Existing modeling, bevel-after-recess,
single-key, and property-keying smokes also pass. Their captures were visually
reviewed. Ten release-backed example workflows pass, including regenerated
schema22 journals and the compact agent snapshot. The complete Python suite
passes against the final release CLI. Evidence:
`artifacts/release-runtime-knife-scale-dof-20261111.json` and the adjacent
per-workflow logs/captures.

- Release CLI SHA-256:
  `2c8d202fc453aaeb24f3a12457bcc724e25ed8dfcfe57eb9c951b4d896b7144a`.
- Release editor SHA-256:
  `65d22d9920f1b3e35f067e2e998457c4f3c27dfe026bdaba61dc6f788a9736c5`.

The portable package passes fresh extraction:
`artifacts/ezee-3d-0.1.0-dev-20261111-knife-scale-dof.zip`.
Size: **33,383,175 bytes**. SHA-256:
`877f8f7748366977842aba8a9c96949fc85882305626979517550f925beadd19`.
Extract it and run `START_EZEE.cmd`; dedicated Knife, time-scaling, and
depth-of-field demo launchers and human test steps are included.

Fresh extraction verifies both executable hashes, schema/registry, bundled
Python Knife workflow, all three new sample/PNG/launcher mappings, complete
replay of all ten bundled schema22 journals with matching saved-scene digests,
texture assets, compact agent snapshot/CLI equality, native Knife/time-scale/
lens smokes, and the getting-started launcher. Extracted captures were visually
reviewed. Workspace-root executables now match the verified manifest.

The release modeling comparison independently passes **56 checkpoint
comparisons / 16 pixel comparisons / 1,523,712 pixels / zero differences**
across CLI, Python, MCP, replay, and reopen. Its native reports cover 12
fixture/profile cases and four bevel-after-recess cases.

Evidence:

- `artifacts/validation-knife-scale-dof-20261111.json`
- `artifacts/verify-20261111-knife-scale-dof/verification.json`
- Adjacent `supplemental-verification.json`
- `artifacts/modeling-knife-scale-dof-release-20261111/verification.json`

Packaged documents retain their creation-time snapshot. Final extraction
results and archive hashes are recorded externally here; previous packages
retain their original checksums and qualification boundaries.

## Scope and open gates

Knife accepts explicit noncrossing boundary-to-boundary chords on convex planar
source faces, with continuous pointer paths and precise numeric fallback. It
shares split vertices across incident faces, repairs neighbors, retains corner
channels and materials, records exact topology lineage, and selects the cut
edges. Interior endpoints/intersections, concave faces, projected cut-through,
holes, freehand retopology, and shape-key topology changes remain open.
Touched polygons can use a new triangulation fan, which may alter interior
interpolation for nonaffine UVs or varying corner normals.

Key time scaling uses an explicit pivot and nonzero factor, including reversal.
It preserves exact values/interpolation and stationary pivot keys, protects
close-key removal footprints, rejects unsafe destinations and stale sources,
and shares disposable preview, atomic Apply/Save, one-step history, and live
agent guards. Full dope-sheet editing, drag/box retiming, clips, and a curve
editor remain open.

Depth of field uses scene-unit aperture radius and axial focal-plane distance,
independent deterministic uniform-area lens sampling, and actual-camera render
metadata. CPU Rendered preview and PNG rendering use the lens. GPU Solid and
Material previews stay pinhole. Motion blur, denoising, area lights, refraction,
and HDR environment maps remain open.

Scripted input and GPU captures do not establish real Windows input or
screen-reader acceptance. NVDA/Narrator, expert preset review, reference-machine
performance, broader Boolean qualification, and public-alpha gates remain open.
