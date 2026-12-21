# General Boolean represented-output qualification

Prepared: 2026-11-04. Status: **bounded diagnostic gate implemented; publishable
general Boolean output remains open**.

## Boundary

`general_boolean_output_audit(left, right, result, limits)` rebuilds a fresh
f64 result with `limits.result` and requires full structured equality with the
caller-supplied result before auditing it. This binds source qualification,
fragment selection, vertex identity and coordinates, operation decisions,
source face/triangle/fragment provenance, reversed flags, UVs, materials,
digests, and shell records. A serialized or caller-mutated `complete` or
`output_geometry_qualified` flag cannot authorize output.

The lower-level `general_boolean_output_graph_audit` is intentionally weaker:
it audits only a supplied represented graph and reports
`provenance_checked: false`. It exists for independent malformed-graph controls
and does not claim source binding, CSG set equivalence, or an editable mesh.

Neither entry point allocates persisted IDs or mutates a source mesh or scene.
The parent disposable candidate wrapper performs a separate all-new-ID
binary32 copy and fresh rounded-source solid qualification. Both audit layers
keep `output_geometry_qualified: false` and
`propagated_error_certified: false`.

## Representability budget

`general_boolean_output_budget` derives the represented-input bounds from the
persisted f32 vertices of both immutable sources:

```text
L = max(source diagonals, 2^-149)
M = max(L, maximum absolute source coordinate)
U = maximum adjacent finite f32 spacing at every source coordinate
B = max(2U, 128*2^-52*(M+L), 1e-12*L)
D_feature = 8B
D_merge = 2B
```

The implementation serializes `B` as `error_budget`, `D_feature` as
`min_feature_gap`, and `D_merge` as `merge_guard`. It rejects nonfinite source
coordinates, nonfinite downcasts, f32 round-trip residuals above `B`, collapsed
distinct symbolic vertices, feature gaps below `D_feature`, and rounded face
orientation/altitude failures. Source-corner coordinates have no artificial
construction allowance; event coordinates reserve the upstream `tau/8`
construction allowance. These are conservative represented-geometry guards,
not certified propagated intervals or a proof that the ideal CSG surface is
unchanged.

## Topology and embedding checks

The audit prechecks vertex/triangle counts and all pair-test caps before
quadratic loops. Checked weighted geometry bytes cover vertices, triangles,
and scratch records; this is not allocator RSS. It rejects nonfinite,
degenerate, duplicate, unused, open, or inconsistently wound triangles and
requires every vertex incident fan to be one closed connected cycle.

Every non-disjoint triangle pair is reclassified with the reviewed source
predicate/contact policy. A strict finite SAT projection separates represented
nonintersecting pairs that are ambiguous to the construction ledger. Shared
source/event contacts are accepted only with exact symbolic IDs and exact
represented coordinates plus an orient3d-certified separating plane. Shared
vertex/edge adjacency is not a blanket exemption; an extra crossing remains a
failure. The same topology/contact pass runs again on rounded f32 coordinates.

Feature checks include all distinct vertex pairs, nonincident vertex/face
distances, and nonincident edge/edge separation. The audit records the minimum
outward-rounded lower bound for the vertex-face and edge-edge families
independently across represented f64 and rounded f32 scans; an absent family
records zero rather than a positive certificate. They are supplementary to the
triangle SAT/contact test; positive feature distances alone never certify an
embedded surface. Each rounded triangle must retain finite area and the sign of
its f64 orientation.

## Cancellation and resource behavior

The output audit checks an atomic token before work, at bounded loop intervals,
and before returning. Upstream source/result reconstruction retains its own
documented polling scope; this does not claim responsive cancellation through
every G0/G1/G2 operation. All counter and allocation arithmetic is checked and
failure returns before a candidate escapes.

## Evidence

- The current output-module suite passes **8** focused tests, including the
  closed-tetra publication gate, binary32 feature collapse, scale-aware
  orientation intervals, and reversed-winding refusal.
- Eleven independent output-oracle tests pass. They cover f32 bit collisions,
  translated spacing, closed interpenetrating shells, shared-vertex crossing,
  vertex-face and edge feature gaps, exact/cap-minus-one limits, immutable
  source-bound provenance tampering, transverse/nested/disconnected/cavity
  candidates, and analytic volumes/incidence/attributes.
- Two private source-contact tests pass: represented rounded-tetra contacts are
  accepted by exact separating planes, while a folded shared-vertex crossing is
  rejected. Existing source-contact regressions remain passing.
- Strict ezee-core all-target Clippy and workspace formatting pass after the
  final source freeze.

The central workspace validation and any later decision/roadmap updates remain
owned by the integration agent. This report does not enable a public command or
modifier and does not close G3.
