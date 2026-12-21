# G3 output qualification review

Prepared: 2026-11-04. Status: **bounded represented-output audit reviewed;
publishable output qualification and the general public Boolean workflow remain open.**

This review applies to the proposed f64-to-f32 output audit following the
bounded result prototype. The audit may strengthen evidence for a source-bound
candidate, but it must not make `output_geometry_qualified` true until all
declared numerical, topology, provenance, and lifecycle gates are complete.

## Required API boundary

An output audit cannot certify an arbitrary deserialized result struct. Result
metadata, source digests, triangle provenance, `complete`, and any claimed
qualification flags are untrusted inputs. The accepted boundary must bind the
candidate to immutable `left` and `right` source meshes and the operation, then
rebuild or independently verify fresh source qualification, the fragment/event
ledger, and every retained result triangle. A result-only helper may be useful
for internal geometry checks, but it must be explicitly unqualified and must
not publish a success flag.

The source-bound audit must verify:

- source and fragment digests are recomputed from the current persisted inputs;
- each output triangle references one source triangle and one retained decision;
- source barycentrics, event/support identity, operand, face/triangle index,
  material slot, UV corners, reversal, and fragment index agree with the fresh
  ledger; and
- every symbolic vertex maps to one finite represented f64 point. Equal source
  corners/events may share only their prescribed identity; unrelated equal or
  near-equal coordinates must not be welded.

No helper may accept a caller-provided `GeneralBooleanSolidQualification` as
proof. A source mesh and its output candidate remain immutable during auditing.

## f32 round-trip contract

The proposal in `GENERAL_BOOLEAN_NUMERICAL_CONTRACT.md` defines diagnostic
quantities `B`, `D_feature`, `D_merge`, and `R32`. The implementation must make
their status explicit and checked:

1. Every f64 point must be finite and convert to finite `f32` in all axes.
2. The represented f32 point must round-trip to f64 with residual `R32 <= B`.
3. Distinct nonincident symbolic features must not collapse after conversion.
   This includes source corners, event vertices, source-edge/event points,
   event/event points, and feature-to-opposite-face distances.
4. Near `f32::MAX`, zero, subnormal, signed-zero, and translation-heavy inputs
   use the actual Rust round-to-nearest conversion and finite-neighbor spacing;
   `f32::INFINITY` or a guessed constant is never accepted.
5. Downcast triangles must remain nondegenerate, preserve finite area and shell
   orientation, and pass the independent topology audit. A successful f64 audit
   does not imply a successful f32 audit.

`D_merge` never authorizes distance-only welding. Required feature identity is
  symbolic first; geometric separation is a rejection test after quantization.
The proposal constants are engineering diagnostics until certified propagated
intervals and represented-input fixtures are reviewed.

## Embedded geometry checks

The audit must check the downcast graph rather than only counts or reported
shells:

- finite nonzero-area triangles and distinct corners;
- no duplicate triangles after canonical index ordering;
- every undirected edge has exactly two opposite uses;
- every vertex link is one connected closed fan;
- strict shell containment/orientation and positive occupied volume in the
  source-bound Mesh candidate wrapper;
- nonadjacent triangle-triangle intersection, including edge-edge and
  vertex-face cases, with exact/guarded predicates and bounded retries; and
- adjacent source triangles are exempt only for their exact prescribed shared
  edge/vertex. Adjacent pairs with extra overlap, a T junction, a coplanar
  area, or an unresolved tangent must reject.

An AABB miss is only a broad-phase skip. A tolerance-expanded AABB hit requires
the full triangle feature test. Coplanar overlap and uncertain contact are
explicit failures, never disjoint. The audit must reject a closed-looking graph
with a crossing between nonadjacent triangles.

## Limits and lifecycle

All pair, feature, output-vertex/triangle, topology, byte, and f32 audit work
must use checked counters and preallocation caps. Pair-count and matrix-size
caps precede quadratic allocation. Cancellation is phase-aware and must drop
the disposable candidate before publication; long pair loops need a defined
polling interval before claiming responsive cancellation.

This stage must not consume persisted `Mesh` component IDs, mutate either
source, write a scene, or expose a modifier/command. A disposable Mesh wrapper
may assign fresh IDs from the target watermark inside a separate candidate,
after prechecking the entire vertex/face allocation range. It commits only
through the later atomic scene transaction. Failed output qualification leaves source bytes,
allocators, history, selections, and revision unchanged.

## Required independent evidence

Independent tests must use raw analytic geometry rather than merely calling the
production validator. They should include separated and nested shells,
disconnected components, a cavity/island, a nonadjacent crossing that preserves
edge incidence, collapsed distinct f32 events, translation-induced f32 spacing,
vertex-face and edge-edge near contacts, reversed difference provenance, UV and
material lineage, source storage reorder, exact caps, cap-minus-one, and
pre-cancel/late-cancel immutability. Each accepted case must inspect the
downcast graph independently; each ambiguous or collapsed case must fail before
publication.

## Current disposition

The represented-output audit and disposable Mesh candidate meet the bounded
review boundary described here. The generic graph helper has no source or solid
authority: it leaves `provenance_checked` false. The source-bound helper
reconstructs the full f64 result, compares all diagnostic fields, then audits
the represented f64 and rounded-f32 graphs. The Mesh wrapper additionally runs
fresh rounded-solid qualification. Both publication and propagated-error flags
remain false. G3 interval certification and G4 scene/modifier work stay open.

The initial `boolean_mesh_result.rs` wrapper has been reviewed directly. It
rebuilds the result from immutable inputs, invokes a source-bound output audit,
prechecks the complete target watermark plus vertex/face ID range, creates a
separate all-new-ID Mesh, preserves source triangle UV/material lineage, clears
corner normals, and runs both `Mesh::validate` and fresh rounded-coordinate solid
qualification. It polls cancellation while copying and before returning. These
are suitable candidate boundaries. They do not certify the ideal-CSG
construction, scene commits, or a complete resource/performance envelope.

## Initial implementation findings

The first `boolean_output.rs` draft did not compile and was returned for repair:
constant `powi` calls are not const on the pinned toolchain, a local `point`
binding shadows the conversion helper, a float accumulator needs an explicit
type, and the candidate wrapper references a nonexistent nested `result` limit.
These integration defects were repaired before the focused passing runs.

The geometric review also found substantive gates that must be resolved before
the module can be called a qualification audit. The pair loop must check folded
or crossing triangles that share one or two symbolic vertices; adjacency alone
does not prove prescribed contact. The rounded f32 graph needs its own edge/fan
closure and nonadjacent triangle-intersection pass, rather than only per-vertex
round-trip and per-triangle area checks. Symbolic vertex keys must be unique and
map to one point; repeated linear key searches must not hide conflicting points
or evade charged work. Fresh fragment provenance must compare every output
triangle's source fragment, event/support identity, UV/material data, reversal,
and coordinates; source digests and retained counts alone are insufficient.

Budget validation must reject nonfinite values explicitly, including NaN
feature gaps and spacing. Negative f32 extrema require finite-neighbor spacing
in the correct direction; calling `next_down(f32::MIN)` reaches negative
infinity and cannot define a finite output budget. These findings leave all
publication flags false; all listed draft defects have now been repaired and
covered by code review plus the focused tests below.

The rewritten body repairs the initial compile/validation structure: it now
checks finite positive budget values, duplicate symbolic keys and zero source
corner IDs, f64 and rounded-f32 vertex fans and pair contacts, dimensionally
correct triangle altitude, vertex-face and edge-edge separation, and explicit
per-triangle orientation agreement. It reuses the existing exact prescribed
contact policy rather than the initial custom triangle intersection routine.
The source-bound entry point now reconstructs the full result from fresh meshes
and compares every result field before setting `provenance_checked`.

Independent fixtures exposed a conservative refusal for valid
generated tetrahedron fragments meeting at one vertex. An exact represented
coordinate plane separates those triangles, but the older prescribed-contact
helper recognizes only a narrower set of triangle supporting planes. The fix
must prove opposite closed coordinate half-spaces with at least one triangle
meeting the plane only at the shared vertex; numerical proximity or adjacency
alone cannot authorize a contact. The exact proof below repaired that refusal
and the independent 11-test oracle suite now passes.

The correction is now a reusable `exact_separating_shared_contact` proof in
`boolean_general.rs`, used by both output-pair checking and the fresh rounded
source audit. The review checked its geometric argument directly. Symbolic IDs
locate equal represented common endpoints; each finite candidate plane contains
those actual shared coordinates. Exact `orient3d` signs place the two convex
triangles in opposite closed half-spaces, and every nonshared vertex of at least
one triangle must lie strictly off the plane. Thus that triangle meets the
plane only at the prescribed shared vertex or shared edge, so the pair cannot
intersect elsewhere. Constructing candidate planes inexactly is safe for this
argument because predicates certify the plane actually represented, rather than
an intended ideal plane. Degenerate planes produce no strict side and cannot
authorize a contact. No epsilon weld or blanket shared-topology exception is
introduced. Existing folded/overlap negative controls must continue to pass.

The review regression suite adds five independent boundary tests: every
nonfinite/nonpositive budget threshold is rejected without mutating the graph;
duplicate symbolic keys and zero source IDs fail before geometry authority;
finite-neighbor spacing is correct at both signs of `f32::MAX`; and signed-zero
plus subnormal inputs retain the minimum binary32 spacing. A fifth control
uses exactly representable small source corners to verify they do not pay
the construction displacement allowance reserved for event vertices. Generic
graph evidence still cannot establish that a corner came from a source; the
source-bound full reconstruction supplies that authority.

Executed checks:

```text
cargo test -p ezee-core --test boolean_output_review_regressions --locked --offline
cargo clippy -p ezee-core --test boolean_output_review_regressions --locked --offline -- -D warnings
cargo test -p ezee-core --test boolean_output_oracles --locked --offline
cargo fmt --all -- --check
```

The review suite passes **5/5**, the independent oracle suite passes **11/11**,
strict targeted Clippy passes, and workspace formatting is clean. The
folded-positive-volume octahedron negative control continues to reject extra
shared-vertex contact. Central workspace evidence is owned separately by the
integration lane.

The remaining limits are material: distance and SAT error allowances are
engineering bounds, not directed-rounding interval certificates; graph
embedding checks are bounded by declared pair/feature caps; full extreme/
near-degenerate and operation-permutation campaigns remain open; and upstream
cancellation is phase-only. Mesh candidate IDs exist only in disposable memory.
No source mutation, scene history transaction, modifier, schema migration, or
public human/agent command is enabled by this work.
