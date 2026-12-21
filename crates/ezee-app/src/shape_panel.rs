//! Native shape targets share the source component gizmos and typed commands.
use crate::{
    component_transform, focus_outline, named_button, named_number, named_text, EzeeApp,
    SelectionMode, ACCENT,
};
use eframe::egui::{self, RichText};
use ezee_core::{Command, Interpolation, ObjectId, Scene, ShapeKeyBlendMode, ShapeKeyId};

pub struct ShapeEditor {
    project: Option<uuid::Uuid>,
    pub selected: Option<(ObjectId, ShapeKeyId)>,
    pub editing: bool,
    pub cage: Option<Scene>,
    pub error: Option<String>,
    cage_revision: Option<u64>,
    new_name: String,
    weight: f32,
    interpolation: Interpolation,
}

impl Default for ShapeEditor {
    fn default() -> Self {
        Self {
            project: None,
            selected: None,
            editing: false,
            cage: None,
            error: None,
            cage_revision: None,
            new_name: "Shape".into(),
            weight: 0.0,
            interpolation: Interpolation::Linear,
        }
    }
}

impl ShapeEditor {
    pub fn active(&self) -> Option<(ObjectId, ShapeKeyId)> {
        self.selected.filter(|_| self.editing)
    }

    pub fn finish(&mut self) {
        self.editing = false;
        self.cage = None;
        self.cage_revision = None;
        self.error = None;
    }

    pub fn invalidate(&mut self) {
        self.cage = None;
        self.cage_revision = None;
    }

    pub fn select(&mut self, scene: &Scene, object: ObjectId, shape: ShapeKeyId) {
        self.finish();
        self.project = Some(scene.project_id);
        self.selected = Some((object, shape));
        let selected = scene
            .object(object)
            .ok()
            .and_then(|object| object.shape_keys.iter().find(|key| key.id == shape));
        self.weight = selected.map_or(0.0, |key| key.weight_at(scene.current_frame));
        self.interpolation = selected
            .and_then(|key| {
                key.keyframes
                    .iter()
                    .rev()
                    .find(|key| key.frame <= scene.current_frame)
                    .or_else(|| key.keyframes.first())
            })
            .map_or(Interpolation::Linear, |key| key.interpolation);
    }

    pub fn reconcile(&mut self, scene: &Scene) {
        let valid = self.project == Some(scene.project_id)
            && self.selected.is_some_and(|(object, shape)| {
                scene.selection().active_object == Some(object)
                    && scene
                        .object(object)
                        .is_ok_and(|o| o.shape_keys.iter().any(|s| s.id == shape))
            });
        if !valid {
            self.finish();
            self.selected = None;
            self.project = Some(scene.project_id);
        }
    }

    pub fn refresh(&mut self, scene: &Scene) {
        self.reconcile(scene);
        let Some((object, shape)) = self.active() else {
            return;
        };
        if self.cage_revision == Some(scene.revision) {
            return;
        }
        self.cage_revision = Some(scene.revision);
        match scene.shape_key_cage_preview(object, shape) {
            Ok(cage) => {
                self.cage = Some(cage);
                self.error = None;
            }
            Err(error) => {
                self.cage = None;
                self.error = Some(error.to_string());
            }
        }
    }

    pub fn allows(&self, command: &Command) -> bool {
        let Some((object, shape)) = self.active() else {
            return true;
        };
        match command {
            Command::SelectVertices { object_id, .. }
            | Command::SelectEdges { object_id, .. }
            | Command::SelectFaces { object_id, .. }
            | Command::ModifyComponentSelection { object_id, .. } => *object_id == object,
            Command::TransformShapeKey {
                object_id,
                shape_key_id,
                ..
            } => *object_id == object && *shape_key_id == shape,
            _ => false,
        }
    }
}

fn shape_name_control(ui: &mut egui::Ui, name: &mut String) -> egui::Response {
    let label = ui.label("Target name");
    let previous = name.clone();
    let response = ui
        .add_sized(
            [150.0, 22.0],
            egui::TextEdit::singleline(name).hint_text("New target name"),
        )
        .labelled_by(label.id);
    named_text(response, "New shape target name", &previous, name)
}

fn shape_weight_control(
    ui: &mut egui::Ui,
    weight: &mut f32,
    blend_mode: ShapeKeyBlendMode,
) -> egui::Response {
    let label = ui.label("Weight to key");
    let range = match blend_mode {
        ShapeKeyBlendMode::LegacyOverride => 0.0..=1.0,
        ShapeKeyBlendMode::Additive => f32::MIN..=f32::MAX,
    };
    let response = ui
        .add(egui::DragValue::new(weight).speed(0.01).range(range))
        .labelled_by(label.id);
    named_number(response, "Shape target weight", f64::from(*weight))
}

impl EzeeApp {
    pub(crate) fn smoke_shapes(&mut self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.shape_editor = ShapeEditor::default();
        self.scene = Scene::default();
        self.sync_draft();
        let object_id = ObjectId(1);
        self.execute(Command::CreateCube {
            name: "Shape target editing".into(),
            size: 2.0,
        });
        self.execute(Command::AddShapeKey {
            object_id,
            name: "Taper and lift".into(),
        });
        let shape_key_id = self.scene.object(object_id)?.shape_keys[0].id;
        self.execute(Command::AddShapeKey {
            object_id,
            name: "Unchanged second target".into(),
        });
        self.execute(Command::SetAnimationSettings {
            settings: ezee_core::AnimationSettings {
                frame_start: 0.0,
                frame_end: 24.0,
                frame_rate: 24.0,
            },
        });
        for (frame, weight) in [(0.0, 0.0), (12.0, 1.0), (24.0, 0.0)] {
            self.execute(Command::SetShapeKeyKeyframe {
                object_id,
                shape_key_id,
                frame,
                weight,
                interpolation: Interpolation::Linear,
            });
        }
        self.execute(Command::AddSubdivision {
            object_id,
            name: "Subdivision".into(),
            levels: 1,
            render_levels: 1,
        });
        self.execute(Command::SelectFaces {
            object_id,
            face_ids: vec![ezee_core::ComponentId(10)],
        });
        self.mode = SelectionMode::Face;
        self.sync_draft();
        self.document_guard.saved(self.scene.digest()?);
        self.begin_shape_edit(object_id, shape_key_id);
        if self.shape_editor.active().is_none() || !self.has_pending_drafts() || self.is_dirty() {
            return Err("shape isolation must block agents without dirtying the document".into());
        }
        let before = self.scene.summary()?;
        let basis = self.scene.object(object_id)?.mesh.clone();
        let other = self.scene.object(object_id)?.shape_keys[1].clone();
        self.components.space = ezee_core::TransformSpace::Local;
        self.components.transform.translation = [0.0, 0.0, 0.4];
        self.components.transform.scale = [0.65, 0.65, 1.0];
        self.refresh_component_preview();
        let expected = self
            .components
            .preview
            .as_ref()
            .ok_or("shape component preview missing")?
            .object(object_id)?
            .mesh
            .clone();
        if self.scene.summary()? != before || !self.is_dirty() {
            return Err("shape preview changed source or bypassed dirty tracking".into());
        }
        self.execute(Command::Transform {
            object_id,
            transform: ezee_core::Transform::default(),
        });
        self.action(crate::Action::Extrude);
        if self.scene.summary()? != before || self.operation.is_some() {
            return Err("shape isolation allowed basis/topology edits".into());
        }
        let editor = crate::EditorState {
            dirty: self.is_dirty(),
            pending_drafts: self.has_pending_drafts(),
            pending_document_action: false,
            active_render_jobs: 0,
        };
        let request =
            serde_json::json!({"jsonrpc":"2.0","id":1,"method":"command.execute","params":{
                "project_id":self.scene.project_id,"expected_revision":self.scene.revision,
                "commands":[{"command":"scene.rename","args":{"object_id":1,"name":"Blocked"}}]
            }})
            .to_string();
        let response: serde_json::Value = serde_json::from_str(&crate::agent_bridge::dispatch(
            &mut self.scene,
            &request,
            &editor,
        ))?;
        if response["error"]["data"]["code"] != "ui_busy" || self.scene.summary()? != before {
            return Err("shape editor did not block live-agent writes".into());
        }
        let dir = tempfile::tempdir()?;
        if self.save_to(dir.path().join("missing/failure.ezee"))
            || self.scene.summary()? != before
            || !self.components.dirty()
        {
            return Err("failed save consumed shape offsets".into());
        }
        let path = dir.path().join("shape.ezee");
        if !self.save_to(path.clone())
            || self.components.dirty()
            || self.is_dirty()
            || self.shape_editor.active().is_none()
        {
            return Err("shape save failed or left dirty offsets".into());
        }
        let reopened = Scene::open(path)?;
        if reopened.object(object_id)?.mesh != basis
            || reopened.object(object_id)?.shape_keys[1] != other
            || reopened
                .shape_key_cage_preview(object_id, shape_key_id)?
                .object(object_id)?
                .mesh
                != expected
        {
            return Err("saved shape target mismatched preview or changed unrelated data".into());
        }
        let committed = self.scene.digest()?;
        self.action(crate::Action::Undo);
        if self.scene.digest()? != before["digest"] {
            return Err("shape undo failed".into());
        }
        self.action(crate::Action::Redo);
        if self.scene.digest()? != committed {
            return Err("shape redo failed".into());
        }
        let journal = serde_json::to_value(self.scene.command_log_file()?)?;
        self.components.transform.translation = [0.1, 0.0, 0.0];
        self.refresh_component_preview();
        self.finish_shape_edit();
        if self.scene.digest()? != committed
            || serde_json::to_value(self.scene.command_log_file()?)? != journal
        {
            return Err("cancelling shape offsets changed source/history".into());
        }
        self.execute(Command::SetFrame { frame: 12.0 });
        let image = self.scene.render()?;
        if image.triangle_count == 0 {
            return Err("authored deformation did not render".into());
        }
        self.begin_shape_edit(object_id, shape_key_id);
        self.mode = SelectionMode::Face;
        self.sync_transform_mode();
        self.action(crate::Action::Move);
        self.frame_selected();
        self.document_path = None;
        self.path = "untitled.ezee".into();
        self.status = "Shape editor: isolated target, preview/save parity, undo/redo, render and agent guards verified".into();
        Ok(())
    }

    pub(crate) fn refresh_component_preview(&mut self) {
        self.shape_editor.refresh(&self.scene);
        if let Some(cage) = &self.shape_editor.cage {
            self.components.update(cage, self.mode);
        } else {
            self.components.update(&self.scene, self.mode);
        }
    }

    pub(crate) fn component_edit_command(&self) -> Option<Command> {
        if let Some((object_id, shape_key_id)) = self.shape_editor.active() {
            Some(Command::TransformShapeKey {
                object_id,
                shape_key_id,
                targets: component_transform::targets(&self.scene, self.mode),
                transform: self.components.transform.clone(),
                space: self.components.space,
                pivot: self
                    .components
                    .custom_pivot
                    .then_some(self.components.pivot),
            })
        } else {
            self.components.command(&self.scene, self.mode)
        }
    }

    pub(crate) fn begin_shape_edit(&mut self, object: ObjectId, shape: ShapeKeyId) {
        if self.has_pending_drafts() || self.document_guard.pending.is_some() || self.drag.is_some()
        {
            self.status =
                "Apply/reset drafts and finish dialogs before editing a shape target".into();
            return;
        }
        match self.scene.shape_key_cage_preview(object, shape) {
            Ok(cage) => {
                self.cancel_operation();
                self.components.reset();
                self.keyframe_editor.cancel();
                self.shape_editor.select(&self.scene, object, shape);
                self.shape_editor.editing = true;
                self.shape_editor.cage = Some(cage);
                self.shape_editor.cage_revision = Some(self.scene.revision);
                if self.mode == SelectionMode::Object {
                    self.mode = SelectionMode::Vertex;
                }
                self.sync_transform_mode();
                self.status =
                    "Editing isolated shape target; select components, then Move/Rotate/Scale"
                        .into();
            }
            Err(error) => {
                self.status = error.to_string();
                self.shape_editor.error = Some(error.to_string());
            }
        }
    }

    pub(crate) fn finish_shape_edit(&mut self) {
        self.components.reset();
        self.drag = None;
        self.shape_editor.finish();
        self.mode = SelectionMode::Object;
        self.sync_transform_mode();
        self.status = "Shape target editing finished; showing animated modifier result".into();
    }

    pub(crate) fn shape_panel(&mut self, ui: &mut egui::Ui, object_id: ObjectId) {
        self.shape_editor.reconcile(&self.scene);
        ui.label(RichText::new("SHAPE KEYS").small().color(ACCENT));
        if let Some((_, shape)) = self.shape_editor.active() {
            let name = self
                .scene
                .object(object_id)
                .ok()
                .and_then(|o| o.shape_keys.iter().find(|s| s.id == shape))
                .map_or("Shape", |s| s.name.as_str());
            ui.strong(format!("Editing target: {name}"));
            ui.small("Isolated target cage at full strength. Basis, other shapes and keyed weights are preserved.");
            ui.small(
                "Select vertices, edges or faces; use Move/Rotate/Scale or numeric offsets below.",
            );
            ui.horizontal_wrapped(|ui| {
                focus_outline(ui.selectable_value(&mut self.mode, SelectionMode::Vertex, "Vertex"));
                focus_outline(ui.selectable_value(&mut self.mode, SelectionMode::Edge, "Edge"));
                focus_outline(ui.selectable_value(&mut self.mode, SelectionMode::Face, "Face"));
            });
            self.sync_transform_mode();
            self.shape_selection_panel(ui, object_id);
            self.component_transform_panel(ui);
            if named_button(
                ui.add_enabled(
                    !self.components.dirty() && self.drag.is_none(),
                    egui::Button::new("Finish target editing"),
                ),
                "Finish shape target editing",
            )
            .clicked()
            {
                self.finish_shape_edit();
            }
            ui.small("Apply or Save commits the target edit. Reset discards offsets. Escape exits and discards pending offsets.");
            if let Some(error) = &self.shape_editor.error {
                ui.colored_label(egui::Color32::LIGHT_RED, error);
            }
            return;
        }
        let shapes: Vec<_> = self
            .scene
            .object(object_id)
            .map(|o| {
                o.shape_keys
                    .iter()
                    .map(|s| (s.id, s.name.clone(), s.keyframes.len()))
                    .collect()
            })
            .unwrap_or_default();
        let blocked = self.has_pending_drafts()
            || self.document_guard.pending.is_some()
            || self.drag.is_some();
        let mut create = false;
        let mut edit = None;
        let mut remove = None;
        let mut key_weight = None;
        ui.add_enabled_ui(!blocked, |ui| {
            ui.horizontal(|ui| {
                shape_name_control(ui, &mut self.shape_editor.new_name);
                create = named_button(ui.button("Add shape"), "Add shape target").clicked();
            });
            if shapes.is_empty() { ui.small("Add a target, edit its components, then key its weight."); }
            for (shape, name, keys) in &shapes {
                let selected = self.shape_editor.selected == Some((object_id, *shape));
                if focus_outline(
                    ui.selectable_label(selected, format!("{name} · {keys} keys (#{})", shape.0)),
                )
                .clicked()
                {
                    self.shape_editor.select(&self.scene, object_id, *shape);
                }
            }
            if let Some((object, shape)) = self.shape_editor.selected {
                if object == object_id {
                    let selected = self.scene.object(object).ok()
                        .and_then(|object| object.shape_keys.iter().find(|key| key.id == shape));
                    let blend_mode = selected.map_or(ShapeKeyBlendMode::default(), |key| key.blend_mode);
                    if let Some(key) = selected {
                        ui.small(format!("{} · default weight {} · current weight {}",
                            if blend_mode == ShapeKeyBlendMode::Additive { "Additive" } else { "Override" },
                            key.default_weight, key.weight_at(self.scene.current_frame)));
                    }
                    ui.horizontal_wrapped(|ui| {
                        if named_button(ui.button("Edit target…"), "Edit shape target").clicked() {
                            edit = Some(shape);
                        }
                        if named_button(ui.button("Remove shape"), "Remove shape target").clicked() {
                            remove = Some(shape);
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        shape_weight_control(ui, &mut self.shape_editor.weight, blend_mode);
                        let combo = egui::ComboBox::new("shape_weight_interpolation", "Shape target interpolation")
                            .selected_text(match self.shape_editor.interpolation {
                                Interpolation::Linear => "Linear",
                                Interpolation::Step => "Step",
                            })
                            .show_ui(ui, |ui| {
                                focus_outline(ui.selectable_value(
                                    &mut self.shape_editor.interpolation,
                                    Interpolation::Linear,
                                    "Linear",
                                ));
                                focus_outline(ui.selectable_value(
                                    &mut self.shape_editor.interpolation,
                                    Interpolation::Step,
                                    "Step",
                                ));
                            });
                        focus_outline(combo.response);
                    });
                    if named_button(
                        ui.button(format!("Key weight at frame {}", self.scene.current_frame)),
                        "Key shape target weight at current frame",
                    )
                    .clicked()
                    {
                        key_weight = Some(shape);
                    }
                    ui.small("Weight is stored only when keyed. Scrub the timeline to inspect the result.");
                }
            }
        });
        if blocked {
            ui.small("Apply/reset pending edits before changing shape keys.");
        }
        if let Some(error) = &self.shape_editor.error {
            ui.colored_label(egui::Color32::LIGHT_RED, error);
        }
        if create {
            self.execute(Command::AddShapeKey {
                object_id,
                name: self.shape_editor.new_name.trim().to_owned(),
            });
            if self.status == "animation.add_shape_key" {
                if let Some(shape) = self
                    .scene
                    .object(object_id)
                    .ok()
                    .and_then(|o| o.shape_keys.last())
                    .map(|s| s.id)
                {
                    self.shape_editor.select(&self.scene, object_id, shape);
                }
            }
        }
        if let Some(shape) = edit {
            self.begin_shape_edit(object_id, shape);
        }
        if let Some(shape_key_id) = remove {
            self.autosave_before_risky_edit();
            self.execute(Command::RemoveShapeKey {
                object_id,
                shape_key_id,
            });
        }
        if let Some(shape_key_id) = key_weight {
            self.execute(Command::SetShapeKeyKeyframe {
                object_id,
                shape_key_id,
                frame: self.scene.current_frame,
                weight: self.shape_editor.weight,
                interpolation: self.shape_editor.interpolation,
            });
        }
    }

    fn shape_selection_panel(&mut self, ui: &mut egui::Ui, object_id: ObjectId) {
        let Ok(object) = self.scene.object(object_id) else {
            return;
        };
        let current = self.scene.selection();
        let choices: Vec<(String, Command, bool)> = match self.mode {
            SelectionMode::Vertex => object
                .mesh
                .vertices
                .iter()
                .map(|v| {
                    let mut ids = current.vertices.clone();
                    let selected = ids.contains(&v.id);
                    if selected {
                        ids.retain(|id| *id != v.id);
                    } else {
                        ids.push(v.id);
                    }
                    (
                        format!("Vertex {}", v.id.0),
                        Command::SelectVertices {
                            object_id,
                            vertex_ids: ids,
                        },
                        selected,
                    )
                })
                .collect(),
            SelectionMode::Edge => object
                .mesh
                .edges()
                .unwrap_or_default()
                .iter()
                .map(|entry| {
                    let mut edges = current.edges.clone();
                    let selected = edges.contains(&entry.edge);
                    if selected {
                        edges.retain(|edge| *edge != entry.edge);
                    } else {
                        edges.push(entry.edge);
                    }
                    (
                        format!("Edge {} / {}", entry.edge.from.0, entry.edge.to.0),
                        Command::SelectEdges { object_id, edges },
                        selected,
                    )
                })
                .collect(),
            SelectionMode::Face => object
                .mesh
                .faces
                .iter()
                .map(|f| {
                    let mut ids = current.faces.clone();
                    let selected = ids.contains(&f.id);
                    if selected {
                        ids.retain(|id| *id != f.id);
                    } else {
                        ids.push(f.id);
                    }
                    (
                        format!("Face {}", f.id.0),
                        Command::SelectFaces {
                            object_id,
                            face_ids: ids,
                        },
                        selected,
                    )
                })
                .collect(),
            SelectionMode::Object => Vec::new(),
        };
        let mut command = None;
        let combo = egui::ComboBox::new("shape_components", "Shape target component selection")
            .selected_text("Toggle components by ID…")
            .show_ui(ui, |ui| {
                for (label, candidate, selected) in choices {
                    if focus_outline(ui.selectable_label(selected, label)).clicked() {
                        command = Some(candidate);
                    }
                }
            });
        focus_outline(combo.response);
        ui.small("Viewport picking uses this target. Shift adds/removes components.");
        if let Some(command) = command {
            self.execute(command);
        }
    }
}

#[cfg(test)]
mod accessibility_tests {
    use super::*;

    #[test]
    fn additive_shape_selection_samples_signed_weight_and_its_control_preserves_it() {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Imported shape controls".into(),
                size: 2.0,
            })
            .unwrap();
        scene
            .execute(Command::AddShapeKey {
                object_id: ObjectId(1),
                name: "Signed target".into(),
            })
            .unwrap();
        let mut shape = scene.object(ObjectId(1)).unwrap().shape_keys[0].clone();
        shape.blend_mode = ShapeKeyBlendMode::Additive;
        shape.default_weight = -1.25;
        scene
            .execute(Command::SetShapeKey {
                object_id: ObjectId(1),
                shape_key: shape.clone(),
            })
            .unwrap();
        let mut editor = ShapeEditor::default();
        editor.select(&scene, ObjectId(1), shape.id);
        assert_eq!(editor.weight, -1.25);
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        for value in [-1.25, 2.5] {
            editor.weight = value;
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    shape_weight_control(ui, &mut editor.weight, ShapeKeyBlendMode::Additive);
                });
            });
            assert_eq!(
                editor.weight, value,
                "opening the control cannot clamp imported weights"
            );
            assert!(output
                .platform_output
                .accesskit_update
                .unwrap()
                .nodes
                .iter()
                .any(|(_, node)| node.label() == Some("Shape target weight")
                    && node.numeric_value() == Some(f64::from(value))));
        }
        scene
            .execute(Command::SetShapeKeyKeyframe {
                object_id: ObjectId(1),
                shape_key_id: shape.id,
                frame: 0.0,
                weight: -0.5,
                interpolation: Interpolation::Step,
            })
            .unwrap();
        editor.select(&scene, ObjectId(1), shape.id);
        assert_eq!(editor.weight, -0.5);
        assert_eq!(editor.interpolation, Interpolation::Step);
    }

    #[test]
    fn shape_target_controls_publish_names_and_keep_keyboard_focus() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut name = String::from("Smile");
        let mut weight = 0.5_f32;
        let mut control = None;
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(700.0, 300.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    shape_name_control(ui, &mut name);
                    control = Some(shape_weight_control(
                        ui,
                        &mut weight,
                        ShapeKeyBlendMode::LegacyOverride,
                    ));
                    named_button(ui.button("Add shape"), "Add shape target");
                });
            },
        );
        let tree = output
            .platform_output
            .accesskit_update
            .expect("shape controls publish an AccessKit tree");
        for expected in [
            "New shape target name",
            "Shape target weight",
            "Add shape target",
        ] {
            assert!(
                tree.nodes
                    .iter()
                    .any(|(_, node)| node.label() == Some(expected)),
                "missing shape control label {expected:?}"
            );
        }
        let response = control.as_ref().expect("shape weight control");
        response.request_focus();
        // egui installs DragValue's text-edit keyboard filter on the frame
        // after focus is requested. Warm that focus before delivering ArrowUp,
        // mirroring the native two-pass focus transition.
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(700.0, 300.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    shape_name_control(ui, &mut name);
                    control = Some(shape_weight_control(
                        ui,
                        &mut weight,
                        ShapeKeyBlendMode::LegacyOverride,
                    ));
                    named_button(ui.button("Add shape"), "Add shape target");
                });
            },
        );
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(700.0, 300.0),
                )),
                events: vec![egui::Event::Key {
                    key: egui::Key::ArrowUp,
                    physical_key: Some(egui::Key::ArrowUp),
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    shape_name_control(ui, &mut name);
                    control = Some(shape_weight_control(
                        ui,
                        &mut weight,
                        ShapeKeyBlendMode::LegacyOverride,
                    ));
                    named_button(ui.button("Add shape"), "Add shape target");
                });
            },
        );
        assert!(
            weight > 0.5,
            "ArrowUp edits the focused shape target weight"
        );
        let response = control.expect("focused shape weight control");
        assert!(ctx.memory(|memory| memory.has_focus(response.id)));
        assert!(output.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::epaint::Shape::Rect(rect)
                if rect.stroke.color == ACCENT && rect.stroke.width == 2.0
                    && rect.rect == response.rect.expand(2.0)
        )));
    }
}
