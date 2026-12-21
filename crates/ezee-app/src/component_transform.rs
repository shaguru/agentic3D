//! Cached component previews reuse the exact transactional core path.
use crate::{
    focus_outline,
    interaction::{self, Handle, SelectionMode},
    keymap::Action,
    named_button, named_checkbox, named_number,
    viewport::Camera,
};
use eframe::egui;
use ezee_core::{Command, ComponentTargets, Scene, Transform, TransformSpace};
use glam::Vec3;

pub struct ComponentDraft {
    pub transform: Transform,
    pub space: TransformSpace,
    pub custom_pivot: bool,
    pub pivot: [f32; 3],
    pub preview: Option<Scene>,
    pub error: Option<String>,
    pub(crate) key: String,
}

impl Default for ComponentDraft {
    fn default() -> Self {
        Self {
            transform: Transform::default(),
            space: TransformSpace::World,
            custom_pivot: false,
            pivot: [0.0; 3],
            preview: None,
            error: None,
            key: String::new(),
        }
    }
}

pub fn targets(scene: &Scene, mode: SelectionMode) -> ComponentTargets {
    let selection = scene.selection();
    match mode {
        SelectionMode::Vertex => ComponentTargets {
            vertices: selection.vertices.clone(),
            ..Default::default()
        },
        SelectionMode::Edge => ComponentTargets {
            edges: selection.edges.clone(),
            ..Default::default()
        },
        SelectionMode::Face => ComponentTargets {
            faces: selection.faces.clone(),
            ..Default::default()
        },
        SelectionMode::Object => ComponentTargets::default(),
    }
}

impl ComponentDraft {
    pub fn dirty(&self) -> bool {
        self.transform != Transform::default()
    }

    pub fn reset(&mut self) {
        self.transform = Transform::default();
        self.preview = None;
        self.error = None;
        self.key.clear();
    }

    pub fn command(&self, scene: &Scene, mode: SelectionMode) -> Option<Command> {
        Some(Command::TransformComponents {
            object_id: scene.selection().active_object?,
            targets: targets(scene, mode),
            transform: self.transform.clone(),
            space: self.space,
            pivot: self.custom_pivot.then_some(self.pivot),
        })
    }

    pub fn update(&mut self, scene: &Scene, mode: SelectionMode) {
        if !self.dirty() || mode == SelectionMode::Object {
            self.preview = None;
            self.error = None;
            self.key.clear();
            return;
        }
        let Some(command) = self.command(scene, mode) else {
            self.reset();
            return;
        };
        let key = format!(
            "{}:{}:{:?}:{}",
            scene.project_id,
            scene.revision,
            mode,
            serde_json::to_string(&command).unwrap_or_default()
        );
        if key == self.key {
            return;
        }
        self.key = key;
        match scene.preview_commands(vec![command]) {
            Ok(preview) => {
                self.preview = Some(preview);
                self.error = None;
            }
            Err(error) => {
                self.preview = None;
                self.error = Some(error.to_string());
            }
        }
    }

    pub fn handles(
        &self,
        scene: &Scene,
        camera: &Camera,
        rect: egui::Rect,
        mode: SelectionMode,
        tool: Action,
    ) -> Vec<Handle> {
        if mode == SelectionMode::Object
            || !matches!(tool, Action::Move | Action::Rotate | Action::Scale)
        {
            return Vec::new();
        }
        let Some(object) = scene
            .selection()
            .active_object
            .and_then(|id| scene.object(id).ok())
            .filter(|o| !o.hidden)
        else {
            return Vec::new();
        };
        let Ok(ids) = targets(scene, mode).vertex_ids(&object.mesh) else {
            return Vec::new();
        };
        let Ok(pose) = object.transform_at(scene.current_frame) else {
            return Vec::new();
        };
        let model = pose.matrix();
        let to_world = |p: Vec3| {
            if self.space == TransformSpace::World {
                p
            } else {
                model.transform_point3(p)
            }
        };
        let pivot = if self.custom_pivot {
            to_world(Vec3::from(self.pivot))
        } else {
            object
                .mesh
                .vertices
                .iter()
                .filter(|v| ids.contains(&v.id))
                .map(|v| model.transform_point3(Vec3::from(v.position)))
                .sum::<Vec3>()
                / ids.len() as f32
        };
        let translation = Vec3::from(self.transform.translation);
        let (origin, axes) = if self.space == TransformSpace::World {
            (pivot + translation, [Vec3::X, Vec3::Y, Vec3::Z])
        } else {
            (
                pivot + model.transform_vector3(translation),
                [Vec3::X, Vec3::Y, Vec3::Z].map(|axis| model.transform_vector3(axis)),
            )
        };
        interaction::handles_at(camera, rect, origin, axes)
    }
}

impl crate::EzeeApp {
    pub(crate) fn component_transform_panel(&mut self, ui: &mut egui::Ui) {
        ui.label(
            egui::RichText::new("COMPONENT TRANSFORM")
                .small()
                .color(crate::ACCENT),
        );
        let selected = self
            .scene
            .selection()
            .active_object
            .and_then(|id| self.scene.object(id).ok())
            .and_then(|object| {
                targets(&self.scene, self.mode)
                    .vertex_ids(&object.mesh)
                    .ok()
            });
        let count = selected.as_ref().map_or(0, |ids| ids.len());
        ui.small(format!(
            "{count} unique vertices. Offsets preview before Apply."
        ));
        if self.snap.enabled {
            ui.small("Increment snap applies to viewport handles; numeric offsets stay exact.");
        }
        ui.horizontal(|ui| {
            ui.label("Axes");
            focus_outline(ui.selectable_value(
                &mut self.components.space,
                TransformSpace::World,
                "World",
            ));
            focus_outline(ui.selectable_value(
                &mut self.components.space,
                TransformSpace::Local,
                "Local",
            ));
        });
        ui.add_enabled_ui(count > 0, |ui| {
            for (label, values, speed) in [
                (
                    "Move offset (m)",
                    &mut self.components.transform.translation,
                    0.02,
                ),
                (
                    "Rotation (°)",
                    &mut self.components.transform.rotation_degrees,
                    1.0,
                ),
                ("Scale", &mut self.components.transform.scale, 0.01),
            ] {
                ui.label(label);
                ui.horizontal(|ui| {
                    for (axis, value) in ["X", "Y", "Z"].into_iter().zip(values) {
                        ui.label(axis);
                        let response =
                            ui.add(egui::DragValue::new(value).speed(speed).max_decimals(3));
                        named_number(
                            response,
                            &format!("Component {label} {axis}"),
                            f64::from(*value),
                        );
                    }
                });
            }
            named_checkbox(
                ui.checkbox(&mut self.components.custom_pivot, "Custom pivot"),
                "Use custom component transform pivot",
                self.components.custom_pivot,
            );
            if self.components.custom_pivot {
                ui.horizontal(|ui| {
                    for (axis, value) in ["X", "Y", "Z"].into_iter().zip(&mut self.components.pivot)
                    {
                        ui.label(axis);
                        let response =
                            ui.add(egui::DragValue::new(value).speed(0.02).max_decimals(3));
                        named_number(response, &format!("Custom pivot {axis}"), f64::from(*value));
                    }
                });
            } else {
                ui.small("Pivot: center of unique selected vertices");
            }
        });
        self.refresh_component_preview();
        if let Some(error) = &self.components.error {
            ui.colored_label(egui::Color32::from_rgb(245, 140, 115), error);
        }
        ui.horizontal(|ui| {
            if named_button(
                ui.add_enabled(
                    self.components.dirty() && self.components.error.is_none(),
                    egui::Button::new("Apply components"),
                ),
                "Apply component transform",
            )
            .clicked()
            {
                self.commit_components();
            }
            if named_button(
                ui.add_enabled(
                    self.components.dirty(),
                    egui::Button::new("Reset components"),
                ),
                "Reset component transform",
            )
            .clicked()
            {
                self.components.reset();
                self.drag = None;
            }
        });
        ui.small(if self.shape_editor.active().is_some() {
            "Edits only this target. Auto-key does not change target geometry."
        } else {
            "Edits basis and shape targets. Auto-key affects Object mode."
        });
    }
}
