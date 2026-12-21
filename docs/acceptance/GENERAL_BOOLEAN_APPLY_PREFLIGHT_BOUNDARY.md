# General Boolean Apply preflight boundary

Prepared: 2026-11-05. Status: **read-only transactional guard snapshot**.

`Scene::general_boolean_apply_preflight` captures the internal diagnostic
modifier evaluation together with the revision and content/state digests,
source-mesh digests, and target/operand allocator watermarks for component,
modifier, and shape-key IDs. `GeneralBooleanApplyPreflight::validate` rechecks
those guards without changing the scene and reports revision, document, source,
or allocator drift explicitly.

The plan cannot publish geometry. `can_apply` is false and validation ends at
the existing diagnostic-only gate status, which requires propagated-error,
output-geometry, scene-dependency, and transactional-Apply qualification.
There is no public command, persisted modifier, history entry, ID allocation,
or mutation path in this boundary.

Focused tests cover a stable snapshot, explicit diagnostic refusal, revision
drift, source-mesh drift, allocator-watermark drift, and unchanged content and
state digests. A future transactional Apply may reuse this guard shape only
after the numerical/output gates are certified and the candidate transaction
has its own atomic commit and rollback evidence.
