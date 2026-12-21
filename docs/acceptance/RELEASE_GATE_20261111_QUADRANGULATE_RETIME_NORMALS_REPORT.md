# Development build: Quadrangulate, multi-key retiming, and normals — 2026-11-11

Three parallel implementation lanes add selected-triangle Quadrangulate,
multi-key offset retiming, and face/corner normal diagnostics. They share the
existing Rust document, history, preview, Python/CLI/MCP, and native editor
contracts. The overall roadmap remains active.

## Validation

- Focused core: **139 unit / 8 Quadrangulate / 39 neighboring tests passed**,
  with one optional benchmark ignored. These 186 checks qualify this slice;
  they are not a new full-core run. The preceding full-core result remains
  **771 passed / 5 ignored**, with its historical evidence unchanged.
- Final native suite: **320 passed / 24 ignored**;
  `artifacts/native-quadrangulate-retime-normals-final-20261111.log`.
  Animation editor coverage comprises **27** tests, including three regressions
  for closely spaced authored keys. Exact source identity is distinct from
  core Remove-key tolerance; unsafe unselected-neighbor removal rejects.
- Full Python suite against the release CLI: **359 passed / 2 skipped**;
  `artifacts/python-quadrangulate-retime-normals-release-20261111.log`.
  Focused Python/API integration also passes **40/40**. Plugin autoload was
  disabled to avoid unrelated global Hydra/OmegaConf plugins.
- Real GPU checks: **11/11** on **NVIDIA GeForce RTX 3090 Ti / Vulkan**.
  Three new tests cover normal visibility/depth policy, cache/resource/context
  behavior, and global-budget truncation/recovery. Eight regressions cover
  orientation, PBR, device replacement, alpha, Blend ordering, shadow caches,
  and capability fallback. Logs and source hashes:
  `artifacts/verify-normal-diagnostics-20261111/`.
- Generated API verification against the release CLI and
  `cargo fmt --all -- --check` pass.
- Public registry: **107 scene commands / 56 native actions / 163 entries**.
  Native project schema remains **21**.
- Release-backed Quadrangulate example produces **12 triangles → 6 quads**
  with unchanged vertices and matching history, reopen, and replay digests:
  `75067a2a1c431fd55033288948746a02fefe5b98585fbf995ad3ccb724de4d77`.

## Release and package boundary

Final release runtime smokes exit successfully and their captures were visually
inspected. Normal vectors have the expected cyan/magenta colors, the staged
Quadrangulate preview shows six quads, and the retimed keys remain visible.
Existing single-key and property-keying regressions also pass after the safety
repair; property keying covers four profiles.

| Workflow | Capture | Result |
| --- | --- | --- |
| Normal diagnostics | `artifacts/native-normals-release-20261111.png` | Scene/history preserved |
| Multi-key retiming | `artifacts/native-multi-key-release-20261111.png` | Preview, collisions, history, Save/reopen and agent guards pass |
| Quadrangulate | `artifacts/native-quadrangulate-release-20261111.png` | 56 operation/profile lifecycle cases; six-quad staged preview |
| Existing transform/shape key editor | `artifacts/native-keyframes-retime-regression-20261111.png` | Passed |
| Existing typed property keys | `artifacts/native-property-retime-regression-20261111.png` | Four profiles passed |

- Release CLI SHA-256:
  `4a2c2e56aa19e08ab5fbad25371761fc5dc1da7faf736a6e4a9a89a7c2b077ba`.
- Release native app SHA-256:
  `ab9133adebb66060c25adf4e8ce2521d0d72611bd6af77c82afb1b37e40b8b1e`.

Archive: `artifacts/ezee-3d-0.1.0-dev-20261111-quadrangulate-retime-normals.zip`.
Size: **32,746,168 bytes**. Extract it and run `START_EZEE.cmd`.
ZIP SHA-256:
`36cef271425ca60b158a24466b52979da2a2169105028d7eda12c274d3df694e`.

Fresh extraction verifies the archive checksum, both executable manifests,
registry/schema, bundled SDK Quadrangulate workflow, its source sample and
launcher mapping, 56-case native modeling smoke, and getting-started CMD
launcher. The example digest matches the release CLI exactly.
Supplemental verification confirms both new native-only sample/PNG hashes,
launcher targets, CLI sample digests, ready assets, and extracted runtime smokes.
Extracted captures were visually inspected. Workspace-root executables match
the verified release manifest.

Evidence:

- `artifacts/verify-20261111-quadrangulate-retime-normals/verification.json`
- Adjacent `supplemental-verification.json`
- `artifacts/validation-quadrangulate-retime-normals-20261111.json`

Packaged documents are a creation-time snapshot. Final extraction results and
the archive checksum are recorded externally here to avoid a self-referential
ZIP hash. The preceding package, counts, hashes, and reports remain unchanged.

## Scope and open gates

Quadrangulate deterministically pairs compatible triangles into convex planar
quads. It protects exact authored corner values and material boundaries, retains
the original geometry/UV fan, and leaves unmatched triangles selected. It does
not guarantee an all-quad result. Within planarity tolerance, a pair without
authored corner normals can acquire a slightly different derived flat normal.

Multi-key retiming uses an explicit offset, disposable preview, and one atomic
history batch. Values/interpolation and committed current-frame/playback
settings are preserved. Close-key removal footprints, occupied destinations,
invalid frames, float collapse, and stale sources are guarded. Box selection,
drag retiming, time scaling, clips, and a curve editor remain outside this slice.

Normal diagnostics are session-only cyan face and magenta corner vectors, with
world-unit length, explicit through-surface display, and a deterministic
50,000-vector global budget. Re-enable the desired controls after opening the
sample project; diagnostic settings are not authored project data.

Real Windows input, NVDA/Narrator, expert preset review, reference-machine
performance, broader Boolean qualification, and public-alpha gates remain
open. A fresh observation of the preceding package exposes named controls,
but both window captures timed out and no input or screen-reader speech was
verified. This does not invalidate the scripted/GPU checks above or qualify
real OS-input acceptance. Knife/cut, persisted seam tables, additional UV sets,
curved UV flattening, clips, morph import, HDR/refraction, and additional
modifiers remain on the roadmap.
