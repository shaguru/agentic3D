# Knife / Cut: explicit source-face boundary chords

`mesh.knife` cuts convex planar source faces between existing vertices and/or
fractional points on their boundary edges. A command can describe a path across
multiple faces, several intersecting or noncrossing cuts in one face, or a fan
of cuts sharing one source boundary endpoint. Interior intersections insert
shared vertices and split every participating chord. Every incident neighbor receives each inserted
edge point, so the result does not leave T junctions.

This delivered scope is boundary-to-boundary cutting on the existing convex
source kernel. Arbitrary user-placed interior endpoints, concave source faces,
holes, screen-projected cut-through,
freehand curves and arbitrary retopology remain open roadmap work.

```json
{
  "command": "mesh.knife",
  "args": {
    "object_id": 1,
    "cuts": [
      {
        "face_id": 5,
        "start": {"kind": "vertex", "vertex_id": 1},
        "end": {
          "kind": "edge",
          "edge": {"from": 2, "to": 4},
          "position": 0.3
        }
      }
    ]
  }
}
```

Both command fields and each cut's `face_id`, `start` and `end` are required.
The Rust entry point is `Mesh::knife(&[KnifeCut]) -> Result<TopologyChange>`.
Exported `KnifePoint` has `Vertex { vertex_id }` and
`Edge { edge: EdgeRef, position: f32 }` variants. An edge fraction is always
measured **from the lower endpoint ID to the higher endpoint ID**, even if its
JSON `from`/`to` fields are supplied in reverse order. For fractions 0 and 1,
use the corresponding explicit vertex endpoint. Fractions must be finite and
strictly within `(0,1)`; valid small fractions are accepted when the resulting
geometry survives the source kernel's precision and nondegeneracy checks.

## Validation and geometry

Every endpoint must belong to the specified source face's boundary. Empty
input never targets all faces or infers a path. Cuts with the same endpoints,
duplicate cuts (including reversed start/end), cuts following an existing
boundary edge, overlapping cuts and degenerate child faces reject atomically.
Cuts on one face may share boundary endpoints or cross internally; multiway
crossings share one inserted interior vertex. The source mesh must already satisfy the editable
kernel's planar convex face, manifold edge and corner-channel invariants.

Limits are explicit: 1–2048 cuts per command, at most 128 cuts per source face,
64 distinct fractional points per source edge and 256 expanded boundary
corners per touched face. These are transaction bounds, not silent truncation.
Any exceeded limit returns an error and leaves the original mesh unchanged.

Intersected faces additionally allow at most **512 interior crossing vertices**
and **4096 planar graph edges** each, with at most **4096 interior vertices**
and **131,072 chord pair checks** over the command. Each arithmetic expansion
is bounded to 128 finite f64 components. Existing source-edge points and all
other limits still apply. A limit failure cannot consume live allocator IDs.

The intersection path projects the planar face onto its dominant coordinate
plane, oriented to match source winding. Robust orientation predicates classify
proper crossings. Exact floating-point expansion arithmetic represents the
homogeneous intersection of lines through the stored f32 boundary endpoints;
two crossings merge only when their homogeneous coordinates are exactly equal.
Thus an exact three-way or higher crossing shares one vertex, while merely
nearby intersections are never welded or snapped together. A crossing angle
whose sine is at most `1e-10`, distinct crossings or chord subsegments separated
by at most `1e-10` times the expanded face extent, and crossings too close to a
boundary endpoint reject with explicit precision advice. Indistinguishable
stored f32 positions reject too. An f64 estimate is used to locate/order exact
certificates, not as permission to merge distinct intersections.

Every chord is split at all its incident crossing vertices. A bounded planar
halfedge traversal extracts the oriented regions; the result must account for
the expected region count, source area and every boundary/cut subsegment's
incidence. Each interior cut subsegment belongs to two child regions and every
source boundary subsegment belongs to one. No disconnected per-chord geometry
is published. The normal final editable-mesh validation also checks the actual
stored f32 geometry. Nonintersecting faces retain the previous exact splitting
path, ordering, corner values and allocation behavior.

Each canonical `(edge, f32 fraction)` is allocated once and reused on both
sides of the source edge. Different fractions remain distinct; fractions that
collapse to the same f32 position, an existing endpoint, a zero-area sliver or
an invalid child face reject instead of snapping or clamping. Chords retain
source winding. Strict convex children remain polygons; weak convex children
with inserted collinear boundary points are triangulated deterministically,
retaining every boundary point. Uncut incident neighbor faces may therefore
be replaced by triangles even though no chord was explicitly drawn on them.

Positions and interpolation arithmetic use f64 before storage in f32. Existing
vertices are never moved or removed. New UV corners are linearly interpolated
from that face's own source edge corners for boundary insertions. For an
**interior crossing**, position and corner attributes come from barycentric
interpolation in the original source polygon's render fan: triangles
`(corner 0, corner i, corner i+1)` in ascending `i`. The first containing fan
triangle is used, with a `1e-12` barycentric containment allowance for f64
roundoff. A point on a fan diagonal therefore uses stable fan order. This
samples nonaffine UVs from the original triangle field rather than averaging
the intersecting chords' endpoint values. A mapped face gives every child
corner at that shared interior vertex the same parent-specific value.
Authored corner normals are linearly
interpolated then normalized, matching the existing edge-split policy; a
cancelling normal rejects. Existing corners are copied unchanged. UV and normal
seams, mapped/unmapped face differences and material boundaries stay separate;
the tool never welds corner channels or averages data between faces. Each child
inherits its own parent face's material slot.

Touched polygons can acquire different triangulation diagonals, including
incident neighbors. Their retained and interpolated boundary corners stay
faithful to the source, but interpolation inside a polygon with nonaffine UVs
or varying corner normals can change. This bounded tool does not insert extra
render-fan edges merely to preserve the old interpolation field everywhere.

## Determinism and transactions

Source edge order and ascending fractions determine inserted vertex IDs.
Source face IDs and normalized endpoint-pair order determine face processing
and child IDs. Interior crossing IDs follow canonical chord-pair discovery;
exact concurrent pairs reuse their first shared ID. Planar graph regions use
canonical cyclic corner order before allocating children. Reordering cuts, reversing start/end, or reversing edge IDs does
not change the result. Shared edge fractions use exact f32 identity; agents
should reuse the same fraction when describing a continuous cross-face path.

`TopologyChange` records every replaced parent and all its children in
`face_remap`, including incident neighbor faces. `removed_edges` names split
source edges; one-point splits use `split_edges`, while multiple points use
`edge_chains` ordered from the lower source vertex ID. `selected_edges` contains
every requested cut **subsegment**, including both sides of every crossing;
`selected_faces` reports children of explicitly cut
faces. Scene selection becomes only the cut edges on the active object.

All work is staged on a candidate mesh. Invalid input, normal cancellation,
geometric failure, shape-key guards and allocator exhaustion cannot consume
source IDs or publish part of a cut. Scene execution uses revision guards,
dry run, one-step undo/redo, failed-batch rollback, Save/reopen and command-log
replay. Remove shape keys before this topology edit; automatic target
retopology is outside this scope.

## Native workflow

Choose **Knife / Cut** in the Operation panel. The viewport boundary picker
uses existing source vertices or points on visible source edges. Click two
endpoints that share a source face to stage a chord, then continue from the
last endpoint across a neighboring face. The prospective segment and staged
preview remain disposable. **Enter** or **Apply** commits the accumulated cut
list as one undo step; **Escape** or **Cancel** discards the operation. Save
includes complete staged cuts atomically, using the same command path.

The Operation panel also provides an explicit numeric list: **Add explicit
cut**, source face ID, Start/End vertex or edge-point kind, endpoint IDs and
canonical edge fraction. These named controls support accessible inspection
and precise agent/human coordination. **Remove cut**, **Clear cuts** and Reset
edit or discard the list. Invalid numeric input stays editable and blocks
publication. Source changes invalidate the pointer placement and preview;
other unfinished drafts and live-agent writes use the normal operation guards.

After Apply, the cut edges are selected in Edge mode. All four navigation
profiles share the same core command and operation lifecycle. Native viewport
picking and the explicit list provide this bounded Knife capability; the wider
Knife/Cut roadmap remains open for the unsupported cases listed above.

The core intersection regression suite independently checks region areas,
Euler/edge incidence, connectedness, winding, every selected subsegment,
multiway rational concurrence, reordered/reversed input, grid arrangements,
source-fan attributes and seams, closed-neighbor repair, budgets, precision and
normal/allocator rejection, exact legacy output, and command preview/history/
Save/reopen/replay. Native staging and agent access use the same unchanged
`mesh.knife` command and endpoint API.
