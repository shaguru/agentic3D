//! Compact, session-local operation history for human review.
//!
//! The panel reads labels from the core history stacks. It never edits the
//! scene, persists UI state, or duplicates snapshot data.
use eframe::egui;
use ezee_core::Scene;

const MAX_ROWS: usize = 12;

#[derive(Clone, Debug, Default)]
pub(crate) struct HistoryPanel {
    pub open: bool,
}

pub(crate) fn readable_label(label: &str) -> String {
    let leaf = label.rsplit('.').next().unwrap_or(label);
    leaf.split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn history_row(ui: &mut egui::Ui, prefix: &str, index: usize, label: &str) {
    let human = readable_label(label);
    let response = ui
        .selectable_label(false, format!("{} {} · {}", prefix, index + 1, human))
        .on_hover_text(format!("{prefix} operation: {label}"));
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Label,
            true,
            format!("{prefix} operation {label}"),
        )
    });
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_role(egui::accesskit::Role::Label);
        node.set_label(format!("{prefix} operation {label}"));
    });
}

impl HistoryPanel {
    pub(crate) fn show(&mut self, ctx: &egui::Context, scene: &Scene) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        egui::Window::new("Operation history")
            .id(egui::Id::new("operation_history"))
            .open(&mut open)
            .resizable(true)
            .default_width(300.0)
            .show(ctx, |ui| {
                ui.label("Session-local undo and redo labels");
                ui.separator();
                ui.heading("Undo");
                let undo = scene.undo_labels();
                let undo_count = undo.len();
                if undo_count == 0 {
                    ui.weak("No committed operations to undo");
                } else {
                    for (index, label) in undo.take(MAX_ROWS).enumerate() {
                        history_row(ui, "Undo", index, label);
                    }
                    if undo_count > MAX_ROWS {
                        ui.weak(format!("{} more undo step(s)", undo_count - MAX_ROWS));
                    }
                }
                ui.separator();
                ui.heading("Redo");
                let redo = scene.redo_labels();
                let redo_count = redo.len();
                if redo_count == 0 {
                    ui.weak("No committed operations to redo");
                } else {
                    for (index, label) in redo.take(MAX_ROWS).enumerate() {
                        history_row(ui, "Redo", index, label);
                    }
                    if redo_count > MAX_ROWS {
                        ui.weak(format!("{} more redo step(s)", redo_count - MAX_ROWS));
                    }
                }
            });
        self.open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ezee_core::{Command, Scene};

    #[test]
    fn labels_are_human_readable_but_history_keeps_exact_command_names() {
        assert_eq!(readable_label("mesh.extrude_options"), "Extrude Options");
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "History".into(),
                size: 2.0,
            })
            .unwrap();
        assert_eq!(scene.undo_label(), Some("scene.create_cube"));
        assert_eq!(
            scene.undo_labels().collect::<Vec<_>>(),
            vec!["scene.create_cube"]
        );
        scene.undo().unwrap();
        assert_eq!(scene.redo_label(), Some("scene.create_cube"));
        assert_eq!(
            scene.redo_labels().collect::<Vec<_>>(),
            vec!["scene.create_cube"]
        );
    }

    #[test]
    fn panel_publishes_accessible_history_and_preserves_scene_digest() {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "History".into(),
                size: 2.0,
            })
            .unwrap();
        let before = scene.digest().unwrap();
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut panel = HistoryPanel { open: true };
        // Floating windows size their content on the first pass. Observe the
        // settled window so rows are in the visible accessibility tree.
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                ..Default::default()
            },
            |ctx| panel.show(ctx, &scene),
        );
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                ..Default::default()
            },
            |ctx| panel.show(ctx, &scene),
        );
        let tree = output
            .platform_output
            .accesskit_update
            .expect("history panel publishes an AccessKit tree");
        assert!(tree
            .nodes
            .iter()
            .any(|(_, node)| { node.label() == Some("Undo operation scene.create_cube") }));
        assert_eq!(scene.digest().unwrap(), before);
    }
}
