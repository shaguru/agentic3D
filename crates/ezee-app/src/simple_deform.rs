//! Simple Deform settings stay correctable drafts until Update or Save.
use crate::{keymap::Action, named_checkbox, named_number, EzeeApp};
use eframe::egui;
use ezee_core::{
    Command, EzeeError, Modifier, ModifierId, ObjectId, Scene, SimpleDeformAxis, SimpleDeformMode,
    SimpleDeformModifier,
};
use std::collections::BTreeMap;

#[derive(Clone)]
struct SettingsDraft {
    project: uuid::Uuid,
    object_id: ObjectId,
    original: SimpleDeformModifier,
    edited: SimpleDeformModifier,
}

impl SettingsDraft {
    fn command(&self, scene: &Scene) -> ezee_core::Result<Command> {
        let source = scene
            .object(self.object_id)?
            .modifiers
            .iter()
            .find(|modifier| modifier.id() == self.original.id);
        if self.project != scene.project_id
            || source != Some(&Modifier::SimpleDeform(self.original.clone()))
            || self.original.id != self.edited.id
        {
            return Err(EzeeError::InvalidArgument(
                "The Simple Deform source changed; reset its settings draft before continuing."
                    .into(),
            ));
        }
        Ok(Command::SetModifier {
            object_id: self.object_id,
            modifier: Modifier::SimpleDeform(self.edited.clone()),
        })
    }
}

#[derive(Default)]
pub(crate) struct SimpleDeformDrafts {
    drafts: BTreeMap<(ObjectId, ModifierId), SettingsDraft>,
    error: Option<String>,
}

impl SimpleDeformDrafts {
    pub fn dirty(&self) -> bool {
        !self.drafts.is_empty()
    }

    pub fn reset(&mut self) {
        self.drafts.clear();
        self.error = None;
    }

    pub fn pending_commands(&self, scene: &Scene) -> ezee_core::Result<Vec<Command>> {
        self.drafts
            .values()
            .map(|draft| draft.command(scene))
            .collect()
    }

    fn stage(
        &mut self,
        scene: &Scene,
        object_id: ObjectId,
        original: &SimpleDeformModifier,
        edited: SimpleDeformModifier,
    ) {
        let key = (object_id, original.id);
        if edited == *original {
            self.drafts.remove(&key);
            self.error = None;
        } else {
            let draft = self.drafts.entry(key).or_insert_with(|| SettingsDraft {
                project: scene.project_id,
                object_id,
                original: original.clone(),
                edited: edited.clone(),
            });
            if draft.edited != edited {
                draft.edited = edited;
                self.error = None;
            }
        }
    }
}

pub(crate) fn add_simple_deform(object_id: ObjectId) -> Command {
    Command::AddSimpleDeform {
        object_id,
        name: "Simple Deform".into(),
        mode: SimpleDeformMode::Bend,
        axis: SimpleDeformAxis::Z,
        angle_degrees: 0.0,
        factor: 0.0,
        length: 2.0,
        origin: [0.0; 3],
        limits: None,
        falloff: 0.0,
    }
}

/// Keep these fields on the same staged modifier as the amount/axis controls.
/// Invalid intervals remain editable: the shared command validator explains
/// them on Update/Save without silently sorting or clamping authored bounds.
fn bounded_deform_controls(ui: &mut egui::Ui, edited: &mut SimpleDeformModifier) {
    let mut use_limits = edited.limits.is_some();
    let mut bounds = edited.limits.unwrap_or([-1.0, 1.0]);
    let response = ui.checkbox(&mut use_limits, "Limit deformation");
    named_checkbox(response, "Simple Deform limit deformation", use_limits);
    if use_limits {
        for (index, label, name) in [
            (
                0,
                "Lower limit (m)",
                "Simple Deform lower axial limit meters",
            ),
            (
                1,
                "Upper limit (m)",
                "Simple Deform upper axial limit meters",
            ),
        ] {
            ui.horizontal(|ui| {
                let label = ui.label(label);
                let response = ui
                    .add(egui::DragValue::new(&mut bounds[index]).speed(0.05))
                    .labelled_by(label.id);
                named_number(response, name, f64::from(bounds[index]));
            });
        }
        ui.horizontal(|ui| {
            let label = ui.label("Falloff (m)");
            let response = ui
                .add(egui::DragValue::new(&mut edited.falloff).speed(0.05))
                .labelled_by(label.id);
            named_number(
                response,
                "Simple Deform falloff meters",
                f64::from(edited.falloff),
            );
        });
        edited.limits = Some(bounds);
        ui.small("Measured from Origin along the local axis. Lower must be below Upper. Falloff must be between zero and half the interval span.");
    } else {
        edited.limits = None;
        edited.falloff = 0.0;
    }
}

impl EzeeApp {
    pub(crate) fn smoke_simple_deform(
        &mut self,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let original_profile = self.profile;
        let directory = tempfile::tempdir()?;
        let mut cases = 0;
        let mut records = Vec::new();
        for profile in 0..self.profiles.len() {
            self.profile = profile;
            for mode in [
                SimpleDeformMode::Bend,
                SimpleDeformMode::Twist,
                SimpleDeformMode::Taper,
            ] {
                for axis in [
                    SimpleDeformAxis::X,
                    SimpleDeformAxis::Y,
                    SimpleDeformAxis::Z,
                ] {
                    for bounded in [false, true] {
                        let mut scene = Scene::default();
                        scene.execute(Command::CreateCylinder {
                            name: "Simple Deform fixture".into(),
                            radius: 0.35,
                            depth: 4.0,
                            segments: 16,
                            height_segments: 12,
                            capped: true,
                        })?;
                        scene.execute(Command::AddSimpleDeform {
                            object_id: ObjectId(1),
                            name: "Simple Deform".into(),
                            mode: SimpleDeformMode::Bend,
                            axis: SimpleDeformAxis::Z,
                            angle_degrees: 0.0,
                            factor: 0.0,
                            length: 4.0,
                            origin: [0.0; 3],
                            limits: None,
                            falloff: 0.0,
                        })?;
                        self.scene = scene;
                        self.mode = crate::SelectionMode::Object;
                        self.sync_draft();
                        let source = match self.scene.object(ObjectId(1))?.modifiers.first() {
                            Some(Modifier::SimpleDeform(modifier)) => modifier.clone(),
                            _ => {
                                return Err(
                                    "Simple Deform fixture did not create a typed modifier".into()
                                )
                            }
                        };
                        let mut edited = source.clone();
                        edited.mode = mode;
                        edited.axis = axis;
                        edited.angle_degrees = 60.0;
                        edited.factor = 0.35;
                        edited.length = 3.0;
                        edited.origin = [0.2, -0.1, 0.0];
                        edited.limits = bounded.then_some([-0.5, 0.5]);
                        edited.falloff = if bounded { 0.1 } else { 0.0 };
                        let before_cancel = self.scene.summary()?;
                        let cancel_journal = serde_json::to_value(self.scene.command_log_file()?)?;
                        let cancel_undo = self.scene.undo_labels().len();
                        let cancel_redo = self.scene.redo_labels().len();
                        self.simple_deform_drafts.stage(
                            &self.scene,
                            ObjectId(1),
                            &source,
                            edited.clone(),
                        );
                        self.simple_deform_drafts.reset();
                        if self.simple_deform_drafts.dirty()
                            || self.scene.summary()? != before_cancel
                            || serde_json::to_value(self.scene.command_log_file()?)?
                                != cancel_journal
                            || self.scene.undo_labels().len() != cancel_undo
                            || self.scene.redo_labels().len() != cancel_redo
                        {
                            return Err(
                                "Simple Deform Reset settings changed committed content/history"
                                    .into(),
                            );
                        }
                        self.simple_deform_drafts.drafts.insert(
                            (ObjectId(1), source.id),
                            SettingsDraft {
                                project: self.scene.project_id,
                                object_id: ObjectId(1),
                                original: source.clone(),
                                edited: edited.clone(),
                            },
                        );
                        let before = self.scene.summary()?;
                        let journal = serde_json::to_value(self.scene.command_log_file()?)?;
                        let preview = self.scene.preview_commands(
                            self.simple_deform_drafts.pending_commands(&self.scene)?,
                        )?;
                        let preview_mesh = preview.object(ObjectId(1))?.evaluate_at(
                            ezee_core::EvaluationTarget::Viewport,
                            self.scene.current_frame,
                        )?;
                        if self.scene.summary()? != before
                            || serde_json::to_value(self.scene.command_log_file()?)? != journal
                        {
                            return Err(
                                "Simple Deform preview changed committed content/history".into()
                            );
                        }
                        if !self.has_pending_drafts() || !self.is_dirty() {
                            return Err(
                                "Simple Deform settings draft bypassed document tracking".into()
                            );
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
                        let response: serde_json::Value = serde_json::from_str(
                            &crate::agent_bridge::dispatch(&mut self.scene, &request, &editor),
                        )?;
                        if response["error"]["data"]["code"] != "ui_busy"
                            || self.scene.summary()? != before
                        {
                            return Err("Simple Deform draft allowed a live-agent write".into());
                        }
                        if self.save_to(directory.path().join("missing/simple-deform.ezee"))
                            || self.scene.summary()? != before
                            || serde_json::to_value(self.scene.command_log_file()?)? != journal
                            || !self.simple_deform_drafts.dirty()
                        {
                            return Err(
                                "failed Simple Deform Save consumed draft content/history".into()
                            );
                        }
                        let undo_before_commit = self.scene.undo_labels().len();
                        let path = directory.path().join(format!(
                            "simple-deform-{profile}-{mode:?}-{axis:?}-{bounded}.ezee"
                        ));
                        // Exercise both native commit paths. Bounded drafts go straight
                        // through document Save; legacy drafts use Update then Save.
                        if bounded {
                            if !self.save_to(path.clone()) {
                                return Err(self.status.clone().into());
                            }
                        } else {
                            self.commit_simple_deform_settings();
                        }
                        if self.simple_deform_drafts.dirty()
                            || self.scene.object(ObjectId(1))?.modifiers.first()
                                != Some(&Modifier::SimpleDeform(edited.clone()))
                            || self.scene.undo_labels().len() != undo_before_commit + 1
                        {
                            return Err("Simple Deform commit did not publish exactly one settings transaction".into());
                        }
                        let committed = self.scene.digest()?;
                        if !self.save_to(path.clone())
                            || self.is_dirty()
                            || Scene::open(&path)?.digest()? != committed
                            || self.scene.undo_labels().len() != undo_before_commit + 1
                        {
                            return Err(
                                "Simple Deform Save/reopen differed or retained a draft".into()
                            );
                        }
                        self.action(Action::Undo);
                        if self.scene.summary()?["digest"] != before["digest"] {
                            return Err("Simple Deform Undo did not restore the source".into());
                        }
                        self.action(Action::Redo);
                        if self.scene.digest()? != committed {
                            return Err("Simple Deform Redo did not restore the settings".into());
                        }
                        let evaluated = self.scene.object(ObjectId(1))?.evaluate_at(
                            ezee_core::EvaluationTarget::Viewport,
                            self.scene.current_frame,
                        )?;
                        let replay = self.scene.command_log_file()?.replay()?;
                        if evaluated != preview_mesh
                            || replay.digest()? != committed
                            || replay.object(ObjectId(1))?.evaluate_at(
                                ezee_core::EvaluationTarget::Viewport,
                                replay.current_frame,
                            )? != evaluated
                        {
                            return Err(
                                "Simple Deform preview, Apply or journal replay differed".into()
                            );
                        }
                        if evaluated.vertices == self.scene.object(ObjectId(1))?.mesh.vertices {
                            return Err(
                                "Simple Deform evaluation produced no geometry change".into()
                            );
                        }
                        let mut invalid = edited.clone();
                        if bounded {
                            match axis {
                                SimpleDeformAxis::X => invalid.limits = Some([0.5, 0.5]),
                                SimpleDeformAxis::Y => invalid.falloff = 0.6,
                                SimpleDeformAxis::Z => invalid.falloff = -0.1,
                            }
                        } else {
                            invalid.length = 0.0;
                        }
                        self.simple_deform_drafts
                            .stage(&self.scene, ObjectId(1), &edited, invalid);
                        let before_invalid = self.scene.summary()?;
                        let journal_invalid = serde_json::to_value(self.scene.command_log_file()?)?;
                        let invalid_undo = self.scene.undo_labels().len();
                        let invalid_redo = self.scene.redo_labels().len();
                        let saved_bytes = std::fs::read(&path)?;
                        self.commit_simple_deform_settings();
                        if self.scene.summary()? != before_invalid
                            || serde_json::to_value(self.scene.command_log_file()?)?
                                != journal_invalid
                            || !self.simple_deform_drafts.dirty()
                        {
                            return Err(
                        "invalid Simple Deform settings changed content/history or lost the draft"
                            .into(),
                    );
                        }
                        if self.save_to(path.clone())
                            || std::fs::read(&path)? != saved_bytes
                            || self.scene.summary()? != before_invalid
                            || serde_json::to_value(self.scene.command_log_file()?)?
                                != journal_invalid
                            || self.scene.undo_labels().len() != invalid_undo
                            || self.scene.redo_labels().len() != invalid_redo
                            || !self.simple_deform_drafts.dirty()
                        {
                            return Err("invalid Simple Deform Save replaced the file or consumed scene/history/draft".into());
                        }
                        self.action(Action::Undo);
                        if self.simple_deform_drafts.dirty()
                            || self.scene.summary()? != before_invalid
                            || serde_json::to_value(self.scene.command_log_file()?)?
                                != journal_invalid
                            || self.scene.undo_labels().len() != invalid_undo
                            || self.scene.redo_labels().len() != invalid_redo
                        {
                            return Err("Undo did not cancel the Simple Deform draft".into());
                        }
                        records.push(serde_json::json!({
                    "profile": self.profiles[profile].name,
                    "mode": mode,
                    "axis": axis,
                    "bounded": bounded,
                    "limits": edited.limits,
                    "falloff": edited.falloff,
                    "commit_path": if bounded { "document_save" } else { "update_then_save" },
                    "preview_apply_replay_match": true,
                    "reset_and_failed_save_preserve_source": true,
                    "save_reopen_undo_redo": true,
                    "exactly_one_commit_history_step": true,
                    "live_agent_draft_guard": true,
                    "invalid_save_preserves_existing_file": true,
                    "invalid_draft_retained_until_undo": true
                }));
                        cases += 1;
                    }
                }
            }
        }
        self.profile = original_profile;
        self.scene = Scene::default();
        for (index, mode, color) in [
            (0, SimpleDeformMode::Bend, [0.65, 0.25, 0.05, 1.0]),
            (1, SimpleDeformMode::Twist, [0.04, 0.35, 0.65, 1.0]),
            (2, SimpleDeformMode::Taper, [0.05, 0.5, 0.25, 1.0]),
        ] {
            let object_id = ObjectId(index + 1);
            let name = format!("{mode:?}");
            self.scene.execute(Command::CreateCylinder {
                name: name.clone(),
                radius: 0.4,
                depth: 4.0,
                segments: 16,
                height_segments: 16,
                capped: true,
            })?;
            self.scene.execute(Command::AddSimpleDeform {
                object_id,
                name: format!("{mode:?}"),
                mode,
                axis: SimpleDeformAxis::Z,
                angle_degrees: 100.0,
                factor: 0.6,
                length: 4.0,
                origin: [0.0, 0.0, -2.0],
                limits: Some([0.5, 3.5]),
                falloff: 0.5,
            })?;
            self.scene.execute(Command::Transform {
                object_id,
                transform: ezee_core::Transform {
                    translation: [(index as f32 - 1.0) * 2.5, 0.0, 2.0],
                    ..Default::default()
                },
            })?;
            self.scene.execute(Command::CreateMaterial {
                material: ezee_core::Material {
                    name: name.clone(),
                    base_color: color,
                    metallic: 0.25,
                    roughness: 0.35,
                    ..Default::default()
                },
            })?;
            self.scene.execute(Command::AssignMaterial {
                object_id,
                material: name,
            })?;
        }
        self.sync_draft();
        self.camera.frame_all(&self.scene, false, None)?;
        if let Some(capture) = &self.options.smoke {
            std::fs::write(
                capture.with_extension("simple-deform.json"),
                serde_json::to_vec_pretty(
                    &serde_json::json!({"profiles": self.profiles.len(), "case_count": cases,
                    "cases": records,
                    "legacy_and_bounded": true, "all_modes_and_axes": true,
                    "os_input_acceptance": false, "screen_reader_acceptance": false}),
                )?,
            )?;
        }
        self.status =
            format!("Simple Deform: {cases} cases · draft/Save/undo/redo/agent guards verified");
        eprintln!(
            "EZEE simple deform smoke: {cases} legacy/bounded Bend/Twist/Taper mode/axis cases across {} profiles passed; preview/replay, invalid settings, draft guards, Save/reopen, undo/redo, and evaluation verified", self.profiles.len()
        );
        Ok(())
    }

    pub(crate) fn pending_simple_deform_controls(&mut self, ui: &mut egui::Ui) {
        ui.label("Simple Deform settings pending");
        ui.small("Update settings, Reset settings, or Save before editing other scene data.");
        let sources: Vec<_> = self
            .simple_deform_drafts
            .drafts
            .values()
            .map(|draft| (draft.object_id, draft.original.clone()))
            .collect();
        for (object_id, original) in sources {
            let (index, count) = self.scene.object(object_id).map_or((0, 1), |object| {
                (
                    object
                        .modifiers
                        .iter()
                        .position(|modifier| modifier.id() == original.id)
                        .unwrap_or(0),
                    object.modifiers.len(),
                )
            });
            self.simple_deform_modifier_controls(
                ui,
                object_id,
                index,
                &Modifier::SimpleDeform(original),
                count,
            );
        }
    }

    pub(crate) fn simple_deform_modifier_controls(
        &mut self,
        ui: &mut egui::Ui,
        object_id: ObjectId,
        index: usize,
        modifier: &Modifier,
        modifier_count: usize,
    ) -> bool {
        let Modifier::SimpleDeform(source) = modifier else {
            return false;
        };
        let mut edited = self
            .simple_deform_drafts
            .drafts
            .get(&(object_id, source.id))
            .map_or_else(|| source.clone(), |draft| draft.edited.clone());
        let mut update = false;
        let mut reset = false;
        let mut command = None;
        egui::CollapsingHeader::new(format!("{}  (#{})", edited.name, edited.id.0))
            .id_salt((object_id, edited.id, "simple_deform"))
            .default_open(true)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Mode");
                    egui::ComboBox::from_id_salt((object_id, edited.id, "mode"))
                        .selected_text(format!("{:?}", edited.mode))
                        .show_ui(ui, |ui| {
                            for mode in [SimpleDeformMode::Bend, SimpleDeformMode::Twist, SimpleDeformMode::Taper] {
                                ui.selectable_value(&mut edited.mode, mode, format!("{mode:?}"));
                            }
                        });
                    ui.label("Axis");
                    for (axis, label) in [(SimpleDeformAxis::X, "X"), (SimpleDeformAxis::Y, "Y"), (SimpleDeformAxis::Z, "Z")] {
                        ui.selectable_value(&mut edited.axis, axis, label);
                    }
                });
                match edited.mode {
                    SimpleDeformMode::Bend | SimpleDeformMode::Twist => {
                        ui.horizontal(|ui| {
                            ui.label("Angle (°)");
                            ui.add(egui::DragValue::new(&mut edited.angle_degrees).speed(0.5).range(-3600.0..=3600.0));
                        });
                    }
                    SimpleDeformMode::Taper => {
                        ui.horizontal(|ui| {
                            ui.label("Factor");
                            ui.add(egui::DragValue::new(&mut edited.factor).speed(0.01).range(-1000.0..=1000.0));
                        });
                    }
                }
                ui.horizontal(|ui| {
                    ui.label("Length (m)");
                    ui.add(egui::DragValue::new(&mut edited.length).speed(0.05).range(0.000001..=1_000_000.0));
                });
                ui.label("Origin (object-local m)");
                ui.horizontal(|ui| {
                    for (axis, value) in ["X ", "Y ", "Z "].into_iter().zip(&mut edited.origin) {
                        ui.add(egui::DragValue::new(value).prefix(axis).speed(0.05).range(-100_000_000.0..=100_000_000.0));
                    }
                });
                bounded_deform_controls(ui, &mut edited);
                ui.small("Deformation uses the chosen local axis, explicit origin and length. Add source segments or Subdivision before this modifier for a smooth curve.");
                ui.small("Limits keep the deformation local to an authored axial interval; falloff gives smooth entry/exit ramps. Positive taper grows away from the origin along the chosen axis.");
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut edited.enabled, "Enabled");
                    ui.checkbox(&mut edited.show_viewport, "Viewport");
                    ui.checkbox(&mut edited.show_render, "Render");
                });
                let changed = edited != *source;
                ui.horizontal_wrapped(|ui| {
                    update = ui.add_enabled(changed, egui::Button::new("Update settings")).clicked();
                    reset = ui.add_enabled(changed, egui::Button::new("Reset settings")).clicked();
                });
                ui.small("Update settings or Save commits one undo step. Reset settings discards the draft. Animate angle/factor in Property Animation.");
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(!changed && index > 0, egui::Button::new("Move up")).clicked() {
                        command = Some(Command::MoveModifier { object_id, modifier_id: edited.id, index: index - 1 });
                    }
                    if ui.add_enabled(!changed && index + 1 < modifier_count, egui::Button::new("Move down")).clicked() {
                        command = Some(Command::MoveModifier { object_id, modifier_id: edited.id, index: index + 1 });
                    }
                    if ui.add_enabled(!changed, egui::Button::new("Apply through")).clicked() {
                        command = Some(Command::ApplyModifier { object_id, modifier_id: edited.id, target: ezee_core::EvaluationTarget::Viewport });
                    }
                    if ui.add_enabled(!changed, egui::Button::new("Remove")).clicked() {
                        command = Some(Command::RemoveModifier { object_id, modifier_id: edited.id });
                    }
                });
                if let Some(error) = &self.simple_deform_drafts.error {
                    ui.colored_label(egui::Color32::LIGHT_RED, error);
                }
            });
        if self.options.smoke_simple_deform {
            ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
        }
        if reset {
            edited = source.clone();
        }
        self.simple_deform_drafts
            .stage(&self.scene, object_id, source, edited);
        if update {
            self.commit_simple_deform_settings();
        }
        if let Some(command) = command {
            self.execute(command);
        }
        true
    }

    fn commit_simple_deform_settings(&mut self) {
        let result = self
            .simple_deform_drafts
            .pending_commands(&self.scene)
            .and_then(|commands| {
                self.scene.execute_batch_from(
                    self.scene.project_id,
                    self.scene.revision,
                    commands,
                    false,
                    ezee_core::CommandOrigin::new("native", "modifier.simple_deform_settings"),
                )
            });
        match result {
            Ok(_) => {
                self.sync_draft();
                self.status = "Simple Deform settings updated".into();
            }
            Err(error) => {
                self.status = error.to_string();
                self.simple_deform_drafts.error = Some(error.to_string());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (Scene, SimpleDeformModifier) {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCylinder {
                name: "Settings fixture".into(),
                radius: 0.3,
                depth: 4.0,
                segments: 8,
                height_segments: 8,
                capped: true,
            })
            .unwrap();
        scene.execute(add_simple_deform(ObjectId(1))).unwrap();
        let Modifier::SimpleDeform(source) =
            scene.object(ObjectId(1)).unwrap().modifiers[0].clone()
        else {
            unreachable!()
        };
        (scene, source)
    }

    #[test]
    fn native_add_starts_at_zero_amount_and_is_one_undoable_step() {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Cube".into(),
                size: 2.0,
            })
            .unwrap();
        let before = scene.digest().unwrap();
        let mesh = scene.object(ObjectId(1)).unwrap().mesh.clone();
        scene.execute(add_simple_deform(ObjectId(1))).unwrap();
        assert_eq!(
            scene
                .object(ObjectId(1))
                .unwrap()
                .evaluate_at(ezee_core::EvaluationTarget::Viewport, 0.0)
                .unwrap(),
            mesh
        );
        scene.undo().unwrap();
        assert_eq!(scene.digest().unwrap(), before);
    }

    #[test]
    fn simple_deform_draft_save_is_atomic_and_preserves_source_on_failure() {
        let (mut scene, source) = fixture();
        let mut edited = source.clone();
        edited.mode = SimpleDeformMode::Twist;
        edited.angle_degrees = 60.0;
        edited.length = 4.0;
        edited.origin = [0.1, 0.2, -0.5];
        let mut drafts = SimpleDeformDrafts::default();
        drafts.stage(&scene, ObjectId(1), &source, edited.clone());
        let before = scene.summary().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let commands = drafts.pending_commands(&scene).unwrap();
        assert!(crate::session::save_document(
            &mut scene,
            commands.clone(),
            &directory.path().join("missing/deform.ezee")
        )
        .is_err());
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        assert!(drafts.dirty());
        let path = directory.path().join("deform.ezee");
        crate::session::save_document(&mut scene, commands, &path).unwrap();
        assert_eq!(
            Scene::open(path).unwrap().digest().unwrap(),
            scene.digest().unwrap()
        );
        assert_eq!(
            scene.object(ObjectId(1)).unwrap().modifiers[0],
            Modifier::SimpleDeform(edited)
        );
        scene.undo().unwrap();
        assert_eq!(scene.digest().unwrap(), before["digest"]);
    }

    #[test]
    fn invalid_simple_deform_settings_keep_correctable_drafts_and_history() {
        let (mut scene, source) = fixture();
        let before = scene.summary().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let mut edited = source.clone();
        edited.length = 0.0;
        let mut drafts = SimpleDeformDrafts::default();
        drafts.stage(&scene, ObjectId(1), &source, edited);
        assert!(scene
            .execute_batch(
                scene.project_id,
                scene.revision,
                drafts.pending_commands(&scene).unwrap(),
                false
            )
            .is_err());
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        assert!(drafts.dirty());
        drafts.stage(&scene, ObjectId(1), &source, source.clone());
        assert!(!drafts.dirty());
        assert_eq!(scene.summary().unwrap(), before);
    }

    #[test]
    fn bounded_deform_drafts_preview_repair_save_and_replay_without_losing_history() {
        for mode in [
            SimpleDeformMode::Bend,
            SimpleDeformMode::Twist,
            SimpleDeformMode::Taper,
        ] {
            for axis in [
                SimpleDeformAxis::X,
                SimpleDeformAxis::Y,
                SimpleDeformAxis::Z,
            ] {
                let (mut scene, source) = fixture();
                let before = scene.summary().unwrap();
                let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
                let mut edited = source.clone();
                edited.mode = mode;
                edited.axis = axis;
                edited.angle_degrees = 20.0;
                edited.factor = 0.15;
                edited.length = 4.0;
                edited.limits = Some([-0.5, 0.5]);
                edited.falloff = 0.1;
                let mut drafts = SimpleDeformDrafts::default();
                let mut invalid = edited.clone();
                invalid.falloff = 0.6;
                drafts.stage(&scene, ObjectId(1), &source, invalid.clone());
                let directory = tempfile::tempdir().unwrap();
                let path = directory.path().join("bounded.ezee");
                scene.save(&path).unwrap();
                let initial_file = std::fs::read(&path).unwrap();
                let initial_undo = scene.undo_labels().len();
                let initial_redo = scene.redo_labels().len();
                let invalid_commands = drafts.pending_commands(&scene).unwrap();
                assert!(
                    crate::session::save_document(&mut scene, invalid_commands, &path).is_err()
                );
                assert_eq!(std::fs::read(&path).unwrap(), initial_file);
                assert!(drafts.dirty());
                assert_eq!(drafts.drafts[&(ObjectId(1), source.id)].edited, invalid);
                assert_eq!(scene.summary().unwrap(), before);
                assert_eq!(
                    serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
                    journal
                );
                assert_eq!(scene.undo_labels().len(), initial_undo);
                assert_eq!(scene.redo_labels().len(), initial_redo);

                drafts.stage(&scene, ObjectId(1), &source, edited.clone());
                let commands = drafts.pending_commands(&scene).unwrap();
                assert!(crate::session::save_document(
                    &mut scene,
                    commands.clone(),
                    &directory.path().join("missing/bounded.ezee")
                )
                .is_err());
                assert_eq!(scene.summary().unwrap(), before);
                assert_eq!(
                    serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
                    journal
                );
                assert_eq!(scene.undo_labels().len(), initial_undo);
                assert_eq!(scene.redo_labels().len(), initial_redo);
                assert_eq!(std::fs::read(&path).unwrap(), initial_file);
                assert_eq!(drafts.drafts[&(ObjectId(1), source.id)].edited, edited);
                let candidate = scene.preview_commands(commands.clone()).unwrap();
                let expected = candidate
                    .object(ObjectId(1))
                    .unwrap()
                    .evaluate_at(ezee_core::EvaluationTarget::Viewport, 0.0)
                    .unwrap();
                assert_eq!(scene.summary().unwrap(), before);
                assert_eq!(
                    serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
                    journal
                );
                let undo_count = scene.undo_labels().len();
                crate::session::save_document(&mut scene, commands, &path).unwrap();
                assert_eq!(scene.undo_labels().len(), undo_count + 1);
                let digest = scene.digest().unwrap();
                let reopened = Scene::open(&path).unwrap();
                let replayed = scene.command_log_file().unwrap().replay().unwrap();
                for result in [&scene, &reopened, &replayed] {
                    assert_eq!(result.digest().unwrap(), digest);
                    assert_eq!(
                        result.object(ObjectId(1)).unwrap().modifiers[0],
                        Modifier::SimpleDeform(edited.clone())
                    );
                    assert_eq!(
                        result
                            .object(ObjectId(1))
                            .unwrap()
                            .evaluate_at(ezee_core::EvaluationTarget::Viewport, 0.0)
                            .unwrap(),
                        expected
                    );
                }
                scene.undo().unwrap();
                assert_eq!(scene.digest().unwrap(), before["digest"]);
                scene.redo().unwrap();
                assert_eq!(scene.digest().unwrap(), digest);
                drafts.reset();
                assert!(!drafts.dirty());
            }
        }
    }

    #[test]
    fn resetting_bounded_deform_drafts_preserves_an_existing_redo_branch() {
        let (mut scene, source) = fixture();
        scene
            .execute(Command::Rename {
                object_id: ObjectId(1),
                name: "Redo destination".into(),
            })
            .unwrap();
        let redo_digest = scene.digest().unwrap();
        scene.undo().unwrap();
        let before = scene.summary().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let undo = scene.undo_labels().map(str::to_owned).collect::<Vec<_>>();
        let redo = scene.redo_labels().map(str::to_owned).collect::<Vec<_>>();
        assert!(!redo.is_empty());
        let mut edited = source.clone();
        edited.mode = SimpleDeformMode::Twist;
        edited.angle_degrees = 30.0;
        edited.limits = Some([-0.5, 0.5]);
        edited.falloff = 0.2;
        let mut drafts = SimpleDeformDrafts::default();
        drafts.stage(&scene, ObjectId(1), &source, edited);
        scene
            .preview_commands(drafts.pending_commands(&scene).unwrap())
            .unwrap();
        drafts.reset();
        assert!(!drafts.dirty());
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        assert_eq!(scene.undo_labels().collect::<Vec<_>>(), undo);
        assert_eq!(scene.redo_labels().collect::<Vec<_>>(), redo);
        scene.redo().unwrap();
        assert_eq!(scene.digest().unwrap(), redo_digest);
    }

    #[test]
    fn bounded_deform_controls_have_named_keyboard_toggle_and_editable_limit_fields() {
        struct Harness {
            ctx: egui::Context,
            edited: SimpleDeformModifier,
            opening: bool,
        }
        impl Harness {
            fn frame(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
                let ctx = self.ctx.clone();
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(850.0, 700.0),
                        )),
                        focused: true,
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            let opener = ui.button("Bounds opener");
                            if self.opening {
                                opener.request_focus();
                            }
                            bounded_deform_controls(ui, &mut self.edited);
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
        let (scene, source) = fixture();
        let before = scene.summary().unwrap();
        let mut h = Harness {
            ctx: egui::Context::default(),
            edited: source,
            opening: true,
        };
        h.ctx.enable_accesskit();
        h.frame(vec![]);
        h.frame(vec![]);
        let output = h.key(egui::Key::Tab, egui::Modifiers::NONE);
        let tree = output.platform_output.accesskit_update.unwrap();
        let (toggle, node) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Simple Deform limit deformation"))
            .unwrap();
        assert_eq!(tree.focus, *toggle);
        assert_eq!(node.role(), egui::accesskit::Role::CheckBox);
        assert_eq!(node.toggled(), Some(egui::accesskit::Toggled::False));
        h.key(egui::Key::Space, egui::Modifiers::NONE);
        assert_eq!(h.edited.limits, Some([-1.0, 1.0]));
        for (label, text) in [
            ("Simple Deform lower axial limit meters", "-0.75"),
            ("Simple Deform upper axial limit meters", "0.75"),
            ("Simple Deform falloff meters", "0.25"),
        ] {
            let output = h.frame(vec![]);
            let tree = output.platform_output.accesskit_update.unwrap();
            let (id, node) = tree
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some(label))
                .unwrap();
            assert!(node.supports_action(egui::accesskit::Action::Focus));
            let id = *id;
            let mut reached = false;
            for _ in 0..8 {
                let output = h.key(egui::Key::Tab, egui::Modifiers::NONE);
                if output.platform_output.accesskit_update.unwrap().focus == id {
                    reached = true;
                    break;
                }
            }
            assert!(reached, "{label} must be reachable by Tab");
            h.key(
                egui::Key::A,
                egui::Modifiers {
                    ctrl: true,
                    command: true,
                    ..egui::Modifiers::NONE
                },
            );
            h.frame(vec![egui::Event::Text(text.into())]);
            h.key(egui::Key::Enter, egui::Modifiers::NONE);
        }
        assert_eq!(h.edited.limits, Some([-0.75, 0.75]));
        assert_eq!(h.edited.falloff, 0.25);
        assert_eq!(scene.summary().unwrap(), before);
        h.edited.limits = Some([1.0, -1.0]);
        h.edited.falloff = -0.5;
        h.frame(vec![]);
        assert_eq!(
            h.edited.limits,
            Some([1.0, -1.0]),
            "invalid interval remains correctable"
        );
        assert_eq!(
            h.edited.falloff, -0.5,
            "invalid falloff remains correctable"
        );
        let output = h.frame(vec![]);
        let tree = output.platform_output.accesskit_update.unwrap();
        let toggle = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Simple Deform limit deformation"))
            .unwrap()
            .0;
        let mut reached = false;
        for _ in 0..8 {
            let output = h.key(egui::Key::Tab, egui::Modifiers::NONE);
            if output.platform_output.accesskit_update.unwrap().focus == toggle {
                reached = true;
                break;
            }
        }
        assert!(reached);
        let output = h.key(egui::Key::Space, egui::Modifiers::NONE);
        assert_eq!(h.edited.limits, None);
        assert_eq!(h.edited.falloff, 0.0);
        assert!(!output
            .platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .iter()
            .any(|(_, node)| node.label() == Some("Simple Deform falloff meters")));
        assert_eq!(scene.summary().unwrap(), before);
    }

    #[test]
    fn stale_foreign_removed_and_id_changed_simple_deform_drafts_cannot_commit() {
        let (mut scene, source) = fixture();
        let mut edited = source.clone();
        edited.angle_degrees = 20.0;
        let mut drafts = SimpleDeformDrafts::default();
        drafts.stage(&scene, ObjectId(1), &source, edited.clone());
        let mut foreign = scene.clone();
        foreign.project_id = uuid::Uuid::new_v4();
        assert!(drafts.pending_commands(&foreign).is_err());
        scene
            .execute(Command::RemoveModifier {
                object_id: ObjectId(1),
                modifier_id: source.id,
            })
            .unwrap();
        assert!(drafts.pending_commands(&scene).is_err());
        scene.undo().unwrap();
        edited.id = ModifierId(999);
        drafts.stage(&scene, ObjectId(1), &source, edited);
        assert!(drafts.pending_commands(&scene).is_err());
    }

    #[test]
    fn simple_deform_modes_and_axes_survive_draft_settings_round_trip() {
        for mode in [
            SimpleDeformMode::Bend,
            SimpleDeformMode::Twist,
            SimpleDeformMode::Taper,
        ] {
            for axis in [
                SimpleDeformAxis::X,
                SimpleDeformAxis::Y,
                SimpleDeformAxis::Z,
            ] {
                let (mut scene, source) = fixture();
                let mut edited = source.clone();
                edited.mode = mode;
                edited.axis = axis;
                edited.angle_degrees = 20.0;
                edited.factor = 0.15;
                edited.length = 4.0;
                let mut drafts = SimpleDeformDrafts::default();
                drafts.stage(&scene, ObjectId(1), &source, edited.clone());
                scene
                    .execute_batch(
                        scene.project_id,
                        scene.revision,
                        drafts.pending_commands(&scene).unwrap(),
                        false,
                    )
                    .unwrap();
                assert_eq!(
                    scene.object(ObjectId(1)).unwrap().modifiers[0],
                    Modifier::SimpleDeform(edited)
                );
                scene.undo().unwrap();
                assert_eq!(
                    scene.object(ObjectId(1)).unwrap().modifiers[0],
                    Modifier::SimpleDeform(source)
                );
            }
        }
    }
}
