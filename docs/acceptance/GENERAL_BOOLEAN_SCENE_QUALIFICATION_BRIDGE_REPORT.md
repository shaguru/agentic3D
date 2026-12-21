# General Boolean scene qualification bridge

The scene qualification bridge binds the deterministic predicate,
construction, contact, and represented-output evidence matrix to a
`GeneralBooleanSceneApplyPreview` guard. It records the matrix digest, scene
guard digest, unavailable domain and transaction gates, and a stable bridge
digest.

The bridge remains diagnostic-only. It rejects a preview that is not explicitly
diagnostic-only, refuses any matrix that claims publication or mutation, keeps
`can_apply` false, and exposes `require_ready()` as a hard refusal while any
domain or Apply gate is open. `revalidate()` checks both the evidence digest
and the complete scene guard before a future simulation boundary.

The focused tests cover stable repeated binding, deterministic refusal of open
qualification gates, evidence-digest drift, and scene guard drift. No scene,
history, selection, allocator, or mesh is mutated.

