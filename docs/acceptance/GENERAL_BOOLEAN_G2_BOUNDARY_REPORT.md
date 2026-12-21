# General Boolean G2 Boundary Qualification Report

This report records the deterministic numerical-boundary checks added for the
diagnostic-only Boolean evaluator. The checks do not certify propagated error,
output geometry, scene dependencies, or transactional Apply.

## Covered boundaries

- The finite f32 source range is sampled at the smallest subnormal, smallest
  normal, unit scale, and maximum finite scale. Each case must either return a
  finite complete diagnostic result with `output_geometry_qualified == false`
  or return a non-empty checked diagnostic. Source meshes remain byte-stable.
- A tetrahedron with a `1e-14` height exercises a near-coplanar/near-parallel
  shell. Solid qualification rejects it because the measured volume cannot
  clear the geometric uncertainty floor.
- Zero geometry budgets and a ray-attempt budget above the fixed sixteen-ray
  sequence are rejected before construction.

## Reproduction

```text
cargo test -p ezee-core --test boolean_extreme_qualification -- --nocapture
```

Result: **3 passed, 0 failed**.

The tests intentionally preserve the current publication boundary. They do not
change `propagated_error_certified`, `output_geometry_qualified`, modifier
availability, or Apply mutation behavior.
