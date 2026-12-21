# Generalized Boolean Apply transaction foundation

## Scope

This slice defines the transaction boundary needed before a generalized
Boolean result can be published into a scene. It is exported by `ezee-core`,
but remains separate from the live `Scene` mutation path until every
qualification gate is certified.

The foundation binds:

- project, revision, content, state, source-mesh, allocator, history, and
  selection guards;
- staged object/component/modifier/shape-key ID ranges with checked overflow and
  exact watermark matching;
- a versioned candidate/output digest pair and all four qualification gates;
- one staged history entry and the post-commit revision/selection state;
- a deterministic plan digest for replay/tamper identity.

## Atomicity contract

`ApplyTransactionPlan::simulate` is diagnostic-only and always reports
`would_mutate: false`. `commit` first checks the complete live guard and all
qualification gates. It then applies the staged guard, history, selection, and
allocation changes to a disposable clone. The live state is replaced only if
the clone validates every postcondition. A malformed state digest, history
entry, allocator range, guard, or revision therefore leaves the caller's state
unchanged.

The normal constructor keeps `mutation_enabled` false. The only enabling hook
is test-only; no public generalized Boolean Apply or scene mutation gate is
opened by this file.

## Focused evidence

The module contains seven deterministic unit tests covering:

1. diagnostic simulation and refusal while gates are closed;
2. revision guard drift before staging;
3. qualified revision/history/selection/allocator commit;
4. rollback after a postcondition failure;
5. malformed allocator range refusal;
6. canonical guard/plan identity; and
7. strict serialization and unknown-field refusal.

The focused Cargo run passes **7/7**. Publication and mutation flags remain
false.
