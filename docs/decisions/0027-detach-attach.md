# Decision 0027: source-face detach and explicit object attachment

Date: 2026-10-28

Status: implemented and verified in the object-combine milestone.

## Decision

Add `mesh.detach_faces {object_id, face_ids, name, copy}` and
`scene.attach_objects {target_object_id, object_ids, bake_evaluated,
evaluation_target}` through the shared command engine. `copy` and
`bake_evaluated` default to false; evaluation defaults to viewport. Native
controls, Python helpers, CLI batches, MCP, and journal replay use these same
typed commands. These edits add no persisted entity, so schema 18 remains
current.

## Detach

Detach moves explicit source faces into one new object; Copy creates that object
without removing the source faces. Face IDs and unsplit vertex IDs remain
unchanged within their respective object scopes. Vertices on the cut border are present in both
objects, with separate ownership. Disconnected fans within either partition
duplicate shared vertices deterministically, including their shape-key target
positions, instead of producing non-manifold vertex contacts. Whole-face corner data follows each face:
UV0, optional normals, and material-slot indices. Both objects keep their
world-space placement through the same object transform and transform tracks.

Shape targets are partitioned by surviving vertex IDs and retain their named
tracks. Modifier stacks are copied and must remain valid for both evaluation
targets. An incompatible active mask or topology-sensitive stack rejects the
transaction with guidance to edit, mute, or apply it first. Detach is not an
implicit evaluated-mesh bake, and input IDs always refer to the source cage.
Moving every face removes the empty source object. Copying every face leaves it
intact. The new object becomes active with its detached faces selected.

Explicit Bevel masks are not expanded to new fan vertices. The first fan keeps
the original vertex ID; additional fans receive fresh IDs, and the result
reports their source-to-target lineage. A split rejects a fresh vertex ID that
already appears in a Bevel mask, so a generated or disabled reference cannot
silently acquire a different owner. General stack mask remapping remains open.

The `ObjectDetached` result identifies the source and new objects, copied/moved
policy, removed-source status, detached face/vertex IDs, and the source topology
change for a move, plus optional nonempty `source_vertex_splits` and
`detached_vertex_splits` mappings. Selection sets that become stale follow the normal atomic
invalidation policy.

## Attach

Attach combines explicit source objects into an explicit target and removes the
sources in one undo step. It does not weld coincident geometry. Input ordering
does not change allocation or remaps. Target component IDs remain stable where
possible, while imported components use fresh target-scoped IDs and explicit
vertex/face remaps. Source positions are transformed into the target's local
coordinates; corner normals use the inverse-transpose linear transform. Source
face materials resolve through a deterministic merged slot list, including
unnamed/default fallbacks, so differing object materials do not silently change
appearance.

Source mode retains the target's modifiers, shape targets, and transform tracks.
Added geometry follows the target after attachment. Sources with independent
modifier stacks, shape data, or transform animation require explicit evaluated
baking because their independent behavior cannot remain on one merged cage.
Source attachment rejects an imported vertex ID that would rebind an existing
target Bevel mask reference. Baking clears the target stack explicitly.

`bake_evaluated=true` snapshots every input, including the target, at the scene's
current frame and the chosen viewport/render target. It freezes the sampled
target transform and replaces its stack, shape targets, and transform tracks
with that evaluated snapshot. This policy is explicit in the native panel and
API. It is not an animation-transfer operation.

Explicit source IDs include hidden objects; target visibility remains the
target's policy. Native candidate lists label hidden sources. The
`ObjectsAttached` result identifies the target, removed objects, per-object
component remaps, and baking policy.

## Verification

Cover partial/full/copy detach, shared borders, disconnected regions, shape
partitioning, mask failures, transforms and inverse-transpose normals,
mixed/fallback materials, UV seams, current-frame bake parity for both targets,
canonical source order, no ID reuse, invalid inputs and exhausted allocators,
named-set invalidation, dry run, history, save/reopen, journals, CLI/MCP/Python
parity, and native preview/Apply/Cancel/Reset/failed-Save behavior across every
input profile. Verify the portable build from a fresh extraction path with
spaces.
