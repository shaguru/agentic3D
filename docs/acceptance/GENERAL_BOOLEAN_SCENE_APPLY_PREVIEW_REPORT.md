# Generalized Boolean scene Apply preview

## Scope

`general_boolean_scene_apply_preview` binds a scene snapshot to the existing
guarded `ApplyTransactionPlan` and `ApplyRuntimeState`. It captures revision,
content/state digests, source mesh digests, allocator watermarks, a selection
digest, and a monotonic history-boundary token. It also records candidate and
output-audit identities in a deterministic transaction plan.

The method is diagnostic-only. It never allocates IDs, writes history,
changes selection, publishes geometry, or mutates the live `Scene`. The plan's
qualification gates remain false and `would_mutate` remains false.

## Revalidation

`GeneralBooleanSceneApplyPreview::revalidate` recaptures all scene guards and
refuses revision, content, source, allocator, selection, or history-boundary
drift before invoking the existing transaction simulation. The private Scene
undo journal is intentionally represented by a monotonic boundary digest until
the public transaction layer owns history snapshots.

## Focused evidence

`crates/ezee-core/tests/boolean_scene_apply_preview.rs` covers stable
diagnostic/non-mutating simulation, revision/source drift refusal, candidate
identity binding, and empty-digest refusal. No publication or mutation gate is
opened by this slice.
