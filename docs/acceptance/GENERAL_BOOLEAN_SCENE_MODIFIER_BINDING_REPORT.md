# Scene-aware generalized Boolean modifier binding

## Scope

`general_boolean_modifier_preview` binds a validated persisted
`GeneralBooleanModifierRecord` to the existing read-only scene preview. It
maps the persisted operation into the evaluator, resolves target and operand
object references through the scene dependency validator, and records the
canonical dependency edge, preview key, frame, target, and a versioned binding
identity.

Target-local records can produce a disposable diagnostic preview. World-space
records are refused until signed/world transform qualification exists. Missing
objects, same-object references, invalid frames, malformed transforms, and
dependency cycles remain deterministic refusals through the existing scene
boundary.

## Safety boundary

The binding allocates no scene IDs, writes no modifier record, changes no
history or selection state, publishes no mesh, and does not enable Apply. Its
status retains `diagnostic_only: true` and false evaluation, publication, and
mutation capabilities. The session-only preview cache is the only state that
may change, and it is excluded from scene serialization and digests.

## Focused evidence

`crates/ezee-core/tests/boolean_modifier_scene_binding.rs` covers stable
target-local identity, frame invalidation, read-only digest preservation, and
deterministic world-space/missing/same-object refusal. Publication and mutation
gates remain false.

