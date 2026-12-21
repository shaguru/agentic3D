# General Boolean full qualification campaign

This campaign joins the declared diagnostic surfaces into one deterministic
integration boundary. It covers all three operations, all five pair-contact
classes, rotated and concave sources, nested and disconnected/contained shells,
animated scene transforms, cancellation, JSON replay, and restrictive geometry
budgets.

The campaign is deliberately diagnostic. A complete result records bounded
work and replay evidence, but `propagated_error_certified`,
`output_geometry_qualified`, publication, and mutation remain false. Scene
previews are cache-keyed by the sampled transform and frame; changing a
transform keyframe creates a new dependency key while repeating the same frame
is byte-stable.

Evidence: `crates/ezee-core/tests/boolean_full_qualification_campaign.rs`.

The focused suite is expected to report five passing tests. Its checks are:

- nine operation/scale cases with deterministic serialized replay;
- explicit `Disjoint`, `Transverse`, `CoplanarOverlap`, `Tangent`, and
  `Ambiguous` contact observations;
- rotated refusal, concave ray ambiguity, nested cavity, disconnected shells,
  and contained operand evidence;
- transform-keyframe cache invalidation and repeated-frame reuse;
- pre-cancellation, JSON result replay, zero-budget refusal, and source
  byte-identity preservation.
