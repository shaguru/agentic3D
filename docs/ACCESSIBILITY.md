# Accessibility status and verification

Updated: 2026-10-31.

## V14 modifier-stack semantics — 2026-10-31

Repeated modifier controls now include the modifier name in their semantic
labels. Add, update, reset, move, apply, remove, and Mirror axis controls expose
named actions or choices with visible keyboard focus. The synthetic regression
`modifier_stack_controls_include_modifier_context_and_keyboard_focus` passes.
This strengthens keyboard and AccessKit preflight coverage; the wider native
keyboard traversal and NVDA/Narrator acceptance remain open. Use the
[V14 acceptance checklist](acceptance/V14_NATIVE_HUMAN_AGENT_CHECKLIST.md) for
real-device evidence.


EZEE has an initial accessibility foundation. The native OS-input and
screen-reader acceptance gates remain **open**. Synthetic egui tests and an
AccessKit tree do not establish that a person can complete the native workflow
with NVDA, Narrator, or a keyboard alone.

## V13 control naming and loopback semantics — 2026-10-31

V13 adds native semantics for outliner visibility, shape name/weight/actions/
component/interpolation controls, and material-dropdown focus outlines. The
final native-app suite passes **195 tests / 10 ignored** within the workspace
run; the focused shape `ArrowUp` case retains focus after normal warmup. These
production egui/AccessKit semantics and synthetic checks do not establish
observed speech or keyboard-only completion with NVDA/Narrator.

The loopback bridge uses an RAII per-client event-registration guard. Malformed
UTF-8, disconnect, and writer-failure paths release the event sender and join
its writer thread. Two real loopback tests cover cleanup plus multi-client
draft/dialog guards, dry runs, stale-revision recovery, rediscovery, commit,
undo/redo, and journal replay. This protects shared human/agent state; OS-input
acceptance remains open.

The final workspace validation is **586 passed / 0 failed / 13 ignored**;
strict Clippy and formatting pass. Release and package identities are indexed
in [Progress](PROGRESS.md#v13-source-integration--2026-10-31). The pre-change
retry at `artifacts/native-cua-attempt-v13-prechange-20261031.json` identifies
the V12 app, sent zero input packets, and remains historical failed evidence.
The wider control audit, Windows input, reader speech, expert review, and
public-alpha accessibility gates remain open. V12 evidence below retains its
exact source/package scope.

Final V13 package verification passed for `artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v13-verified-20261031.zip`. Fresh extraction authority is
`artifacts/verify alpha responsive-v13-verified 20261031/verification.json`. The earlier v13-final archive is preserved as an intermediate historical package.
The verification matched the packaged CLI/app binary hashes, schema 21, registry
(92 commands, 51 native actions, 143 entries), packaged Python workflow, sample
assets, launchers, and human-guide documentation. Public-alpha acceptance is
still false: native OS input, NVDA/Narrator and expert review, presentation FPS,
interactive/cache-qualified startup, the 100 ms committed-edit target, save
responsiveness, support/publication policy, Boolean coverage, and sustained
fuzzing remain open.

## V12 dialog and shortcut integration — 2026-10-31

Import Cancel and Diagnostics Close have focused-layer Escape, initial
primary-control focus, stable live status/error feedback, distinct diagnostic
finding names, and post-close focus checks. Primitive and Operation now own
current and previous-pass focus. Escape dismisses an open popup before closing
the owning dialog. Primitive return focus is limited to an eligible enabled
Background control known to egui; transient window/palette return is excluded
and unrelated focus is preserved. Generic current-pass opener validation
remains open because egui can report a previous-pass control. Operation opens
with the selected named radio control focused and cleans focus on close.
Stable polite, atomic, nonfocusable Status feedback covers selection/preview;
assertive blocked/error Alert feedback remains.

The parent shortcut guard covers Import, Diagnostics, Primitive, Operation,
and all open popups. Direct panel coverage passes **8 primitive / 38 operation
cases**; earlier Import/Diagnostics and global Escape regressions remain in the
single final workspace result of **581 Rust tests / 13 ignored**, including
**192 native-app tests / 10 ignored**. Exact-release Python records **228
cases: 227 passed / 1 opt-in native skipped**. [Progress](PROGRESS.md#v12-source-integration--2026-10-31)
indexes final hashes, logs, and scripted native reports. These tests do not
establish observed speech, real keyboard delivery, expert workflow acceptance,
or a complete control-by-control audit.

The retry at `artifacts/native-cua-attempt-next-20261031.json` launched one
targetable window, but both captures timed out. Zero keyboard/pointer packets
were sent and no semantic workflow or reader speech was observed. It identifies
the pre-follow-up app, not the final V12 binary. The broader control audit,
Windows input, NVDA/Narrator, expert, and current-pass opener gates remain open.

## V11b palette-focus follow-up — 2026-10-31

Closing command search releases its transient search-field focus before another
dialog captures it. A new regression covers F3 → Create → Cancel, avoiding
a return target in a palette that has already closed. The final app suite
passes **177 tests / 10 ignored**; [Progress](PROGRESS.md#v11b-source-integration--2026-10-31)
records the explicit combined-suite validation and final binary identity.
This fixes the observed synthetic path; broad dialog focus return and real
NVDA/Narrator acceptance remain open. V11 results below retain their own scope.

## V11 primitive focus and operation errors — 2026-10-31

Create Primitive now offers a named Cancel button and popup-aware Escape
cancellation. The name field takes initial focus, and cancellation or a close
after successful creation restores the opening control's focus. Modeling
preview/commit errors use stable, nonfocusable AccessKit `Alert` nodes with
assertive, atomic live semantics, preserving focus while parameters are
corrected. Three new synthetic keyboard/semantic regressions cover these
behaviors. Final V11 source validation passes **561 Rust tests / 13 ignored**,
including **176 native-app tests / 10 ignored**; the release Python suite passes
**216 cases: 215 passed / 1 opt-in native skipped**. These are synthetic
tree/focus and scripted tests. Wider control/dialog focus audits, observed
speech, and NVDA/Narrator acceptance remain open. [Progress](PROGRESS.md#v11-source-integration--2026-10-31)
holds exact hashes, native reports, and the external package authority.

## V10 status-feedback source coverage — 2026-10-31

Global command/document feedback now publishes an AccessKit `Status` node with
polite, atomic live semantics. The existing visible text is preserved; changed
feedback keeps its identity through wrapping and does not move keyboard focus.
The focused `status_feedback_publishes_a_polite_live_status_without_focus` and
`status_feedback_keeps_identity_on_wrap_and_does_not_steal_editor_focus` tests
both pass. This verifies production-helper tree/focus behavior, not reader
speech. [Progress](PROGRESS.md#v10-source-integration--2026-10-31) records central
integration and package evidence.

The final-source workspace run passes **551 Rust tests / 13 ignored**, including
**171 native-app tests / 10 ignored** (`artifacts/rust-v10-workspace.log`).
The two status regressions are included in that native-app result. The
final-release CLI passes **213 Python cases: 212 passed / 1 opt-in native
skipped** (`artifacts/python-v10-full.log`); formatting, strict Clippy,
generated references, and release compilation pass. The exact app's
`artifacts/native-performance-v10-20261031.json` preserves all five scripted
workflow checks while explicitly excluding reader, OS-input, and presentation
acceptance. None of these results verifies spoken output.

The native v9b retry in `artifacts/native-cua-attempt-v9b-20261031.json` found
the editor but timed out during initial and refreshed screenshot capture. Its
accessibility query exposed window chrome only. No OS key or click was sent,
and no semantic workflow or NVDA/Narrator announcement was observed. Native
input, reader acceptance, and the remaining control audit stay open.

## Implemented coverage

- The native `eframe` dependency enables its `accesskit` feature. The platform
  integration can publish the egui accessibility tree when requested by an
  assistive technology.
- Toolbar actions have descriptive names, including Create, Undo, Redo,
  command search, Help, operation panel, keymap profile, shortcut editor, and
  autosave settings. Disabled Undo/Redo keep their disabled semantics.
- The Project field has a real text-input name, its current value, and a
  relationship to its visible label. Save, Open, Import, and Render PNG have
  descriptive action names.
- Timeline previous/next buttons have names instead of relying on arrow
  glyphs. The current frame is a named numeric control with its current value
  and visible-label relationship. Animation start, end, and FPS values are
  named individually. Auto-key retains checkbox state; key-transform, Apply,
  and Reset actions have descriptive names.
- Shortcut-edit fields are associated with their visible action labels.
- The Create Primitive dialog names its primitive-type combo box, primitive name
  field, dimension and segment fields, cylinder-cap checkbox, Create action,
  and Reset action. Numeric fields retain visible-label relationships and the
  focus outline used by the main toolbar.
- The modeling operation footer names Apply, Reset values, and Cancel / Close
  actions and applies the same visible focus outline. This covers the shared
  commit surface used by Extrude, Inset, Loop Cut, Bevel, and the other
  operation panels.
- Operation parameters expose names and focus outlines for Extrude, Inset, Loop
  Cut, Edge Slide, Bevel, Bridge, Weld, Detach, Attach, Fill, and transform
  options, including axis-specific direction fields and profile-curve editing
  controls. The shared Bevel profile editor names segment, scalar, point, add,
  rounded, chamfer, and remove controls.
- Object transform position, rotation, and scale fields now expose axis-specific
  names and visible-label relationships. Apply and Reset retain named actions
  and the focus outline.
- Material assignment, material names, PBR sliders, color/texture fields,
  texture color space, UV actions, and material commit actions expose semantic
  names and focus outlines. Property animation value editors use the selected
  property's name for scalar, RGB, and boolean controls, and key/remove/reset/
  clear actions are named by their effect.
- Command search takes focus when opened. Type to filter, use Up/Down to
  choose a result, Enter to dispatch its catalog action, and Escape to close.
  Tab/Shift+Tab can move to result buttons; Enter/Space activates focused
  buttons. Changing the search resets the selected result. Empty results do
  not dispatch an action. Global modeling hotkeys are suspended while the
  palette is open.
- Help includes keyboard navigation instructions. Its shortcut-editor and
  close buttons have descriptive names.
- Outliner object visibility/name/selection controls, tool-mode and component
  selection actions, select-through, framing, projection, named views, and
  Properties actions for diagnostics, duplicate/delete, attach, freeze/reset,
  topology operations, detach, slide, dissolve, and bevel now publish
  descriptive names and the same visible focus outline.
- The controls above receive a mint outline when they have keyboard focus,
  in addition to normal egui styling. Focus remains distinct from hover and
  the selected palette result.
- Render output size, samples, bounce count, seed, camera vectors/FOV,
  environment color, and point-light name/position/color/intensity controls now
  publish descriptive names. Numeric/text fields refer to their visible
  labels; render draft actions and lighting-preset controls use the shared
  visible focus outline.
- The bottom status feedback is a stable AccessKit `Status` node with a polite,
  atomic live region. Save, import, render, draft-guard, and command feedback
  retain their existing visible text while assistive technology can announce
  the complete changed message without taking keyboard focus.
- Keyframe filters, exact-key selection, interpolation, frame/weight/transform
  editors, and Apply/Reset/Delete actions have semantic names and visible
  focus. The frame editor supports focused arrow-key editing. The exact-key
  selector remains a keyboard-accessible alternative to pointer marker picking;
  the custom track canvas still needs native accessibility review.
- Import paths and commit actions, diagnostics targets/actions, increment
  snapping, and UV transform parameters/actions use semantic names and visible
  focus. Material color pickers distinguish base color from emission, and
  assignment/slot/texture-space selectors receive the focus outline.

## Automated regression coverage

The following tests live in `crates/ezee-app/src/main.rs` and exercise the
same helpers used by the native UI. Their results must be recorded by the
central integration run; adding a test is not evidence that it passed.

- `core_controls_publish_accesskit_names_roles_values_and_label_relationships`:
  enables AccessKit on an egui Context and inspects its real
  `platform_output.accesskit_update`. Checks Project and palette text-input
  names/values, timeline numeric role/value, visible-label relationships,
  palette focus, and Help button names/click actions.
- `core_keyboard_focus_traverses_enabled_buttons_and_draws_visible_outline`:
  sends Tab/Shift+Tab/Enter/Space events through egui, checks that disabled
  controls are skipped, and verifies the focused control's accent stroke in
  the paint output.
- `command_palette_keyboard_routes_selected_catalog_action_and_handles_no_matches`:
  checks initial search focus, Up/Down selection and wrapping, Enter action
  routing, typed filtering, empty matches, and Escape for all three profiles.
- `primitive_panel_publishes_named_accesskit_controls` checks the Create
  Primitive dialog's combo box, text input, numeric fields, checkbox, and
  actions in the real AccessKit tree.
- `operation_footer_publishes_named_actions_and_focus_outline` checks the
  shared operation Apply/Reset/Cancel footer's action names in the real
  AccessKit tree.
- `property_value_editor_publishes_named_accesskit_controls` checks that the
  property animation scalar editor publishes the selected property name in the
  real AccessKit tree.
- `operation_parameters_publish_named_extrude_controls` checks the shared
  operation parameter surface for a real Extrude control tree, including its
  numeric field, checkbox, and direction selector.
- `properties_and_viewport_action_controls_publish_names_and_focus` checks the
  outliner, component/tool selectors, framing/projection/named-view actions,
  and representative Properties actions for semantic names and focus outlines.
- Existing `getting_started_footer_accepts_pointer_and_keyboard_activation`
  covers pointer clicks and Enter/Space activation on the Help footer.
- `render_settings_controls_publish_named_numeric_color_and_action_controls`
  checks the actual render settings editors' numeric/color names, width role,
  value, and visible-label relationship.
- `keyframe_edit_controls_publish_named_accesskit_values_and_keyboard_edits`
  checks the actual frame/interpolation editor names, frame role/value,
  keyboard focus, ArrowUp editing, and visible focus outline.
- `import_panel_publishes_named_path_and_action_controls` checks the actual
  Import window's path value and named commit action.
- `toolbar_publishes_named_snap_controls` checks the actual snapping toolbar.
- `diagnostics_controls_publish_named_targets_and_actions` checks the actual
  diagnostics target/refresh surface.
- `status_feedback_publishes_a_polite_live_status_without_focus` checks the
  production status helper's Status role, polite atomic live region, message,
  and absence of a focus action.
- `status_feedback_keeps_identity_on_wrap_and_does_not_steal_editor_focus`
  checks Ready-to-failed-Save feedback in the real wrapped status layout. The
  message keeps its node ID across width/text changes, repeated frames keep
  announcement semantics equal, and a focused editor retains focus even with
  the screen-reader option enabled.

These checks do not inject real Windows input, initialize a native screen
reader, verify spoken output, or inspect the entire editor's accessibility
tree.

The earlier central 2026-10-29 run passed the foundation regressions, 154 native-app tests
(10 opt-in ignored), the full 521-test workspace (13 ignored), strict Clippy,
and the release build. The separate real-GPU Python/MCP bridge test also
passed against the release app. That bridge test does not send OS input or
run a screen reader.

The follow-up native-app run passed 163 tests (10 opt-in ignored), including
the five render, keyframe, import, diagnostics, and snapping regressions above.
The focused keymap suite passed all 12 tests. These panel regressions inspect
the production egui controls; they remain synthetic input/tree evidence and do
not close any native screen-reader or OS-input acceptance gate.

The 2026-10-31 status follow-up passes both focused status regressions with
`cargo test -p ezee-app --locked -j 2 status_feedback -- --nocapture`. The
native AccessKit adapter activates lazily after an assistive-technology tree
request; its first synchronous query can contain a placeholder until the
requested repaint publishes the egui tree. This source behavior does not prove
that a particular native query activated the adapter or that speech occurred.

## Native acceptance checklist — still open

Record the build identifier, Windows version, display scale, reader and reader
version, profile, and observed result for each run. Include failures and
reproduction steps; do not close a gate from a screenshot alone.

- [ ] With real Tab/Shift+Tab input, reach core toolbar, project, timeline,
      palette, Help, and modeling operation controls in a usable order.
- [ ] Confirm a visible focus indicator at 100%, 150%, and 200% display scale.
- [ ] Use a keyboard to open command search, filter, choose a result, run it,
      close the palette, and resume the editor without losing focus.
- [ ] Use a keyboard to create a primitive, set an operation's numeric values,
      apply/cancel it, undo/redo, save, reopen, and render.
- [ ] Check NVDA and Windows Narrator announcements for names, roles, values,
      disabled states, checkbox states, and focus changes on the core controls.
- [ ] Verify named numeric controls remain editable and announce their updated
      values while typing, using arrow keys, and committing/resetting drafts.
- [ ] Confirm NVDA and Windows Narrator announce representative Save, import,
      render, and draft-guard feedback from the live status region.
- [ ] Verify modal dialogs retain focus appropriately and return it to a
      sensible control after dismissal; check first launch, unsaved changes,
      recovery, import, and error handling.
- [ ] Review text contrast, focus contrast, readable sizing, and layout at the
      supported minimum window size and display scales.

## Remaining audit scope

Operation, primitive, transform, component, outliner, framing, projection,
representative Properties controls, and global status feedback now have
synthetic semantic/name coverage.
Representative render, keyframe, import, diagnostics, snapping, UV, and material
controls now have synthetic semantic/focus coverage. Modifier stacks, popup
contents, per-operation error details, dialog focus retention/return, UV and
animation canvases, and custom viewport manipulation still need a complete
control-by-control keyboard audit. A text label next to a widget or a hover
tooltip alone is insufficient. Custom viewport selection and manipulation also
need an explicit accessible interaction design; this milestone does not claim
complete keyboard-only 3D modeling or screen-reader support.
