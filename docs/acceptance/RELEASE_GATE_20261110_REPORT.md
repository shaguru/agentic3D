# Windows test build verification — 2026-11-10

The workspace, multi-object selection, preselection, and UV grid command slice
is integrated with workspace keyboard access, native UV grid preview controls,
and real Python/MCP/CLI parity coverage. This is a development test build;
the original public-alpha acceptance gates remain open.

## Delivered build

- Archive: `artifacts/ezee-3d-0.1.0-dev-20261110-workspaces-uv.zip`.
- Adjacent `.zip.sha256` binds the exact archive bytes and filename.
- Verification: `artifacts/verify-20261110-workspaces-uv/verification.json`.
- CLI SHA-256: `9a9616d3ea0c850aafd88ae97b5a2fc3e51896b7764620e8d26513e662e6dcca`.
- Native app SHA-256: `5a8f80bc3df3563c3b463b2138eb18824742a649dd87bc02713ba9349292c13f`.
- Project schema: **21**. Registry: **102 commands, 55 actions, 157 entries**.
- Build command: `cargo build --release --workspace --target-dir
  E:\Codex\EZEE_3D_target_integrated_next`.

## Source and transport validation

- Full core suite: **745 passed, 5 ignored**, including 139 unit tests.
  Log: `artifacts/resume-core-20261110.log`.
- Full native app suite: **255 passed, 10 GPU ignored**.
  Log: `artifacts/app-suite-20261110.log`.
- Full release Python suite: **302 cases: 300 passed, 2 skipped**.
  Log: `artifacts/python-suite-20261110.log`.
- Generated Python/action/reference check against the release CLI passes.
  `cargo fmt --all -- --check` passes.
- Six new real transport tests cover selection/UV grid discovery, schemas,
  Python/MCP/CLI state equality, dry-run, invalid and stale writes, redo branch
  preservation, partial UV mapping, geometry/shape-key/modifier preservation,
  sorted selection/focus, save/reopen, and command-log replay. The focused
  parity/registry/MCP suite passes **19/19** against debug and release CLI.
- Canonical modeling and reverse-bevel fixture digests were refreshed for the
  new persisted `selected_objects` field while keeping strict comparisons.
  Current reverse-bevel final digest:
  `02352132044b92550c55ee0836f40c83b4b9632ea3b0ad1d2ed0e76ee6999235`.

## Fresh extraction verification

The verifier checks the external archive checksum, both manifest-bound binary
hashes/sizes, schema, registry counts, packaged UV example and its assets,
native launcher/capture, and the getting-started CMD launcher. Invocation:

```powershell
python tools/verify_windows_package.py artifacts/ezee-3d-0.1.0-dev-20261110-workspaces-uv.zip --destination artifacts/verify-20261110-workspaces-uv --example uv_transform_model.py --sample uv-transform.ezee --launcher START_UV_TRANSFORM_DEMO.cmd --native-smoke=--smoke-uv-transform --feature-doc docs/TEXTURES_UV_FULL.md --human-guide
```

The native smoke runs eight transform draft/Apply/Save/history/agent-guard
cases across four profiles, then presents a staged grid packing preview.
The captured UV panel was visually inspected. Seven native UV panel tests
add grid packing lifecycle, selection isolation, save failure, invalid input,
stale-source, history, reopen, and replay evidence.

## Remaining acceptance

Scripted smoke and synthetic egui focus tests do not establish real Windows
pointer/keyboard, NVDA/Narrator, or expert workflow acceptance. The native
OS-input and public-alpha gates remain false/open. General UV unwrap/seam/
island tools, multi-object transforms, GPU IBL/reflection parity, device-loss
recovery, and the broader original roadmap remain incomplete. Existing egui
deprecation/dead-code warnings remain; the release builds successfully.
