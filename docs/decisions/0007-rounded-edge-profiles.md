# Bounded rounded edge profiles

Date: 2026-10-25

Status: accepted implementation slice. Extends the initial bevel contract in
0003; it does not add custom curves or general corner remeshing.

## Decision

`mesh.bevel`, `mesh.bevel_edges`, and `modifier.add_bevel` accept 1–16 segments
and a scalar profile in [0.05, 0.95]. One segment is the original flat chamfer;
the profile has no geometric effect at that resolution. At multiple segments,
0.5 gives circular cross-section samples. Lower values flatten toward the
straight chamfer and higher values retain more of the original edge.

For each selected convex edge, the immutable incident faces define setback
points A and B at `width` meters and the original edge point O. The profile is
a rational quadratic:

```
Q(t) = ((1-t)^2 A + 2 w t(1-t) O + t^2 B)
       / ((1-t)^2 + 2 w t(1-t) + t^2)
w = cos(dihedral/2) * profile/(1-profile)
t = i/segments, i = 0..segments
```

Each successive pair of samples defines a planar chord cut along the edge.
At profile 0.5 the weight is the circular-arc weight for the face-normal
dihedral, including non-right angles. Surface strips remain faceted; no
smoothing or weighted-normal pass is implied.

The original local source-fan checks apply to every cut. Connected strips meet
at sharp intersections. Complete three-edge corners receive a planar miter
through the three source-face inset points. On a rounded corner that patch can
have more than three boundary vertices. Custom miter modes and spherical
corner patches remain separate kernel work.

## Topology and attributes

Clipping retains shared boundary vertices even when an intermediate face has
collinear corners. Internal construction validation allows those corners while
checking manifold connectivity, planarity, convexity, and finite coordinates.
Before commit, affected polygons with collinear corners become centroid
triangles, and the full strict editable-mesh validator runs. New selection and
original-to-final face lineage include those triangles.

Normals use translated double-precision accumulation to avoid cancellation on
thin strips. Existing UV islands are interpolated from immutable original
source faces, avoiding repeated interpolation through thin descendants. New
faces use dominant-axis projection if the source has any UV0.

All-edge rounded evaluation invokes this same edge kernel and orders source
face descendants first. It therefore requires convex, non-coplanar source
edges and one surviving inset face per original face. One-segment evaluation
retains its earlier wider support, including coplanar modeling edges.

## Interfaces and limits

Rust command schemas, modifier validation, native controls, CLI, Python, and
MCP expose the same bounds. Existing schema-8 modifier fields store these
parameters, so no migration is needed. Vertex bevel deliberately retains
`segments=1`, `profile=0.5`. No parameter is silently clamped or approximated
by flat subdivision.

The bounds cap the cost of repeated candidate clipping. Extreme widths or
small geometry can still reject under existing tolerances. Global overlap
detection, clamp-overlap, open boundaries, custom curves, and caching
remain open. Failed construction or modifier evaluation preserves all live
document state through the existing atomic transaction path.

## Evidence

`tests/rounded_bevel.rs` covers exact circular radii, a non-right dihedral,
the 2/3/4/8/16 segment and 0.05/0.2/0.5/0.8/0.95 profile sweep, outward closed
topology, UV junctions, deterministic order, invalid input rollback, and
destructive/modifier parity. Python/MCP tests cover real subprocesses and
save/reopen. `--smoke-rounded-bevel` uses the native Edge-mode action.
