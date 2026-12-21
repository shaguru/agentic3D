# General Boolean represented-output independent oracles

Prepared: 2026-11-04. Status: **11/11 focused tests pass; strict Clippy and
owned-source formatting pass**. Full G3, propagated construction-error
certification, modifier lifecycle, and public-command gates remain open.

The independent suite is
[boolean_output_oracles.rs](../../crates/ezee-core/tests/boolean_output_oracles.rs).
It checks the output audit directly and the fresh-input disposable binary32
candidate wrapper. Every accepted candidate must keep
`output_geometry_qualified == false`; a successful represented-output audit
does not turn upstream heuristic construction bounds into certified intervals.

## Independent controls and witnesses

The suite contains its own scalar vector arithmetic, translated signed-volume
sum, opposite edge-incidence map, and solid-angle winding formula. It does not
call the production validator to derive those expected quantities. Returned
candidate f32 coordinates are promoted exactly to f64 for independent analysis.

The pure binary32 control uses exact bit witnesses:

- At `2^24`, f64 values `2^24` and `2^24 + 1/2` are distinct but round to the same
  binary32 bit pattern. The upper finite-neighbor spacing is exactly two.
- At `2^20`, the upper binary32 spacing is exactly `1/8`; the proposed output
  budget therefore has `B >= 1/4` and `D_feature >= 2` at that translated scale.
- The least positive binary32 subnormal is `2^-149`; the finite lower neighbor
  of `f32::MAX` remains finite.

A second pure control constructs two outward side-four tetrahedra, one at the
origin and one translated by `(1/2,1/2,1/2)`, with disjoint component identities.
Each graph edge has exactly two opposite uses. Their independently summed
oriented volume is `64/3`, so closed incidence and positive volume both pass.
Nevertheless, an edge of the second tetrahedron crosses the first tetrahedron's
slant face `x+y+z=4` at parameter `5/8`, at `(3,1/2,1/2)`. All three coordinates
are strictly positive, proving the crossing is in the face's relative interior.
The production graph audit must refuse this topologically closed crossing.

## Production audit checks

| Fixture | Independent target |
| --- | --- |
| Closed crossing shells | Refuse despite closed opposite incidence and positive signed volume; the strict crossing witness is analytic. |
| Closed folded octahedron | Standard diamond equator, top `(0,0,1)`, and the bottom moved to `(3/4,3/4,3/4)`: every edge has two opposite uses and signed volume is positive `1/6`. Two triangles share a declared vertex and also cross at `(1/13,6/13,6/13)`, requiring refusal of extra contact rather than blanket adjacency exemption. |
| Close vertex/face gap with separated vertex pairs | A side-`1/2` tetra at `(1,1,2+2^-21)` lies strictly outside the side-four origin tetra. All vertex pairs exceed `D_feature` and all coordinates are exactly binary32; its first vertex is only `2^-21/sqrt(3)` from the strict interior of the other tetra's slant face, below `D_feature`, and must refuse. |
| Distinct f64 vertices with equal f32 positions | Refuse the feature collapse; no coordinate-distance weld is permitted. |
| Finite f64 position outside f32 range | Refuse the nonfinite downcast. |
| Translated small-feature intersection | An origin tetra intersection passes. Its exact dyadic f64 graph translated by `2^20` still has distinct, exactly representable positions, but its side-`5/4` features fall below the translated `D_feature >= 2` budget and must refuse. This isolates output feature policy from upstream source/event refusal. |
| Separated two-tetra graph | Accept represented coordinates and require exact resource caps to pass; cap-minus-one must fail for vertices, triangles, triangle pairs, vertex pairs, feature work, and weighted geometry bytes without changing graph bytes. |
| Caller-mutated result provenance | A fresh-source audit must refuse changed source face ID, material slot, or UV values even when the caller leaves source digests and success flags unchanged. |

The graph-only API is deliberately tested separately from source provenance.
It has no source meshes from which to establish that a triangle belongs to the
correct Boolean operation. The fresh-input candidate API rebuilds the Boolean
result from sources, rather than treating serialized diagnostic fields as
authority.

## Disposable binary32 candidate checks

For side-two tetrahedra at offsets zero and `(1/4,1/4,1/4)`, the exact analytic
volumes are:

```text
intersection = 125/384
union = 899/384
left difference right = 129/128
```

Every operation's returned binary32 mesh must independently have opposite
closed edge incidence and the expected volume within `1e-7`. The test checks
the returned positions against the audit's downcast records, and source UVs
against the independent linear map `(x, y+2z)` at each corner. Source operand
material offsets are distinct. Difference cut UV ordering must remain linked
to the corresponding result triangle's corner order.

Fresh component IDs are checked directly: target allocator watermark nine is
the first candidate vertex ID; vertices then triangle faces use consecutive
fresh IDs. The candidate's UV/material records must match result provenance;
corner normals are cleared. Source mesh bytes must remain unchanged across
every accepted operation.

Two further candidate cases exercise shell semantics using independent
solid-angle winding:

- Outer side-four cube minus a centered side-one cube: volume 63, winding zero
  in the cavity, one in occupied material, zero outside.
- Side-four cube union a detached side-one cube centered at `(4,0,0)`:
  volume 65, winding one in each component and zero in the intervening gap.

Both candidate meshes must independently pass closed incidence. Volumes and
winding for these exact dyadic cube fixtures use `1e-10` absolute tolerance.
These are regression samples, not a proof of membership at every point.

## Executed checks and limitations

On pinned Rust 1.88.0:

```text
cargo test -p ezee-core --test boolean_output_oracles --locked --offline
cargo clippy -p ezee-core --test boolean_output_oracles --locked --offline -- -D warnings
rustfmt --edition 2021 --check crates/ezee-core/tests/boolean_output_oracles.rs
```

Result: **11 passed, zero failed**. This includes five actual disposable
binary32 Mesh candidates: tetra union/intersection/difference, nested cavity
difference, and disconnected cube union. The raw graph tests additionally check
accepted separated graphs and multiple explicit refusals independently of Mesh
construction.

The first executable run exposed two production refusals: the known tetra
union candidate and difference audit received `Ambiguous` pair classifications
for small event-coordinate residuals. The union pair had only one prescribed
shared vertex; the difference pair was strictly separated. Their analytic
operation requirements remained unchanged. The production correction adds a
conservative separating-axis proof for strict separation and an exact
orientation-sign proof of prescribed shared contact. The latter locates common
points by symbolic output indices and requires opposite represented half-spaces;
distance-only welding and blanket adjacency exemptions are not used. The folded
octahedron test remains a negative control against extra shared-vertex contact.

Earlier compiles while the modules were still being authored failed on missing
imports and temporary source replacement errors; those are not geometry
evidence. A single `into_iter_on_ref` test-style warning was corrected before
the passing strict Clippy run. All local Markdown links in this report resolve.

The suite is finite, small, and well conditioned except for explicit refusal
witnesses. It does not close arbitrary-coordinate interval propagation,
general output geometric embedding, exhaustive feature separation, every
nonconvex/genus fixture, responsive inner-loop cancellation, measured process
memory/performance, scene atomicity, modifier behavior, or public human/agent
acceptance. Weighted geometry-byte caps are accounting checks, not RSS proof.
