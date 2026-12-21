# 0001: Shared Rust document engine with native and headless clients

Date: 2026-10-25
Status: accepted for the development slice; review before public alpha.

## Product and platform

EZEE 3D is a focused modeler for humans and automation. Start on Windows 10/11
with a wgpu-capable GPU. Validate on Windows 11 and the available RTX 3090 Ti.
Linux CI validates the headless core; macOS/Linux UI support remains unverified.
Use MIT for project code and document third-party asset licenses separately.

## Runtime

Rust 1.88.0, Cargo workspace, serde schemas. Native projects are schema 12;
schemas 1 through 11 migrate on open. ezee-core has no GUI or interpreter dependency.
ezee-app uses eframe/egui 0.31.1, winit, and wgpu 24. Final rendering
will be a separate module with a backend decision after geometry is reliable.
The viewport currently uses direct-light metallic/roughness GGX shading.

The UI calls the core in process. The CLI can own the same engine headlessly.
The dependency-free Python client controls a child process over JSON-RPC 2.0
stdio. This proves the command boundary without making interactive edits depend
on IPC latency. A Python MCP stdio adapter now maps the generated schema to tools.
Attaching agents to an already-open UI remains a subsequent adapter, preserving
the same single-writer and revision semantics.

## Coordinates and color

Right-handed, +Z up, meters. Object transforms use intrinsic XYZ Euler degrees
in the API; evaluation uses radians and quaternions. Positive nonzero scale only
for this slice. Negative scale and shear need explicit future winding rules.
Materials store scene-linear RGB. The viewport outputs to an sRGB texture with
a simple Reinhard display mapping. Full OCIO/ACES and texture color-space
handling remain open decisions.

## Topology and identity

Persist ordered polygon loops and derive half-edge adjacency; keep render
triangles separate. The initial edit kernel accepts planar convex polygons and
manifold/boundary edges. Holes, concave ngons, self-intersections, and unrestricted
non-manifold editing need further kernel work. Unsupported edits return errors
and the complete transaction rolls back.

Projects have UUIDs. Object and component references are persisted monotonic
u64 IDs, scoped by project and mesh. Edges are canonical endpoint pairs derived
from polygon loops; loop cut returns explicit split-edge and face-lineage
mappings. Array indices are never API identities.
Watermarks survive undo so stale IDs cannot silently select a newly created
component on a branch. Universal entity UUIDs/generational arenas are still a
roadmap item; do not claim this initial representation already implements them.

## Transactions and files

One writer, project UUID plus expected revision for automation writes, atomic
command batches, no automatic stale-write retries. Undo/redo increments revision.
Snapshot history is bounded at 200 committed transactions for this slice.
Delta-based history and continuous-operation performance are later work.

Native .ezee is schema-versioned JSON. Writes use a synced same-directory
temporary file and replace the target; an existing project is copied to .bak.
Unsupported schemas are rejected before deserializing their document layout.
Schemas 1 through 11 migrate in memory to schema 12 without changing their source file.
Saving writes schema 12. Content digests include vertex/edge selection, modifier data/masks, UV0, texture references,
so an old build's digest is not a cross-version compatibility guarantee.
Autosave, recovery UI, and asset packing remain outstanding.

## Deferred choices

- Final ray-tracing backend, acceleration structure, sampling and denoising.
- Full modifier dependency graph and cache strategy; the current typed stack
  evaluates Bevel freshly and records dependency keys (decision 0003).
- GPU mesh cache and large-scene performance budgets.
- Concave/non-planar geometry policy and robust boolean library.
- Public API stability window and project migrations before release.
- MCP progress/cancellation and optional embedded Python. Opt-in native IPC is
  implemented in [decision 0009](0009-live-editor-agent-bridge.md).
- glTF implementation and texture/material asset references.
