# Decision 0034: bevel construction after inset and recess

Date: 2026-10-28

## Problem

The five-command `examples/bevel-after-recess.json` recipe creates a scaled
cube, insets its top, recesses that panel, then rounds the twelve original
convex outer edges. The previous build rejects a generated face with a tiny
negative turn along a nominally straight boundary. Repeated floating-point
clipping introduces that residual at coplanar inset-rim subdivisions.

The source mesh is valid. Relaxing editable/final mesh validation would hide
invalid results and weaken every other modeling operation.

## Decision

Keep the strict source and final polygon validators. During closed bevel
construction, recognize only new polygons with forward boundary segments,
a bounded angular residual, and a bounded point-to-span residual. Validate
an explicitly triangulated clone of those construction faces before further
clipping; retain the original working boundary subdivisions for subsequent
cuts. The final existing construction repair performs the corresponding
triangulation before strict output validation and commit.

The primary certificate uses angle sine at most `1e-4` and positional deviation
at most `1e-5 * max(1, span length)`. For shallow profile chords where repeated
clipping amplifies the intersection error, the fallback requires all three
points to be within four coordinate ULPs of one immutable source supporting
plane, then budgets the line residual by the sine of that source plane and the
construction plane. It chooses an explicit decomposition; it does not make a
non-convex polygon valid. Source faces and triangles are excluded. Shared
boundary vertices are retained, and face lineage expands to the actual
children. UVs and material indices follow those children.
All attempts remain on disposable candidates, preserving transaction,
allocator, history, and dry-run behavior on failure.

## Evidence and boundaries

The exact formerly failing recipe is frozen alongside prefix checkpoints.
Core tests compare its cavity vertices, faces, UVs, topology, and missing
rectangular-prism volume across four widths (`0.02`, `0.04`, `0.06`, `0.08`)
and every exposed segment count (`1..=16`, 64 cases). Edge ordering,
unsupported all-edge cavity bevel, and local overlap errors have regression
coverage. The original three modeling fixture digests remain unchanged.
CLI, Python, MCP, journal replay, native numeric previews/history/Save, and
CPU render comparisons exercise the same shared solver.

This supports the explicit original convex outer-edge selection. Selecting
every edge of the recessed mesh also selects concave/coplanar cavity edges
and remains unsupported. Top valence-four coplanar rim corners retain their
existing strip-intersection miter policy; this change does not expand the
valence-three corner-patch contract or add global intersection detection.
Small or extreme geometry may still reject atomically. Native input reports
continue to distinguish synthetic egui events from actual OS input.
