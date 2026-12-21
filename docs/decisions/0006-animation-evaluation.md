# 0006: Deterministic transform and shape-key animation

Date: 2026-10-25  
Status: accepted

## Decision

Animation is part of the same Rust scene and command model as modeling,
materials, modifiers, and rendering. Schema 7 persists a scene `current_frame`,
validated playback `frame_start`, `frame_end`, and `frame_rate`, sorted transform
keyframes, named object-local shape keys, and sorted shape-key weight keyframes.
Each key stores either linear or stepped interpolation. A key at an existing
frame replaces the previous key within a small floating-point tolerance.

Shape keys store only target vertex positions and use the source mesh as the
basis. At evaluation time, the basis-to-target deltas are blended by the sampled
weight, then the modifier stack evaluates. Object transforms are sampled in
object space after geometry evaluation. Rendering and viewport evaluation accept
an explicit frame; rendering a frame does not mutate the document current frame.

## Why

This keeps agent workflows deterministic and makes a human timeline useful
without introducing an action graph, constraints, NLA clips, or a second
animation runtime. Stable component IDs let agents edit only the vertices they
intend to change. The source mesh remains editable and the existing transaction,
revision, undo, digest, and save/reopen guarantees cover animation edits.

## Consequences

- Shape-key targets survive save/reopen and are validated against the source
  mesh's component IDs.
- Non-planar evaluated deformation output is accepted by the renderable mesh
  validator and triangulated for display/rendering; editable source geometry
  remains restricted to the current planar convex kernel.
- Bezier interpolation, independent channel curves, constraints, rigs, and clips
  remain later extensions. Frame-range output is implemented as a streamed,
  deterministic render operation that uses the persisted playback range by
  default.
- A future modifier that changes topology must define how it maps shape-key
  component IDs before being allowed after shape keys.
- Source topology edits are rejected while shape keys exist; this keeps target
  IDs reliable instead of silently retargeting or losing a deformation.
