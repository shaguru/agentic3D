# 0043: Exact state-hash reuse and validation provenance

Date: 2026-11-01

Status: implemented; V15 integration evidence is recorded separately.

## Problem

The committed dense-edit path repeatedly serializes the complete typed Scene
to produce journal state hashes. These hashes include allocation state, unlike
the public content digest. A warm pre-state hash need not be rebuilt when the
persisted document is unchanged.

The position-only mesh validator also needs proof that unchanged topology and
attributes previously passed full validation. A deserialized Scene has no such
proof, even after cloning or calculating a digest.

## Decision

Cache the result of the original `blake3(serde_json::to_vec(scene))` operation.
Do not change the hash algorithm, serialization order, numeric representation,
project schema, or journal format. A small metadata key covers schema version,
project identity, revision, render and animation settings, current-frame bits,
and every root allocation watermark. Encoding frame bits preserves signed-zero
distinctions. Private contents change only through controlled mutations.

Candidates start with an empty state cache. Applying a command and restoring
history explicitly invalidate it; a successful commit transfers the candidate
cache. History restoration also clears the content-digest cache, including when
a caller changes the public revision to collide with an earlier cache key.

Track full mesh validation with a private, session-only provenance flag.
Deserialization starts untrusted. Full scene validation establishes trust only
on success. Component transforms use affected-face validation only when the
source mesh is trusted; otherwise they run full renderable validation. The
remaining scene invariants and all other meshes are still checked. Mutable
object access clears trust. History snapshots preserve their own provenance,
so undo cannot lend a valid replacement's trust to invalid imported contents.

The public Object transform API retains full validation and atomic rollback.
Caches and provenance are excluded from persistence and both digest contracts.

## Verification boundary

The digest-contract suite compares journal hashes with independently serialized
typed Scenes across metadata changes, signed zero, clones, rollback, history,
and replay. The scene-validation suite covers malformed topology and retained
UVs, unrelated-object corruption, undo/redo of untrusted data, preview/dry-run
atomicity, and public Object parity for vertex, edge, and face transforms.

Release benchmark evidence must distinguish instrumented and ordinary builds,
retain binary identities, and preserve mesh/selection/digest/history parity.
These changes alone do not establish the 100 ms edit target, native input,
screen-reader acceptance, presentation FPS, or public-alpha readiness.
