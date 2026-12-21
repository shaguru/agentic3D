# Decision 0024: bounded bevel profile curves

Date: 2026-10-28

Status: implemented and verified in the bevel-profile development build.

## Decision

Extend the existing additive bevel option commands and Bevel modifier with an
optional `profile_curve`. The field is a bounded list of two-factor samples.
Each sample `[a, b]` is a coefficient pair for the two incident-face setback
vectors at the source edge; the constructed point is `a * setback_a + b *
setback_b`. A curve has 2 through 17 samples, begins exactly at `[1, 0]`, ends
exactly at `[0, 1]`, decreases its first factor strictly, increases its second
factor strictly, and has strictly clockwise (negative) turns between every
three consecutive samples. Adjacent factors differ by more than `0.000001`;
consecutive segment cross products must be below `-0.000001`. Factors must be
finite and in `[0, 1]`; the curve
sample count is `segments + 1`. Interior collinear samples are rejected so
every requested segment has an explicit, non-degenerate profile plane.

The field is accepted by `mesh.bevel_options`, `mesh.bevel_edges_options`, and
`modifier.add_bevel_options`. Existing commands and helpers omit it by default,
which delegates to the unchanged scalar profile solver. Vertex masks require the
field to be `None`, just as they require the legacy one-segment profile. A reversed
edge endpoint or changed selection order produces the same result because the
profile is resolved against the canonical source edge orientation.

Schema 17 persists the optional curve in Bevel modifiers. Schemas 1–16 gain
`None` in memory and retain their original bytes until an explicit save. The
curve does not create a new command name or registry entry; its schema is part
of the existing additive options commands.

## Rationale

The representation is small, inspectable, and deterministic for agents while
still giving a human a compact curve editor. Coefficient samples describe the
actual cross-section in the two incident face planes, so the same curve works
for different dihedral angles and widths. Strict monotonicity and clockwise
turns reject self-crossing or concave profiles before any IDs are allocated.
The legacy scalar solver's geometry, IDs and errors remain unchanged when no
curve is given.

This is a local profile contract. It does not solve open-boundary bevels,
concave or saddle miters, or intersections between distant geometry.

## Validation

Cover endpoint/order/turn/segment-count validation, scalar geometry and error
parity, selected/all-edge geometry, miter and overlap-clamp interaction,
modifier evaluation and Apply, animated shape-key sampling, save/reopen,
journal replay, schema-16 migration, allocator rollback, native draft reset,
preview/Apply/Cancel, and sync/async/CLI/MCP parity.
