# 0050 — Explicit topology acceptance and refusal policy

Date: 2026-11-14

Status: adopted for the current editable-mesh kernel; broader repair remains
deferred.

## Decision

Keep editable polygon topology and render triangles as separate representations.
Every command validates its source and candidate result before committing; a
failed validation rolls back the entire transaction. Stable monotonic component
IDs and explicit lineage mappings are the API identity. Array positions are
never component references.

The current kernel accepts finite vertices, ordered polygon loops, planar or
otherwise explicitly supported faces, boundary edges, and the documented
manifold cases. It reports boundary edges as valid warnings. It rejects or
diagnoses duplicate IDs, missing vertices, degenerate/collinear faces,
unsupported concave or self-intersecting regions, inconsistent winding,
non-manifold edges/vertex fans, non-finite coordinates, stale UV/corner data,
and any operation-specific shape or seam violation. Coincident positions with
different IDs are not silently welded.

Rendered/evaluated geometry may support a wider subset than planar modeling
tools. The diagnostic report therefore publishes independent
`valid_editable` and `valid_renderable` flags. A renderable warning does not
authorize an edit, and a diagnostic read never repairs or mutates the scene.

Global surface-intersection detection, automatic repair, unrestricted hole and
concave editing, and generalized self-intersection handling remain future
work. Commands must return a structured refusal with affected IDs and a
suggested next action instead of silently triangulating, merging, or dropping
attributes.

## Rationale and verification

This policy preserves predictable agent behavior and makes human error visible
without weakening the authoritative validators. `Mesh::validate()` and
`Mesh::validate_renderable()` are the source of truth; CLI, Python, JSON-RPC,
MCP, and native diagnostics share their report schema. Fixtures and diagnostics
tests cover open, degenerate, non-manifold, and invalid meshes, while modeling
tests cover atomic rollback and lineage.

See [`MESH_DIAGNOSTICS.md`](../MESH_DIAGNOSTICS.md),
[`MODELING_TOPOLOGY.md`](../MODELING_TOPOLOGY.md), and
[Topology and identity](0001-foundation.md#topology-and-identity).

