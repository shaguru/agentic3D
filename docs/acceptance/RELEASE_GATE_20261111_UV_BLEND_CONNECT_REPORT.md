# Development build: UV unwrap, Blend, and boundary Connect — 2026-11-11

This milestone adds native connected-island UV projection, normal/height maps,
bounded material transparency, corrected GPU Blend ordering, and boundary
Connect through the shared command engine and native Operation panel.

## Source validation

- Core suite: **755 passed / 5 ignored**; no further core changes in the final
  native/API integration batch.
- Native suite: `cargo test -p ezee-app -j 1 --quiet` — **281 passed / 16 ignored**.
- Python: `python -m pytest -q python/tests` with `PYTHONPATH=python` and external
  plugin autoload disabled — **348 passed / 2 skipped**.
- Native Connect: **3/3** focused tests, including disposable preview, invalid
  selection, Apply, history, failed Save, and save/reopen.
- Five focused GPU checks pass on **RTX 3090 Ti / Vulkan**: Blend compositing,
  Blend creation-order/camera-direction/face-slot ordering, alpha mask,
  normal/height maps, and replacement-device recovery. Mesh-cache tests: **6/6**.
- Generated command/action APIs and references verify against the rebuilt CLI.
- `cargo fmt --all -- --check` passes.
- Cached native debug executable: **48 operation/profile smoke cases passed**
  through `--smoke-bridge`, exit code 0; capture:
  `artifacts/native-connect-20261111.png`.
- Public registry: **104 scene commands / 55 native actions / 159 entries**.
- Native project schema: **21**.

`examples/connect_model.py` creates the editable source, connected result,
command-log base, journal, and PNG. It checks undo/redo, save/reopen, and replay.
Debug and release CLI runs produced the same PNG SHA-256:
`02e11e8685197aa983bf1339e13b12b29b050ce6e4df07b4c88d542e57f5c936`.

## Package verification contract

Portable package name:
`artifacts/ezee-3d-0.1.0-dev-20261111-uv-blend-connect.zip`.
`BUILD_INFO.json` identifies both release executables, sizes, hashes, schema,
and registry. The adjacent `.zip.sha256` binds the archive bytes and filename.
Fresh extraction evidence is written to
`artifacts/verify-20261111-uv-blend-connect/verification.json`.

Fresh extraction verification **passed** for this package:

- Archive SHA-256:
  `aa421601403897790e36f17167b5f9e34022d19be201a1d78f18c6cc57fed3f4`.
- Release CLI SHA-256:
  `2b5f1e0a1d1e09a395de7b818bca812ed0d873f11328bcdea1e648bd9030637a`.
- Release native app SHA-256:
  `c19036f5071345af40a79c1ed6dc2423e0470098c4f61517ccf07525fe930891`.
- Both binary manifests, schema **21**, registry **104/55/159**, packaged Connect
  workflow, source assets/demo launcher, release native smoke, and getting-started
  launcher: **passed**.
- The release native capture visibly reports **48 preview/profile cases passed**;
  the capture and guide evidence are stored in the extraction folder above.

Workspace-root executables were refreshed from these verified release binaries.

The verification runs the shipped Connect Python example, checks the source
sample's assets and launcher, starts the native executable through its
PowerShell launcher with `--smoke-bridge`, and verifies the getting-started
launcher. The native modeling smoke covers 48 operation/profile cases,
including Connect preview/cancel/apply, undo/redo, guarded agent writes, failed
Save, and save/reopen.

## Remaining gates

Connect creates one planar quad from two compatible boundary edges. General
interior-edge Connect, knife/cut, and quadrangulate remain open. Connected-chart
UV projection does not flatten arbitrary curved surfaces. GPU centroid sorting
does not solve intersecting/cyclic transparent polygons; refraction,
texture-alpha masking, and HDR IBL remain open.

These automated checks do not qualify real Windows input, NVDA/Narrator,
expert preset acceptance, or the full public-alpha release gates. The roadmap
and active implementation goal remain open.
