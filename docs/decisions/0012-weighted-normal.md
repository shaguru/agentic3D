# 0012: Per-face-corner weighted normals

Date: 2026-10-26  
Status: accepted for the development slice; review before public alpha.

## Decision

The first Weighted Normal modifier stores derived normals per face corner in
`Mesh.corner_normals`, keyed by source face ID. Each corner receives the
normalized area-weighted sum of adjacent face normals, blended with its source
face normal by a `strength` value in `0..=1`. The editable vertex and face
topology remains unchanged. Corner normals are persisted when a modifier is
applied and are carried through CPU ray shading, the GPU viewport, and glTF
export.

## Rationale

Per-corner storage keeps the data model ready for sharp boundaries and
smoothing groups without forcing an early vertex-splitting policy. It also
gives humans and agents a direct, inspectable result while preserving the
non-destructive modifier contract. A small bounded strength control is easy to
expose consistently in the native inspector, CLI, Python, JSON-RPC, and MCP.

## Consequences

Topology edits and modifiers that generate new geometry clear stale corner
normals before evaluation. Existing schema 11 projects migrate to schema 12
with no corner data and therefore retain their prior flat shading until a
Weighted Normal modifier is added. The current slice does not include
keep-sharp angle thresholds, smoothing groups, custom weighting modes, or a
GPU evaluation cache; those remain follow-up decisions.
