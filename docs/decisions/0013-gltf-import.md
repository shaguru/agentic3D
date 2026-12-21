# 0013: Resolve glTF imports into shared scene commands

Status: accepted for the development subset, 2026-10-26.

## Context

Humans and agents need to exchange scenes with other tools while `.ezee`
remains the editable format. Import must share native undo history, revision
guards, and replay behavior. A journal must not depend on external files that
may change or disappear.

## Decision

Parse a bounded glTF 2.0 JSON subset in the Rust core. Resolve buffer data,
materials, transforms, camera/lights, and basic animation before applying one
`scene.import_data` command. The command carries typed, serializable scene
data and returns newly allocated object IDs. The normal command transaction
validates the candidate scene before commit.

CLI import creates a fresh project. Python, JSON-RPC, and MCP import into the
current document. The live native bridge applies its normal revision and UI
write guards. Each primitive becomes a native object and the node hierarchy
is flattened because the current scene has no object-parent model. Material
name collisions receive a numbered suffix. Imported camera, lights, and timing
can update the document's shared render/animation settings.

Convert glTF's Y-up world into native Z-up coordinates. New exports identify
their coordinate convention; older EZEE exports retain a compatibility path.
Validate buffer paths, bounds, types, topology, and animation. Reject features
whose geometry or motion cannot be represented safely in the current subset;
return warnings for documented factor fallbacks and approximate animation.

## Consequences

Imports are undoable, revision-guarded, and journal-replayable without original
files. The resolved command is larger than a path-only event, and glTF does not
restore modifiers, topology intent, rigs, or full material graphs. JSON `.gltf`
is supported first; GLB, texture-image interchange, skins, morph import, and
richer animation remain future work. See [Interchange](../INTERCHANGE.md).
