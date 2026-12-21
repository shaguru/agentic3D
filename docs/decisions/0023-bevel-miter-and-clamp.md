# 0023 — Explicit bevel miter and width clamping

Date: 2026-10-28

Status: accepted for the development build.

## Decision

Keep existing bevel commands and their default construction paths. Add options
commands for all-edge and selected-edge destructive bevel, plus an options
constructor for Bevel modifiers. Each accepts `miter` and `clamp_overlap`.
`Auto` retains the existing corner patch; `Patch` requests it explicitly.
`Sharp` keeps the neighboring bevel-plane intersection when the resulting
candidate validates. These choices concern the supported convex corner
solver; they do not imply arbitrary concave/saddle or open-boundary miters.

Overlap clamping reduces one uniform width for the requested operation. It
starts every trial from the immutable source so rejected candidates consume
no IDs or partially modify the document. Only typed width-related construction
failures may initiate or continue the search. Invalid arguments, missing IDs,
unsupported input, asset problems, and allocator failures propagate normally.
The destructive options result reports `requested_width`, `effective_width`,
`clamped`, and the full topology change.

Store modifier options in schema 16 and migrate older project files in memory
using Auto miter and disabled clamping. Native save writes schema 16. Command
journals retain the exact-schema replay rule from decision 0022.

## Rationale

These controls improve a common modeling tool without a new dependency,
alternate command engine, or implicit selection semantics. Explicit applied
width makes automated edits inspectable when the requested width cannot fit.
The same solver serves direct commands, disposable native previews, animated
modifier evaluation, and headless clients.

Custom profile curves remain a separate requirement. They need a bounded,
monotone/convex profile contract and robust chord construction before accepting
arbitrary user points. The current scalar analytic profile remains available.

## Validation

Verify legacy geometry/ID parity, distinct supported miter results, clamped
width validity and determinism, immutable failed candidates, UV/material
propagation, modifier parity, schema-15 migration, dry-run/history/save/replay,
native preview and cancellation, and Python/CLI/MCP agreement. Record results
in `docs/PROGRESS.md` after the integrated gates pass.
