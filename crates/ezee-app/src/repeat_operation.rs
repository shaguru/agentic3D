//! Session-only modeling repeat. Recipes retain parameters, never source IDs.
use crate::{
    interaction::SelectionMode,
    operation_panel::{OperationKind, OperationParameters},
};
use ezee_core::{Command, CommandOrigin, CommandResult, Scene};

#[derive(Clone, Debug, PartialEq)]
struct Recipe {
    project: uuid::Uuid,
    operation: OperationKind,
    parameters: OperationParameters,
}

#[derive(Default)]
pub(crate) struct RepeatOperation {
    last: Option<Recipe>,
}

pub(crate) struct PreparedRepeat {
    project: uuid::Uuid,
    revision: u64,
    mode: SelectionMode,
    pub operation: OperationKind,
    pub parameters: OperationParameters,
    pub command: Command,
}

pub(crate) struct RepeatOutcome {
    pub operation: OperationKind,
    pub parameters: OperationParameters,
    pub name: &'static str,
    pub results: Vec<CommandResult>,
    pub mode: SelectionMode,
}

impl RepeatOperation {
    pub fn clear(&mut self) {
        self.last = None;
    }

    /// Call only after the native operation has committed successfully, either
    /// through Apply or an atomic Save. Unsupported operations retain the
    /// previous recipe in this project; a different project invalidates it.
    pub fn record(
        &mut self,
        scene: &Scene,
        operation: OperationKind,
        parameters: &OperationParameters,
    ) -> bool {
        self.reconcile(scene);
        let Some(parameters) = repeat_parameters(operation, parameters) else {
            return false;
        };
        self.last = Some(Recipe {
            project: scene.project_id,
            operation,
            parameters,
        });
        true
    }

    pub fn last_operation(&self, scene: &Scene) -> Option<OperationKind> {
        self.last
            .as_ref()
            .filter(|last| last.project == scene.project_id)
            .map(|last| last.operation)
    }

    pub fn reconcile(&mut self, scene: &Scene) {
        if self
            .last
            .as_ref()
            .is_some_and(|last| last.project != scene.project_id)
        {
            self.clear();
        }
    }

    /// `blocked` covers pending drafts, document dialogs, and active pointer
    /// gestures. Preparation never changes the document or consumes a recipe.
    pub fn prepare(
        &mut self,
        scene: &Scene,
        mode: SelectionMode,
        blocked: bool,
    ) -> Result<PreparedRepeat, String> {
        self.reconcile(scene);
        if blocked {
            return Err("Finish or cancel pending edits, dialogs and pointer gestures before repeating an operation.".into());
        }
        let last = self
            .last
            .as_ref()
            .ok_or("No repeatable modeling operation in this project yet.")?;
        let command = last
            .parameters
            .command(last.operation, mode, scene.selection())?;
        Ok(PreparedRepeat {
            project: scene.project_id,
            revision: scene.revision,
            mode,
            operation: last.operation,
            parameters: last.parameters.clone(),
            command,
        })
    }
}

impl PreparedRepeat {
    /// The shared command transaction validates all geometry before publishing.
    /// Captured project/revision prevents preparing against one selection and
    /// committing after another command changed that source.
    pub fn commit(self, scene: &mut Scene) -> Result<RepeatOutcome, String> {
        let name = self.command.name();
        let execution = scene
            .execute_batch_from(
                self.project,
                self.revision,
                vec![self.command],
                false,
                CommandOrigin::new("native", "ui.repeat_last"),
            )
            .map_err(|error| error.to_string())?;
        Ok(RepeatOutcome {
            operation: self.operation,
            parameters: self.parameters,
            name,
            results: execution.results,
            mode: mode_after(self.operation, self.mode),
        })
    }
}

/// Match the ordinary native Apply mode transition. Component lineage itself
/// comes from the shared command, including a new Extrude/Inset cap selection.
pub(crate) fn mode_after(operation: OperationKind, current: SelectionMode) -> SelectionMode {
    match operation {
        OperationKind::Bevel
        | OperationKind::BevelAll
        | OperationKind::Dissolve
        | OperationKind::Bridge
        | OperationKind::ConnectBoundaryEdges
        | OperationKind::FillHoles
        | OperationKind::Triangulate
        | OperationKind::Quadrangulate => SelectionMode::Face,
        _ => current,
    }
}

/// A deliberately explicit allowlist: no Knife points, object lists, source
/// topology masks, placement seeds, transform-bake flags, or arbitrary command
/// snapshots can escape into a repeat recipe.
fn repeat_parameters(
    operation: OperationKind,
    source: &OperationParameters,
) -> Option<OperationParameters> {
    let mut result = OperationParameters::default();
    match operation {
        OperationKind::FillHoles => {
            result.fill_triangulate = source.fill_triangulate;
            result.fill_material_slot = source.fill_material_slot;
        }
        OperationKind::Extrude => {
            result.extrude = source.extrude;
            result.extrude_individual = source.extrude_individual;
            result.extrude_use_direction = source.extrude_use_direction;
            result.extrude_direction = source.extrude_direction;
        }
        OperationKind::Inset => {
            result.inset = source.inset;
            result.inset_percentage = source.inset_percentage;
            result.inset_individual = source.inset_individual;
        }
        OperationKind::LoopCut => {
            result.loop_position = source.loop_position;
            result.loop_count = source.loop_count;
            result.loop_slide = source.loop_slide;
            result.loop_use_offset = source.loop_use_offset;
            result.loop_offset = source.loop_offset;
        }
        OperationKind::EdgeSlide => result.edge_slide_factor = source.edge_slide_factor,
        OperationKind::Bevel | OperationKind::BevelAll => {
            result.bevel_width = source.bevel_width;
            result.bevel_segments = source.bevel_segments;
            result.bevel_profile = source.bevel_profile;
            result.bevel_profile_curve = source.bevel_profile_curve.clone();
            result.bevel_miter = source.bevel_miter;
            result.bevel_clamp_overlap = source.bevel_clamp_overlap;
            result.bevel_boundary_mode = source.bevel_boundary_mode;
        }
        OperationKind::Bridge => {
            result.bridge_spans = source.bridge_spans;
            result.bridge_twist = source.bridge_twist;
            result.bridge_taper = source.bridge_taper;
        }
        OperationKind::RollBoundaryEdge => {
            result.rim_radius = source.rim_radius;
            result.rim_segments = source.rim_segments;
            result.rim_side = source.rim_side;
        }
        OperationKind::ConnectEdges => {
            result.connect_segments = source.connect_segments;
            result.connect_slide = source.connect_slide;
        }
        OperationKind::Weld => result.weld_distance = source.weld_distance,
        OperationKind::Triangulate
        | OperationKind::Quadrangulate
        | OperationKind::Dissolve
        | OperationKind::ConnectBoundaryEdges => {}
        OperationKind::Knife
        | OperationKind::Detach
        | OperationKind::Attach
        | OperationKind::BooleanUnionDisjoint
        | OperationKind::BooleanBoxUnion
        | OperationKind::BooleanBoxIntersection
        | OperationKind::BooleanBoxDifference
        | OperationKind::FreezeTransforms
        | OperationKind::ResetTransforms => return None,
    }
    Some(result)
}

/// Standalone native lifecycle fixture. Production Apply/Save hook acceptance
/// belongs to the app shell; this helper exercises the exact recipe controller.
#[cfg(test)]
pub(crate) fn smoke_repeat_last() -> ezee_core::Result<Scene> {
    use ezee_core::{ComponentId, ObjectId};
    let failure = |message: String| ezee_core::EzeeError::InvalidArgument(message);
    let mut scene = Scene::default();
    scene.execute(Command::CreateCube {
        name: "Repeat Extrude fixture".into(),
        size: 2.0,
    })?;
    scene.execute(Command::SelectFaces {
        object_id: ObjectId(1),
        face_ids: vec![ComponentId(10)],
    })?;
    let parameters = OperationParameters {
        extrude: 0.35,
        ..Default::default()
    };
    let first = parameters
        .command(
            OperationKind::Extrude,
            SelectionMode::Face,
            scene.selection(),
        )
        .map_err(failure)?;
    scene.execute(first)?;
    let mut repeat = RepeatOperation::default();
    if !repeat.record(&scene, OperationKind::Extrude, &parameters) {
        return Err(failure(
            "repeat smoke: successful Extrude was not recorded".into(),
        ));
    }
    for _ in 0..2 {
        let before = scene.summary()?;
        let journal = serde_json::to_value(scene.command_log_file()?)?;
        let history = scene.undo_labels().len();
        if repeat.prepare(&scene, SelectionMode::Face, true).is_ok() {
            return Err(failure("repeat smoke: draft blocker was ignored".into()));
        }
        let prepared = repeat
            .prepare(&scene, SelectionMode::Face, false)
            .map_err(failure)?;
        let candidate = scene.preview_commands(vec![prepared.command.clone()])?;
        if scene.summary()? != before
            || serde_json::to_value(scene.command_log_file()?)? != journal
            || scene.undo_labels().len() != history
        {
            return Err(failure(
                "repeat smoke: preparation or preview changed the source".into(),
            ));
        }
        let expected = candidate.digest()?;
        let outcome = prepared.commit(&mut scene).map_err(failure)?;
        if outcome.mode != SelectionMode::Face
            || scene.digest()? != expected
            || scene.revision != before["revision"].as_u64().unwrap() + 1
            || scene.undo_labels().len() != history + 1
        {
            return Err(failure(
                "repeat smoke: repeated command differed from candidate/history".into(),
            ));
        }
        repeat.record(&scene, outcome.operation, &outcome.parameters);
        scene.undo()?;
        if scene.digest()? != before["digest"] {
            return Err(failure("repeat smoke: Undo was not one step".into()));
        }
        scene.redo()?;
        if scene.digest()? != expected {
            return Err(failure("repeat smoke: Redo changed the result".into()));
        }
    }
    Ok(scene)
}

impl crate::EzeeApp {
    /// Exercise production Apply, action dispatch, Save publication and the
    /// native draft/dialog gates. No physical OS input injection is claimed.
    pub(crate) fn smoke_repeat_last_native(
        &mut self,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        use crate::{keymap::Action, session::PendingAction};
        use eframe::egui;
        use ezee_core::{ComponentId, ObjectId};
        let directory = tempfile::tempdir()?;
        let original_profile = self.profile;
        for profile in 0..self.profiles.len() {
            self.cancel_operation();
            self.scene = Scene::default();
            self.repeat_operation.clear();
            self.document_guard.pending = None;
            self.scene.execute(Command::CreateCube {
                name: "Repeat native fixture".into(),
                size: 2.0,
            })?;
            self.scene.execute(Command::SelectFaces {
                object_id: ObjectId(1),
                face_ids: vec![ComponentId(10)],
            })?;
            self.mode = SelectionMode::Face;
            self.profile = profile;
            self.sync_draft();
            self.activate_operation(OperationKind::Extrude);
            self.modeling.extrude = 0.23;
            self.refresh_modeling_preview();
            let expected = self
                .modeling_preview
                .scene
                .as_ref()
                .ok_or("Repeat smoke: missing initial Extrude preview")?
                .digest()?;
            self.apply_operation();
            if self.scene.digest()? != expected
                || self.repeat_operation.last_operation(&self.scene) != Some(OperationKind::Extrude)
                || self.has_pending_drafts()
            {
                return Err(
                    "Repeat smoke: successful production Apply did not capture Extrude".into(),
                );
            }
            let before = self.scene.summary()?;
            let journal = serde_json::to_value(self.scene.command_log_file()?)?;
            let history = self.scene.undo_labels().len();
            let prepared = self
                .repeat_operation
                .prepare(&self.scene, self.mode, false)?;
            let expected = self
                .scene
                .preview_commands(vec![prepared.command])?
                .digest()?;
            if self.scene.summary()? != before
                || serde_json::to_value(self.scene.command_log_file()?)? != journal
            {
                return Err("Repeat smoke: preparation changed the source".into());
            }
            let ctx = egui::Context::default();
            let modifiers = egui::Modifiers {
                shift: true,
                ..egui::Modifiers::NONE
            };
            let mut resolved = None;
            let _ = ctx.run(
                egui::RawInput {
                    modifiers,
                    events: vec![egui::Event::Key {
                        key: egui::Key::R,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers,
                    }],
                    ..Default::default()
                },
                |ctx| {
                    resolved = ctx.input(|input| self.profiles[profile].action(input, true));
                },
            );
            if resolved != Some(Action::RepeatLast) {
                return Err("Repeat smoke: Shift+R did not resolve".into());
            }
            self.action(resolved.unwrap());
            if self.scene.digest()? != expected
                || self.scene.undo_labels().len() != history + 1
                || self.scene.revision != before["revision"].as_u64().unwrap() + 1
                || self.mode != SelectionMode::Face
            {
                return Err(format!(
                    "Repeat smoke: production action differed from candidate: {}",
                    self.status
                )
                .into());
            }
            self.action(Action::Undo);
            if self.scene.digest()? != before["digest"] {
                return Err("Repeat smoke: native Undo was not one step".into());
            }
            self.action(Action::Redo);
            if self.scene.digest()? != expected {
                return Err("Repeat smoke: native Redo changed the result".into());
            }
            // Every failed/blocked action must retain the saved recipe and all
            // source history, including an unrelated Undo/Redo branch.
            for blocked in [
                "draft",
                "document",
                "import",
                "primitive",
                "recovery",
                "selection",
            ] {
                let old_recipe = self.repeat_operation.last.clone();
                let before = self.scene.summary()?;
                let journal = serde_json::to_value(self.scene.command_log_file()?)?;
                match blocked {
                    "draft" => {
                        self.components.transform.translation = [0.13, 0.0, 0.0];
                        self.refresh_component_preview();
                    }
                    "document" => self.document_guard.pending = Some(PendingAction::Close),
                    "import" => self.import_panel.open = true,
                    "primitive" => self.primitives.open = true,
                    "recovery" => self.recovery_dialog = true,
                    "selection" => {
                        self.selection_rect = Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(20.0, 20.0),
                        ))
                    }
                    _ => unreachable!(),
                }
                self.action(Action::RepeatLast);
                if self.scene.summary()? != before
                    || serde_json::to_value(self.scene.command_log_file()?)? != journal
                    || self.repeat_operation.last != old_recipe
                {
                    return Err(format!(
                        "Repeat smoke: {blocked} blocker changed source/history/recipe"
                    )
                    .into());
                }
                if blocked == "draft" && self.components.transform.translation != [0.13, 0.0, 0.0] {
                    return Err("Repeat smoke: blocked action consumed component draft".into());
                }
                self.document_guard.pending = None;
                self.import_panel.open = false;
                self.primitives.open = false;
                self.recovery_dialog = false;
                self.selection_rect = None;
                self.sync_draft();
            }
            let old_recipe = self.repeat_operation.last.clone();
            let before = self.scene.summary()?;
            let journal = serde_json::to_value(self.scene.command_log_file()?)?;
            self.activate_operation(OperationKind::Inset);
            self.modeling.inset = 100.0;
            self.refresh_modeling_preview();
            self.apply_operation();
            if self.scene.summary()? != before
                || serde_json::to_value(self.scene.command_log_file()?)? != journal
                || self.repeat_operation.last != old_recipe
                || self.operation_error.is_none()
            {
                return Err(
                    "Repeat smoke: failed production Apply replaced the recipe or source".into(),
                );
            }
            self.cancel_operation();
            self.activate_operation(OperationKind::Inset);
            self.modeling.inset = 0.08;
            self.refresh_modeling_preview();
            let expected = self
                .modeling_preview
                .scene
                .as_ref()
                .ok_or("Repeat smoke: missing Inset Save candidate")?
                .digest()?;
            let old_recipe = self.repeat_operation.last.clone();
            let before = self.scene.summary()?;
            let journal = serde_json::to_value(self.scene.command_log_file()?)?;
            // A pending modeling operation is itself a repeat blocker.
            self.action(Action::RepeatLast);
            if self.scene.summary()? != before
                || self.operation != Some(OperationKind::Inset)
                || self.modeling.inset != 0.08
                || self.repeat_operation.last != old_recipe
            {
                return Err("Repeat smoke: repeat consumed a pending modeling draft".into());
            }
            if self.save_to(directory.path().join("missing/repeat.ezee"))
                || self.scene.summary()? != before
                || serde_json::to_value(self.scene.command_log_file()?)? != journal
                || self.repeat_operation.last != old_recipe
                || self.operation != Some(OperationKind::Inset)
            {
                return Err(
                    "Repeat smoke: failed production Save replaced the recipe or draft".into(),
                );
            }
            let path = directory.path().join(format!("repeat-{profile}.ezee"));
            if !self.save_to(path.clone())
                || self.scene.digest()? != expected
                || Scene::open(path)?.digest()? != expected
                || self.repeat_operation.last_operation(&self.scene) != Some(OperationKind::Inset)
            {
                return Err(
                    "Repeat smoke: successful production Save did not capture Inset".into(),
                );
            }
            self.action(Action::RepeatLast);
            if !self.status.starts_with("Repeated mesh.inset") || self.has_pending_drafts() {
                return Err(format!(
                    "Repeat smoke: saved Inset could not repeat: {}",
                    self.status
                )
                .into());
            }
            let valid_scene = self.scene.clone();
            self.scene = Scene::default();
            self.sync_draft();
            let before = self.scene.summary()?;
            self.action(Action::RepeatLast);
            if self.repeat_operation.last.is_some() || self.scene.summary()? != before {
                return Err("Repeat smoke: fresh project retained the old recipe".into());
            }
            self.scene = valid_scene;
            self.sync_draft();
            self.repeat_operation.record(
                &self.scene,
                OperationKind::Inset,
                &OperationParameters {
                    inset: 0.08,
                    ..Default::default()
                },
            );
        }
        self.profile = original_profile;
        self.document_path = None;
        self.path = "untitled.ezee".into();
        self.frame_all();
        self.status = format!("Repeat last operation: Apply/Save capture, Shift+R, current cap, blockers, failed Save, project identity and one-step history verified across {} profiles", self.profiles.len());
        eprintln!("{}", self.status);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ezee_core::{ComponentId as Id, EdgeRef, ObjectId};

    fn selected_cube() -> Scene {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Repeat fixture".into(),
                size: 2.0,
            })
            .unwrap();
        scene
            .execute(Command::SelectFaces {
                object_id: ObjectId(1),
                face_ids: vec![Id(10)],
            })
            .unwrap();
        scene
    }

    fn apply_and_record(
        repeat: &mut RepeatOperation,
        scene: &mut Scene,
        operation: OperationKind,
        parameters: &OperationParameters,
        mode: SelectionMode,
    ) -> Result<(), String> {
        let command = parameters.command(operation, mode, scene.selection())?;
        scene
            .execute_batch_from(
                scene.project_id,
                scene.revision,
                vec![command],
                false,
                CommandOrigin::new("native", "test.apply"),
            )
            .map_err(|error| error.to_string())?;
        repeat.record(scene, operation, parameters);
        Ok(())
    }

    fn journal(scene: &Scene) -> serde_json::Value {
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap()
    }

    #[test]
    fn repeat_has_no_recipe_until_successful_apply_and_ignores_failed_capture() {
        let mut repeat = RepeatOperation::default();
        let mut scene = selected_cube();
        assert!(repeat.prepare(&scene, SelectionMode::Face, false).is_err());
        let good = OperationParameters {
            inset: 0.12,
            ..Default::default()
        };
        apply_and_record(
            &mut repeat,
            &mut scene,
            OperationKind::Inset,
            &good,
            SelectionMode::Face,
        )
        .unwrap();
        let stored = repeat.last.clone();
        let before = scene.summary().unwrap();
        let before_journal = journal(&scene);
        let invalid = OperationParameters {
            inset: 100.0,
            ..Default::default()
        };
        assert!(apply_and_record(
            &mut repeat,
            &mut scene,
            OperationKind::Inset,
            &invalid,
            SelectionMode::Face
        )
        .is_err());
        assert_eq!(repeat.last, stored);
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(journal(&scene), before_journal);
        assert_eq!(
            repeat
                .prepare(&scene, SelectionMode::Face, false)
                .unwrap()
                .parameters
                .inset,
            0.12
        );
    }

    #[test]
    fn repeat_extrude_and_inset_follow_current_cap_lineage_with_one_history_step() {
        for operation in [OperationKind::Extrude, OperationKind::Inset] {
            let mut scene = selected_cube();
            let initial_faces = scene.selection().faces.clone();
            let parameters = OperationParameters {
                extrude: 0.31,
                inset: 0.08,
                ..Default::default()
            };
            let mut repeat = RepeatOperation::default();
            apply_and_record(
                &mut repeat,
                &mut scene,
                operation,
                &parameters,
                SelectionMode::Face,
            )
            .unwrap();
            assert_ne!(scene.selection().faces, initial_faces);
            for _ in 0..2 {
                let before = scene.summary().unwrap();
                let before_journal = journal(&scene);
                let before_history = scene.undo_labels().len();
                let current_faces = scene.selection().faces.clone();
                let prepared = repeat.prepare(&scene, SelectionMode::Face, false).unwrap();
                let expected_command = parameters
                    .command(operation, SelectionMode::Face, scene.selection())
                    .unwrap();
                assert_eq!(
                    serde_json::to_value(&prepared.command).unwrap(),
                    serde_json::to_value(expected_command).unwrap()
                );
                let candidate = scene
                    .preview_commands(vec![prepared.command.clone()])
                    .unwrap();
                assert_eq!(scene.summary().unwrap(), before);
                assert_eq!(journal(&scene), before_journal);
                let outcome = prepared.commit(&mut scene).unwrap();
                assert_eq!(outcome.mode, SelectionMode::Face);
                assert!(!outcome.results.is_empty());
                assert_eq!(scene.digest().unwrap(), candidate.digest().unwrap());
                assert_eq!(scene.selection(), candidate.selection());
                assert_ne!(scene.selection().faces, current_faces);
                assert_eq!(scene.revision, before["revision"].as_u64().unwrap() + 1);
                assert_eq!(scene.undo_labels().len(), before_history + 1);
                assert_eq!(scene.undo_label(), Some(outcome.name));
                let last = scene.command_log_file().unwrap().entries.pop().unwrap();
                assert_eq!(last.origin.client, "native");
                assert_eq!(last.origin.action, "ui.repeat_last");
                let after = scene.digest().unwrap();
                scene.undo().unwrap();
                assert_eq!(scene.digest().unwrap(), before["digest"]);
                scene.redo().unwrap();
                assert_eq!(scene.digest().unwrap(), after);
            }
        }
    }

    #[test]
    fn repeat_uses_a_new_active_object_and_the_current_selected_faces() {
        let mut scene = selected_cube();
        let mut repeat = RepeatOperation::default();
        let parameters = OperationParameters {
            extrude: 0.27,
            ..Default::default()
        };
        apply_and_record(
            &mut repeat,
            &mut scene,
            OperationKind::Extrude,
            &parameters,
            SelectionMode::Face,
        )
        .unwrap();
        let untouched = scene.object(ObjectId(1)).unwrap().clone();
        scene
            .execute(Command::CreateCube {
                name: "New current target".into(),
                size: 2.0,
            })
            .unwrap();
        let face = scene.object(ObjectId(2)).unwrap().mesh.faces[1].id;
        scene
            .execute(Command::SelectFaces {
                object_id: ObjectId(2),
                face_ids: vec![face],
            })
            .unwrap();
        let prepared = repeat.prepare(&scene, SelectionMode::Face, false).unwrap();
        match &prepared.command {
            Command::Extrude {
                object_id,
                face_ids,
                distance,
            } => {
                assert_eq!(*object_id, ObjectId(2));
                assert_eq!(*face_ids, vec![face]);
                assert_eq!(*distance, 0.27);
            }
            _ => panic!("unexpected repeat command"),
        }
        prepared.commit(&mut scene).unwrap();
        assert_eq!(scene.object(ObjectId(1)).unwrap(), &untouched);
        assert_eq!(scene.selection().active_object, Some(ObjectId(2)));
    }

    #[test]
    fn repeat_allowlist_preserves_only_relevant_parameters_and_rebinds_all_masks() {
        let scene = selected_cube();
        let selection = ezee_core::Selection {
            active_object: Some(ObjectId(91)),
            vertices: vec![Id(101), Id(102), Id(103)],
            edges: vec![
                EdgeRef::new(Id(101), Id(102)).unwrap(),
                EdgeRef::new(Id(103), Id(104)).unwrap(),
            ],
            faces: vec![Id(201), Id(202)],
        };
        let source = OperationParameters {
            fill_triangulate: true,
            fill_material_slot: Some(2),
            extrude: -0.23,
            extrude_individual: true,
            extrude_use_direction: true,
            extrude_direction: [1.0, 2.0, 3.0],
            inset: 0.14,
            inset_percentage: true,
            inset_individual: false,
            loop_position: 0.37,
            loop_count: 3,
            loop_slide: 0.2,
            loop_use_offset: true,
            loop_offset: 0.07,
            edge_slide_factor: -0.18,
            rim_radius: 0.23,
            rim_segments: 3,
            rim_side: ezee_core::RolledRimSide::AgainstNormal,
            bevel_width: 0.07,
            bevel_segments: 2,
            bevel_profile: 0.3,
            bevel_miter: ezee_core::MiterMode::Patch,
            bevel_clamp_overlap: true,
            bevel_profile_curve: Some(vec![[0.0, 0.0], [0.5, 0.3], [1.0, 1.0]]),
            bridge_spans: 3,
            bridge_twist: 1,
            bridge_taper: 0.8,
            connect_segments: 2,
            connect_slide: -0.2,
            weld_distance: 0.02,
            attach_target: Some(ObjectId(501)),
            attach_sources: vec![ObjectId(502)],
            boolean_target: Some(ObjectId(503)),
            boolean_operand: Some(ObjectId(504)),
            knife_cuts: vec![ezee_core::KnifeCut {
                face_id: Id(999),
                start: ezee_core::KnifePoint::Vertex { vertex_id: Id(997) },
                end: ezee_core::KnifePoint::Vertex { vertex_id: Id(998) },
            }],
            detach_name: "Stale name".into(),
            detach_copy: true,
            freeze_bake_animation: true,
            reset_clear_animation: true,
            ..Default::default()
        };
        for (operation, mode, edge_count) in [
            (OperationKind::FillHoles, SelectionMode::Edge, 4),
            (OperationKind::Triangulate, SelectionMode::Face, 2),
            (OperationKind::Quadrangulate, SelectionMode::Face, 2),
            (OperationKind::Extrude, SelectionMode::Face, 2),
            (OperationKind::Inset, SelectionMode::Face, 2),
            (OperationKind::LoopCut, SelectionMode::Edge, 1),
            (OperationKind::EdgeSlide, SelectionMode::Edge, 2),
            (OperationKind::Bevel, SelectionMode::Edge, 2),
            (OperationKind::Bevel, SelectionMode::Vertex, 2),
            (OperationKind::BevelAll, SelectionMode::Object, 2),
            (OperationKind::Dissolve, SelectionMode::Edge, 2),
            (OperationKind::Dissolve, SelectionMode::Vertex, 2),
            (OperationKind::Bridge, SelectionMode::Edge, 8),
            (OperationKind::ConnectEdges, SelectionMode::Edge, 2),
            (OperationKind::ConnectBoundaryEdges, SelectionMode::Edge, 2),
            (OperationKind::RollBoundaryEdge, SelectionMode::Edge, 1),
            (OperationKind::Weld, SelectionMode::Vertex, 2),
        ] {
            let mut current = selection.clone();
            current.edges = (0..edge_count)
                .map(|index| EdgeRef::new(Id(index + 101), Id(index + 102)).unwrap())
                .collect();
            let mut repeat = RepeatOperation::default();
            assert!(repeat.record(&scene, operation, &source));
            let captured = &repeat.last.as_ref().unwrap().parameters;
            assert!(captured.knife_cuts.is_empty());
            assert!(captured.attach_target.is_none() && captured.attach_sources.is_empty());
            assert!(captured.boolean_target.is_none() && captured.boolean_operand.is_none());
            assert!(!captured.freeze_bake_animation && !captured.reset_clear_animation);
            assert_eq!(
                captured.detach_name,
                OperationParameters::default().detach_name
            );
            let expected = source.command(operation, mode, &current).unwrap();
            let actual = captured.command(operation, mode, &current).unwrap();
            assert_eq!(
                serde_json::to_value(actual).unwrap(),
                serde_json::to_value(expected).unwrap(),
                "{operation:?} {mode:?}"
            );
        }
    }

    #[test]
    fn repeat_unsupported_operations_retain_the_previous_recipe_and_project_change_invalidates_it()
    {
        let mut scene = selected_cube();
        let mut repeat = RepeatOperation::default();
        let parameters = OperationParameters::default();
        assert!(repeat.record(&scene, OperationKind::Extrude, &parameters));
        let previous = repeat.last.clone();
        for unsupported in [
            OperationKind::Knife,
            OperationKind::Detach,
            OperationKind::Attach,
            OperationKind::BooleanUnionDisjoint,
            OperationKind::BooleanBoxUnion,
            OperationKind::BooleanBoxIntersection,
            OperationKind::BooleanBoxDifference,
            OperationKind::FreezeTransforms,
            OperationKind::ResetTransforms,
        ] {
            assert!(!repeat.record(&scene, unsupported, &parameters));
            assert_eq!(repeat.last, previous);
        }
        let original = scene.clone();
        scene.project_id = uuid::Uuid::new_v4();
        assert_eq!(repeat.last_operation(&scene), None);
        assert!(repeat.prepare(&scene, SelectionMode::Face, true).is_err());
        assert!(
            repeat.last.is_none(),
            "even a blocked invocation reconciles project identity"
        );
        assert!(
            repeat
                .prepare(&original, SelectionMode::Face, false)
                .is_err(),
            "returning to the old project must not resurrect its invalidated session recipe"
        );
        repeat.record(&scene, OperationKind::Inset, &parameters);
        repeat.clear();
        assert!(repeat.last.is_none());
    }

    #[test]
    fn repeat_blocked_invalid_selection_and_geometry_failure_preserve_source_redo_and_recipe() {
        let mut scene = selected_cube();
        let mut repeat = RepeatOperation::default();
        let parameters = OperationParameters {
            inset: 0.2,
            ..Default::default()
        };
        apply_and_record(
            &mut repeat,
            &mut scene,
            OperationKind::Inset,
            &parameters,
            SelectionMode::Face,
        )
        .unwrap();
        scene
            .execute(Command::CreatePlane {
                name: "Too narrow for prior inset".into(),
                width: 0.1,
                length: 0.1,
                segments_x: 1,
                segments_y: 1,
            })
            .unwrap();
        let face = scene.object(ObjectId(2)).unwrap().mesh.faces[0].id;
        scene
            .execute(Command::SelectFaces {
                object_id: ObjectId(2),
                face_ids: vec![face],
            })
            .unwrap();
        scene
            .execute(Command::Rename {
                object_id: ObjectId(2),
                name: "Temporary rename".into(),
            })
            .unwrap();
        scene.undo().unwrap();
        let stored = repeat.last.clone();
        let before = scene.summary().unwrap();
        let before_journal = journal(&scene);
        let redo = scene.redo_labels().map(str::to_owned).collect::<Vec<_>>();
        assert!(!redo.is_empty());
        assert!(repeat.prepare(&scene, SelectionMode::Face, true).is_err());
        assert!(repeat
            .prepare(&scene, SelectionMode::Object, false)
            .is_err());
        assert!(repeat
            .prepare(&scene, SelectionMode::Face, false)
            .unwrap()
            .commit(&mut scene)
            .is_err());
        assert_eq!(repeat.last, stored);
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(journal(&scene), before_journal);
        assert_eq!(
            scene.redo_labels().collect::<Vec<_>>(),
            redo.iter().map(String::as_str).collect::<Vec<_>>()
        );
    }

    #[test]
    fn repeat_prepared_command_rejects_stale_revision_or_project_without_mutation() {
        for stale_project in [false, true] {
            let mut scene = selected_cube();
            let mut repeat = RepeatOperation::default();
            repeat.record(
                &scene,
                OperationKind::Extrude,
                &OperationParameters::default(),
            );
            let prepared = repeat.prepare(&scene, SelectionMode::Face, false).unwrap();
            if stale_project {
                scene.project_id = uuid::Uuid::new_v4();
            } else {
                scene
                    .execute(Command::SelectFaces {
                        object_id: ObjectId(1),
                        face_ids: vec![Id(11)],
                    })
                    .unwrap();
            }
            let before = scene.summary().unwrap();
            let before_journal = journal(&scene);
            assert!(prepared.commit(&mut scene).is_err());
            assert_eq!(scene.summary().unwrap(), before);
            assert_eq!(journal(&scene), before_journal);
        }
    }

    #[test]
    fn repeat_save_capture_happens_only_after_atomic_save_succeeds() {
        let directory = tempfile::tempdir().unwrap();
        let mut scene = selected_cube();
        let mut repeat = RepeatOperation::default();
        let first = OperationParameters {
            extrude: 0.17,
            ..Default::default()
        };
        apply_and_record(
            &mut repeat,
            &mut scene,
            OperationKind::Extrude,
            &first,
            SelectionMode::Face,
        )
        .unwrap();
        let stored = repeat.last.clone();
        let next = OperationParameters {
            inset: 0.12,
            ..Default::default()
        };
        let command = next
            .command(OperationKind::Inset, SelectionMode::Face, scene.selection())
            .unwrap();
        let before = scene.summary().unwrap();
        let before_journal = journal(&scene);
        let missing = directory.path().join("missing/repeat.ezee");
        if crate::session::save_document(&mut scene, vec![command.clone()], &missing).is_ok() {
            repeat.record(&scene, OperationKind::Inset, &next);
        }
        assert_eq!(repeat.last, stored);
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(journal(&scene), before_journal);
        let path = directory.path().join("repeat.ezee");
        crate::session::save_document(&mut scene, vec![command], &path).unwrap();
        repeat.record(&scene, OperationKind::Inset, &next);
        assert_eq!(repeat.last_operation(&scene), Some(OperationKind::Inset));
        assert_eq!(
            Scene::open(&path).unwrap().digest().unwrap(),
            scene.digest().unwrap()
        );
        let prepared = repeat.prepare(&scene, SelectionMode::Face, false).unwrap();
        assert_eq!(prepared.parameters.inset, 0.12);
        let reopened = Scene::open(&path).unwrap();
        assert!(
            RepeatOperation::default()
                .prepare(&reopened, SelectionMode::Face, false)
                .is_err(),
            "a saved document does not persist native repeat state"
        );
    }

    #[test]
    fn repeat_mode_transition_matches_apply_and_standalone_smoke_is_replayable() {
        for operation in [
            OperationKind::Bevel,
            OperationKind::BevelAll,
            OperationKind::Dissolve,
            OperationKind::Bridge,
            OperationKind::ConnectBoundaryEdges,
            OperationKind::FillHoles,
            OperationKind::Triangulate,
            OperationKind::Quadrangulate,
        ] {
            assert_eq!(
                mode_after(operation, SelectionMode::Edge),
                SelectionMode::Face
            );
        }
        for operation in [
            OperationKind::Extrude,
            OperationKind::Inset,
            OperationKind::LoopCut,
            OperationKind::EdgeSlide,
            OperationKind::ConnectEdges,
            OperationKind::Weld,
        ] {
            assert_eq!(
                mode_after(operation, SelectionMode::Vertex),
                SelectionMode::Vertex
            );
        }
        let scene = smoke_repeat_last().unwrap();
        assert_eq!(
            scene
                .command_log_file()
                .unwrap()
                .replay()
                .unwrap()
                .digest()
                .unwrap(),
            scene.digest().unwrap()
        );
    }
}
