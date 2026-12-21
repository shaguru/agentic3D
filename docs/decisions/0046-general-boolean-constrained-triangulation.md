# 0046: General Boolean constrained triangulation

Date: 2026-11-04. Status: **Spade 2.15.0 selected and integrated for a bounded
diagnostic G2 prototype; full G2/G3 and public Boolean-operation gates remain
open.** This decision supplements the frozen
[construction/event contract](0045-general-boolean-construction-and-event-identity.md).
It does not revise that contract or authorize a final output mesh.

## Decision

Use exactly `spade = "=2.15.0"` behind an EZEE-owned planar-graph wrapper.
Spade supplies constrained Delaunay triangulation (CDT). EZEE owns source and
event identity, conditioning, graph validation, attributes, deterministic
insertion/output order, work accounting, and acceptance checks. A library face
iterator or vertex handle is never a persisted EZEE identity.

The implementation is the pure `general_boolean_fragment_ledger` constructor
in [boolean_fragments.rs](../../crates/ezee-core/src/boolean_fragments.rs). It
rebuilds source and event ledgers from fresh immutable meshes, then returns
per-source-triangle vertices, constraints, and triangle fragments. It allocates
no mesh component IDs and performs no scene command, modifier evaluation,
inside/outside result selection, stitching, or f32 mesh storage.
The fragment constructor does not implicitly run the separate full source
self-intersection audit or source-solid qualifier; later acceptance must retain
their independent evidence.

## Alternatives assessed

| Alternative | Benefits | Cost and rejection reason |
| --- | --- | --- |
| In-tree ear clipping with bridges | Small implementation for one simple polygon; direct control over ordering. | Correct holes, multiple loops, internal cuts, degeneracy, robust visibility, and nonoverlap require a substantial arrangement kernel. Bridging can introduce unsupported diagonals or omit a loop. This is not the selected general G2 algorithm. |
| In-tree CDT or full planar arrangement | Complete control of predicates, ties, memory, and instrumentation. | Much larger correctness and maintenance burden: edge recovery, legalization, degeneracy, constraints, and topology must all be independently qualified. Keep as a possible replacement if the library boundary becomes inadequate. |
| Pinned Spade CDT plus EZEE wrapper | Existing robust-predicate CDT, Rust integration, explicit insertion errors, and constraint-preservation queries. | Requires dependency/license qualification and an explicit numerical/identity wrapper. Spade does not decide Boolean domains or prove EZEE provenance. Selected. |

## Dependency, license, and compiler evidence

The normalized published manifest for Spade 2.15.0 declares edition 2021 and
`MIT OR Apache-2.0`. EZEE includes its unmodified MIT notice in
[spade-2.15.0-MIT.txt](../licenses/spade-2.15.0-MIT.txt). The package registry
checksum recorded in `Cargo.lock` is
`fb313e1c8afee5b5647e00ee0fe6855e3d529eb863a0fdae1d60006c4d1e9990`.

The selected lock graph uses these relevant versions:

| Package | Locked version | Relationship |
| --- | --- | --- |
| spade | 2.15.0 | Exact direct dependency; new package. |
| allocator-api2 | 0.2.21 | New dependency through hashbrown. Its MIT notice is retained in [allocator-api2-0.2.21-MIT.txt](../licenses/allocator-api2-0.2.21-MIT.txt). |
| hashbrown | 0.15.5 | Reused locked package for Spade; another unrelated hashbrown version can coexist in the workspace lock. |
| num-traits | 0.2.19 | Reused locked package. |
| robust | 1.2.0 | Reused exact-pinned predicate package; [MIT notice](../licenses/robust-1.2.0-MIT.txt). |
| smallvec | 1.16.4 | Reused locked package. Spade's manifest requirement is 1.15.1; that is not the resolved lock version. |

Spade 2.15.0 has **no declared `rust-version`** in the inspected published
manifest; registry metadata reports the MSRV as unknown. Its changelog states
that 2.13.0 raised the MSRV to 1.56.1. That historical note does not establish
the current dependency graph's minimum compiler. The project is pinned to Rust
1.88.0. `cargo check -p ezee-core --offline` passed on that pinned compiler after
integration, and the fragment oracle tests compile and pass on it. Claim Rust
1.88.0 compatibility for the observed graph, not an independently verified
minimum compiler of 1.56.1.

Dependency-source evidence was inspected in the local published
`spade-2.15.0` package: `Cargo.toml`, `CHANGELOG.md`, `src/cdt.rs`, and
`src/delaunay_core/math.rs`. The changelog documents stable CDT vertex loading
and nonpanicking `try_bulk_load_cdt` in 2.15.0. The current wrapper uses sorted
incremental insertion and `try_add_constraint`, rather than relying on bulk
loading order. A dependency update must repeat the license, compiler,
determinism, coordinate-range, constraint, and oracle checks.

## Numerical and topology boundary

1. Persisted finite f32 source coordinates promote exactly to f64. G1 canonical
   event points remain guarded f64 constructions. G2 must reuse those points;
   it must not independently intersect triangles or distance-weld endpoints.
2. Each source triangle has a normalized `(beta, gamma)` frame. Its domain is
   the unit right triangle and its normalized area is 0.5. The wrapper checks
   basis conditioning and reconstruction residuals. Robust orientation on
   these computed local f64 values does not make their construction exact.
   The recorded `max_combined_event_error` includes the G1 construction bound,
   frame reconstruction residual, and arithmetic allowance, and is checked
   against `tau/8`. Event construction plus frame error must respect that boundary;
   a local transform cannot relax the G1 tolerance.
3. Spade's robust orientation/incircle implementation uses `robust::orient2d`
   and `robust::incircle`. Its permitted coordinate range is zero, or nonzero
   absolute value in `[2^-142, 2^201]`. Insertion failures propagate as explicit
   diagnostics. Normalizing a triangle helps range, but a tiny nonzero local
   coordinate can still be inadmissible. No `mitigate_underflow`, coordinate
   clamping, jitter, or silent coordinate replacement is permitted. For proved
   source-edge support, paired complementary local barycentric weights keep
   the source boundary exactly collinear; their world reconstruction cost is
   included in the combined guard above. The canonical 3D event is unchanged.
4. Vertices have typed symbolic origins: `SourceCorner(ComponentId)` or
   `Event(u32)`. The source corner order and event identities determine local
   indexes; insertion order is separately sorted by typed symbolic identity.
   A CDT insertion that merges distinct symbolic vertices fails explicitly.
5. Source boundaries, including persisted face-fan diagonals, are constraints.
   An original source edge receives the same canonical event sequence in both
   incident source triangles. Boundary support is symbolic; a near-zero local
   component is not by itself evidence of source-edge identity.
6. Constraints are pre-split at existing canonical graph vertices. Their
   insertion order is sorted by canonical endpoint identities. Proper interior
   crossings without an existing canonical event, duplicate/overlapping edges,
   unresolved T-junctions, near-coincident splits, and dangling or branched
   interior events reject. The wrapper does not ask CDT to invent a new event.
   Spade permits endpoint contact but does not accept arbitrary crossing input
   constraints as an already valid planar graph.
7. Each inserted presplit constraint must exist in the CDT afterward. Every
   source triangle must be covered exactly once. Boundary edges have one use;
   internal edges have two opposite uses. No constraint may disappear merely
   because the resulting total area appears plausible.
8. Triangle winding is preserved. Each returned triangle is cyclically rotated
   to its smallest local vertex index, then triangles are sorted by that tuple.
   This postprocessing supplies EZEE output order independently of library
   handle/face iteration order. Fixed insertion order also fixes the selected
   cocircular tie outcome for this dependency version. It is not a promise
   that an upgraded CDT will choose the same unconstrained diagonal.
9. UV0 is evaluated from the originating source triangle's corner UVs and
   barycentrics; source-face material lineage stays on the triangle record.
   Coincident geometric event positions do not merge per-corner UV seams.
   An absent UV attribute remains absent. Generated normals and final output
   material resolution belong to later result construction.
10. No sliver is silently deleted, and no gap is heuristically filled.
    Degenerate or unresolved tiny fragments reject the entire candidate.

## Loops, holes, and domain selection

A constrained triangulation is a subdivision, not a filled-polygon or Boolean
classification policy. G2 triangulates **the entire source triangle** on both
sides of every closed cut loop. In particular, a loop strictly inside a source
triangle must retain its interior as well as its surrounding region. Dropping
the interior would already remove a valid potential Boolean fragment.

The production oracle exercises a 2x2 square loop strictly inside a right
triangle of area 128. Both the area-4 interior and area-124 exterior survive.
An independent exact integer oracle also describes an area-48 annulus, with
all outer/hole constraints and eight conforming triangles. That annulus is a
domain/coverage reference, not evidence that G2 already removes a Boolean hole.
See [the oracle report](../acceptance/GENERAL_BOOLEAN_FRAGMENT_ORACLE_REPORT.md).

Multiple disjoint or nested loops and disconnected retained domains require
explicit later inside/outside labels and independent coverage evidence. Never
choose the domain by face-iterator order, simple vertex sorting, or an
unqualified parity heuristic. The current single-loop fixture does not certify
every multiple-loop/nested-hole configuration.

## Bounded work and cancellation limits

`GeneralBooleanFragmentLimits` checks fragment, vertex, constraint, planar-test,
and estimated geometry-byte counters with overflow-safe arithmetic. Source and
event construction retain their separate limits. Graph validation and pairwise
coverage checks charge planar tests, and output/scratch accounting is charged
before the corresponding construction work. A limit overrun returns an error;
no partial ledger or scene mutation is committed.

The geometry-byte counter is conservative application accounting, not allocator
instrumentation or measured process RSS. Spade's internal operation count and
allocator calls are not individually charged to the planar-test counter.
Current representative weights are 4096 bytes per fragment vertex, 1024 per
constraint, 512 per fragment, and 1024 per source-triangle record, with separate
event/segment incidence and scratch charges. These weights are accounting
allowances, not measured struct sizes or hard allocator limits.
Finite input caps bound the accepted problem size but do not constitute a hard
wall-clock guarantee. The synchronous public constructor currently has no
cancellation token. Responsive cancellation, a qualified scheduling boundary,
and defensible memory/time envelopes remain requirements before a long-running
interactive Boolean command is enabled.

## Acceptance boundary

The decision and focused tests establish a pinned, tested diagnostic fragment
prototype. They do not close full G0/G1, full G2, or G3. The following remain
separate gates: broader nonconvex/multiple-loop qualification, complete solid
classification, kept-fragment selection, stitching, f32 representability and
output quantization, watertight manifold output validation, atomic scene commit,
and public command/modifier behavior. Frozen acceptance manifests and roadmap
gates must be updated only by the integration owner with current evidence.
