//! Live Boolean controls. Editing settings is a correctable, source-bound draft.
use crate::{focus_outline, named_button, named_checkbox, EzeeApp};
use eframe::egui;
use ezee_core::{
    BooleanModifier, Command, EvaluationTarget, EzeeError, GeneralBooleanResultOperation, Modifier,
    ModifierId, ObjectId, Scene,
};
use std::collections::BTreeMap;

#[derive(Clone)]
struct SettingsDraft {
    project: uuid::Uuid,
    revision: u64,
    frame: u32,
    object_id: ObjectId,
    original: BooleanModifier,
    edited: BooleanModifier,
}

impl SettingsDraft {
    fn command(&self, scene: &Scene) -> ezee_core::Result<Command> {
        let source = scene
            .object(self.object_id)?
            .modifiers
            .iter()
            .find(|modifier| modifier.id() == self.original.id);
        if self.project != scene.project_id
            || self.revision != scene.revision
            || self.frame != scene.current_frame.to_bits()
            || source != Some(&Modifier::Boolean(self.original.clone()))
            || self.original.id != self.edited.id
        {
            return Err(EzeeError::InvalidArgument(
                "The Boolean source or current frame changed; cancel its settings draft before continuing.".into(),
            ));
        }
        validate_choice(
            scene,
            self.object_id,
            self.edited.operand_object_id,
            self.edited.operand_material_slot,
        )?;
        Ok(Command::SetModifier {
            object_id: self.object_id,
            modifier: Modifier::Boolean(self.edited.clone()),
        })
    }
}

pub(crate) struct BooleanAddDraft {
    pub open: bool,
    pub operand_object_id: Option<ObjectId>,
    pub operation: GeneralBooleanResultOperation,
    pub operand_material_slot: Option<u32>,
    target: Option<(uuid::Uuid, ObjectId)>,
    drafts: BTreeMap<(ObjectId, ModifierId), SettingsDraft>,
    error: Option<String>,
    validation: Option<String>,
}

impl Default for BooleanAddDraft {
    fn default() -> Self {
        Self {
            open: false,
            operand_object_id: None,
            operation: GeneralBooleanResultOperation::Difference,
            operand_material_slot: None,
            target: None,
            drafts: BTreeMap::new(),
            error: None,
            validation: None,
        }
    }
}

impl BooleanAddDraft {
    pub fn dirty(&self) -> bool {
        !self.drafts.is_empty()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn pending_commands(&self, scene: &Scene) -> ezee_core::Result<Vec<Command>> {
        self.drafts
            .values()
            .map(|draft| draft.command(scene))
            .collect()
    }

    pub(crate) fn ensure_target(&mut self, scene: &Scene, object_id: ObjectId) {
        let target = (scene.project_id, object_id);
        if self.target != Some(target) {
            self.target = Some(target);
            self.operand_object_id = None;
            self.operation = GeneralBooleanResultOperation::Difference;
            self.operand_material_slot = None;
            self.error = None;
            self.validation = None;
        }
    }

    pub(crate) fn add_command(
        &self,
        scene: &Scene,
        object_id: ObjectId,
    ) -> ezee_core::Result<Command> {
        if self.target != Some((scene.project_id, object_id)) {
            return Err(EzeeError::InvalidArgument(
                "Choose the Boolean target again.".into(),
            ));
        }
        let operand = self.operand_object_id.ok_or_else(|| {
            EzeeError::InvalidArgument(
                "Choose a distinct operand object for the Boolean modifier.".into(),
            )
        })?;
        validate_choice(scene, object_id, operand, self.operand_material_slot)?;
        Ok(Command::AddBoolean {
            object_id,
            name: "Boolean".into(),
            operand_object_id: operand,
            operation: self.operation,
            operand_material_slot: self.operand_material_slot,
        })
    }

    pub(crate) fn stage(
        &mut self,
        scene: &Scene,
        object_id: ObjectId,
        source: &BooleanModifier,
        edited: BooleanModifier,
    ) {
        let key = (object_id, source.id);
        if edited == *source {
            if self.drafts.remove(&key).is_some() {
                self.error = None;
                self.validation = None;
            }
        } else {
            let draft = self.drafts.entry(key).or_insert_with(|| SettingsDraft {
                project: scene.project_id,
                revision: scene.revision,
                frame: scene.current_frame.to_bits(),
                object_id,
                original: source.clone(),
                edited: source.clone(),
            });
            if draft.edited != edited {
                draft.edited = edited;
                self.error = None;
                self.validation = None;
            }
        }
    }
}

fn validate_choice(
    scene: &Scene,
    object_id: ObjectId,
    operand: ObjectId,
    slot: Option<u32>,
) -> ezee_core::Result<()> {
    let object = scene.object(object_id)?;
    scene.object(operand)?;
    if object_id == operand {
        return Err(EzeeError::InvalidArgument(
            "Boolean target and operand must be different objects.".into(),
        ));
    }
    if slot.is_some_and(|slot| slot as usize >= object.material_slots.len()) {
        return Err(EzeeError::InvalidArgument(
            "Choose an existing target material slot or target fallback.".into(),
        ));
    }
    Ok(())
}

fn operation_label(operation: GeneralBooleanResultOperation) -> &'static str {
    match operation {
        GeneralBooleanResultOperation::Union => "Union",
        GeneralBooleanResultOperation::Intersection => "Intersection",
        GeneralBooleanResultOperation::Difference => "Difference (target − operand)",
    }
}

fn object_label(scene: &Scene, id: ObjectId) -> String {
    scene.object(id).map_or_else(
        |_| format!("Missing object #{}", id.0),
        |object| {
            format!(
                "#{} · {}{}",
                id.0,
                object.name,
                if object.hidden { " (hidden)" } else { "" }
            )
        },
    )
}

fn choices_controls(
    ui: &mut egui::Ui,
    scene: &Scene,
    target: ObjectId,
    operand: &mut Option<ObjectId>,
    operation: &mut GeneralBooleanResultOperation,
    slot: &mut Option<u32>,
    allow_empty_operand: bool,
) {
    ui.horizontal_wrapped(|ui| {
        let label = ui.label("Operand");
        let combo = egui::ComboBox::from_id_salt("operand")
            .selected_text(
                operand.map_or_else(|| "Choose an object…".into(), |id| object_label(scene, id)),
            )
            .show_ui(ui, |ui| {
                if allow_empty_operand {
                    focus_outline(ui.selectable_value(operand, None, "Choose an object…"));
                }
                for object in scene
                    .objects()
                    .values()
                    .filter(|object| object.id != target)
                {
                    focus_outline(ui.selectable_value(
                        operand,
                        Some(object.id),
                        object_label(scene, object.id),
                    ));
                }
            });
        let response = combo.response.labelled_by(label.id);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::ComboBox,
                response.enabled(),
                "Boolean operand object",
            )
        });
        focus_outline(response);
    });
    ui.horizontal_wrapped(|ui| {
        let label = ui.label("Operation");
        let combo = egui::ComboBox::from_id_salt("operation")
            .selected_text(operation_label(*operation))
            .show_ui(ui, |ui| {
                for value in [
                    GeneralBooleanResultOperation::Union,
                    GeneralBooleanResultOperation::Intersection,
                    GeneralBooleanResultOperation::Difference,
                ] {
                    focus_outline(ui.selectable_value(operation, value, operation_label(value)));
                }
            });
        let response = combo.response.labelled_by(label.id);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::ComboBox,
                response.enabled(),
                "Boolean operation",
            )
        });
        focus_outline(response);
    });
    ui.horizontal_wrapped(|ui| {
        let label = ui.label("Cut faces");
        let materials = scene
            .object(target)
            .map(|object| object.material_slots.as_slice())
            .unwrap_or(&[]);
        let text = slot.map_or_else(
            || "Target fallback".into(),
            |index| {
                materials.get(index as usize).map_or_else(
                    || format!("Missing slot {index}"),
                    |name| format!("Slot {index} · {name}"),
                )
            },
        );
        let combo = egui::ComboBox::from_id_salt("cut_material")
            .selected_text(text)
            .show_ui(ui, |ui| {
                focus_outline(ui.selectable_value(slot, None, "Target fallback"));
                for (index, name) in materials.iter().enumerate() {
                    focus_outline(ui.selectable_value(
                        slot,
                        Some(index as u32),
                        format!("Slot {index} · {name}"),
                    ));
                }
            });
        let response = combo.response.labelled_by(label.id);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::ComboBox,
                response.enabled(),
                "Boolean operand face target material slot",
            )
        });
        focus_outline(response);
    });
}

pub(crate) fn validate_candidate(
    scene: &Scene,
    commands: Vec<Command>,
    objects: &[ObjectId],
) -> ezee_core::Result<String> {
    let candidate = scene.preview_commands(commands)?;
    let mut counts = Vec::new();
    for object_id in objects {
        let viewport = candidate.evaluate_object_at(
            *object_id,
            EvaluationTarget::Viewport,
            candidate.current_frame,
        )?;
        candidate.evaluate_object_at(
            *object_id,
            EvaluationTarget::Render,
            candidate.current_frame,
        )?;
        counts.push(format!(
            "#{}: {} vertices, {} faces",
            object_id.0,
            viewport.vertices.len(),
            viewport.faces.len()
        ));
    }
    Ok(format!(
        "Validated at frame {} · {}",
        candidate.current_frame,
        counts.join("; ")
    ))
}

impl EzeeApp {
    /// Inspect every other pending editor without hiding Boolean drafts from
    /// normal dirty tracking or allowing this commit to discard another draft.
    fn boolean_other_edits_pending(&mut self) -> bool {
        let own = std::mem::take(&mut self.boolean_add);
        let blocked = self.has_pending_drafts() || self.document_guard.pending.is_some();
        self.boolean_add = own;
        blocked
    }

    pub(crate) fn add_boolean_modifier_controls(&mut self, ui: &mut egui::Ui, object_id: ObjectId) {
        self.boolean_add.ensure_target(&self.scene, object_id);
        let blocked = self.has_pending_drafts() || self.document_guard.pending.is_some();
        if named_button(
            ui.add_enabled(!blocked, egui::Button::new("Add Boolean modifier…")),
            "Configure a live Boolean modifier",
        )
        .clicked()
        {
            self.boolean_add.open = !self.boolean_add.open;
        }
        if !self.boolean_add.open {
            return;
        }
        let mut add = false;
        let mut validate = false;
        let mut cancel = false;
        ui.push_id((object_id,"add_boolean"),|ui| {
            ui.group(|ui| {
                ui.label("Live Boolean modifier");
                ui.small(format!("Target: {}",object_label(&self.scene,object_id)));
                let before = (self.boolean_add.operand_object_id,self.boolean_add.operation,self.boolean_add.operand_material_slot);
                ui.add_enabled_ui(!blocked,|ui| choices_controls(ui,&self.scene,object_id,
                    &mut self.boolean_add.operand_object_id,&mut self.boolean_add.operation,&mut self.boolean_add.operand_material_slot,true));
                if before != (self.boolean_add.operand_object_id,self.boolean_add.operation,self.boolean_add.operand_material_slot) {
                    self.boolean_add.error = None;
                    self.boolean_add.validation = None;
                }
                ui.small("The operand stays live and is retained. Hidden operands still contribute. Hide it explicitly if you want only the result visible.");
                ui.small("Use closed solids. Axis-aligned boxes support overlapping faces. General meshes reject unresolved coplanar contact, touching surfaces, empty results and precision failures.");
                let valid_choice = self.boolean_add.add_command(&self.scene,object_id).is_ok();
                ui.horizontal_wrapped(|ui| {
                    validate = named_button(ui.add_enabled(!blocked && valid_choice,egui::Button::new("Validate")),"Validate Boolean modifier without changing the scene").clicked();
                    add = named_button(ui.add_enabled(!blocked && valid_choice,egui::Button::new("Add Boolean")),"Add configured Boolean modifier").clicked();
                    cancel = named_button(ui.button("Cancel"),"Cancel adding Boolean modifier").clicked();
                });
                if !valid_choice { ui.small("Choose another object as the operand."); }
                if blocked { ui.small("Finish the current edit before adding a modifier."); }
                if let Some(text) = &self.boolean_add.validation { ui.small(text); }
                if let Some(error) = &self.boolean_add.error { ui.colored_label(egui::Color32::LIGHT_RED,error); }
            });
        });
        if cancel {
            self.boolean_add.open = false;
            self.boolean_add.error = None;
            self.boolean_add.validation = None;
        }
        if validate {
            let result = self
                .boolean_add
                .add_command(&self.scene, object_id)
                .and_then(|command| validate_candidate(&self.scene, vec![command], &[object_id]));
            self.boolean_validation_result(result);
        }
        if add && !blocked {
            match self.boolean_add.add_command(&self.scene, object_id) {
                Ok(command) => {
                    let revision = self.scene.revision;
                    self.execute(command);
                    if self.scene.revision == revision {
                        self.boolean_add.error = Some(self.status.clone());
                    }
                }
                Err(error) => {
                    self.boolean_add.error = Some(error.to_string());
                    self.status = error.to_string();
                }
            }
        }
    }

    pub(crate) fn pending_boolean_controls(&mut self, ui: &mut egui::Ui) {
        ui.label("Boolean settings pending");
        ui.small("Apply settings, Cancel settings, or Save before changing other scene data.");
        let sources: Vec<_> = self
            .boolean_add
            .drafts
            .values()
            .map(|draft| (draft.object_id, draft.original.clone()))
            .collect();
        for (object_id, source) in sources {
            let (index, count) = self.scene.object(object_id).map_or((0, 1), |object| {
                (
                    object
                        .modifiers
                        .iter()
                        .position(|modifier| modifier.id() == source.id)
                        .unwrap_or(0),
                    object.modifiers.len(),
                )
            });
            self.boolean_modifier_controls(ui, object_id, index, &Modifier::Boolean(source), count);
        }
    }

    pub(crate) fn boolean_modifier_controls(
        &mut self,
        ui: &mut egui::Ui,
        object_id: ObjectId,
        index: usize,
        modifier: &Modifier,
        modifier_count: usize,
    ) -> bool {
        let Modifier::Boolean(source) = modifier else {
            return false;
        };
        let mut edited = self
            .boolean_add
            .drafts
            .get(&(object_id, source.id))
            .map_or_else(|| source.clone(), |draft| draft.edited.clone());
        let blocked = self.boolean_other_edits_pending();
        let mut apply = false;
        let mut cancel = false;
        let mut validate = false;
        let mut command = None;
        egui::CollapsingHeader::new(format!("{}  (#{})",source.name,source.id.0))
            .id_salt((object_id,source.id,"boolean")).default_open(true).show(ui,|ui| {
                ui.push_id((object_id,source.id,"boolean_settings"),|ui| {
                    ui.add_enabled_ui(!blocked,|ui| {
                        let mut operand = Some(edited.operand_object_id);
                        choices_controls(ui,&self.scene,object_id,&mut operand,&mut edited.operation,&mut edited.operand_material_slot,false);
                        if let Some(operand) = operand { edited.operand_object_id = operand; }
                        ui.horizontal_wrapped(|ui| {
                            for (value,label,name) in [
                                (&mut edited.enabled,"Enabled","Enable Boolean modifier"),
                                (&mut edited.show_viewport,"Viewport","Show Boolean modifier in viewport"),
                                (&mut edited.show_render,"Render","Show Boolean modifier in render"),
                            ] {
                                let response = ui.checkbox(value,label);
                                named_checkbox(response,&format!("{} #{} {name}",source.name,source.id.0),*value);
                            }
                        });
                    });
                    ui.small("Operand faces use the chosen target slot or target fallback. The operand object's material table is retained.");
                    let changed = edited != *source;
                    ui.horizontal_wrapped(|ui| {
                        validate = named_button(ui.add_enabled(!blocked && changed,egui::Button::new("Validate settings")),"Validate Boolean settings draft").clicked();
                        apply = named_button(ui.add_enabled(!blocked && changed,egui::Button::new("Apply settings")),"Apply Boolean settings draft").clicked();
                        cancel = named_button(ui.add_enabled(changed,egui::Button::new("Cancel settings")),"Cancel Boolean settings draft").clicked();
                    });
                    ui.small("Settings remain a draft until Apply or Save. Validate checks a disposable result at the current frame.");
                    ui.horizontal_wrapped(|ui| {
                        let ready = !blocked && !changed && !self.boolean_add.dirty();
                        if named_button(ui.add_enabled(ready && index > 0,egui::Button::new("Move up")),"Move Boolean modifier up").clicked() {
                            command = Some(Command::MoveModifier { object_id,modifier_id:source.id,index:index-1 });
                        }
                        if named_button(ui.add_enabled(ready && index+1 < modifier_count,egui::Button::new("Move down")),"Move Boolean modifier down").clicked() {
                            command = Some(Command::MoveModifier { object_id,modifier_id:source.id,index:index+1 });
                        }
                        if named_button(ui.add_enabled(ready,egui::Button::new("Apply through")),"Apply modifier stack through Boolean").clicked() {
                            command = Some(Command::ApplyModifier { object_id,modifier_id:source.id,target:EvaluationTarget::Viewport });
                        }
                        if named_button(ui.add_enabled(ready,egui::Button::new("Remove")),"Remove Boolean modifier").clicked() {
                            command = Some(Command::RemoveModifier { object_id,modifier_id:source.id });
                        }
                    });
                    ui.small("Apply through writes the evaluated stack prefix into the target source mesh. The operand stays in the scene.");
                    if let Some(text) = &self.boolean_add.validation { ui.small(text); }
                    if let Some(error) = &self.boolean_add.error { ui.colored_label(egui::Color32::LIGHT_RED,error); }
                    if blocked { ui.small("Finish the other pending edit before changing Boolean settings."); }
                });
            });
        if cancel {
            edited = source.clone();
        }
        self.boolean_add
            .stage(&self.scene, object_id, source, edited);
        if validate {
            self.validate_boolean_settings();
        }
        if apply {
            self.commit_boolean_settings();
        }
        if let Some(command) = command {
            self.execute(command);
        }
        true
    }

    fn boolean_validation_result(&mut self, result: ezee_core::Result<String>) {
        match result {
            Ok(text) => {
                self.boolean_add.error = None;
                self.status = text.clone();
                self.boolean_add.validation = Some(text);
            }
            Err(error) => {
                self.boolean_add.validation = None;
                self.status = error.to_string();
                self.boolean_add.error = Some(error.to_string());
            }
        }
    }

    pub(crate) fn validate_boolean_settings(&mut self) {
        let objects: Vec<_> = self
            .boolean_add
            .drafts
            .values()
            .map(|draft| draft.object_id)
            .collect();
        let result = self
            .boolean_add
            .pending_commands(&self.scene)
            .and_then(|commands| validate_candidate(&self.scene, commands, &objects));
        self.boolean_validation_result(result);
    }

    pub(crate) fn commit_boolean_settings(&mut self) {
        if self.boolean_other_edits_pending() {
            self.status = "Finish the other pending edit before applying Boolean settings.".into();
            return;
        }
        let objects: Vec<_> = self
            .boolean_add
            .drafts
            .values()
            .map(|draft| draft.object_id)
            .collect();
        let result = self
            .boolean_add
            .pending_commands(&self.scene)
            .and_then(|commands| {
                validate_candidate(&self.scene, commands.clone(), &objects)?;
                self.scene.execute_batch_from(
                    self.scene.project_id,
                    self.scene.revision,
                    commands,
                    false,
                    ezee_core::CommandOrigin::new("native", "modifier.boolean_settings"),
                )
            });
        match result {
            Ok(_) => {
                self.sync_draft();
                self.status = "Boolean settings applied".into();
            }
            Err(error) => {
                self.status = error.to_string();
                self.boolean_add.error = Some(error.to_string());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Scene {
        let mut scene = Scene::default();
        for (name, size) in [("Target solid", 4.0), ("Operand solid", 1.0)] {
            scene
                .execute(Command::CreateCube {
                    name: name.into(),
                    size,
                })
                .unwrap();
        }
        scene
            .execute(Command::SelectObject { id: ObjectId(1) })
            .unwrap();
        scene
    }

    fn add(scene: &mut Scene) -> BooleanModifier {
        let mut draft = BooleanAddDraft::default();
        draft.ensure_target(scene, ObjectId(1));
        draft.operand_object_id = Some(ObjectId(2));
        scene
            .execute(draft.add_command(scene, ObjectId(1)).unwrap())
            .unwrap();
        let Modifier::Boolean(source) = scene.object(ObjectId(1)).unwrap().modifiers[0].clone()
        else {
            unreachable!()
        };
        source
    }

    #[test]
    fn native_add_requires_explicit_distinct_operand_and_keeps_hidden_objects_available() {
        let mut scene = fixture();
        let mut draft = BooleanAddDraft::default();
        draft.ensure_target(&scene, ObjectId(1));
        assert!(draft.add_command(&scene, ObjectId(1)).is_err());
        draft.operand_object_id = Some(ObjectId(1));
        assert!(draft.add_command(&scene, ObjectId(1)).is_err());
        draft.operand_object_id = Some(ObjectId(999));
        assert!(draft.add_command(&scene, ObjectId(1)).is_err());
        scene
            .execute(Command::Hide {
                object_id: ObjectId(2),
                hidden: true,
            })
            .unwrap();
        draft.operand_object_id = Some(ObjectId(2));
        assert!(draft.add_command(&scene, ObjectId(1)).is_ok());
        assert_eq!(
            object_label(&scene, ObjectId(2)),
            "#2 · Operand solid (hidden)"
        );
        assert_eq!(draft.operation, GeneralBooleanResultOperation::Difference);
        assert_eq!(draft.operand_material_slot, None);
        // Configuring Add has no authored content until Add is pressed.
        assert!(!draft.dirty());
        assert!(draft.pending_commands(&scene).unwrap().is_empty());
        draft.operand_material_slot = Some(0);
        assert!(draft.add_command(&scene, ObjectId(1)).is_err());
    }

    #[test]
    fn native_add_all_operations_preserve_operand_source_and_one_step_history() {
        for operation in [
            GeneralBooleanResultOperation::Union,
            GeneralBooleanResultOperation::Intersection,
            GeneralBooleanResultOperation::Difference,
        ] {
            let mut scene = fixture();
            let before = scene.summary().unwrap();
            let operand = scene.object(ObjectId(2)).unwrap().clone();
            let source = scene.object(ObjectId(1)).unwrap().mesh.clone();
            let history = scene.undo_labels().len();
            let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
            let mut draft = BooleanAddDraft::default();
            draft.ensure_target(&scene, ObjectId(1));
            draft.operand_object_id = Some(ObjectId(2));
            draft.operation = operation;
            let command = draft.add_command(&scene, ObjectId(1)).unwrap();
            let message =
                validate_candidate(&scene, vec![command.clone()], &[ObjectId(1)]).unwrap();
            assert!(message.starts_with("Validated at frame "));
            assert_eq!(scene.summary().unwrap(), before);
            assert_eq!(
                serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
                journal
            );
            scene.execute(command).unwrap();
            assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, source);
            assert_eq!(scene.object(ObjectId(2)).unwrap(), &operand);
            assert_eq!(scene.undo_labels().len(), history + 1);
            let after = scene.digest().unwrap();
            scene.undo().unwrap();
            assert_eq!(scene.digest().unwrap(), before["digest"]);
            scene.redo().unwrap();
            assert_eq!(scene.digest().unwrap(), after);
        }
    }

    #[test]
    fn invalid_add_validation_keeps_source_journal_and_operand_untouched() {
        let mut scene = fixture();
        scene
            .execute(Command::CreatePlane {
                name: "Open operand".into(),
                width: 1.0,
                length: 1.0,
                segments_x: 1,
                segments_y: 1,
            })
            .unwrap();
        let mut draft = BooleanAddDraft::default();
        draft.ensure_target(&scene, ObjectId(1));
        draft.operand_object_id = Some(ObjectId(3));
        let before = scene.summary().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let command = draft.add_command(&scene, ObjectId(1)).unwrap();
        assert!(validate_candidate(&scene, vec![command.clone()], &[ObjectId(1)]).is_err());
        assert!(scene.execute(command).is_err());
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        assert_eq!(draft.operand_object_id, Some(ObjectId(3)));
    }

    #[test]
    fn boolean_settings_are_correctable_drafts_until_atomic_apply_and_undo() {
        let mut scene = fixture();
        let source = add(&mut scene);
        let before = scene.summary().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let history = scene.undo_labels().len();
        let mut edited = source.clone();
        edited.operation = GeneralBooleanResultOperation::Intersection;
        edited.show_render = false;
        let mut drafts = BooleanAddDraft::default();
        drafts.stage(&scene, ObjectId(1), &source, edited.clone());
        assert!(drafts.dirty());
        let commands = drafts.pending_commands(&scene).unwrap();
        validate_candidate(&scene, commands.clone(), &[ObjectId(1)]).unwrap();
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        scene
            .execute_batch(scene.project_id, scene.revision, commands, false)
            .unwrap();
        assert_eq!(scene.undo_labels().len(), history + 1);
        assert_eq!(
            scene.object(ObjectId(1)).unwrap().modifiers[0],
            Modifier::Boolean(edited)
        );
        let after = scene.digest().unwrap();
        scene.undo().unwrap();
        assert_eq!(scene.digest().unwrap(), before["digest"]);
        scene.redo().unwrap();
        assert_eq!(scene.digest().unwrap(), after);
    }

    #[test]
    fn failed_boolean_save_and_invalid_settings_keep_correctable_drafts() {
        let mut scene = fixture();
        let source = add(&mut scene);
        let mut drafts = BooleanAddDraft::default();
        let mut edited = source.clone();
        edited.enabled = false;
        drafts.stage(&scene, ObjectId(1), &source, edited);
        let directory = tempfile::tempdir().unwrap();
        let before = scene.summary().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let commands = drafts.pending_commands(&scene).unwrap();
        assert!(crate::session::save_document(
            &mut scene,
            commands,
            &directory.path().join("missing/result.ezee")
        )
        .is_err());
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        assert!(drafts.dirty());
        let mut invalid = source.clone();
        invalid.operand_object_id = ObjectId(1);
        drafts.stage(&scene, ObjectId(1), &source, invalid);
        assert!(drafts.pending_commands(&scene).is_err());
        assert!(drafts.dirty());
        drafts.stage(&scene, ObjectId(1), &source, source.clone());
        assert!(!drafts.dirty());
        assert_eq!(scene.summary().unwrap(), before);
    }

    #[test]
    fn boolean_settings_reject_stale_source_frame_removed_modifier_and_changed_ids() {
        let mut scene = fixture();
        let source = add(&mut scene);
        let mut edited = source.clone();
        edited.show_viewport = false;
        let mut drafts = BooleanAddDraft::default();
        drafts.stage(&scene, ObjectId(1), &source, edited.clone());
        for cause in ["project", "revision", "frame", "removed", "source"] {
            let mut changed = scene.clone();
            match cause {
                "project" => changed.project_id = uuid::Uuid::new_v4(),
                "revision" => changed.revision += 1,
                "frame" => changed.current_frame += 1.0,
                "removed" => {
                    changed
                        .execute(Command::RemoveModifier {
                            object_id: ObjectId(1),
                            modifier_id: source.id,
                        })
                        .unwrap();
                }
                "source" => {
                    let mut replacement = source.clone();
                    replacement.enabled = false;
                    changed
                        .execute(Command::SetModifier {
                            object_id: ObjectId(1),
                            modifier: Modifier::Boolean(replacement),
                        })
                        .unwrap();
                }
                _ => unreachable!(),
            }
            assert!(drafts.pending_commands(&changed).is_err(), "{cause}");
        }
        edited.id = ModifierId(999);
        drafts.stage(&scene, ObjectId(1), &source, edited);
        assert!(drafts.pending_commands(&scene).is_err());
    }

    #[test]
    fn add_target_changes_reset_explicit_reference_and_material_choice() {
        let scene = fixture();
        let mut draft = BooleanAddDraft {
            open: true,
            ..Default::default()
        };
        draft.ensure_target(&scene, ObjectId(1));
        draft.operand_object_id = Some(ObjectId(2));
        draft.operation = GeneralBooleanResultOperation::Union;
        draft.operand_material_slot = Some(9);
        draft.ensure_target(&scene, ObjectId(2));
        assert_eq!(draft.operand_object_id, None);
        assert_eq!(draft.operand_material_slot, None);
        assert_eq!(draft.operation, GeneralBooleanResultOperation::Difference);
        assert!(draft.open);
        draft.reset();
        assert!(!draft.open && !draft.dirty());
    }
}
