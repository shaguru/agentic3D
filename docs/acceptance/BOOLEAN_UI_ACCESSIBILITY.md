# Boolean operation panel accessibility acceptance

The native Boolean union panel uses the same disposable modeling preview as
other operations. This note records the native accessibility contract for the
disjoint-only MVP so UI regressions stay visible while the command surface
evolves.

## Required semantics

- [x] The operation is exposed by the existing Operation window as
      **Boolean union (disjoint)**.
- [x] Target and operand are explicit object selectors with stable labels
      **Target object** and **Operand object**. The operand list excludes the
      current target, so an equal pair cannot be chosen through the UI.
- [x] Missing operand guidance is published as a polite status message:
      **Choose one separate operand object.**
- [x] Equal target/operand validation is published as an assertive alert and
      leaves the focused control in place:
      **Boolean union error: Boolean union target and operand must be distinct
      objects.**
- [x] The preview result is published as a polite status message containing
      the retained target and removed operand IDs.
- [x] Apply, Reset values, and Cancel / Close expose named buttons through
      AccessKit. Apply is disabled while the target/operand selection is
      invalid; Escape closes the panel after dismissing an open selector popup.
- [x] Tab traversal reaches both selectors and all three footer actions without
      requiring pointer input.

## Evidence

The contract is covered by the native `operation_panel` tests:

- `boolean_operation_controls_publish_target_operand_feedback_and_commit_labels`
  checks selector, feedback, alert, and footer semantics.
- `boolean_operation_keyboard_traversal_reaches_selectors_and_footer_actions`
  drives Tab traversal and verifies focus reaches every required control.
- `boolean_union_disjoint_preview_apply_cancel_and_history_are_atomic` and
  `boolean_union_disjoint_rejects_missing_or_equal_operand_without_mutation`
  verify that accessible validation states correspond to the same atomic
  preview/apply/cancel behavior used by pointer workflows.

This is intentionally limited to the conservative disconnected union. A later
general Boolean tool must add explicit operation mode and operand-order labels
before extending this acceptance contract.
