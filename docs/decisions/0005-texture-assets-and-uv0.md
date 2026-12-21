# 0005: Project-relative base-color assets and face-corner UV0

Date: 2026-10-25  
Status: accepted for the development slice.

## Decision

Schema 5 adds optional base-color image references and UV0. PNG/JPEG files remain
external project-relative assets. Paths are portable `/` components with no
roots, drives, traversal, or symbolic-link escape. Scene save/open retains
references even when a file is missing. Migration from schemas 1–4 never invents
UVs or texture values and does not rewrite the source file.

Image references explicitly select sRGB (default) or Linear. Both CPU and GPU
paths decode RGB into linear light before bilinear filtering. Sampling repeats
with a bottom-left UV origin. Alpha is sampled as data, while viewport output
stays opaque. Base-color images multiply the shared material factor.

UV0 is keyed by face ID with one value per corner in polygon order. Shared
vertices can have different UVs in adjacent faces. Modeling kernels propagate
attributes; modifier evaluation preserves the source. Bevel creates separate
projected islands for new bridge and corner faces. No packing or stitching is
implied. The exact rules are in [the contract](../TEXTURES_UV.md).

The session stores the absolute project path separately from serialized content,
revision, history, and digest. `save_as` updates this context only after a
successful write. A Save As in a new folder resolves paths in that folder and
does not copy assets. `project.assets` explicitly reads disk and reports file
content digests without mutating the document. Native Open invalidates texture
bindings; other disk changes use an explicit reload button. File reads, decode,
and GPU uploads do not run on every viewport frame.

Each image is bounded to 4096 pixels per dimension, 32 MiB compressed bytes,
and 128 MiB decoder allocation limits; loaded RGBA8 images share a 256 MiB
budget. Unsupported, missing, corrupt, and oversized files produce diagnostics
and use the material-factor fallback in the native viewport.

## Consequences

The first texture slice is usable from both native controls and agent commands.
Asset digests are separate from scene digests, so tools can verify external
dependencies explicitly. Portable projects require copying the image folder
with the `.ezee` file. Async asset loading, mipmaps, packing/relinking tools,
additional material channels, material slots, and native render controls remain
future work. The CPU renderer now consumes this contract; its subset is
documented in [RENDERING.md](../RENDERING.md).

## Evidence

- `crates/ezee-core/tests/uv.rs`: seam-aware interpolation, extrusion, Bevel,
  atomic validation, history, prefix apply, and file round trips.
- `crates/ezee-core/tests/assets.rs`: color-space/filtering/origin behavior,
  JPEG/PNG decoding, external changes, relocation, failures, limits, and migration.
- `python/tests/test_textures.py`: real SDK and MCP subprocesses, schema discovery,
  asset reports, UV commands, modifiers, save/reopen, and missing-file recovery.
- `examples/texture_model.py` and `docs/images/textures.png`.
