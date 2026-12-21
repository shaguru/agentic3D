# 0004: Native draft safety and shared PBR materials

Date: 2026-10-25  
Status: accepted for the development slice.

## Decision

The native editor keeps a saved content digest separate from the text path and
from numeric drafts. Transform, modifier, and material drafts are converted into
commands and applied to a candidate scene before the candidate is serialized. A
disk failure or validation failure leaves the live document, undo history, and
queued replacement unchanged. Open and close requests on dirty content require
Save, Discard, or Cancel. The save dialog never allows a queued Open target to
be overwritten by mistake.

The selected Max, Blender, or Maya profile is a user preference stored in a
versioned local JSON file, separate from project content. Missing, corrupt, or
future settings fall back without rewriting the file.

Materials are shared scene data. The core stores scene-linear base color,
metallic, roughness, emission, and ambient occlusion. A complete `material.set`
can rename a material and updates all object users atomically. Remove refuses to
leave dangling assignments unless explicit `unassign=true` is provided. The
viewport converts sRGB picker values to linear storage and evaluates emission and
AO in the same GPU material path used by agents. Schema 5 adds project-relative
base-color PNG/JPEG references, per-face-corner UV0, bounded decode and asset
diagnostics, and the native GPU texture cache. Material slots, other texture
channels, transparency, transmission, normal/height maps, and final-render
parity remain follow-up decisions.

## Evidence

`crates/ezee-app/src/session.rs`, `crates/ezee-core/tests/materials.rs`,
`crates/ezee-core/tests/assets.rs`, `crates/ezee-core/tests/uv.rs`,
Python/MCP integration tests, `docs/images/material-inspector.png`, and
`docs/images/textures.png`.
