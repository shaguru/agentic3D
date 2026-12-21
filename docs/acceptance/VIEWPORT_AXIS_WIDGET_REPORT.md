# Viewport axis widget

Date: 2026-11-07

The viewport now contains a compact clickable axis widget component. It exposes
Top, Bottom, Front, Back, Left, Right, and User face intents and draws a small
RGB axis cue plus the current perspective/orthographic state. Each face has a
keyboard/accessibility label and a rectangular hit target suitable for mouse or
touch input.

The component returns `AxisWidgetAction` instead of mutating the camera, scene,
or history. The native editor can dispatch its existing named-view actions so
Camera/User bookkeeping remains centralized in `EzeeApp::action`.

## Accessibility and keyboard acceptance

Each face is an egui button with a descriptive AccessKit name: **Top view**,
**Bottom view**, **Front view**, **Back view**, **Left view**, **Right view**,
or **User view**. The seven faces participate in normal egui keyboard focus
traversal, show the shared mint focus outline, and activate their existing
view intent with Enter or Space. This keeps keyboard and assistive-technology
activation on the same intent-only path as pointer clicks.

When a face has keyboard focus, the Arrow keys now move focus spatially through
the view cube. Navigation chooses the nearest face in the requested direction,
skips the intentionally empty grid cells, and never activates a view by itself.
This gives keyboard and screen-reader users a predictable spatial route while
preserving Tab traversal and the intent-only camera contract.

Focused egui coverage lives beside the widget:

- `faces_publish_descriptive_accesskit_button_names` checks button roles,
  descriptive labels, and the AccessKit Click action for all seven faces.
- `keyboard_activation_reaches_every_face_and_keeps_camera_immutable` checks
  Enter and Space activation, visible focus outlines, and no camera mutation.
- `tab_traversal_visits_each_face_without_pointer_input` checks keyboard-only
  traversal across every face.
- `arrow_keys_follow_spatial_faces_and_skip_empty_grid_cells` checks directional
  focus movement, empty-cell skipping, and no accidental view activation.

Evidence:

- `crates/ezee-app/src/axis_widget.rs`
- `crates/ezee-app/src/viewport.rs`
- `crates/ezee-app/src/axis_widget.rs` tests for compact layout, non-overlap,
  clickable face intent, and no camera mutation

Parent integration:

```rust
if let Some(intent) = self.camera.axis_widget(ui) {
    match intent {
        viewport::axis_widget::AxisWidgetAction::View(view) => {
            self.set_named_view(view, "Axis widget view");
        }
        viewport::axis_widget::AxisWidgetAction::User => self.set_user_view(),
    }
}
```

The widget does not create a scene revision or undo entry. Native app test
validation is intentionally serialized by the parent lane.
