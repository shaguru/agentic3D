# 0015: Component transforms through the transactional core

Status: accepted, 2026-10-27.

Use one `mesh.transform_components` command for explicit vertex, edge, and face
targets. Resolve their union to unique source vertex IDs, then apply scale,
intrinsic XYZ rotation, and translation about an explicit pivot or selection
centroid. Local space uses mesh coordinates; World uses the object's evaluated
transform at the current frame. Default the API to Local and native UI to World.

Preserve topology, selection, UVs, component IDs, and modifiers. Apply the same
affine edit to matching sparse shape-key targets and invalidate stored corner
normals. Reject invalid geometry or either target's modifier evaluation before
commit. Component edits author basis geometry rather than automatic animation
keys. No native schema migration is necessary.

Reuse the scene transaction validator for disposable previews. Rendering,
picking, markers, framing, numeric Apply, and gizmo commits consume the same
validated geometry. A drag commits one command; cancellation restores the prior
numeric draft. Saving commits valid drafts atomically with the save operation.
Python, CLI, JSON-RPC, and MCP expose the same revision-guarded command.

Non-planar convex cages can render, while operations requiring planar source
faces may reject them. General object pivots, negative scale, snapping, global
self-intersection checks, and component animation-key authoring remain open.
