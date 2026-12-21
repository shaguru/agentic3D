//! Small creation form; parameters create source geometry through shared commands.
use eframe::egui::{self, Color32, Stroke};
use ezee_core::Command;

const ACCENT: Color32 = Color32::from_rgb(105, 219, 192);

fn focus_outline(response: egui::Response) -> egui::Response {
    if response.has_focus() {
        response.ctx.layer_painter(response.layer_id).rect_stroke(
            response.rect.expand(2.0),
            3.0,
            Stroke::new(2.0, ACCENT),
            egui::StrokeKind::Outside,
        );
    }
    response
}

fn named_button(response: egui::Response, label: &str) -> egui::Response {
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, response.enabled(), label)
    });
    focus_outline(response)
}

fn named_number(response: egui::Response, label: &str, value: f64) -> egui::Response {
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::drag_value(response.enabled(), value);
        info.label = Some(label.into());
        info
    });
    focus_outline(response)
}

fn named_text(response: egui::Response, label: &str, value: &str) -> egui::Response {
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::text_edit(response.enabled(), value, value);
        info.label = Some(label.into());
        info
    });
    focus_outline(response)
}

fn named_checkbox(response: egui::Response, label: &str, checked: bool) -> egui::Response {
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::Checkbox,
            response.enabled(),
            checked,
            label,
        )
    });
    focus_outline(response)
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum PrimitiveKind {
    #[default]
    Cube,
    Plane,
    Cylinder,
    Sphere,
}

impl PrimitiveKind {
    fn label(self) -> &'static str {
        match self {
            Self::Cube => "Cube",
            Self::Plane => "Plane",
            Self::Cylinder => "Cylinder",
            Self::Sphere => "UV sphere",
        }
    }
}

pub struct PrimitivePanel {
    pub open: bool,
    was_open: bool,
    return_focus: Option<egui::Id>,
    focused_control: Option<egui::Id>,
    kind: PrimitiveKind,
    name: String,
    size: f32,
    width: f32,
    length: f32,
    radius: f32,
    depth: f32,
    segments_x: u32,
    segments_y: u32,
    segments: u32,
    height_segments: u32,
    rings: u32,
    capped: bool,
}

impl Default for PrimitivePanel {
    fn default() -> Self {
        Self {
            open: false,
            was_open: false,
            return_focus: None,
            focused_control: None,
            kind: PrimitiveKind::Cube,
            name: String::new(),
            size: 2.0,
            width: 2.0,
            length: 2.0,
            radius: 1.0,
            depth: 2.0,
            segments_x: 1,
            segments_y: 1,
            segments: 32,
            height_segments: 1,
            rings: 16,
            capped: true,
        }
    }
}

impl PrimitivePanel {
    pub(crate) fn owns_keyboard_focus(&self, ctx: &egui::Context) -> bool {
        if !self.open {
            return false;
        }
        ctx.memory(|memory| memory.focused())
            .or_else(|| {
                self.focused_control
                    .filter(|id| ctx.memory(|memory| memory.had_focus_last_frame(*id)))
            })
            .and_then(|id| ctx.read_response(id))
            .is_some_and(|response| {
                response.layer_id
                    == egui::LayerId::new(egui::Order::Middle, egui::Id::new("primitive_creation"))
            })
    }

    fn restore_focus(&mut self, ctx: &egui::Context) {
        let focused = ctx.memory(|memory| memory.focused());
        let focused_here = focused.filter(|id| {
            ctx.read_response(*id).is_some_and(|response| {
                response.layer_id
                    == egui::LayerId::new(egui::Order::Middle, egui::Id::new("primitive_creation"))
            })
        });
        if let Some(id) = focused_here {
            ctx.memory_mut(|memory| memory.surrender_focus(id));
        }
        if focused.is_none() || focused_here.is_some() {
            if let Some(id) = self.return_focus.take().filter(|id| {
                // read_response includes the previous pass. This guards an
                // opener that is already gone; generic current-pass emission
                // remains a separate focus-return acceptance requirement.
                ctx.read_response(*id).is_some_and(|response| {
                    response.enabled() && response.layer_id.order == egui::Order::Background
                })
            }) {
                ctx.memory_mut(|memory| memory.request_focus(id));
            }
        }
        self.return_focus = None;
        self.was_open = false;
        self.focused_control = None;
    }

    fn command(&self, revision: u64) -> Command {
        let name = if self.name.trim().is_empty() {
            format!("{} {}", self.kind.label(), revision.saturating_add(1))
        } else {
            self.name.clone()
        };
        match self.kind {
            PrimitiveKind::Cube => Command::CreateCube {
                name,
                size: self.size,
            },
            PrimitiveKind::Plane => Command::CreatePlane {
                name,
                width: self.width,
                length: self.length,
                segments_x: self.segments_x,
                segments_y: self.segments_y,
            },
            PrimitiveKind::Cylinder => Command::CreateCylinder {
                name,
                radius: self.radius,
                depth: self.depth,
                segments: self.segments,
                height_segments: self.height_segments,
                capped: self.capped,
            },
            PrimitiveKind::Sphere => Command::CreateUvSphere {
                name,
                radius: self.radius,
                segments: self.segments,
                rings: self.rings,
            },
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, revision: u64) -> Option<Command> {
        if !self.open {
            if self.was_open {
                // Creation is committed by the caller, which closes the form
                // only after success. Return focus on the following frame.
                self.restore_focus(ctx);
            }
            return None;
        }
        let opening = !self.was_open;
        if opening {
            self.return_focus = ctx.memory(|memory| memory.focused()).filter(|id| {
                ctx.read_response(*id).is_some_and(|response| {
                    response.layer_id.order == egui::Order::Background && response.enabled()
                })
            });
            self.was_open = true;
        }
        // A combobox gets the first Escape to close its own popup.
        let popup_open = ctx.memory(|memory| memory.any_popup_open());
        let owns_focus = self.owns_keyboard_focus(ctx);
        let popup_escape =
            owns_focus && popup_open && ctx.input(|input| input.key_pressed(egui::Key::Escape));
        let escape_closes = owns_focus
            && !popup_open
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let mut open = self.open;
        let mut cancel = escape_closes;
        let mut command = None;
        egui::Window::new("Create primitive")
            .id(egui::Id::new("primitive_creation"))
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| {
                let primitive_type = egui::ComboBox::new("primitive_kind", "Primitive type")
                    .selected_text(self.kind.label())
                    .show_ui(ui, |ui| {
                        for kind in [
                            PrimitiveKind::Cube,
                            PrimitiveKind::Plane,
                            PrimitiveKind::Cylinder,
                            PrimitiveKind::Sphere,
                        ] {
                            ui.selectable_value(&mut self.kind, kind, kind.label());
                        }
                    });
                primitive_type.response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::ComboBox,
                        primitive_type.response.enabled(),
                        format!("Primitive type: {}", self.kind.label()),
                    )
                });
                focus_outline(primitive_type.response);
                ui.horizontal(|ui| {
                    let label = ui.label("Name");
                    let response = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.name)
                                .hint_text("Automatic name")
                                .desired_width(210.0),
                        )
                        .labelled_by(label.id);
                    let response = named_text(response, "Primitive name", &self.name);
                    if opening {
                        response.request_focus();
                    }
                });
                egui::Grid::new("primitive_dimensions").show(ui, |ui| match self.kind {
                    PrimitiveKind::Cube => dimension(ui, "Size (m)", &mut self.size),
                    PrimitiveKind::Plane => {
                        dimension(ui, "Width / X (m)", &mut self.width);
                        dimension(ui, "Length / Y (m)", &mut self.length);
                        segments(ui, "X segments", &mut self.segments_x, 1..=64);
                        segments(ui, "Y segments", &mut self.segments_y, 1..=64);
                    }
                    PrimitiveKind::Cylinder => {
                        dimension(ui, "Radius (m)", &mut self.radius);
                        dimension(ui, "Depth / Z (m)", &mut self.depth);
                        segments(ui, "Radial segments", &mut self.segments, 3..=128);
                        segments(ui, "Height segments", &mut self.height_segments, 1..=64);
                    }
                    PrimitiveKind::Sphere => {
                        dimension(ui, "Radius (m)", &mut self.radius);
                        segments(ui, "Segments", &mut self.segments, 3..=128);
                        segments(ui, "Latitude divisions", &mut self.rings, 2..=64);
                    }
                });
                if self.kind == PrimitiveKind::Cylinder {
                    let response = ui.checkbox(&mut self.capped, "Cap ends");
                    named_checkbox(response, "Cap cylinder ends", self.capped);
                }
                ui.small("Created at the origin, with Z up. Move after creation.");
                ui.small("Create commits one undo step. This form has no scene preview.");
                ui.horizontal(|ui| {
                    if named_button(ui.button("Create"), "Create primitive").clicked() {
                        command = Some(self.command(revision));
                    }
                    if named_button(ui.button("Reset values"), "Reset primitive values").clicked() {
                        let kind = self.kind;
                        let return_focus = self.return_focus;
                        *self = Self {
                            open: true,
                            was_open: true,
                            return_focus,
                            kind,
                            ..Self::default()
                        };
                    }
                    cancel |=
                        named_button(ui.button("Cancel"), "Cancel primitive creation").clicked();
                });
                ui.small("Escape cancels without creating geometry.");
            });
        if popup_escape && ctx.memory(|memory| memory.focused()).is_none() {
            if let Some(id) = self.focused_control {
                if ctx.read_response(id).is_some() {
                    ctx.memory_mut(|memory| memory.request_focus(id));
                }
            }
        }
        self.focused_control = ctx.memory(|memory| memory.focused()).filter(|id| {
            ctx.read_response(*id).is_some_and(|response| {
                response.layer_id
                    == egui::LayerId::new(egui::Order::Middle, egui::Id::new("primitive_creation"))
            })
        });
        self.open = open && !cancel;
        if !self.open {
            command = None;
            self.restore_focus(ctx);
        }
        command
    }
}

fn dimension(ui: &mut egui::Ui, label: &str, value: &mut f32) {
    let label_response = ui.label(label);
    let response = ui
        .add(
            egui::DragValue::new(value)
                .speed(0.05)
                .range(0.0001..=100_000.0),
        )
        .labelled_by(label_response.id);
    named_number(response, label, f64::from(*value));
    ui.end_row();
}

fn segments(ui: &mut egui::Ui, label: &str, value: &mut u32, range: std::ops::RangeInclusive<u32>) {
    let label_response = ui.label(label);
    let response = ui
        .add(egui::DragValue::new(value).range(range))
        .labelled_by(label_response.id);
    named_number(response, label, f64::from(*value));
    ui.end_row();
}

#[cfg(test)]
mod tests {
    use super::*;
    use ezee_core::Scene;

    #[test]
    fn primitive_panel_publishes_named_accesskit_controls() {
        let context = egui::Context::default();
        context.enable_accesskit();
        let mut panel = PrimitivePanel {
            open: true,
            kind: PrimitiveKind::Cylinder,
            ..Default::default()
        };
        let mut update = None;
        for _ in 0..3 {
            let output = context.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(900.0, 700.0),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    panel.show(ctx, 0);
                },
            );
            if output.platform_output.accesskit_update.is_some() {
                update = output.platform_output.accesskit_update;
            }
        }
        let tree = update.expect("primitive panel publishes an AccessKit tree");
        let labels: Vec<String> = tree
            .nodes
            .iter()
            .filter_map(|(_, node)| node.label().map(ToOwned::to_owned))
            .collect();
        for expected in [
            "Primitive type: Cylinder",
            "Primitive name",
            "Radius (m)",
            "Depth / Z (m)",
            "Radial segments",
            "Height segments",
            "Cap cylinder ends",
            "Create primitive",
            "Reset primitive values",
            "Cancel primitive creation",
        ] {
            assert!(
                labels.iter().any(|label| label == expected),
                "missing AccessKit label {expected:?}; labels={labels:?}"
            );
        }
    }

    fn keyboard_event(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn frame(
        ctx: &egui::Context,
        panel: &mut PrimitivePanel,
        events: Vec<egui::Event>,
        focus_opener: bool,
    ) -> (egui::FullOutput, Option<Command>, egui::Id) {
        let mut command = None;
        let mut opener = egui::Id::NULL;
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 700.0),
                )),
                events,
                focused: true,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let response = ui.button("Open primitive form");
                    opener = response.id;
                    if focus_opener {
                        response.request_focus();
                    }
                });
                command = panel.show(ctx, 0);
            },
        );
        (output, command, opener)
    }

    fn focused_label(output: &egui::FullOutput) -> Option<&str> {
        let tree = output.platform_output.accesskit_update.as_ref()?;
        tree.nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .and_then(|(_, node)| node.label())
    }

    fn assert_valid_focus(output: &egui::FullOutput) {
        let tree = output.platform_output.accesskit_update.as_ref().unwrap();
        assert!(tree.nodes.iter().any(|(id, _)| *id == tree.focus));
    }

    #[test]
    fn primitive_escape_ignores_an_unrelated_control_and_external_close_preserves_its_focus() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut panel = PrimitivePanel {
            open: true,
            ..Default::default()
        };
        let _ = frame(&ctx, &mut panel, Vec::new(), false);
        let (_, _, opener) = frame(&ctx, &mut panel, Vec::new(), true);
        let (output, command, _) = frame(
            &ctx,
            &mut panel,
            vec![keyboard_event(egui::Key::Escape)],
            false,
        );
        assert!(panel.open);
        assert!(command.is_none());
        assert_valid_focus(&output);
        let _ = frame(&ctx, &mut panel, Vec::new(), true);
        panel.open = false;
        let (output, _, _) = frame(&ctx, &mut panel, Vec::new(), false);
        assert_eq!(ctx.memory(|memory| memory.focused()), Some(opener));
        assert_valid_focus(&output);
    }

    #[test]
    fn primitive_popup_escape_closes_the_popup_before_the_form() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut panel = PrimitivePanel {
            open: true,
            ..Default::default()
        };
        let _ = frame(&ctx, &mut panel, Vec::new(), false);
        let mut previous = keyboard_event(egui::Key::Tab);
        if let egui::Event::Key { modifiers, .. } = &mut previous {
            modifiers.shift = true;
        }
        let _ = frame(&ctx, &mut panel, vec![previous], false);
        let (output, _, _) = frame(&ctx, &mut panel, Vec::new(), false);
        assert_eq!(focused_label(&output), Some("Primitive type: Cube"));
        let _ = frame(
            &ctx,
            &mut panel,
            vec![keyboard_event(egui::Key::Enter)],
            false,
        );
        assert!(ctx.memory(|memory| memory.any_popup_open()));
        let (output, command, _) = frame(
            &ctx,
            &mut panel,
            vec![keyboard_event(egui::Key::Escape)],
            false,
        );
        assert!(panel.open);
        assert!(command.is_none());
        assert!(!ctx.memory(|memory| memory.any_popup_open()));
        assert_valid_focus(&output);
        let (_, command, _) = frame(
            &ctx,
            &mut panel,
            vec![keyboard_event(egui::Key::Escape)],
            false,
        );
        assert!(!panel.open);
        assert!(command.is_none());
        let (output, _, _) = frame(&ctx, &mut panel, Vec::new(), false);
        assert_valid_focus(&output);
    }

    #[test]
    fn primitive_reset_is_keyboard_accessible_and_keeps_the_opener_for_cancel() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut panel = PrimitivePanel::default();
        let (_, _, opener) = frame(&ctx, &mut panel, Vec::new(), true);
        panel.open = true;
        panel.size = 7.0;
        panel.name = "Draft cube".into();
        let _ = frame(&ctx, &mut panel, Vec::new(), false);
        let mut reached_reset = false;
        for _ in 0..10 {
            let _ = frame(
                &ctx,
                &mut panel,
                vec![keyboard_event(egui::Key::Tab)],
                false,
            );
            let (output, _, _) = frame(&ctx, &mut panel, Vec::new(), false);
            if focused_label(&output) == Some("Reset primitive values") {
                reached_reset = true;
                break;
            }
        }
        assert!(reached_reset);
        let (_, command, _) = frame(
            &ctx,
            &mut panel,
            vec![keyboard_event(egui::Key::Enter)],
            false,
        );
        assert!(command.is_none());
        assert_eq!(panel.size, PrimitivePanel::default().size);
        assert!(panel.name.is_empty());
        assert_eq!(panel.return_focus, Some(opener));
        let (output, _, _) = frame(&ctx, &mut panel, Vec::new(), false);
        assert_eq!(focused_label(&output), Some("Reset primitive values"));
        let _ = frame(
            &ctx,
            &mut panel,
            vec![keyboard_event(egui::Key::Tab)],
            false,
        );
        let _ = frame(&ctx, &mut panel, Vec::new(), false);
        let _ = frame(
            &ctx,
            &mut panel,
            vec![keyboard_event(egui::Key::Enter)],
            false,
        );
        assert!(!panel.open);
        assert_eq!(ctx.memory(|memory| memory.focused()), Some(opener));
    }

    #[test]
    fn primitive_never_restores_focus_to_a_disappeared_window_control() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut panel = PrimitivePanel::default();
        let mut transient = None;
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 700.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::Window::new("Transient launcher").show(ctx, |ui| {
                    let button = ui.button("Open Create Primitive");
                    transient = Some(button.id);
                    button.request_focus();
                    panel.open = true;
                });
                assert!(panel.show(ctx, 0).is_none());
            },
        );
        assert_eq!(panel.return_focus, None);
        let _ = frame(&ctx, &mut panel, Vec::new(), false);
        let (output, command, _) = frame(
            &ctx,
            &mut panel,
            vec![keyboard_event(egui::Key::Escape)],
            false,
        );
        assert!(!panel.open);
        assert!(command.is_none());
        assert_ne!(ctx.memory(|memory| memory.focused()), transient);
        assert_valid_focus(&output);
        let (output, _, _) = frame(&ctx, &mut panel, Vec::new(), false);
        assert_valid_focus(&output);
    }

    #[test]
    fn primitive_keyboard_traversal_reaches_cancel_and_restores_the_opener() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut panel = PrimitivePanel::default();
        let (_, _, opener) = frame(&ctx, &mut panel, Vec::new(), true);
        panel.open = true;
        let _ = frame(&ctx, &mut panel, Vec::new(), false);
        let (output, _, _) = frame(&ctx, &mut panel, Vec::new(), false);
        assert_eq!(focused_label(&output), Some("Primitive name"));
        let mut reached_cancel = false;
        for _ in 0..12 {
            let _ = frame(
                &ctx,
                &mut panel,
                vec![keyboard_event(egui::Key::Tab)],
                false,
            );
            let (output, command, _) = frame(&ctx, &mut panel, Vec::new(), false);
            assert!(command.is_none(), "Tab must not create geometry");
            if focused_label(&output) == Some("Cancel primitive creation") {
                reached_cancel = true;
                break;
            }
        }
        assert!(reached_cancel, "Tab must reach the explicit Cancel action");
        let (_, command, _) = frame(
            &ctx,
            &mut panel,
            vec![keyboard_event(egui::Key::Enter)],
            false,
        );
        assert!(command.is_none());
        assert!(!panel.open);
        assert_eq!(ctx.memory(|memory| memory.focused()), Some(opener));
    }

    #[test]
    fn primitive_escape_and_successful_external_close_restore_focus_without_a_command() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut panel = PrimitivePanel::default();
        let (_, _, opener) = frame(&ctx, &mut panel, Vec::new(), true);
        panel.open = true;
        let _ = frame(&ctx, &mut panel, Vec::new(), false);
        let (_, command, _) = frame(
            &ctx,
            &mut panel,
            vec![keyboard_event(egui::Key::Escape)],
            false,
        );
        assert!(command.is_none());
        assert!(!panel.open);
        assert_eq!(ctx.memory(|memory| memory.focused()), Some(opener));
        panel.open = true;
        let _ = frame(&ctx, &mut panel, Vec::new(), false);
        panel.open = false; // The caller closes only after committing creation.
        let (_, command, _) = frame(&ctx, &mut panel, Vec::new(), false);
        assert!(command.is_none());
        assert_eq!(ctx.memory(|memory| memory.focused()), Some(opener));
    }

    #[test]
    fn form_creates_every_primitive_through_one_undoable_command() {
        for kind in [
            PrimitiveKind::Cube,
            PrimitiveKind::Plane,
            PrimitiveKind::Cylinder,
            PrimitiveKind::Sphere,
        ] {
            let panel = PrimitivePanel {
                kind,
                ..Default::default()
            };
            let mut scene = Scene::default();
            let before = scene.digest().unwrap();
            scene.execute(panel.command(scene.revision)).unwrap();
            scene.validate().unwrap();
            assert_eq!(scene.objects().len(), 1);
            assert!(scene
                .object(scene.selection().active_object.unwrap())
                .unwrap()
                .name
                .starts_with(kind.label()));
            scene.undo().unwrap();
            assert_eq!(scene.digest().unwrap(), before);
        }
    }
}
