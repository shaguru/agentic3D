# General Boolean modifier boundary

Prepared: 2026-11-05. Status: **internal diagnostic boundary only**.

`Scene::evaluate_general_boolean_modifier` is an internal, disposable
evaluation seam for the future scene Boolean modifier. It accepts a target,
operand, operation, evaluation target, frame, and existing result limits, then
delegates to `Scene::general_boolean_preview`. The returned value retains the
ordinary dependency trace and disposable generalized Boolean result together
with an explicit gate status.

The gate status is intentionally diagnostic-only. Propagated-error
certification, represented output qualification, complete scene-dependency
qualification, and transactional Apply are all false. Calling
`require_publishable` therefore returns a structured refusal listing the
unavailable gates. The boundary creates no serialized modifier, scene command,
history entry, component ID, or allocator change.

Focused tests prove that a successful diagnostic evaluation leaves content and
state digests unchanged and that the boundary inherits same-object and other
preview guards. This seam is preparation for a qualified modifier evaluator;
it does not make a public modifier or Apply workflow available.
