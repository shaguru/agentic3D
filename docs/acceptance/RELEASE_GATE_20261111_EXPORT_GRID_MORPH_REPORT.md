# Native export, grid snapping and morph import development release gate

Date: 2026-11-11. Source, release runtime, fresh package verification and
development-build delivery pass. The overall roadmap remains active.

- [x] Native glTF/GLB Export prepares committed-scene output in a worker,
  reviews replacement separately, cancels publication and rejects stale work.
- [x] Absolute world-grid Move supports axes/planes, rotated Local constraints,
  captured settings, vertex/grid/increment priority and guarded history.
- [x] Editable additive POSITION morph import retains overlaps, signed defaults,
  STEP/LINEAR weight tracks and separate transform animation. Native controls
  and shared Python/CLI/MCP paths respect the target's weight policy.
- [x] Focused core: **94 passed** (72 integration and 22 glTF library tests).
  Full native: **413 passed / 24 ignored**. Full Python: **401 passed / two
  skipped**, separately against debug and release executables.
- [x] Formatting, generated API parity, debug/release workspace builds and
  seven native workflows on each configuration pass. Release captures inspected.
- [x] Release morph example generates and replays; legacy glTF bytes, PNG bytes
  and PNG metadata match the preceding verified release.
- [x] Build one candidate, extract once and verify all packaged bytes, binary
  and sample hashes, journals, examples, launchers and native workflows.
- [x] Record final archive/binary hashes and copy the verified root executables.

Build: `artifacts/ezee-3d-0.1.0-dev-20261111-export-grid-morph.zip`,
**36,305,803 bytes**, SHA-256
`a86c8cd584259e9edd8ee562fadbb763ba16ff6e4023429fa914c9b5d6bcec01`.
CLI SHA-256: `9132d32862b8bda143c878af0fbd270c66ebac3dcc5208033a7ec2c4cd8527e3`.
Editor SHA-256: `f6873633e87b6ec10d7880a00dde5c206b099042236e7586c423f9db3e9edf71`.

Fresh extraction verifies **695 unchanged package files**, **17 sample hashes**,
**17 source-independent journals / 213 entries**, snapshot SDK/CLI parity,
both SDK examples, seven shipped morph tests, animated and unanimated default
round trips, four help launchers, seven native workflows and getting-started
help. Extracted export/grid/morph/guide captures were inspected. Workspace
executables match the verified package. The preceding verified build is kept.

The first harness failure is retained. Canonical Windows verbatim and DOS paths
identified the same output but failed lexical containment. The verifier now
checks `samefile` identity and normalized display-path containment. No package
bytes changed; the passing second run reused the same extraction. Packaged
documents retain their creation-time pending status and earlier lower roadmap
wording; this report and the final validation record establish current delivery.

Schema **22**; registry **111 commands / 58 actions / 169 entries**. Additive
shape fields are optional capabilities; older strict readers reject them.
Absolute float32 target storage imposes documented precision rejection limits.
POSITION-only additive export retains basis normals and warns about shading.

Native executable smokes exercise production controllers and synthetic input;
they do not establish real Windows pointer/keyboard or screen-reader acceptance.
Broader GPU/OS support, expert preset review, reference performance, general
Booleans and remaining roadmap/public-alpha gates stay open.

Evidence: `artifacts/core-export-grid-morph-tests-20261111.log`,
`artifacts/core-gltf-library-export-grid-morph-20261111.log`,
`artifacts/native-export-grid-morph-tests-20261111.log`,
`artifacts/python-export-grid-morph-debug-pytest-20261111.log`,
`artifacts/python-export-grid-morph-release-20261111.log`,
`artifacts/build-export-grid-morph-release-20261111.log`, and
`I:/EZEE_3D_builds/runtime-export-grid-morph/release-runtime.json`.
Final delivery evidence is
`artifacts/validation-export-grid-morph-20261111.json` and
`I:/EZEE_3D_builds/verified_export_grid_morph_evidence/verification.json`.
