# General Boolean source and triangle-pair groundwork

Date: 2026-11-04. Status: **implemented diagnostic groundwork; G0/G1 partial**.

`general_boolean_ledger` in `crates/ezee-core/src/boolean_general.rs` accepts
two borrowed source meshes and explicit work limits. It returns deterministic
source triangle records and cross-source pair diagnostics. It does not return
an edited mesh, consume IDs, create a scene command, or change the existing
box/disjoint APIs.

## Implemented boundary

- Source faces pass the existing strict editable validator; sources must have
  closed local topology and finite outward total volume. Fan triangles retain
  operand, source face and triangle identity, corner IDs, positions, UV0, and
  material slot. Original source records remain untouched.
- Triangle order follows source face ID and the persisted first-corner fan.
  Vertex/face storage reordering and sparse high IDs do not change the ledger.
- Inclusive source/triangle AABBs produce stable candidate pairs. An overall
  separated source AABB avoids triangle pair work. A deterministic X-axis
  sweep retains active source intervals and tests only cross-source pairs
  whose X intervals overlap at the declared tolerance. Each full primitive
  AABB test is charged to its explicit budget; the final candidate list stays
  sorted by source triangle identity. Worst-case overlapping intervals still
  require quadratic work and fail explicitly at the cap.
- Adaptive `orient3d`/`orient2d` predicates classify represented source values.
  Plane-cut projections use guarded `f64` construction. Pair classes remain
  `disjoint`, `transverse`, `coplanar_overlap`, `tangent`, or `ambiguous`.
  Coplanar/contact/ambiguous diagnostics are not accepted CSG results.
- Defaults allow 16,384 triangles per operand, 1,000,000 AABB pair tests,
  1,000,000 candidate pairs, and 262,144 non-disjoint diagnostic events.
  Checked limits fail before returning a partial ledger.

The `self_intersections_checked` field is explicitly false. Local closure and
positive total volume do not establish absence of distant self-intersections,
proper shell nesting, or correct winding of every disconnected shell. Callers
must not treat this source record as a fully qualified general Boolean solid.

## Opt-in source surface audit

`general_boolean_source_audit` now inspects every unordered triangle pair
under separate deterministic pair/candidate/finding limits. Shared source
vertices and edges are accepted only when supporting-plane or projected
predicates restrict contact to that support. Extra adjacent overlap remains a
finding. `ReportFindings` returns the diagnostic record; `RejectFindings`
returns a structured error. Exceeding a finding cap errors explicitly.

The audit retains a source triangle-record BLAKE3 digest and leaves
`shell_containment_checked: false`. The ordinary ledger still leaves
`self_intersections_checked: false`. Clean surface diagnostics do not prove
shell nesting, cavity orientation, or complete general-solid qualification.
Eleven focused tests include analytically intersecting closed shells and a
folded adjacent-triangle overlap fixture. See [the implementation note](G0_G1_IMPLEMENTATION_NOTE.md).

## Verification scope

`boolean_broad_phase.rs` compares accelerated candidates and charged work
against an independent Cartesian oracle over raw source records, including 64
rotations, inclusive boundary ties, and storage reorderings. A 1,536-triangle
per-source fixture reduces more than 2.3 million Cartesian combinations to
fewer than 20,000 full AABB tests. Exact work/candidate caps and cap-minus-one
failure preserve both sources. These are work-count facts, not wall-clock
performance measurements.

`boolean_general_preflight.rs` covers source attributes, immutable inputs,
sparse/reordered IDs, stable serialization, rotated transverse candidates,
AABB false positives, exact coplanar/tangent cases, near-contact ambiguity,
malformed/nonplanar/degenerate/open/reversed sources, and work-budget failures.

`robust_predicate_contract.rs` uses a determinant-one cancellation fixture,
finite `f32` exponent extremes, and an independent `i128` determinant oracle
for 2,048 tetrahedra. Dependency/license and numerical boundaries are in
[decision 0044](../decisions/0044-general-boolean-predicate-boundary.md).

The Boolean-pair seeded campaign now also evaluates diagnostic ledgers for its
original and rotated box sources, compares raw-record volume/provenance facts,
checks storage-reordering determinism, and hashes the complete diagnostic
outcomes for independent process replay. That extends diagnostic coverage; it
does not turn the campaign into a general-CSG qualification.

The source-audit integration extends those witnesses with full-pair counts,
clean-source findings, source-record identity, and storage-reordering checks
for each original and rotated cube. Sources remain byte-equivalent afterward.

Final integration evidence is recorded separately in
`artifacts/validation-general-ledger-session-20261104.json`.

The earlier ledger-session candidate's focused suite passed **8 tests**, and the predicate suite
passes **3 tests**. The full workspace passes **648 tests / 0 failed /
15 ignored**, strict Clippy and formatting. A fresh four-family smoke passes
**512 scheduled cases / 2,048 evaluations** with all process replays verified,
zero findings, and stable candidate identity. The read-only evidence verifier
accepted that capture against its recorded source. After source-audit changes,
this capture is historical evidence. Artifacts:
`artifacts/robustness-ledger-session-smoke-20261104/campaign.json` and
`artifacts/robustness-ledger-session-smoke-verification-20261104.json`.
This remains a short seeded diagnostic record; sustained qualification stays
open.

## Remaining work

The separate source-shell qualifier now checks audited shell containment and
alternating orientation with bounded exact-predicate ray queries; its scope is
recorded in [the solid report](GENERAL_BOOLEAN_SOLID_QUALIFICATION_REPORT.md).
This does not upgrade the ordinary ledger or qualify arbitrary output geometry.

Complete broader numerical/source qualification, constructed event
identity and its independent evidence, shared-edge endpoint ordering, fragment graphs and triangulation,
solid classification, stitching, output qualification, scene dependencies,
and a non-destructive Boolean modifier. No general command/API/native control
is exposed by this groundwork. The combined stage gates in
[the implementation plan](GENERALIZED_BOOLEAN_IMPLEMENTATION_PLAN.md) remain
open.
