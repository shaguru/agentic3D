# Decision 0030: editable local Bend, Twist, and Taper

Date: 2026-10-28

## Decision

Add one typed Simple Deform modifier with Bend, Twist, and Taper modes, explicit
object-local axis/origin/length, angular strength, and taper factor. Preserve
source topology and attributes, use existing stack visibility/reorder/apply,
and expose angular/factor channels through the typed property animation system.
Persist the modifier in native schema 21 and migrate prior projects in memory.

The deformer consumes the previous stack result. Shape keys remain before the
stack; object TRS remains after it. It does not silently add geometry, change
editable topology validation, normalize to changing bounds, or introduce
another scene dependency/gizmo object. Users can place loop cuts or Subdivision
before deformation when the source needs more segments.

Normal transformation uses the local Jacobian inverse transpose. Keep authored
corner normals through the deformation and through hidden/muted instances.
Reject finite-geometry or locally singular/inverted results through the normal
modifier diagnostic/transaction path. Local validity does not prove absence of
distant surface intersections.

## Animation and interchange

The scalar angle and factor channels use the existing Linear/Step property
tracks; bases stay editable. Cache keys include sampled parameters, and render
targets evaluate their own stack visibility. Existing animation lifecycle and
prefix-Apply guards prevent silent motion loss.

Native projects and journals retain all editable data. glTF exports sampled
render geometry and explicitly reports nonlinear morph-export limitations.
Linear shape-target interpolation cannot reproduce a general Bend/Twist/Taper
applied after an animated shape, even if its topology is unchanged.

See [SIMPLE_DEFORM.md](../SIMPLE_DEFORM.md) for formulas and the public contract,
and `docs/PROGRESS.md` for completed verification evidence.
