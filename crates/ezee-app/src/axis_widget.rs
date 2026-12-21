//! Compact clickable viewport axis widget.
//!
//! The widget deliberately returns a view intent instead of changing the
//! editor state. The owner can dispatch the existing named-view actions so
//! Camera/User bookkeeping remains in one place and no scene/history entry is
//! created by a click.

use super::{Camera, NamedView};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};

const WIDGET_SIZE: Vec2 = Vec2::new(178.0, 152.0);
const GRID_ORIGIN: Vec2 = Vec2::new(8.0, 8.0);
const CELL_SIZE: Vec2 = Vec2::new(54.0, 28.0);
const GAP: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AxisWidgetAction {
    View(NamedView),
    User,
}

#[derive(Clone, Copy)]
struct Face {
    action: AxisWidgetAction,
    label: &'static str,
    accessibility_label: &'static str,
    column: u8,
    row: u8,
}

const FACES: [Face; 7] = [
    Face {
        action: AxisWidgetAction::View(NamedView::Top),
        label: "Top",
        accessibility_label: "Top view",
        column: 1,
        row: 0,
    },
    Face {
        action: AxisWidgetAction::View(NamedView::Front),
        label: "Front",
        accessibility_label: "Front view",
        column: 1,
        row: 1,
    },
    Face {
        action: AxisWidgetAction::View(NamedView::Bottom),
        label: "Bottom",
        accessibility_label: "Bottom view",
        column: 1,
        row: 2,
    },
    Face {
        action: AxisWidgetAction::View(NamedView::Left),
        label: "Left",
        accessibility_label: "Left view",
        column: 0,
        row: 1,
    },
    Face {
        action: AxisWidgetAction::View(NamedView::Right),
        label: "Right",
        accessibility_label: "Right view",
        column: 2,
        row: 1,
    },
    Face {
        action: AxisWidgetAction::View(NamedView::Back),
        label: "Back",
        accessibility_label: "Back view",
        column: 0,
        row: 2,
    },
    Face {
        action: AxisWidgetAction::User,
        label: "User",
        accessibility_label: "User view",
        column: 2,
        row: 2,
    },
];

fn face_rect(widget: Rect, face: Face) -> Rect {
    let origin = widget.min + GRID_ORIGIN;
    let min = origin
        + Vec2::new(
            f32::from(face.column) * (CELL_SIZE.x + GAP),
            f32::from(face.row) * (CELL_SIZE.y + GAP),
        );
    Rect::from_min_size(min, CELL_SIZE)
}

#[cfg(test)]
fn widget_rect(min: Pos2) -> Rect {
    Rect::from_min_size(min, WIDGET_SIZE)
}

fn face_color(action: AxisWidgetAction, hovered: bool) -> Color32 {
    if hovered {
        return Color32::from_rgb(76, 138, 139);
    }
    match action {
        AxisWidgetAction::View(NamedView::Top | NamedView::Bottom) => {
            Color32::from_rgb(67, 102, 134)
        }
        AxisWidgetAction::View(NamedView::Front | NamedView::Back) => {
            Color32::from_rgb(77, 121, 103)
        }
        AxisWidgetAction::View(NamedView::Left | NamedView::Right) => {
            Color32::from_rgb(128, 94, 70)
        }
        AxisWidgetAction::User => Color32::from_rgb(90, 90, 103),
    }
}

/// Return the nearest face in the requested spatial direction.  The grid has
/// intentional gaps (for example, there is no face above Left), so directional
/// navigation uses the forward distance first and the perpendicular distance
/// as a stable tie-breaker instead of stopping at an empty cell.
fn directional_neighbor(index: usize, key: egui::Key) -> Option<usize> {
    let source = FACES.get(index)?;
    let (direction_x, direction_y) = match key {
        egui::Key::ArrowUp => (0.0_f32, -1.0_f32),
        egui::Key::ArrowDown => (0.0, 1.0),
        egui::Key::ArrowLeft => (-1.0, 0.0),
        egui::Key::ArrowRight => (1.0, 0.0),
        _ => return None,
    };
    let source_x = f32::from(source.column);
    let source_y = f32::from(source.row);
    FACES
        .iter()
        .enumerate()
        .filter(|(candidate_index, candidate)| {
            *candidate_index != index
                && ((f32::from(candidate.column) - source_x) * direction_x
                    + (f32::from(candidate.row) - source_y) * direction_y)
                    > 0.0
        })
        .min_by(|(_, left), (_, right)| {
            let left_dx = f32::from(left.column) - source_x;
            let left_dy = f32::from(left.row) - source_y;
            let right_dx = f32::from(right.column) - source_x;
            let right_dy = f32::from(right.row) - source_y;
            let left_forward = left_dx * direction_x + left_dy * direction_y;
            let right_forward = right_dx * direction_x + right_dy * direction_y;
            let left_perpendicular = (left_dx * direction_y - left_dy * direction_x).abs();
            let right_perpendicular = (right_dx * direction_y - right_dy * direction_x).abs();
            left_forward
                .total_cmp(&right_forward)
                .then_with(|| left_perpendicular.total_cmp(&right_perpendicular))
        })
        .map(|(candidate_index, _)| candidate_index)
}

/// Show the widget and return the view intent clicked during this frame.
pub(crate) fn show(ui: &mut egui::Ui, camera: &Camera) -> Option<AxisWidgetAction> {
    let (widget, _) = ui.allocate_exact_size(WIDGET_SIZE, Sense::hover());
    let painter = ui.painter_at(widget);
    painter.rect_filled(widget, 6.0, Color32::from_gray(29));
    painter.rect_stroke(
        widget,
        6.0,
        Stroke::new(1.0, Color32::from_gray(76)),
        egui::StrokeKind::Inside,
    );

    // A small isometric cue makes the button grid read as a view cube while
    // retaining generous rectangular hit targets for mouse and touch input.
    let cube_center = Pos2::new(widget.center().x, widget.bottom() - 28.0);
    let axis = 11.0;
    painter.line_segment(
        [cube_center, cube_center + Vec2::new(axis, -axis * 0.7)],
        Stroke::new(2.0, Color32::from_rgb(223, 96, 96)),
    );
    painter.line_segment(
        [cube_center, cube_center + Vec2::new(-axis, -axis * 0.7)],
        Stroke::new(2.0, Color32::from_rgb(103, 178, 111)),
    );
    painter.line_segment(
        [cube_center, cube_center + Vec2::new(0.0, axis)],
        Stroke::new(2.0, Color32::from_rgb(102, 145, 220)),
    );
    painter.text(
        widget.left_top() + Vec2::new(8.0, 112.0),
        Align2::LEFT_TOP,
        if camera.orthographic {
            "Axis • Ortho"
        } else {
            "Axis • Persp"
        },
        FontId::proportional(11.0),
        Color32::from_gray(180),
    );

    let mut clicked = None;
    for (index, face) in FACES.into_iter().enumerate() {
        let rect = face_rect(widget, face);
        let response = ui.interact(
            rect,
            ui.make_persistent_id(("axis_widget_face", index)),
            Sense::click(),
        );
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                response.enabled(),
                face.accessibility_label,
            )
        });
        painter.rect_filled(rect, 4.0, face_color(face.action, response.hovered()));
        painter.rect_stroke(
            rect,
            4.0,
            Stroke::new(1.0, Color32::from_gray(118)),
            egui::StrokeKind::Inside,
        );
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            face.label,
            FontId::proportional(11.0),
            Color32::WHITE,
        );
        // Draw this after the face so keyboard focus is visible against the
        // custom fill and text, matching the rest of the editor's controls.
        let response = crate::focus_outline(response);
        if response.has_focus() {
            for key in [
                egui::Key::ArrowUp,
                egui::Key::ArrowDown,
                egui::Key::ArrowLeft,
                egui::Key::ArrowRight,
            ] {
                if ui.input(|input| input.key_pressed(key)) {
                    if let Some(next) = directional_neighbor(index, key) {
                        ui.memory_mut(|memory| {
                            memory.request_focus(ui.make_persistent_id(("axis_widget_face", next)))
                        });
                    }
                    break;
                }
            }
        }
        if response.clicked() {
            clicked = Some(face.action);
        }
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keyboard_event(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn face_id(index: usize) -> egui::Id {
        egui::Id::new("axis_widget_test").with(("axis_widget_face", index))
    }

    fn frame_output(
        ctx: &egui::Context,
        camera: &Camera,
        events: Vec<egui::Event>,
    ) -> (Option<AxisWidgetAction>, egui::FullOutput) {
        let mut action = None;
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(320.0, 260.0))),
                events,
                focused: true,
                ..Default::default()
            },
            |ctx| {
                egui::Area::new(egui::Id::new("axis_widget_test"))
                    .fixed_pos(Pos2::ZERO)
                    .show(ctx, |ui| action = show(ui, camera));
            },
        );
        (action, output)
    }

    fn frame(
        ctx: &egui::Context,
        camera: &Camera,
        events: Vec<egui::Event>,
    ) -> Option<AxisWidgetAction> {
        frame_output(ctx, camera, events).0
    }

    #[test]
    fn face_layout_is_compact_non_overlapping_and_inside_widget() {
        let widget = widget_rect(Pos2::ZERO);
        let mut seen = Vec::new();
        for face in FACES {
            let rect = face_rect(widget, face);
            assert!(widget.contains(rect.min) && widget.contains(rect.max));
            assert!(seen.iter().all(|other: &Rect| !other.intersects(rect)));
            seen.push(rect);
        }
        assert_eq!(FACES.len(), 7);
    }

    #[test]
    fn clicking_face_returns_view_intent_without_mutating_camera() {
        let context = egui::Context::default();
        let camera = Camera::default();
        let before = (
            camera.target,
            camera.yaw,
            camera.pitch,
            camera.distance,
            camera.orthographic,
        );
        let widget = widget_rect(Pos2::ZERO);
        let face = face_rect(widget, FACES[0]);
        let point = face.center();
        assert_eq!(frame(&context, &camera, vec![]), None);
        assert_eq!(
            frame(&context, &camera, vec![egui::Event::PointerMoved(point)],),
            None
        );
        assert_eq!(
            frame(
                &context,
                &camera,
                vec![egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                }],
            ),
            None
        );
        assert_eq!(
            frame(
                &context,
                &camera,
                vec![egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            ),
            Some(AxisWidgetAction::View(NamedView::Top))
        );
        assert_eq!(
            (
                camera.target,
                camera.yaw,
                camera.pitch,
                camera.distance,
                camera.orthographic
            ),
            before
        );
    }

    #[test]
    fn faces_publish_descriptive_accesskit_button_names() {
        let context = egui::Context::default();
        context.enable_accesskit();
        let camera = Camera::default();
        let (_, output) = frame_output(&context, &camera, vec![]);
        let tree = output
            .platform_output
            .accesskit_update
            .expect("axis faces publish an AccessKit tree");
        for face in FACES {
            let node = tree
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some(face.accessibility_label))
                .map(|(_, node)| node);
            let node = node.unwrap_or_else(|| {
                panic!(
                    "missing AccessKit node for {:?}; labels={:?}",
                    face.action,
                    tree.nodes
                        .iter()
                        .filter_map(|(_, node)| node.label())
                        .collect::<Vec<_>>()
                )
            });
            assert_eq!(node.role(), egui::accesskit::Role::Button);
            assert_eq!(node.label(), Some(face.accessibility_label));
            assert!(node.supports_action(egui::accesskit::Action::Click));
        }
    }

    #[test]
    fn keyboard_activation_reaches_every_face_and_keeps_camera_immutable() {
        let context = egui::Context::default();
        let camera = Camera::default();
        let before = (
            camera.target,
            camera.yaw,
            camera.pitch,
            camera.distance,
            camera.orthographic,
        );

        // Warm the widget tree before installing focus, mirroring native egui
        // focus traversal where the target is known from the prior pass.
        assert_eq!(frame(&context, &camera, vec![]), None);
        for (index, face) in FACES.into_iter().enumerate() {
            context.memory_mut(|memory| memory.request_focus(face_id(index)));
            assert_eq!(frame(&context, &camera, vec![]), None);
            let key = if index % 2 == 0 {
                egui::Key::Enter
            } else {
                egui::Key::Space
            };
            let (action, output) = frame_output(&context, &camera, vec![keyboard_event(key)]);
            assert_eq!(action, Some(face.action));
            let rect = face_rect(widget_rect(Pos2::ZERO), face);
            assert!(
                output.shapes.iter().any(|shape| {
                    matches!(
                        &shape.shape,
                        egui::epaint::Shape::Rect(painted)
                            if painted.stroke.color == crate::ACCENT
                                && painted.stroke.width == 2.0
                                && painted.rect == rect.expand(2.0)
                    )
                }),
                "focused {} face should have a visible keyboard outline",
                face.label
            );
        }
        assert_eq!(
            (
                camera.target,
                camera.yaw,
                camera.pitch,
                camera.distance,
                camera.orthographic
            ),
            before
        );
    }

    #[test]
    fn tab_traversal_visits_each_face_without_pointer_input() {
        let context = egui::Context::default();
        let camera = Camera::default();
        assert_eq!(frame(&context, &camera, vec![]), None);
        context.memory_mut(|memory| memory.request_focus(face_id(0)));
        assert_eq!(frame(&context, &camera, vec![]), None);
        for (expected_index, face) in FACES.iter().enumerate().skip(1) {
            assert_eq!(
                frame(&context, &camera, vec![keyboard_event(egui::Key::Tab)]),
                None
            );
            // egui applies the next-focus request at the end of the Tab
            // frame, so observe it on the following idle pass.
            assert_eq!(frame(&context, &camera, vec![]), None);
            assert!(
                context.memory(|memory| memory.has_focus(face_id(expected_index))),
                "Tab traversal should focus the {} face",
                face.label
            );
        }
    }

    #[test]
    fn arrow_keys_follow_spatial_faces_and_skip_empty_grid_cells() {
        let context = egui::Context::default();
        let camera = Camera::default();
        assert_eq!(frame(&context, &camera, vec![]), None);

        // Front -> Left exercises a horizontal move. Left -> Top exercises a
        // diagonal move over the intentionally empty upper-left grid cell.
        context.memory_mut(|memory| memory.request_focus(face_id(1)));
        assert_eq!(frame(&context, &camera, vec![]), None);
        assert_eq!(
            frame(
                &context,
                &camera,
                vec![keyboard_event(egui::Key::ArrowLeft)]
            ),
            None
        );
        assert_eq!(
            frame(&context, &camera, vec![]),
            None,
            "directional focus changes must not activate a view"
        );
        assert!(context.memory(|memory| memory.has_focus(face_id(3))));

        assert_eq!(
            frame(&context, &camera, vec![keyboard_event(egui::Key::ArrowUp)]),
            None
        );
        assert_eq!(frame(&context, &camera, vec![]), None);
        assert!(context.memory(|memory| memory.has_focus(face_id(0))));
    }
}
