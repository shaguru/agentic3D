# 0014: OBJ convenience import through resolved scene data

Status: accepted, 2026-10-26.

OBJ is a convenience path for static polygon models. Preserve its supported
polygon loops and shared position indices so imported quads remain useful for
editing, with UV and normal seams stored per corner. Use the existing typed
`scene.import_data` payload and transaction rather than a new mutation command.
The historical Rust payload name `ImportedGltf` remains unchanged for schema
and generated Python compatibility; it carries format-independent resolved
objects, materials, and optional scene settings.

Convert contiguous OBJ object/group/material sections into native objects
because native objects currently have one material. Interpret units as meters
and coordinates as Z-up, reporting that assumption. Approximate the supported
scalar MTL subset and report unsupported shading/texture data. Reject invalid
indices, unsupported surfaces, and topology outside the editable kernel rather
than silently triangulating it. OBJ must not reset render or animation state.

Native UI, CLI, JSON-RPC, Python, and MCP use the same core import path. Import
is one undo step, and resolved journal events replay without source assets.
The native panel also exposes the existing glTF importer and guards pending
drafts/dialogs. This adds no schema version or scene command count change.
Input limits and synchronous execution are documented in `INTERCHANGE.md`;
long-job progress/cancellation and richer interchange remain roadmap work.
