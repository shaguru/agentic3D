# Generalized Boolean G3 Surface Fixture Report

This report records the deterministic fixture campaign for the next G3 gate.
The campaign exercises the disposable f32 candidate path over the shape
families that can change shell topology or point-in-solid classification. It
does not authorize scene publication or mutation.

## Fixture matrix

| Fixture | Operation | Evidence | Current result |
| --- | --- | --- | --- |
| Rotated transverse cubes | Difference | Repeatable candidate bytes, retained classifications, source byte identity | Diagnostic candidate only |
| Concave integer-cell L shell plus detached cube | Union | Concave source shell, two output shells, source byte identity | Diagnostic candidate only |
| Nested outer and inner cubes | Difference | Two result shells, depth-one inward cavity, positive occupied volume | Diagnostic candidate only |
| Disconnected two-cube source plus contained cube | Difference | Two source shells and retained containment-depth evidence | Diagnostic candidate only |
| Same-winding nested shells | Union | Deterministic refusal before candidate construction | Refused |

The fixtures are implemented in
`crates/ezee-core/tests/boolean_g3_surface_fixtures.rs`. Every accepted
candidate asserts all of the following:

- the source meshes serialize identically before and after evaluation;
- the result and output audit are complete and deterministic;
- `output_geometry_qualified` is false on the candidate, result, and audit;
- `propagated_error_certified` is false on the output audit.

The invalid nested-winding case verifies that containment disagreement is
reported before any candidate can be published. This preserves the current
fail-closed contract while giving G3 a stable regression fixture for future
interval and scene integration work.

## Validation

Focused command:

```text
cargo test -p ezee-core --test boolean_g3_surface_fixtures -- --nocapture
```

The focused test is run independently from the workspace validation campaign.
Full workspace validation remains the parent integration lane's
responsibility.

## Gate status

This campaign adds evidence only. It does not change any publication or
mutation gate:

- `output_geometry_qualified`: false
- `propagated_error_certified`: false
- public generalized Boolean modifier: unavailable
- public generalized Boolean Apply: unavailable
- scene mutation and allocator/history effects: false
