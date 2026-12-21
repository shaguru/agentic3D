# GLB / EXR / vertex snapping development release gate

## GLB export, linear OpenEXR, and Move vertex snapping — 2026-11-11

Three agents implemented separate source lanes; the coordinator integrated and
verified the shared editor, CLI, sync/async Python, JSON-RPC and MCP behavior.

- [x] Binary GLB geometry/images with existing transforms, materials, cameras,
  lights and animation subset; standard HDR emissive-strength round trips.
- [x] True scene-linear RGB float32 OpenEXR stills, sequences and jobs, with
  progress/cancellation, atomic output and matching display previews.
- [x] Optional visible-source vertex snapping for axis/plane Move, with captured
  constraints, deterministic witnesses, World/Local components and four profiles.
- [x] Focused core **125**, full native **390 / 24 ignored**, full release Python
  **394 / two skipped**, generated API parity and formatting. All seven debug and
  release native workflows and both examples pass; captures were inspected.
- [x] Package and freshly verify the Windows build: `ezee-3d-0.1.0-dev-20261111-glb-exr-snap.zip`.
  All **16 journals / 211 entries**, eleven new sample hashes,
  independent GLB/EXR decoding, launchers, native workflows and snapshot parity pass.

Build: `artifacts/ezee-3d-0.1.0-dev-20261111-glb-exr-snap.zip` (36,100,590 bytes).
SHA-256: `e82ccb86966c9e8346f5b1e4bf5769c21599b8cdbdfb58cd9900c58c20ca671b`.
Schema **22**, registry **111 commands / 58 actions / 169 entries**. Workspace
executables match the verified package. Ordinary glTF bytes, PNG bytes and PNG
metadata match the prior release; HDR emission now uses the standard extension.
Evidence: `artifacts/validation-glb-exr-snap-20261111.json` and
`docs/acceptance/RELEASE_GATE_20261111_GLB_EXR_SNAP_REPORT.md`.
Packaged documents retain their creation-time candidate status; these external
records establish completed extraction verification. GPU/OS/reader acceptance,
glTF morph import, grid/edge/surface snapping and the overall roadmap remain open.

Independent EXR decoding verifies unclipped RGB float32 radiance, ZIP scanlines,
chromaticities and digest metadata. The native worker verifies completion preview
parity and actual row progress across App updates before cancellation. Snap
acceptance covers synthetic production pointer dispatch and guarded history; it
does not replace native OS-input or screen-reader acceptance.
