# Decision 0029: typed modifier and material property animation

Date: 2026-10-28

## Decision

Extend the shared animation command system with explicit property targets,
typed values, sorted keyframes, and Linear/Step interpolation. Persist the
tracks in native schema 20 and migrate older projects with empty tracks.

Modifier identity is the existing object ID plus modifier ID. Material identity
is the existing shared material name. Target properties are closed enums;
values have the scalar/vector/color type required by that property. This keeps
schemas discoverable and prevents an agent from writing arbitrary internal
paths. Supported topology-changing integer fields and boolean controls use
Step interpolation only; their values are never rounded. Enum fields remain
unkeyed.

Base parameters remain authored data. Sampling produces evaluated parameters
without changing their base values, project revision, or command history.
Both rendering targets and native display must sample the same frame. Modifier
cache dependencies must include the sampled parameters so scrubbing cannot
reuse geometry from another pose.

The human UI and agent SDK use the same four commands: set an explicit key,
insert a sampled key, remove a key, and clear a track. Animation edits keep the
existing transaction, undo, dirty-draft, atomic Save, and live-agent guards.

## Scope

This slice adds bounded property animation to the existing lightweight editor.
It does not add expression evaluation, drivers, Bezier curves, constraints,
action clips, or general rigging. Existing object-transform and shape-weight
commands remain available. Shared material animation affects all its users.

Native files retain the complete editable result. Exporting to the supported
glTF subset requires sampled values and explicit warnings where tracks cannot
be represented. Silent animation loss is not acceptable.

See [PROPERTY_ANIMATION.md](../PROPERTY_ANIMATION.md) for the public contract
and `docs/PROGRESS.md` for completed validation evidence.
