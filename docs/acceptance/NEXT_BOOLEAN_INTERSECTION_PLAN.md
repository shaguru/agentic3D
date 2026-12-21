# Next Boolean intersection boundary

Status: **bounded axis-aligned box slice implemented; generalized CSG remains
open**. The current core implements `boolean_axis_aligned_boxes` for verified
eight-corner, six-quad boxes and retains `boolean_union_disjoint` for general
separated solids. Arbitrary polygon splitting, rotated inputs, and a Boolean
modifier still require a later kernel.

## Canonical fixture

Use two outward-oriented, closed cubes with side length `2`:

- `left`: `[-1, 1] x [-1, 1] x [-1, 1]`;
- `right`: `[0, 2] x [-1, 1] x [-1, 1]` (translated by `+1` on X).

The independent oracle in
`crates/ezee-core/tests/boolean_intersection_contract.rs` requires:

| result | bounds | volume | vertices | edges | faces | triangles | boundary edges |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| intersection | `[0,-1,-1]` to `[1,1,1]` | 4 | 8 | 12 | 6 | 12 | 0 |
| left difference | `[-1,-1,-1]` to `[0,1,1]` | 4 | 8 | 12 | 6 | 12 | 0 |
| right difference | `[1,-1,-1]` to `[2,1,1]` | 4 | 8 | 12 | 6 | 12 | 0 |

The union volume identity is `8 + 8 - 4 = 12`. The expected outputs are
closed, outward-oriented solids. Future tests must also verify deterministic
IDs, face winding, UV/corner-normal/material lineage, and atomic scene
transactions.

## Current behavior and explicit gate

- [x] Classify the fixture as `overlapping` with a finite tolerance.
- [x] Record the analytic intersection and ordered-difference oracle.
- [x] Preserve the stable diagnostic that the legacy disjoint-union preflight
      rejects overlapping operands; callers use the bounded box API for this
      supported fixture.
- [x] Keep the disjoint union command from silently treating overlap as a
      disconnected concatenation.
- [x] Implement versioned `mesh.boolean_boxes` union, intersection, and ordered
      difference semantics and expose them through scene/API/native surfaces.
- [x] Split the bounded box arrangement into cells, classify occupied cells,
      stitch exposed faces, and validate manifold incidence and signed volume.
- [x] Replace the ignored oracle hand-off test with production operation calls
      and retain this fixture as a release regression.
- [ ] Implement generalized arbitrary-mesh face splitting, fragment
      classification, intersection-loop stitching, and a robust Boolean
      modifier.

The box operation is a real implementation for its explicitly bounded input
contract. It does not establish arbitrary-mesh CSG, generalized Boolean
coverage, sustained fuzzing, or release acceptance.
