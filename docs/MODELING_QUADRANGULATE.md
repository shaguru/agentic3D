# Tris to Quads / Quadrangulate

`mesh.quadrangulate_faces` joins compatible adjacent source triangles into
convex planar quads. It is a deterministic triangle-pairing tool for imported
or deliberately triangulated meshes. It does not rebuild arbitrary topology,
relax vertices, flatten curved surfaces, or guarantee an all-quad result.

```json
{
  "command": "mesh.quadrangulate_faces",
  "args": {"object_id": 1, "face_ids": [15, 16, 17, 18]}
}
```

Both fields are required. `face_ids` must contain at least two unique existing
source triangle IDs. Empty input never means the entire mesh. Unknown or
duplicate IDs, quads/ngons in the scope, invalid source meshes, shape keys, and
component-ID exhaustion reject atomically. The direct Rust entry point is
`Mesh::quadrangulate_faces(&face_ids) -> Result<TopologyChange>`; the scene
command adds the normal revision, history, selection and persistence behavior.

## Pairing rules

Only an interior edge with exactly two selected incident triangles can become
a candidate. The merged boundary must contain four distinct source vertices,
follow the source winding, and satisfy the editable kernel's planar and strict
convexity checks. Concave, collinear, degenerate and self-touching boundaries
are skipped. Both triangle normals must agree within a dot-product difference
of `0.00000001` (approximately `0.0081` degrees). The quad also uses the normal
core planarity bound of `0.00001 * max(1, face_extent)`; this tool never projects
or moves a vertex to make a bent pair fit.

Material slots must match exactly, including fallback (`null`) versus an
explicit slot. Each UV0 and corner-normal channel must be present on both
triangles or absent on both. Where the triangles share vertices, corresponding
corner values must match bit for bit. Even a tiny authored UV discrepancy,
normal discrepancy, missing channel, or signed-zero discrepancy protects that
division. The operation never welds, averages, clears or reprojects attributes.
Material slots and every retained corner value are copied unchanged.

Candidates are ranked by:

1. Lowest worst absolute cosine of the four interior corner angles: values
   closer to zero prefer corners near 90 degrees.
2. Lowest longer-to-shorter diagonal length ratio: values near one prefer
   balanced diagonals when angle quality ties.
3. Canonical shared-edge endpoint IDs, then sorted parent face IDs.

The best available candidate is accepted, and candidates touching either of
its triangles are skipped. This is a deterministic greedy matching; it does
not compute a global maximum matching or guarantee the most possible quads.
Unmatched triangles survive unchanged. Candidates that cross protected
attributes or fail geometry checks are skipped so other pairs can still be
processed. If no pair qualifies, the command returns a useful error and leaves
the scene unchanged.

## IDs, interpolation and transactions

Each accepted pair receives one new face ID, allocated in sorted parent-face
order after pairing is settled. Both parent triangles retire and map to that
quad in `TopologyChange.face_remap`; their shared edge appears in
`removed_edges`. No vertices are created, deleted, reordered or moved. Other
faces and all their attributes keep their IDs and values.

The lower-ID endpoint of the removed diagonal starts the quad's corner list;
the other endpoint becomes corner 2. Consequently the renderer's `0–2` fan
diagonal reproduces the original triangles, preserving their triangulation,
UV interpolation and authored corner-normal interpolation. Source winding is
retained, including reversed but consistently wound surfaces.

For pairs accepted within planarity tolerance without authored corner normals,
merging recomputes one polygon flat normal and may slightly change shading.

Selection becomes the newly created quads plus unmatched selected triangles,
sorted by ID. Unselected faces are never added. All work occurs on a candidate
mesh; validation and allocator failures cannot consume IDs or publish a
partial result. The scene command supports dry run, revision guards, one-step
undo/redo, failed-batch rollback, Save/reopen and command-log replay. Shape keys
must be removed first, following the normal topology-edit guard; a pairing
valid on the base could create invalid quads in a deformed target.

## Native operation panel

In **Face** mode, select the source triangles and choose **Tris to Quads** in
the **Operation** panel. The operation has no hidden tolerance slider or
profile-specific geometry behavior. The labeled operation choice and standard
preview/Apply/Cancel controls participate in the panel's keyboard focus and
accessibility behavior.

Preview uses the same command as Apply on a disposable scene. **Cancel**
discards it. **Apply** commits one undo step and leaves the resulting quads and
unmatched triangles selected in Face mode. **Save** includes the active
operation atomically; validation or disk-write failures retain the original
document and operation for correction. Other pending drafts, live-agent writes,
history, stale-selection changes and preview invalidation follow the existing
operation guards. The 3ds Max, Blender, Maya and EZEE profiles share this path.
