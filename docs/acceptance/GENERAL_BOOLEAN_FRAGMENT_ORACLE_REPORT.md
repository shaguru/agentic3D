# General Boolean fragment oracle report

Prepared: 2026-11-04. Status: **7 independent oracle controls and 4 production
fragment-oracle tests pass; complete G2/G3 and public Boolean-operation gates
remain open.**

The selected CDT decision is
[ADR 0046](../decisions/0046-general-boolean-constrained-triangulation.md).
This report distinguishes tests of the oracle itself from tests of the actual
public `general_boolean_fragment_ledger` output. A hand-built triangulation
passing its own contract is not production triangulation evidence.

## Independent integer controls

[boolean_fragment_oracles.rs](../../crates/ezee-core/tests/boolean_fragment_oracles.rs)
does not call any production fragment API. It uses small integer coordinates,
integer orientation and shoelace/determinant calculations, canonical edge
incidence, and an exact integer separating-axis test for triangle interiors.
The selected coordinate bounds keep the intermediate arithmetic within the
test types; this is not a general arbitrary-magnitude integer geometry library.

| Control | Analytic expectation and verified invariant |
| --- | --- |
| Oblique dyadic tetrahedron | Corners `(0,0,0)`, `(4,0,0)`, `(1,4,0)`, `(0,1,4)` give determinant 64 and volume `64/6`. Outward surface determinant sum is 64, with four distinct source-face/corner provenance tuples. |
| Persisted quad fan | A 4x4 square has doubled area 32. The persisted first-corner diagonal is required, both source triangles retain their corner lineage, boundary edges have one use, and the diagonal has two. Canonical provenance/geometry order survives reversed fragment order. |
| Closed-loop annulus | The outer 8x8 square minus the inner 4x4 square has area 48, doubled area 96. Four conforming trapezoids split into eight triangles; every outer/hole edge has one use, every other edge has two, no pair overlaps in positive area, no T-junction exists, and no triangle enters the hole. |
| Duplicate/missing-constraint controls | Duplicate geometry with identical provenance rejects. Distinct fragments may legitimately share original source provenance. A required unrepresented crossing diagonal rejects. |
| Matching-area overlap control | Two coincident triangles with different source labels and the expected total area still reject for positive-area overlap. Total area alone is insufficient. |
| T-junction control | A complete square whose one diagonal half is subdivided and the incident half is not rejects despite correct total area and nonoverlapping triangle interiors. |
| Constraint-chain control | Forward/reversed collinear chains cover a required edge; a positive-length gap rejects. Coverage does not require an unsplit long edge when a valid chain exists. |

Source provenance alone is not fragment identity: several distinct valid
fragments may come from the same source triangle and original corner tuple.
The duplicate control therefore includes canonical fragment geometry. The
conforming hole fixture also verifies boundary incidence rather than relying
on a matching area sum.

## Production output checked independently

[boolean_fragment_production_oracles.rs](../../crates/ezee-core/tests/boolean_fragment_production_oracles.rs)
calls the exported constructor on fresh meshes. It computes local oriented
areas from returned vertices, compares each fragment's reported area, sums
coverage against analytic source area 0.5, checks pairwise triangle overlap by
an independently implemented separating-axis test, checks full constraint
coverage by collinear edge chains, verifies boundary/internal edge incidence,
and rejects unsplit fragment T-junctions. Source-face IDs, persisted fan index,
source-corner IDs/positions, material lineage, finite barycentrics, barycentric
sum/range, and reconstruction from source positions are checked separately.

The independent f64 checks use explicit conservative tolerances: normalized
area/coverage `1e-10`, reported-sum agreement `1e-12`, point reconstruction
`1e-9`, and normalized SAT/collinearity scale `1e-12`. They are regression
oracles for these well-conditioned fixtures, not exact predicates for all
possible floating-point geometry. The integer controls exercise the corresponding
failure modes without those floating-point tolerances.

| Production fixture | Observed acceptance evidence |
| --- | --- |
| Disjoint persisted quad-fan cubes | Two side-2 cubes separated by an X translation of 5. Exactly 24 source-triangle records and 24 fragments. Every record covers its own source triangle, keeps its persisted fan lineage, and retains three source-boundary constraints. A persisted face diagonal remains an independent boundary in each incident source triangle. |
| Transverse closed curve across cube faces | Side-2 cubes shifted by `(0.8,0.4,0.2)`. Every source triangle is completely covered. Each unique intersection segment occurs in both participating operands; the event graph has degree two at every event and is connected, proving one closed cycle. All source constraints are represented by fragment edge chains. |
| Byte replay | Repeated fresh construction of that transverse fixture produces equal ledgers and identical JSON bytes. No claim about other architectures or future CDT versions follows from this one replay fixture. |
| Detached cut loop strictly inside one source triangle | A tetrahedron with horizontal source triangle `(0,0,0),(16,0,0),(0,16,0)` and fourth point `(0,0,-16)` is cut by a side-2 cube centered at `(4,4,0)`. The resulting square `x,y=[3,5], z=0` has eight canonical loop events, all strictly inside the source triangle, each with cut degree two. The source triangle retains both normalized area `4/256` inside the loop and `124/256` outside, totaling `128/256=0.5`. Thus the CDT preserves a detached closed constraint loop without discarding its interior or filling over its boundary. |

The last fixture is a direct production check of the failure mode that a
boundary-only polygon splitter would miss. It tests G2 subdivision of both
regions; it does not test a final Boolean hole or inside/outside selection.

## Executed validation

On the workspace's pinned Rust 1.88.0:

```text
cargo test -p ezee-core --test boolean_fragment_oracles --test boolean_fragment_production_oracles
```

Result: **7/7 integer controls and 4/4 production-oracle tests passed**. Panic
messages under `--nocapture` are expected only inside the explicit negative
controls; the test results themselves pass. The following checks also passed
against the stabilized source:

```text
cargo fmt --check
cargo clippy -p ezee-core --test boolean_fragment_oracles --test boolean_fragment_production_oracles -- -D warnings
```

The integration owner also observed `cargo check -p ezee-core --offline` pass
after pinning Spade 2.15.0 on Rust 1.88.0. This report's tests operate on the
actual registered production module, rather than a mock fragment constructor.

## Limits and remaining evidence

These tests do not prove complete Boolean mesh construction. The following
must remain open or be supplied by separately identified current evidence:

- actual cut-fragment UV interpolation, per-corner UV seams, material lineage,
  and canonical event-point equality across both operands; the independent
  review lane owns additional adversarial attribute checks;
- cut segmentation of a persisted fan diagonal on both incident triangles,
  including non-dyadic parameters and reversed input order;
- multiple disjoint/nested loops, nonconvex sources, and disconnected retained
  regions, with analytic or independent reference coverage;
- exact-minus-one work-cap failures and unchanged source/scene state on every
  failure; the review lane owns the current cap/atomicity suite;
- cancellation and an interactive scheduling boundary, actual memory/time
  qualification, and seeded campaigns for the new fragment stage;
- retained-fragment classification, stitching, f32 quantization/representability,
  watertight manifold output, shell orientation, and analytic Boolean volume
  identities for the final mesh;
- final source/solid qualifications and source/event/fragment identity links
  surviving through result validation and atomic scene commit.

No roadmap checkbox or frozen G0/G1 fixture manifest is changed by this report.
The source-solid and numerical/event gates remain distinct from successful
fragment triangulation. The fragment constructor does not implicitly call the
separate full source self-intersection audit or source-solid qualifier. Its
recorded `max_combined_event_error <= tau/8` is a construction guard, not that
missing source/solid qualification.
