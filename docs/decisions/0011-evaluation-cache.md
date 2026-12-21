# 0011: Minimum-branch modifier evaluation cache

Date: 2026-10-26  
Status: accepted

## Decision

Cache evaluated object-local geometry by the tuple `(dependency key, target,
frame, modifier prefix)`. The cache belongs to the live `Object` session state,
is skipped by serde, and is excluded from content digests and command-log
state. Each entry stores a validated `Mesh` and the dependency key that
produced it.

When evaluating a stack prefix, the evaluator searches for the longest cached
prefix whose key still matches. It resumes from that mesh and evaluates only
the remaining modifiers, storing each new prefix as it completes. A later
modifier edit therefore invalidates that modifier and all following prefixes,
while unchanged earlier prefixes remain reusable. Source-mesh and shape-key
changes change every affected prefix key and cause a cold evaluation from the
source mesh.

Viewport and render targets have independent cache slots, as do animation
frames. Cache counters are exposed through `Object::evaluation_cache_stats`
for diagnostics and performance tests. They are not part of the persisted
project or agent scene summary.

## Consequences

- Repeated viewport redraws and inspection calls avoid re-running unchanged
  topology modifiers.
- Applying a modifier prefix can reuse the same evaluated result used for
  preview, while preserving the source/modifier transaction guarantees.
- Cache memory is bounded to 64 target/frame/prefix entries per object and is
  released when the object/session is dropped; a global cache is intentionally
  avoided.
- GPU mesh caches, cross-object dependency graphs, and persistent derived
  geometry remain future work until measured workloads justify them.

## Verification

`crates/ezee-core/tests/evaluation_cache.rs` verifies exact-branch reuse,
minimum-branch invalidation after a later modifier edit, independent viewport
and render slots, and unchanged document digests.
