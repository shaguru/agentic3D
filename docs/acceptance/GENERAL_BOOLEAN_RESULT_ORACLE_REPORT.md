# General Boolean f64 result oracle report

Prepared: 2026-11-04. Status: **11/11 focused tests pass: five independent
oracle controls and six public-result tests. Full G3, output-geometry/f32,
modifier, and public-operation release gates remain open.**

[boolean_result_oracles.rs](../../crates/ezee-core/tests/boolean_result_oracles.rs)
checks actual disposable f64 `general_boolean_result` outputs. The suite
exercises **20 accepted operation results and three explicit empty-result
failures**. It does not convert those results to an editable `Mesh`, allocate
scene IDs, or invoke a command or modifier. Every accepted result is required
to retain `output_geometry_qualified == false`.

## Oracle independence

The test file has its own small integer/dyadic controls and independent f64
surface analysis. It never calls production source/result validation as its
sole oracle. For actual returned vertices and triangles it independently:

- checks finite points, valid references, nonzero triangle area, and duplicate
  triangles after canonical corner ordering;
- builds an edge incidence map and requires exactly two opposite directed uses
  of every undirected edge;
- counts connected surface components without reading the reported shell list;
- computes oriented volume from scalar triple products divided by six and
  compares it with an analytic box/simplex/prism reference;
- evaluates signed solid-angle winding with an `atan2` formula at boundary-away
  samples and compares it with analytic set membership. This differs from the
  production finite-ray classifier and its retry directions;
- independently evaluates the other operand at every returned fragment sample,
  then checks the operation truth table, retained flag, reversal flag, and
  retained-triangle count;
- snapshots serialized source meshes around every accepted construction and
  every expected empty failure, requiring unchanged input bytes.

The standard sample grid has 12 coordinates per axis and 1728 points. It uses
eighth-unit offsets that avoid the tested source boundaries. The cavity/island
case removes samples on the island boundary and adds direct occupied/empty
probes. These are regression samples, not a proof of all points in space.

The independent f64 volume tolerance is `1e-9*max(abs(expected_volume),1)`;
reported-volume agreement is `1e-10`; solid-angle winding must agree with the
analytic occupied value zero or one within `1e-9`. Triangle squared cross-product
area must exceed `1e-20`. These bounds apply to the well-conditioned, small,
dyadic fixtures here. They are not a general numerical contract or a final
output quantization rule.

## Analytic operation references and actual results

`U`, `I`, and `D` below mean union, intersection, and ordered left-minus-right
difference. All listed nonempty cases were executed through the public f64
constructor and checked with the independent surface/volume/membership oracles.

| Fixture | Analytic target and verified result |
| --- | --- |
| Transverse cubes | Side-2 cubes: left `[-1,1]^3`; right bounds `[-0.25,-0.5,-0.75]` to `[1.75,1.5,1.25]`. Overlap dimensions are `1.25*1.5*1.75`, so `I=3.28125`, `U=12.71875`, `D=4.71875`. Each result has one independently counted surface component. |
| Transverse simplices | Side-2 positive-axis tetrahedra with offsets `(0,0,0)` and `(0.25,0.25,0.25)`. Each source volume is `8/6`. Their intersection is a translated axis simplex of side `1.25`, giving `I=1.25^3/6`, `U=16/6-I`, `D=8/6-I`. All three operations have one surface component. Membership uses coordinate lower bounds and the explicit sum plane rather than production predicates. |
| Detached tetra/cube loop | Side-8 positive-axis tetrahedron, volume `512/6`, cut by cube bounds `[0.5,0.5,-1]` to `[1.5,1.5,1]`. The tetra base cuts a closed square strictly inside one triangle. The overlap is the unit prism `[0.5,1.5]^2 x [0,1]`, so `I=1`, `U=512/6+1`, `D=512/6-1`. All three operations retain the correct occupied regions and one surface component. |
| Nested solids without crossings | Outer cube `[-2,2]^3`, volume 64, and inner cube `[-0.5,0.5]^3`, volume 1. `U=64`, `I=1`, `D=63`. The difference has two independently counted closed surfaces; its reported shell volumes are also checked against outward 64 and inward -1. The right-operand cut triangles are reversed. |
| Intersection equal to target | Swap the nested operands: the smaller target's intersection with the containing cube remains a valid nonempty volume-1 result. It must not be confused with a consumed or empty target. |
| Disjoint solids | Two side-2 cubes with a gap: left `[-1,1]^3`, right `[4,6] x [-1,1]^2`. `U=16` has two surface components and `D=8` has one. The empty intersection returns the explicit empty-result failure and preserves source bytes. |
| Disconnected source | Combine those two disjoint cubes as one left operand; the right operand is the inner volume-1 cube in the first component. `U=16` has two surfaces, `I=1` has one, and `D=15` has three, including the new cavity. Membership checks both disconnected occupied components and the empty space between them. |
| Cavity source and separate island | Left operand is the volume-64 outer cube with an inward volume-1 cavity, so its occupied volume is 63. Right operand is a side-0.25 cube entirely inside the empty cavity, volume `1/64`. `U=63+1/64` has three surfaces with an occupied island inside the cavity; `D=63` has two. The empty intersection rejects. Thus the classifier distinguishes empty cavity space from the left operand's AABB. |

The third expected empty failure is the smaller nested target minus its
containing cube. Together, the three failures check the explicit empty-result
policy for disjoint intersection, an island in a cavity, and consumed ordered
difference. They do not request an empty editable-mesh lifecycle.

For each returned decision, the independent table is:

| Operation | Left-source fragment retained when | Right-source fragment retained when | Reversal |
| --- | --- | --- | --- |
| Union | outside right | outside left | none |
| Intersection | inside right | inside left | none |
| Left difference right | outside right | inside left | retained right-source triangles reverse |

This checks both the claimed `other_inside` value and the selection logic.
Matching final volume alone would not establish that logic or correct spatial
membership.

## Controls of the independent oracle

Five tests run without the public result constructor:

1. An integer tetrahedron determinant and membership control, plus the analytic
   tetra/cube overlap prism.
2. Box volume truth tables for separated, overlapping, nested, and touching
   sets, including open/closed boundary membership. The touching reference is
   mathematical only; it does not claim production support for contacts.
3. Two disconnected outward cube shells with exactly opposite edge incidence.
4. Nested/cavity volume and inward-shell incidence references.
5. A solid-angle cavity reference: winding zero in the cavity, one in occupied
   material, zero outside. Removing one triangle must fail independent closed
   incidence, even though the remaining points and most triangles are valid.

These controls establish expected calculations and detect an open surface.
They do not substitute for the six tests of actual public-constructor outputs.

## Executed checks and remaining scope

On pinned Rust 1.88.0:

```text
cargo test -p ezee-core --test boolean_result_oracles -- --nocapture
```

Result: **11 passed, zero failed**. The panic printed by the intentional
open-surface negative control is caught and expected. These checks also passed:

```text
cargo clippy -p ezee-core --test boolean_result_oracles -- -D warnings
cargo fmt --check
```

All local Markdown links in this report resolve.

This evidence qualifies the listed f64 result fixtures only. It does not prove
that all closed outputs are geometrically embedded, that every nonconvex or
genus-one input is supported, or that no pair of nonadjacent output triangles
intersects. The current `output_geometry_qualified` flag remains false. Broader
independent output surface-intersection checks, vertex-link topology checks,
adversarial near-degeneracy, identity/provenance/UV/material preservation,
budget and cancellation campaigns, and cross-process replay belong to their
separate gates and owning evidence.

Final f32 representability and quantization, editable-mesh publication,
source/result identity links at commit, atomic scene changes, modifier-stack
behavior, and human/agent public command acceptance remain open. This report
changes no roadmap checkbox or frozen prior acceptance manifest.
