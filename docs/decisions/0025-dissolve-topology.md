# Decision 0025: surface-preserving edge and vertex dissolve

Date: 2026-10-28

Status: implemented and verified in the dissolve development build.

## Decision

Add `mesh.dissolve_edges { object_id, edges }` and
`mesh.dissolve_vertices { object_id, vertex_ids }`, both returning the existing
`TopologyChanged` result. The native `ui.dissolve` action opens the appropriate
preview in Edge or Vertex mode. Python, async object handles, CLI batches, MCP,
and the live editor bridge execute the same Rust commands.

Edge dissolve removes selected interior divisions while retaining the surface
of the connected incident-face region. Vertex dissolve removes selected
vertices and rebuilds their planar incident-face regions. Removing selected
components must not fall back to deleting their incident surface.

Editable faces use the existing planar convex kernel. A strictly convex region
can become an ngon. A simple concave region or a boundary with collinear corners
uses deterministic triangulation, bounded to 256 retained boundary corners per
region. New diagonals must not recreate explicitly
dissolved edges. Regions with holes, touching or self-intersecting boundaries,
nonplanar incident faces, or incompatible material/corner attributes reject
atomically. Unselected internal divisions must not disappear silently.

Retained source vertex IDs and positions remain stable; affected source faces
retire and receive explicit face lineage. Unreferenced interior vertices are
removed. Retained UV and normal corners remain attached to the correct vertices.
Removing divisions can change interpolation inside the region; no promise of
arbitrary texture or shading-field equivalence follows from retaining corners.
Removing a boundary vertex can simplify the outline by joining its surviving
neighbors; removing a collinear boundary point preserves the outline.

Shape data may be preserved only when the same edit yields compatible topology
on the basis and target cages. Unsafe shape or modifier evaluation rejects the
entire transaction. Selection, named sets, revision, allocation watermarks, and
history follow the shared atomic-edit contract.

## Compatibility

These are additive commands, with no changes to Delete or Weld behavior. Delete
continues to remove incident topology; Weld continues to merge by distance.
No new persisted entity is introduced, so native schema 17 remains current.
The catalog gains two scene commands and one native action.

## Validation

Verify surface coverage, winding, removed-edge absence, retained vertices,
concave/collinear tessellation, interior fans, boundary vertex simplification,
UV/normal/material behavior, malformed selections, holes and nonplanarity,
deterministic input ordering, candidate and allocator rollback, shape cages,
both modifier targets, named sets, dry run, undo/redo, save/reopen, and journal
replay. Native tests must exercise preview, Apply, Cancel, Save, error feedback,
and discovery under all four input profiles. Test the packaged Python workflow
and launcher from a fresh extraction directory containing spaces.
