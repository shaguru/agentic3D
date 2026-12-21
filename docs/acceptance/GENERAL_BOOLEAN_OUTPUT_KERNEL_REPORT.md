# Represented output audit and disposable binary32 candidates

Prepared: 2026-11-04. Status: **bounded implementation centrally validated;
full G3 and public Boolean workflow qualification remain open**.

## Implemented path

`general_boolean_output_graph_audit` inspects a caller-supplied disposable graph
without trusting completion flags. It checks unique symbolic vertex identities,
finite coordinates, distinct nondegenerate triangles, opposite edge incidence,
connected vertex fans, prescribed shared contact, nonadjacent surface pairs,
and represented feature separation. It repeats geometry/topology checks after
the actual f32 downcast and checks orientation agreement between each original
and rounded triangle. Generic graph evidence does not establish source lineage.

`general_boolean_output_audit(left, right, result, limits)` rebuilds the entire
f64 result from current immutable sources under explicit reconstruction limits.
Full result equality binds coordinates, operation decisions, source/event/
fragment identity, source qualification records, triangle provenance, UV corners,
material slots, and reversal. Copying a digest or changing serialized flags
cannot authorize a modified graph. The audit then examines both represented
surfaces. Its cancellation variant and upstream result reconstruction poll the
same shared token at cooperative work boundaries. Allocator growth, individual
third-party calls, and destruction remain indivisible; no hard latency/RSS
bound is claimed. See [the cancellation review](GENERAL_BOOLEAN_CANCELLATION_REVIEW.md).

`general_boolean_mesh_candidate` performs fresh result construction and that
source-bound audit, then creates a disposable editable f32 Mesh. It prechecks
the complete all-new component ID range at the target allocator watermark,
copies canonical vertices followed by result triangles, retains per-corner UVs
and material slots, and clears corner normals. It checks the final allocator
watermark against the preflight plan. Source allocators remain unchanged even
on success. Finally it runs `Mesh::validate` and fresh solid qualification on
the rounded candidate rather than trusting f64 shell flags.

The result and audit reconstruction policies must match. An explicit policy
mismatch rejects; no caller limit is silently widened. The rounded solid has
its own independent limits because it can contain more triangles than a source.
Candidate copying polls cancellation before each vertex/face and between phases.
No scene mutation, schema change, modifier, or native/Python/CLI/MCP command is
introduced by these Rust APIs.

## Geometry and precision boundaries

The represented-output budget follows the diagnostic proposal recorded in
[decision 0047](../decisions/0047-general-boolean-represented-output-audit.md).
It records source scale/magnitude, finite-neighbor f32 spacing, the error budget,
feature/merge thresholds, and a separate engineering construction allowance.
Finite rounding and actual round-trip displacement are mandatory. Binary32
extrema use their finite inward neighbor; zero/subnormal spacing uses `2^-149`.
Exact persisted source-corner coordinates have no construction displacement;
constructed events retain their separate allowance.

Source predicates and guarded f64 construction remain separate contracts.
Output thresholds never relax G1 `tau/8` or authorize a coordinate-distance
weld. Triangle altitude has distance units and is compared with the feature
threshold; squared area is not compared with an incompatible distance budget.

Surface checks combine conservative separating-axis projections with existing
exact-predicate triangle classification and explicit symbolic shared-contact
proofs. A known shared edge/vertex is exempt only when geometry proves contact
is confined to that simplex. Auxiliary finite represented planes through shared
coordinates are accepted only after robust orientation signs certify opposite
halfspaces. Neither proximity roots nor blanket adjacency skipping are used.
Unresolved contact or intersection rejects.

Nonincident vertex-face and edge-edge checks supplement all distinct-vertex
separation. Vertex-face projection refuses ill-conditioned bases and subtracts
roundoff allowances. Edge-edge projection axes establish conservative separation
estimates. These guards are engineering error accounting, not certified
directed-rounding interval arithmetic. Full propagated event/classification/
conversion proof remains open.

## Work, memory, and failure behavior

Limits independently bound output vertices/triangles, two represented surface
pair passes, vertex pairs, feature tests, and weighted scratch accounting.
Checked pair totals precede pair work; counts/products cannot wrap. Upstream
source/event/fragment/result and rounded-solid limits remain separate.
The candidate's checked weighted allowance includes retained result/audit
accounting and candidate mesh/ID storage categories. It is not a process RSS,
allocator peak, or end-to-end performance certificate.

Nonfinite/overflowing downcasts, collapsed vertices, unresolved orientation,
surface intersections, insufficient feature gaps, malformed topology, changed
provenance, exhausted IDs, budgets, and cancellation all return explicit errors.
Both source byte streams and allocator watermarks remain unchanged. All returned
Mesh IDs belong only to disposable candidate storage; scene commit has not been
implemented by this path.

## Evidence and remaining work

Independent oracle and review evidence is maintained separately in
[the oracle report](GENERAL_BOOLEAN_OUTPUT_ORACLE_REPORT.md) and
[the review](GENERAL_BOOLEAN_OUTPUT_REVIEW.md). The production lane's
[qualification details](GENERAL_BOOLEAN_OUTPUT_QUALIFICATION_REPORT.md) record
the audit thresholds and private controls. Main-owned candidate tests cover
exact versus exhausted ID capacity near `u64::MAX`, exact byte caps, mismatched
reconstruction policies, pre-cancel, source immutability, storage reordering,
and fresh-process replay of all three operations including allocation plans.
Central integration results are recorded after source freeze in
`artifacts/validation-g3-output-20261104.json`.

Final frozen-source validation passes 761 Rust tests, zero failures, and
15 ignored across 81 suites. Workspace formatting, compilation, and strict
all-target Clippy pass. Source and test hashes were checked after every stage.

`binary32_candidate_checked` records the completed bounded conversion plus
rounded Mesh/solid checks. `complete` does not close G3. Both
`output_geometry_qualified` and `propagated_error_certified` remain false.
The generic audit also leaves `provenance_checked` false; only fresh-source
reconstruction establishes that additional evidence.

Remaining gates include rigorous interval propagation, complete numerical/
contact and operation/permutation coverage, responsive upstream cancellation,
measured resource envelopes, scene dependencies/transforms/cache invalidation,
modifier preview/Apply atomicity, and shared public human/agent surfaces. The
existing box commands retain their separate versioned input/output contract.
