//! Device preferences for increment, grid, source-vertex, edge and surface snapping.
use crate::{focus_outline, keymap::Action, named_checkbox, named_number};
use eframe::egui;
use serde::{Deserialize, Serialize};

/// egui 0.31 removes disabled widgets from keyboard traversal, but still
/// advertises their focus/click actions through AccessKit. Keep the gesture
/// lock consistent for keyboard and assistive-technology navigation.
fn gesture_control(response: egui::Response) -> egui::Response {
    if !response.enabled() {
        response.surrender_focus();
        response.ctx.accesskit_node_builder(response.id, |node| {
            node.remove_action(egui::accesskit::Action::Focus);
            node.remove_action(egui::accesskit::Action::Click);
        });
    }
    response
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SnapSettings {
    pub enabled: bool,
    /// Distance in the active coordinate space, in meters.
    pub move_increment: f32,
    /// Angular delta in degrees.
    pub rotation_increment: f32,
    /// Scale-factor delta: 0.1 means 10% of the drag-start scale.
    pub scale_increment: f32,
    /// Independent source-vertex acquisition for Move handles.
    pub vertex_enabled: bool,
    /// Acquisition and constrained witness radius in logical UI pixels.
    pub vertex_radius: f32,
    /// Independent source-edge acquisition for Move handles.
    pub edge_enabled: bool,
    /// Acquisition and constrained witness radius in logical UI pixels.
    pub edge_radius: f32,
    /// Independent source-surface acquisition for Move handles.
    pub surface_enabled: bool,
    /// Acquisition and constrained witness radius in logical UI pixels.
    pub surface_radius: f32,
    /// Independent absolute world-origin grid for Move handles.
    pub grid_enabled: bool,
    /// World-space spacing in meters, independent of authored Local units.
    pub grid_step: f32,
}

impl Default for SnapSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            move_increment: 0.1,
            rotation_increment: 5.0,
            scale_increment: 0.1,
            vertex_enabled: false,
            vertex_radius: 12.0,
            edge_enabled: false,
            edge_radius: 12.0,
            surface_enabled: false,
            surface_radius: 12.0,
            grid_enabled: false,
            grid_step: 1.0,
        }
    }
}

impl SnapSettings {
    /// Persistence is strict: never turn a malformed on-disk value into a
    /// different setting while accepting the rest of the preferences file.
    pub fn validate(self) -> Result<(), &'static str> {
        for (value, min, max, error) in [
            (
                self.move_increment,
                0.000001,
                1_000_000.0,
                "Move snap increment must be finite and between 0.000001 and 1000000 meters",
            ),
            (
                self.rotation_increment,
                0.001,
                360.0,
                "Rotation snap increment must be finite and between 0.001 and 360 degrees",
            ),
            (
                self.scale_increment,
                0.00001,
                100.0,
                "Scale snap increment must be finite and between 0.001 and 10000 percent",
            ),
            (
                self.vertex_radius,
                2.0,
                64.0,
                "Vertex snap radius must be finite and between 2 and 64 pixels",
            ),
            (
                self.edge_radius,
                2.0,
                64.0,
                "Edge snap radius must be finite and between 2 and 64 pixels",
            ),
            (
                self.surface_radius,
                2.0,
                64.0,
                "Surface snap radius must be finite and between 2 and 64 pixels",
            ),
            (
                self.grid_step,
                0.000001,
                1_000_000.0,
                "World grid step must be finite and between 0.000001 and 1000000 meters",
            ),
        ] {
            if !value.is_finite() || !(min..=max).contains(&value) {
                return Err(error);
            }
        }
        Ok(())
    }

    pub fn normalized(self) -> Self {
        let defaults = Self::default();
        Self {
            enabled: self.enabled,
            move_increment: positive_increment(self.move_increment, defaults.move_increment),
            rotation_increment: positive_increment(
                self.rotation_increment,
                defaults.rotation_increment,
            ),
            scale_increment: positive_increment(self.scale_increment, defaults.scale_increment),
            vertex_enabled: self.vertex_enabled,
            vertex_radius: positive_increment(self.vertex_radius, defaults.vertex_radius)
                .clamp(2.0, 64.0),
            edge_enabled: self.edge_enabled,
            edge_radius: positive_increment(self.edge_radius, defaults.edge_radius)
                .clamp(2.0, 64.0),
            surface_enabled: self.surface_enabled,
            surface_radius: positive_increment(self.surface_radius, defaults.surface_radius)
                .clamp(2.0, 64.0),
            grid_enabled: self.grid_enabled,
            grid_step: positive_increment(self.grid_step, defaults.grid_step)
                .clamp(0.000001, 1_000_000.0),
        }
    }

    pub fn move_delta(self, value: f32) -> f32 {
        quantize(value, self.move_increment, self.enabled)
    }

    pub fn rotation_delta(self, value: f32) -> f32 {
        quantize(value, self.rotation_increment, self.enabled)
    }

    pub fn scale_delta(self, value: f32) -> f32 {
        quantize(value, self.scale_increment, self.enabled)
    }

    pub fn status(self, tool: Action) -> String {
        if tool == Action::Move {
            let settings = self.normalized();
            let modes = [
                ("Vertex", self.vertex_enabled, settings.vertex_radius),
                ("Edge", self.edge_enabled, settings.edge_radius),
                ("Surface", self.surface_enabled, settings.surface_radius),
            ];
            if let Some(first) = modes.iter().position(|(_, enabled, _)| *enabled) {
                let mut text = format!("Snap: {} · {:.0} px", modes[first].0, modes[first].2);
                for (name, enabled, _) in modes.iter().skip(first + 1) {
                    if *enabled {
                        text.push_str(&format!(" · {} fallback", name.to_lowercase()));
                    }
                }
                if self.grid_enabled {
                    text.push_str(" · world grid fallback");
                }
                if self.enabled {
                    text.push_str(" · increments fallback");
                }
                return text;
            }
        }
        if tool == Action::Move && self.grid_enabled {
            return format!(
                "Snap: World grid · {} m{}",
                self.normalized().grid_step,
                if self.enabled {
                    " · increments fallback"
                } else {
                    ""
                }
            );
        }
        if !self.enabled {
            return "Snap: Off".into();
        }
        let settings = self.normalized();
        match tool {
            Action::Move => format!("Snap: Δ {} m", settings.move_increment),
            Action::Rotate => format!("Snap: Δ {}°", settings.rotation_increment),
            Action::Scale => format!("Snap: Δ {}%", settings.scale_increment * 100.0),
            _ => "Snap: Increment".into(),
        }
    }

    pub fn description(self) -> String {
        let settings = self.normalized();
        format!(
            "Viewport handle increments: {} m, {}°, {}% of drag-start scale. \
             Deltas snap from the drag start in the active axes. Numeric fields stay exact. \
             Move priority: vertex → edge → surface → world grid → increments/free movement. \
             Settings are saved on this device. Each drag keeps its starting settings.",
            settings.move_increment,
            settings.rotation_increment,
            settings.scale_increment * 100.0,
        )
    }

    /// Returns whether a user changed the setting. Disable controls during a
    /// gesture: each drag retains the settings it captured when it started.
    pub fn toolbar(&mut self, ui: &mut egui::Ui, gesture_active: bool) -> bool {
        let before = *self;
        ui.add_enabled_ui(!gesture_active, |ui| {
            gesture_control(named_checkbox(
                ui.checkbox(&mut self.enabled, "Snap"),
                "Enable viewport increment snapping",
                self.enabled,
            ))
            .on_hover_text(self.description());
            gesture_control(named_checkbox(
                ui.checkbox(&mut self.vertex_enabled, "Vertex snap"),
                "Enable viewport vertex snapping", self.vertex_enabled,
            )).on_hover_text("Move only. Acquire visible committed source vertices near the moving gizmo pivot. Axis/plane constraints remain active; the yellow witness shows any remaining gap.");
            gesture_control(named_checkbox(
                ui.checkbox(&mut self.edge_enabled, "Edge snap"),
                "Enable viewport edge snapping", self.edge_enabled,
            )).on_hover_text("Move only. Acquire visible committed source edges near the moving gizmo pivot. Axis/plane constraints remain active. Vertex targets take priority, then edges, world grid and increments.");
            gesture_control(named_checkbox(ui.checkbox(&mut self.grid_enabled, "Grid snap"),
                "Enable viewport world grid snapping", self.grid_enabled))
                .on_hover_text("Move only. Snap the moving pivot to the absolute world-origin grid while preserving its axis/plane. Rotated Local constraints snap their dominant world coordinate(s). Vertex and edge targets take priority.");
            gesture_control(named_checkbox(
                ui.checkbox(&mut self.surface_enabled, "Surface snap"),
                "Enable viewport surface snapping", self.surface_enabled,
            )).on_hover_text("Move only. Acquire visible committed source faces near the moving gizmo pivot. Vertex and edge targets take priority. Axis/plane constraints remain active; the witness shows any remaining gap.");
            let menu = ui.menu_button("Snap settings", |ui| {
                ui.label("Viewport increment snapping");
                ui.horizontal(|ui| {
                    let label = ui.label("Move");
                    let response = if gesture_active {
                        ui.label(format!("{} m", self.move_increment))
                    } else {
                        ui.add(egui::DragValue::new(&mut self.move_increment)
                            .range(0.000001..=1_000_000.0).speed(0.01).max_decimals(6).suffix(" m"))
                    }.labelled_by(label.id);
                    named_number(
                        response,
                        "Move snap increment meters",
                        f64::from(self.move_increment),
                    );
                });
                ui.horizontal(|ui| {
                    let label = ui.label("Rotate");
                    let response = if gesture_active {
                        ui.label(format!("{}°", self.rotation_increment))
                    } else {
                        ui.add(egui::DragValue::new(&mut self.rotation_increment)
                            .range(0.001..=360.0).speed(1.0).max_decimals(3).suffix("°"))
                    }.labelled_by(label.id);
                    named_number(
                        response,
                        "Rotation snap increment degrees",
                        f64::from(self.rotation_increment),
                    );
                });
                ui.horizontal(|ui| {
                    let label = ui.label("Scale");
                    let mut percent = self.scale_increment * 100.0;
                    let response = if gesture_active {
                        ui.label(format!("{percent}%"))
                    } else {
                        ui.add(egui::DragValue::new(&mut percent)
                            .range(0.001..=10_000.0).speed(1.0).max_decimals(3).suffix("%"))
                    }.labelled_by(label.id);
                    if named_number(
                        response,
                        "Scale snap increment percent",
                        f64::from(percent),
                    )
                    .changed()
                    {
                        self.scale_increment = percent / 100.0;
                    }
                });
                ui.small("Scale steps are relative to the drag-start scale.");
                ui.separator();
                ui.label("Vertex snapping (Move)");
                ui.horizontal(|ui| {
                    let label = ui.label("Radius");
                    // Disabled DragValue registers focus in egui 0.31. Render
                    // a nonfocusable value while a gesture owns its settings.
                    let response = if gesture_active {
                        ui.label(format!("{:.0} px", self.vertex_radius))
                    } else {
                        ui.add(egui::DragValue::new(&mut self.vertex_radius).range(2.0..=64.0)
                            .speed(1.0).max_decimals(0).suffix(" px"))
                    }.labelled_by(label.id);
                    named_number(response, "Vertex snap radius pixels", f64::from(self.vertex_radius));
                });
                ui.small("Visible source cage only. Selected moving vertices are excluded. Yellow link shows the constrained target gap.");
                ui.separator();
                ui.label("Edge snapping (Move)");
                ui.horizontal(|ui| {
                    let label = ui.label("Radius");
                    let response = if gesture_active {
                        ui.label(format!("{:.0} px", self.edge_radius))
                    } else {
                        ui.add(egui::DragValue::new(&mut self.edge_radius).range(2.0..=64.0)
                            .speed(1.0).max_decimals(0).suffix(" px"))
                    }.labelled_by(label.id);
                    named_number(response, "Edge snap radius pixels", f64::from(self.edge_radius));
                });
                ui.small("Visible source cage only. Vertex targets take priority; an edge miss falls back to grid or increments/free movement.");
                ui.label("World grid snapping (Move)");
                ui.horizontal(|ui| {
                    let label = ui.label("Grid step");
                    let response = if gesture_active { ui.label(format!("{} m", self.grid_step)) }
                        else { ui.add(egui::DragValue::new(&mut self.grid_step).range(0.000001..=1_000_000.0)
                            .speed(0.01).max_decimals(6).suffix(" m")) }.labelled_by(label.id);
                    named_number(response, "World grid snap step meters", f64::from(self.grid_step));
                });
                ui.small("Origin (0,0,0). Axis: dominant world coordinate. Plane: best world pair. Cyan witness names constrained dimensions.");
                ui.separator();
                ui.label("Surface snapping (Move)");
                ui.horizontal(|ui| {
                    let label = ui.label("Radius");
                    let response = if gesture_active {
                        ui.label(format!("{:.0} px", self.surface_radius))
                    } else {
                        ui.add(egui::DragValue::new(&mut self.surface_radius).range(2.0..=64.0)
                            .speed(1.0).max_decimals(0).suffix(" px"))
                    }.labelled_by(label.id);
                    named_number(response, "Surface snap radius pixels", f64::from(self.surface_radius));
                });
                ui.small("Visible source faces only. Moving geometry is excluded. The constrained target can leave a visible gap from the face.");
                ui.small("Priority: vertex target → edge target → surface target → world grid → increments/free movement.");
                ui.small("Numeric fields stay exact. Settings are saved on this device.");
            });
            gesture_control(focus_outline(menu.response));
        });
        *self = self.normalized();
        *self != before
    }
}

fn positive_increment(value: f32, fallback: f32) -> f32 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        fallback
    }
}

fn quantize(value: f32, increment: f32, enabled: bool) -> f32 {
    if !enabled || !value.is_finite() || !increment.is_finite() || increment <= 0.0 {
        return value;
    }
    // f64 keeps division by a tiny finite step from overflowing before rounding.
    let rounded = ((f64::from(value) / f64::from(increment)).round() * f64::from(increment)) as f32;
    if rounded.is_finite() {
        rounded
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolbar_publishes_named_snap_controls() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut settings = SnapSettings::default();
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(600.0, 260.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    settings.toolbar(ui, false);
                });
            },
        );
        let tree = output
            .platform_output
            .accesskit_update
            .expect("snap controls publish an AccessKit tree");
        let labels: Vec<String> = tree
            .nodes
            .iter()
            .filter_map(|(_, node)| node.label().map(ToOwned::to_owned))
            .collect();
        for expected in [
            "Enable viewport increment snapping",
            "Enable viewport vertex snapping",
            "Enable viewport edge snapping",
            "Enable viewport surface snapping",
            "Enable viewport world grid snapping",
            "Snap settings",
        ] {
            assert!(
                labels.iter().any(|label| label == expected),
                "missing snap label {expected:?}; labels={labels:?}"
            );
        }
    }

    #[test]
    fn settings_reject_invalid_increments_and_status_describes_the_active_tool() {
        let settings = SnapSettings {
            enabled: true,
            move_increment: f32::NAN,
            rotation_increment: -1.0,
            scale_increment: f32::INFINITY,
            ..Default::default()
        }
        .normalized();
        assert_eq!(settings.move_increment, 0.1);
        assert_eq!(settings.rotation_increment, 5.0);
        assert_eq!(settings.scale_increment, 0.1);
        assert_eq!(settings.status(Action::Move), "Snap: Δ 0.1 m");
        assert_eq!(settings.status(Action::Rotate), "Snap: Δ 5°");
        assert_eq!(settings.status(Action::Scale), "Snap: Δ 10%");
        assert_eq!(settings.status(Action::Select), "Snap: Increment");
        assert_eq!(SnapSettings::default().status(Action::Scale), "Snap: Off");
        assert!(settings.description().contains("Numeric fields stay exact"));
    }

    #[test]
    fn vertex_radius_is_bounded_and_move_status_distinguishes_increment_fallback() {
        for (radius, expected) in [
            (f32::NAN, 12.0),
            (f32::INFINITY, 12.0),
            (-1.0, 12.0),
            (0.0, 12.0),
            (0.5, 2.0),
            (120.0, 64.0),
            (24.0, 24.0),
        ] {
            let settings = SnapSettings {
                vertex_enabled: true,
                vertex_radius: radius,
                ..Default::default()
            }
            .normalized();
            assert_eq!(settings.vertex_radius, expected);
            assert!(settings
                .status(Action::Move)
                .contains(&format!("{expected:.0} px")));
            assert_eq!(settings.status(Action::Rotate), "Snap: Off");
        }
        let settings = SnapSettings {
            enabled: true,
            vertex_enabled: true,
            ..Default::default()
        };
        assert_eq!(
            settings.status(Action::Move),
            "Snap: Vertex · 12 px · increments fallback"
        );
        assert_eq!(settings.status(Action::Scale), "Snap: Δ 10%");
        assert!(!SnapSettings::default().vertex_enabled);
    }

    #[test]
    fn snap_controls_support_keyboard_toggles_radius_editing_and_gesture_lock() {
        struct Toolbar {
            ctx: egui::Context,
            settings: SnapSettings,
            opening: bool,
            gesture_active: bool,
            changes: usize,
        }
        impl Toolbar {
            fn frame(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
                let ctx = self.ctx.clone();
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(850.0, 800.0),
                        )),
                        events,
                        focused: true,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            let opener = ui.button("Snap test opener");
                            if self.opening {
                                opener.request_focus();
                            }
                            if self.settings.toolbar(ui, self.gesture_active) {
                                self.changes += 1;
                            }
                        });
                    },
                );
                self.opening = false;
                output
            }
            fn key(&mut self, key: egui::Key, modifiers: egui::Modifiers) -> egui::FullOutput {
                self.frame(vec![egui::Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed: true,
                    repeat: false,
                    modifiers,
                }]);
                self.frame(vec![egui::Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed: false,
                    repeat: false,
                    modifiers,
                }])
            }
        }
        let mut h = Toolbar {
            ctx: egui::Context::default(),
            settings: SnapSettings::default(),
            opening: true,
            gesture_active: false,
            changes: 0,
        };
        h.ctx.enable_accesskit();
        h.frame(vec![]);
        h.frame(vec![]);
        h.key(egui::Key::Tab, egui::Modifiers::NONE);
        let output = h.key(egui::Key::Tab, egui::Modifiers::NONE);
        let tree = output.platform_output.accesskit_update.unwrap();
        let (id, node) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Enable viewport vertex snapping"))
            .unwrap();
        assert_eq!(tree.focus, *id);
        assert_eq!(node.role(), egui::accesskit::Role::CheckBox);
        assert_eq!(node.toggled(), Some(egui::accesskit::Toggled::False));
        assert!(node.supports_action(egui::accesskit::Action::Focus));
        assert!(output.shapes.iter().any(|shape| matches!(&shape.shape, egui::epaint::Shape::Rect(rect) if rect.stroke.color == crate::ACCENT && rect.stroke.width == 2.0)));
        let output = h.key(egui::Key::Space, egui::Modifiers::NONE);
        assert!(h.settings.vertex_enabled);
        assert!(!h.settings.enabled);
        assert!(output
            .platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .iter()
            .any(|(node_id, node)| node_id == id
                && node.toggled() == Some(egui::accesskit::Toggled::True)));
        h.key(egui::Key::Tab, egui::Modifiers::NONE);
        let output = h.key(egui::Key::Space, egui::Modifiers::NONE);
        assert!(h.settings.edge_enabled);
        assert!(h.settings.vertex_enabled);
        assert!(!h.settings.grid_enabled);
        assert!(output
            .platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .iter()
            .any(
                |(_, node)| node.label() == Some("Enable viewport edge snapping")
                    && node.role() == egui::accesskit::Role::CheckBox
                    && node.toggled() == Some(egui::accesskit::Toggled::True)
                    && node.supports_action(egui::accesskit::Action::Focus)
            ));
        h.key(egui::Key::Tab, egui::Modifiers::NONE);
        let output = h.key(egui::Key::Space, egui::Modifiers::NONE);
        assert!(h.settings.grid_enabled);
        assert!(h.settings.vertex_enabled);
        assert!(output
            .platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .iter()
            .any(
                |(_, node)| node.label() == Some("Enable viewport world grid snapping")
                    && node.toggled() == Some(egui::accesskit::Toggled::True)
            ));
        h.key(egui::Key::Tab, egui::Modifiers::NONE);
        let output = h.key(egui::Key::Space, egui::Modifiers::NONE);
        assert!(h.settings.surface_enabled);
        assert!(output
            .platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .iter()
            .any(
                |(_, node)| node.label() == Some("Enable viewport surface snapping")
                    && node.toggled() == Some(egui::accesskit::Toggled::True)
            ));
        h.key(egui::Key::Tab, egui::Modifiers::NONE);
        h.key(egui::Key::Enter, egui::Modifiers::NONE);
        let output = h.frame(vec![]);
        let tree = output.platform_output.accesskit_update.unwrap();
        let (radius_id, radius) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Vertex snap radius pixels"))
            .expect("named radius in keyboard-opened settings");
        let radius_id = *radius_id;
        assert!(radius.supports_action(egui::accesskit::Action::Focus));
        assert!(!radius.is_disabled());
        let mut reached = false;
        for _ in 0..12 {
            let output = h.key(egui::Key::Tab, egui::Modifiers::NONE);
            let tree = output.platform_output.accesskit_update.as_ref().unwrap();
            if tree.focus == radius_id {
                reached = true;
                break;
            }
        }
        assert!(reached, "radius must be reachable by Tab");
        // DragValue becomes a TextEdit immediately on Tab focus. Enter at
        // this point would finish editing and surrender that focus.
        h.key(
            egui::Key::A,
            egui::Modifiers {
                ctrl: true,
                command: true,
                ..egui::Modifiers::NONE
            },
        );
        h.frame(vec![egui::Event::Text("24".into())]);
        h.key(egui::Key::Enter, egui::Modifiers::NONE);
        assert_eq!(h.settings.vertex_radius, 24.0);
        let output = h.frame(vec![]);
        let tree = output.platform_output.accesskit_update.unwrap();
        let (edge_id, edge_radius) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Edge snap radius pixels"))
            .expect("named edge radius in keyboard-opened settings");
        assert!(edge_radius.supports_action(egui::accesskit::Action::Focus));
        let edge_id = *edge_id;
        let mut reached = false;
        for _ in 0..12 {
            let output = h.key(egui::Key::Tab, egui::Modifiers::NONE);
            let tree = output.platform_output.accesskit_update.as_ref().unwrap();
            if tree.focus == edge_id {
                reached = true;
                break;
            }
        }
        assert!(reached, "edge radius must be reachable by Tab");
        h.key(
            egui::Key::A,
            egui::Modifiers {
                ctrl: true,
                command: true,
                ..egui::Modifiers::NONE
            },
        );
        h.frame(vec![egui::Event::Text("32".into())]);
        h.key(egui::Key::Enter, egui::Modifiers::NONE);
        assert_eq!(h.settings.edge_radius, 32.0);
        let output = h.frame(vec![]);
        let tree = output.platform_output.accesskit_update.unwrap();
        let (grid_id, _) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("World grid snap step meters"))
            .expect("named world-grid step");
        let grid_id = *grid_id;
        let mut reached = false;
        // Surface snapping adds a toggle and radius control to the toolbar
        // traversal before the world-grid field.
        for _ in 0..20 {
            let output = h.key(egui::Key::Tab, egui::Modifiers::NONE);
            let tree = output.platform_output.accesskit_update.as_ref().unwrap();
            if tree.focus == grid_id {
                reached = true;
                break;
            }
        }
        assert!(reached, "world-grid step must be reachable by Tab");
        h.key(
            egui::Key::A,
            egui::Modifiers {
                ctrl: true,
                command: true,
                ..egui::Modifiers::NONE
            },
        );
        h.frame(vec![egui::Event::Text("0.5".into())]);
        h.key(egui::Key::Enter, egui::Modifiers::NONE);
        assert_eq!(h.settings.grid_step, 0.5);
        assert_eq!(h.settings.vertex_radius, 24.0);
        assert_eq!(h.settings.edge_radius, 32.0);
        assert_eq!(
            h.settings.move_increment,
            SnapSettings::default().move_increment
        );
        let settings = h.settings;
        let changes = h.changes;
        h.frame(vec![]);
        h.frame(vec![]);
        assert_eq!(
            h.changes, changes,
            "unchanged frames must not request preference writes"
        );
        h.gesture_active = true;
        let output = h.frame(vec![]);
        let tree = output.platform_output.accesskit_update.unwrap();
        let mut disabled_ids = Vec::new();
        for name in [
            "Enable viewport increment snapping",
            "Enable viewport vertex snapping",
            "Enable viewport edge snapping",
            "Enable viewport surface snapping",
            "Enable viewport world grid snapping",
            "Snap settings",
        ] {
            let (node_id, node) = tree
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some(name))
                .unwrap();
            assert!(
                node.is_disabled(),
                "gesture control {name} must be disabled"
            );
            assert!(
                !node.supports_action(egui::accesskit::Action::Focus),
                "disabled {name} must not be focusable"
            );
            assert!(!node.supports_action(egui::accesskit::Action::Click));
            disabled_ids.push(*node_id);
        }
        for (_, node) in &tree.nodes {
            if [
                "Move snap increment meters",
                "Rotation snap increment degrees",
                "Scale snap increment percent",
                "Vertex snap radius pixels",
                "Edge snap radius pixels",
                "Surface snap radius pixels",
                "World grid snap step meters",
            ]
            .contains(&node.label().unwrap_or(""))
            {
                assert!(
                    !node.supports_action(egui::accesskit::Action::Focus),
                    "disabled numeric snap control must not be focusable"
                );
            }
        }
        for modifiers in [
            egui::Modifiers::NONE,
            egui::Modifiers {
                shift: true,
                ..egui::Modifiers::NONE
            },
        ] {
            let output = h.key(egui::Key::Tab, modifiers);
            assert!(
                !disabled_ids.contains(&output.platform_output.accesskit_update.unwrap().focus),
                "Tab traversal must skip gesture-locked controls"
            );
        }
        let output = h.frame(vec![egui::Event::AccessKitActionRequest(
            egui::accesskit::ActionRequest {
                action: egui::accesskit::Action::Focus,
                target: disabled_ids[0],
                data: None,
            },
        )]);
        assert!(
            !disabled_ids.contains(&output.platform_output.accesskit_update.unwrap().focus),
            "a stale assistive focus request cannot focus a locked control"
        );
        h.key(egui::Key::Space, egui::Modifiers::NONE);
        h.key(egui::Key::ArrowUp, egui::Modifiers::NONE);
        assert_eq!(
            h.settings, settings,
            "active gesture keeps all captured settings"
        );
        assert_eq!(h.changes, changes);
        // The temporary lock must not make controls inaccessible after release.
        h.gesture_active = false;
        h.opening = true;
        h.frame(vec![]);
        let output = h.key(egui::Key::Tab, egui::Modifiers::NONE);
        let tree = output.platform_output.accesskit_update.unwrap();
        let (node_id, node) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Enable viewport increment snapping"))
            .unwrap();
        assert_eq!(tree.focus, *node_id);
        assert!(node.supports_action(egui::accesskit::Action::Focus) && !node.is_disabled());
        h.key(egui::Key::Space, egui::Modifiers::NONE);
        assert!(h.settings.enabled);
        assert_eq!(h.changes, changes + 1);
    }

    #[test]
    fn edge_radius_bounds_and_priority_status_leave_other_tools_independent() {
        for (radius, expected) in [
            (f32::NAN, 12.0),
            (f32::INFINITY, 12.0),
            (-1.0, 12.0),
            (0.0, 12.0),
            (0.5, 2.0),
            (120.0, 64.0),
            (24.0, 24.0),
        ] {
            let settings = SnapSettings {
                edge_enabled: true,
                edge_radius: radius,
                ..Default::default()
            }
            .normalized();
            assert_eq!(settings.edge_radius, expected);
            assert!(settings
                .status(Action::Move)
                .starts_with(&format!("Snap: Edge · {expected:.0} px")));
            assert_eq!(settings.status(Action::Rotate), "Snap: Off");
            assert_eq!(settings.status(Action::Scale), "Snap: Off");
            assert!(!settings.enabled && !settings.vertex_enabled && !settings.grid_enabled);
        }
        let mut settings = SnapSettings {
            enabled: true,
            vertex_enabled: true,
            edge_enabled: true,
            grid_enabled: true,
            ..Default::default()
        };
        assert_eq!(
            settings.status(Action::Move),
            "Snap: Vertex · 12 px · edge fallback · world grid fallback · increments fallback"
        );
        settings.vertex_enabled = false;
        assert_eq!(
            settings.status(Action::Move),
            "Snap: Edge · 12 px · world grid fallback · increments fallback"
        );
        assert_eq!(settings.status(Action::Rotate), "Snap: Δ 5°");
        assert_eq!(settings.status(Action::Scale), "Snap: Δ 10%");
        assert!(settings
            .description()
            .contains("Settings are saved on this device"));
        assert!(!SnapSettings::default().edge_enabled);
    }

    #[test]
    fn world_grid_settings_are_independent_bounded_and_describe_priority() {
        for (step, expected) in [
            (f32::NAN, 1.0),
            (f32::INFINITY, 1.0),
            (0.0, 1.0),
            (-1.0, 1.0),
            (1.0e-9, 0.000001),
            (1.0e9, 1_000_000.0),
            (0.5, 0.5),
        ] {
            let settings = SnapSettings {
                grid_enabled: true,
                grid_step: step,
                ..Default::default()
            }
            .normalized();
            assert_eq!(settings.grid_step, expected);
            assert!(!settings.enabled && !settings.vertex_enabled);
            assert!(settings.status(Action::Move).contains("World grid"));
            assert_eq!(settings.status(Action::Rotate), "Snap: Off");
            assert_eq!(settings.move_delta(0.34), 0.34);
        }
        let settings = SnapSettings {
            vertex_enabled: true,
            grid_enabled: true,
            enabled: true,
            ..Default::default()
        };
        assert_eq!(
            settings.status(Action::Move),
            "Snap: Vertex · 12 px · world grid fallback · increments fallback"
        );
        assert!(!SnapSettings::default().grid_enabled);
    }
}
