# General Boolean solid qualification

Prepared: 2026-11-04. Status: **bounded source-shell qualification implemented;
the complete G0/G1 and Boolean-construction gates remain open.**

`general_boolean_solid_qualification` is a bounded, read-only source gate. It
retains the complete `general_boolean_source_audit` evidence, groups oriented
triangle records into edge-connected shells, measures each shell's signed
volume with an explicit roundoff bound, and classifies strict containment with
adaptive exact `orient3d` ray predicates. The result does not allocate mesh IDs,
mutate the source, split fragments, or produce a Boolean result.

The qualification contract is deliberately conservative:

- all same-source surface pairs must pass the existing prescribed-contact audit;
- every shell must be a closed oriented edge-connected component;
- each shell's source vertex is tested against every other shell using a bounded
  deterministic ray sequence; edge, vertex, and coplanar hits retry, while
  non-finite predicates and exhausted queries reject explicitly;
- containment must form a strict parent chain with no crossing or overlapping
  shells; disconnected shells have depth zero;
- depth-zero and even-depth shells wind outward, odd-depth cavity shells wind
  inward, and total occupied volume must have a positive, separated sign.

The public report records shell triangle indexes, source-face identity, signed
volume/error bound, containment depth/parent, ray and containment work counts,
and the retained audit digest. The retained audit's own
`shell_containment_checked` field remains false; the separate successful
qualification report records `shell_containment_checked: true`. Ordinary source
ledgers retain `self_intersections_checked: false` and are not upgraded by this
opt-in function.

Defaults retain the source audit's 16,384-triangle, 1,000,000-pair,
1,000,000-candidate, and 262,144-finding caps, plus 256 shells, 65,536 ordered
containment queries, 1,000,000 attempted ray-triangle tests, and sixteen ray
directions per query. The unordered source-pair budget limits the actually
processable triangle count before scanning; these defaults do not promise a
full audit of every 16,384-triangle source. All pair/query counts are prechecked
before their respective loops/matrix allocation. Failed-direction triangle
tests consume the same global ray budget as successful directions. Source
validation and adjacency extraction remain bounded by the source-record limits.

## Predicate and measurement boundary

A containment query starts at an original represented source vertex. The
surface audit and edge connectivity are prerequisites: a connected shell
disjoint from another closed shell has constant inside/outside membership.
Each represented finite segment endpoint is checked outside the complete source
AABB. Adaptive `orient3d` signs decide segment-plane and segment-edge sidedness;
the implementation constructs no ray/plane intersection coordinates. A valid
strict crossing contributes to odd/even parity. The AABB establishes only the
external endpoint; it does not decide point membership. No centroid or
near-integer approximate winding rule is used.

Signed shell volume uses an original shell vertex as reference, an error-free
two-component subtraction decomposition, explicit determinant roundoff bounds,
and a scale floor. Unseparated signs reject. This is a conservative measured
volume contract, not an exact-construction or arbitrary-scale completeness
claim. Rays can remain ambiguous on valid sources after all sixteen attempts;
that outcome is an explicit failure. The input restrictions of the existing
source extractor still apply, including strict editable convex planar faces and
positive, nonzero total signed source volume.

## Focused verification scope

`crates/ezee-core/tests/boolean_solid_qualification.rs` contains eleven cases:

- single and disconnected outward cubes with independently analytic volumes;
- nested cube cavities and depth-two islands, including parent/depth and
  alternating-winding assertions;
- wrong-winding detached and nested shells whose total source volume remains
  positive;
- crossing and touching surfaces rejected by the prerequisite audit;
- sparse near-`u64::MAX` IDs and storage reordering with identical reports and
  immutable inputs;
- separate shell/query/ray/retry caps, exact-cap acceptance, and exhausted rays;
- an analytic tetrahedron with a cube inside its AABB but outside its solid,
  plus a correctly nested cavity;
- affine-sheared/translated nested surfaces with preserved analytic volume;
- invalid limits, non-finite sources, and reversed whole-source rejection.

The focused current suite passes **11 tests / 0 failures** with
`cargo test -p ezee-core --test boolean_solid_qualification`; the two owned Rust
files also pass direct formatting checks. Workspace integration evidence is
recorded separately.

`boolean_solid_nonconvex.rs` adds four independent integer-cell boundary
fixtures. A concave L and a genus-one square ring distinguish a small inward
cavity from an outward solid in an empty notch/through-hole within the outer
AABB. Analytic cell volumes, shell depths, winding, immutable inputs, and
identical reordered reports pass; a determinant-one dyadic shear/translation
preserves those facts. An inward shell in the through-hole rejects as wrong
depth-zero winding. The ring's raw polygon Euler characteristic is zero.
All four tests pass. Two private source-contact tests additionally distinguish
exact vertex-only collinear contact from positive-length overlapping edges in
both coplanar and noncoplanar configurations, in both operand orders.

The added polycube fixtures exposed conservative audit findings on collinear
edges that extend in opposite directions from a shared vertex. The audit now
uses exact supporting-plane or separating-line predicates, then compares closed
intervals on a nonconstant source coordinate. Only singleton contact at the
shared source vertex is prescribed. An independent exact-rational review of
the 18 L and 76 ring contacts and the interval proof found no extra crossings;
same-directed overlapping intervals remain findings.

Broader numerical/nonconvex/genus qualification and sustained/sanitizer/
lower-resource campaigns remain open. This stage returns source evidence only. Fragment splitting,
fragment classification, stitching, modifier lifecycle, and human/agent command
parity remain later stages in the generalized Boolean implementation plan.
