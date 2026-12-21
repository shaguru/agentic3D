# 0003: Typed, source-preserving modifier evaluation

Date: 2026-10-25; cache revision: 2026-10-26  
Status: accepted for the typed modifier stack and session-only prefix cache.

## Decision

The editable object owns a validated source mesh and an ordered list of typed
modifiers. Evaluation clones the source in object-local coordinates and applies
enabled modifiers in order. Viewport and render evaluation use the same stack,
with independent visibility switches. The result is validated before it is
returned, applied, or used to commit a source/modifier edit.

Each modifier has an object-local monotonic `ModifierId`, a display name, typed
parameters, an enabled flag, and target visibility. IDs never become array
indices and allocation watermarks survive undo/redo branches. A dependency key
hashes the source mesh, modifier parameters, and evaluation target. The
evaluator keeps a session-only cache entry for each target, frame, and modifier
prefix. Each entry stores the prefix dependency key and the validated
evaluated mesh. When a later source/modifier edit changes a key, that slot is
replaced while entries for unchanged earlier prefixes remain reusable. Cache
state is excluded from serialization, scene digests, undo snapshots as
document content, and command-log state.

`modifier.apply` evaluates through the selected modifier for an explicit target,
replaces the source with that result, and removes the whole applied prefix. A
failed evaluation leaves source mesh, selection, revision, history, and all ID
watermarks unchanged because command batches evaluate a candidate scene and
commit only after validation.

## Why

Keeping source and derived meshes separate lets a human inspect and edit the
cage while seeing the result in Object mode. It also gives agents a precise
read path: `scene.object` exposes source topology and stack parameters, while
`scene.evaluate`/`ezee_evaluate` exposes derived geometry and statistics. One
typed command path serves native UI, CLI, Python, and MCP without UI scraping.

The cache is intentionally keyed by the same inspectable dependency data used
by `evaluation_key_at`, rather than by mutable revision numbers. This makes
invalidation conservative and deterministic: a source edit invalidates every
affected prefix, while a later modifier edit preserves all earlier prefixes.
Large-scene GPU caches and cross-object dependency caches remain deferred until
benchmarks provide evidence for their invalidation and memory costs.

## Initial Bevel limits

The first Bevel modifier uses the truncated-polyhedron construction: every
source face receives an inset face, every interior edge receives a bridge quad,
and every source vertex receives a closed fan. It accepts closed manifold
meshes, a finite positive width, exactly one segment, and profile `0.5`.
Selected neighborhoods, open boundaries, rounded segments, arbitrary profiles,
miter modes, overlap clamping, and global self-intersection detection were
follow-up work at this initial decision. Errors are structured as
`modifier_evaluation_failed` and never silently return the source mesh as if
the modifier succeeded.

The subsequent bounded rounded edge/profile contract is recorded in
[0007-rounded-edge-profiles.md](0007-rounded-edge-profiles.md). Selected edge
and vertex kernels are documented in [the current contract](../MODELING_BEVEL.md).

## Consequences

- The source mesh remains editable and the viewport can display a source cage in
  component modes.
- Applying a stack prefix changes topology and therefore clears component
  selection; the command result reports applied IDs and evaluated statistics.
- Modifier IDs are stable within an object, while derived component IDs are not
  source editing handles and must be rediscovered after evaluation.
- A cold evaluation is proportional to the source mesh and stack length; a
  later evaluation can resume from the longest unchanged cached prefix.
- Schema 3 stores modifier arrays and per-object allocation watermarks; schemas
  1 and 2 migrate to an empty stack in memory. Schema 4 adds emission/AO defaults
  while preserving existing stacks (decision 0004).

