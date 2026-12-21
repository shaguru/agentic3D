# Development build: island packing, key duplication, and face orientation — 2026-11-11

Three parallel implementation lanes are integrated: whole-chart UV packing,
committed-key duplication, and a blue/red Face orientation viewport. The
portable build also includes the preceding selected-edge Connect, independent
UV-corner editing, and CPU/GPU base-color texture-alpha work.

## Current validation

- Focused core: **139 unit / 26 UV / 2 registry tests passed**. These 167 checks
  qualify this slice; they are not a new full-core run. The preceding full-core
  result remains **771 passed / 5 ignored**, recorded in
  `artifacts/core-selected-connect-uv-corners-alpha-20261111.log`.
- Full native suite after final sidebar and diagnostic-color fixes:
  **303 passed / 21 ignored**;
  `artifacts/native-island-keys-orientation-20261111.log`.
- Animation editor: **16/16** focused tests. Display controls: **3/3**.
- Full Python suite against the release CLI: **355 passed / 2 skipped**;
  `artifacts/python-island-keys-orientation-release-20261111.log`.
  Focused Python/API integration: **40/40**. Plugin autoload was disabled to
  avoid unrelated global Hydra/OmegaConf plugins.
- Real GPU checks: **9/9** on **NVIDIA GeForce RTX 3090 Ti / Vulkan**.
  Two orientation tests cover winding, camera/transform changes, Mirror, source
  cage, material independence, and selected-face hue; seven rendering tests
  cover PBR, device replacement, fallback, alpha visibility/shadows, Blend
  ordering, and shadow-cache invalidation. Logs and source hashes:
  `artifacts/verify-face-orientation-20261111/`.
- Generated API verification against the release CLI and
  `cargo fmt --all -- --check` pass.
- Public registry: **106 scene commands / 55 native actions / 161 entries**.
  Native project schema remains **21**.

## Final release runtime

All four smoke modes exit successfully with the final native release executable.
Screenshots were visually inspected. The property selector stays within the
sidebar, and selected back faces retain red diagnostic fill with gold outlines.

| Workflow | Capture | Result |
| --- | --- | --- |
| UV drafts and whole-island packing | `artifacts/native-island-pack-release-20261111.png` | 20 cases across four profiles |
| Transform and shape-key duplication | `artifacts/native-key-copy-release-20261111.png` | Passed |
| Typed property-key duplication | `artifacts/native-property-copy-release-20261111.png` | Four profiles passed |
| Face orientation | `artifacts/native-face-orientation-20261111.png` | Blue fronts/red backs confirmed |

## Verified portable build

Archive: `artifacts/ezee-3d-0.1.0-dev-20261111-island-keys-orientation.zip`.
Size: **31,797,255 bytes**. Extract it and run `START_EZEE.cmd`.

- ZIP SHA-256:
  `175d0d559d87e7b6afd9f9dcd1b6908b114319ced596234d7bf137f0a6063594`.
- Release CLI SHA-256:
  `4ae3c5cc03af7edc7612b39f46999f39359e7a1e15a1988cf5cda1200fe7e0a3`.
- Release native app SHA-256:
  `61cdbc62e46e3f3887eae2e2723ab8435cf8d83611bd3f2af490a1f6dbeec4f3`.

Fresh extraction verification passed: archive checksum, both binary manifests,
schema/registry, bundled SDK island-pack workflow, sample-relative assets,
`START_UV_ISLAND_PACK_DEMO.cmd` target, native PowerShell launcher with the
20-case UV smoke, and the getting-started CMD launcher. Extracted screenshots
also render correctly. Results:
`artifacts/verify-20261111-island-keys-orientation/verification.json`.

Supplemental verification runs the shipped interior-Connect and texture-alpha
examples using only the extracted SDK/CLI. Both pass; all three shipped
texture-alpha material assets are ready with complete UV0. The orientation
launcher targets its shipped sample, and its PNG matches the reviewed release
capture. Results: the extraction folder's `supplemental-verification.json`.

The release CLI and extracted CLI/SDK produce identical example digests:

| Example | Digest |
| --- | --- |
| UV island packing | `620a24a755ab5f23d6ae61627bf3cc19ce671a7007307e435ccc1b39ad53870e` |
| Interior Connect | `ddeb8df3eaa296931adeb2eed79381871c182b3140a30996c1eeb7cc2e15deaf` |
| Texture alpha | `87750bbf3bc228a92e94b770516ab81b292d55d97aea90a126c5dd3880ee5794` |

Workspace-root executables now match these verified release binaries. Packaged
documents are a creation-time snapshot; subsequent extraction results and the
ZIP hash are recorded externally here to avoid a self-referential archive hash.
Integrated machine-readable evidence:
`artifacts/validation-island-keys-orientation-20261111.json`.

The preceding `20261111-uv-blend-connect` package, hash, registry counts, and
verification record remain historical evidence and have not been rewritten.

## Open roadmap gates

This is a development build. Real Windows input, NVDA/Narrator, expert preset
acceptance, reference-machine performance, and public-alpha qualification remain
open. Scripted native fixtures and GPU tests do not establish those gates.

UV packing preserves whole inferred charts; it does not flatten curved surfaces
or persist seam tables. Different islands may use different uniform scale
factors. Key duplication requires an empty explicit destination. Face orientation
is session-only, and committed object scales still require positive values.
Refraction, HDR IBL/reflection parity, knife/cut, quadrangulate, additional UV
sets, animation clips, morph import, and additional modifiers remain on the
roadmap. The overall implementation goal remains active.
