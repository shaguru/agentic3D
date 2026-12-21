# 0044: Adaptive source predicates for general Booleans

Date: 2026-11-04

Status: predicate dependency selected and exercised; G0 and G1 remain partial.

## Problem

The axis-aligned box kernel does not need arbitrary triangle intersections.
The next general kernel does. Direct floating-point determinants can lose a
nonzero orientation sign through cancellation, and a geometric epsilon cannot
recover that sign. A wrong sign can omit an intersection or join unrelated
surfaces before splitting begins.

## Decision

Pin `robust` to version `1.2.0` in `ezee-core` and retain its crates.io checksum
in `Cargo.lock`. Use its adaptive `orient3d` and `orient2d` predicates when
classifying represented source triangles and projected coplanar triangles.
Keep the existing box and disjoint Boolean contracts unchanged.

The package is a Rust port of Jonathan Richard Shewchuk's adaptive predicates,
maintained by GeoRust. Its manifest declares edition 2021 and
`MIT OR Apache-2.0`; it has no runtime dependencies and no build script. We
select its MIT terms and retain the original notice in
[robust-1.2.0-MIT.txt](../licenses/robust-1.2.0-MIT.txt). The repository's
Windows packaging copies `docs/`, including this notice. This is the dependency
and notice review for this addition, not a license audit of the entire project.

Source triangle coordinates originate in finite persisted `f32` values and are
converted exactly to `f64`. That exponent range avoids the overflow/underflow
conditions that prevent an unrestricted promise for arbitrary `f64` inputs.
The exact-sign claim concerns those represented values. It does not recover
features already lost when coordinates were stored in `f32`.

Adaptive predicates do not provide exact intersection coordinates. Plane-cut
parameters and projected intervals are constructed in `f64`; inconsistent
signs, near-zero distances, near-parallel planes, non-finite intermediates,
and intervals inside the declared ambiguity budget must remain explicit
`Ambiguous` findings. The current ledger is diagnostic groundwork and cannot
be treated as an accepted general Boolean solid.

The initial general preflight preserves the source face's first-corner fan
triangulation, UV seams, material slot, source IDs, and deterministic triangle
identity. Existing strict mesh validation retains its own planarity tolerance;
triangulation does not silently alter the persisted source mesh.

## Verification

`crates/ezee-core/tests/robust_predicate_contract.rs` checks:

- a determinant-one integer fixture whose direct `f64` determinant cancels to
  zero while the adaptive predicate retains its sign;
- signs and finite results at subnormal, minimum-normal, unit, and maximum
  finite `f32` scales;
- 2,048 tetrahedra against an independent `i128` determinant oracle.

The focused dependency contract passes three tests on the pinned Rust 1.88
Windows toolchain. Integration results are recorded separately so this decision
does not imply unsupported platforms were qualified.

## Remaining numerical and kernel work

G0 still requires a reviewed constrained-triangulation decision, constructed
intersection error bounds, shared endpoint identity and ordering, shell
containment/orientation rules, work budgets for later phases, and a canonical
fixture manifest. G1 still requires complete source self-intersection checks
and a shared construction ledger. Fragment splitting, classification against
solids, stitching, and scene-aware Boolean modifiers remain later stages in
[the implementation plan](../acceptance/GENERALIZED_BOOLEAN_IMPLEMENTATION_PLAN.md).
