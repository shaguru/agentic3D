//! Native acceptance for the searchable Add Modifier catalog.
//!
//! The catalog is intentionally tested through the editor's real dispatch
//! method.  This keeps the smoke path useful when a modifier's defaults or
//! dedicated draft workflow changes: a direct core command test cannot prove
//! that the human-facing menu reaches the same route.

use crate::{keymap::Action, modifier_catalog, EzeeApp, SelectionMode};
use ezee_core::{Command, EvaluationTarget, Modifier, ObjectId, Scene, Transform};
use serde_json::json;

type SmokeResult<T = ()> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

const CHOICES: [modifier_catalog::ModifierChoice; 9] = [
    modifier_catalog::ModifierChoice::Bevel,
    modifier_catalog::ModifierChoice::Mirror,
    modifier_catalog::ModifierChoice::Array,
    modifier_catalog::ModifierChoice::Solidify,
    modifier_catalog::ModifierChoice::Subdivision,
    modifier_catalog::ModifierChoice::SimpleDeform,
    modifier_catalog::ModifierChoice::Transform,
    modifier_catalog::ModifierChoice::WeightedNormal,
    modifier_catalog::ModifierChoice::Boolean,
];

fn cube_scene(name: &str, size: f32) -> ezee_core::Result<Scene> {
    let mut scene = Scene::default();
    scene.execute(Command::CreateCube {
        name: name.into(),
        size,
    })?;
    Ok(scene)
}

fn modifier_type(modifier: &Modifier) -> &'static str {
    match modifier {
        Modifier::Bevel(_) => "bevel",
        Modifier::Mirror(_) => "mirror",
        Modifier::Array(_) => "array",
        Modifier::Solidify(_) => "solidify",
        Modifier::Subdivision(_) => "subdivision",
        Modifier::SimpleDeform(_) => "simple_deform",
        Modifier::Transform(_) => "transform",
        Modifier::WeightedNormal(_) => "weighted_normal",
        Modifier::Boolean(_) => "boolean",
    }
}

fn signed_volume(mesh: &ezee_core::Mesh) -> ezee_core::Result<f64> {
    let mut total = 0.0;
    for face in &mesh.faces {
        let a = glam::DVec3::from_array(mesh.vertex(face.vertices[0])?.position.map(f64::from));
        for index in 1..face.vertices.len() - 1 {
            let b =
                glam::DVec3::from_array(mesh.vertex(face.vertices[index])?.position.map(f64::from));
            let c = glam::DVec3::from_array(
                mesh.vertex(face.vertices[index + 1])?
                    .position
                    .map(f64::from),
            );
            total += a.dot(b.cross(c)) / 6.0;
        }
    }
    Ok(total)
}

fn default_settings_match(
    modifier: &Modifier,
    settings: &crate::operation_panel::OperationParameters,
) -> bool {
    match modifier {
        Modifier::Bevel(value) => {
            value.width == settings.bevel_width
                && value.segments == settings.bevel_segments
                && value.profile == settings.bevel_profile
                && value.miter == settings.bevel_miter
                && value.clamp_overlap == settings.bevel_clamp_overlap
                && value.profile_curve == settings.bevel_profile_curve
                && value.edge_mask.is_empty()
                && value.vertex_mask.is_empty()
                && value.boundary_mode == ezee_core::BevelBoundaryMode::ClosedOnly
        }
        Modifier::Mirror(value) => {
            value.axis == ezee_core::MirrorAxis::X
                && value.merge
                && !value.clipping
                && !value.bisect
                && value.merge_distance == 0.001
        }
        Modifier::Array(value) => {
            value.count == 2
                && value.offset == [2.0, 0.0, 0.0]
                && value.object_offset == Transform::default()
        }
        Modifier::Solidify(value) => value.thickness == 0.1 && value.offset == 0.0,
        Modifier::Subdivision(value) => value.levels == 1 && value.render_levels == 2,
        Modifier::SimpleDeform(value) => {
            value.mode == ezee_core::SimpleDeformMode::Bend
                && value.axis == ezee_core::SimpleDeformAxis::Z
                && value.angle_degrees == 0.0
                && value.factor == 0.0
                && value.length == 2.0
                && value.origin == [0.0; 3]
                && value.limits.is_none()
                && value.falloff == 0.0
        }
        Modifier::Transform(value) => value.transform == Transform::default(),
        Modifier::WeightedNormal(value) => value.strength == 1.0,
        Modifier::Boolean(_) => false,
    }
}

fn unchanged(
    scene: &Scene,
    summary: &serde_json::Value,
    journal: &serde_json::Value,
    message: &str,
) -> SmokeResult {
    if scene.summary()? != *summary || serde_json::to_value(scene.command_log_file()?)? != *journal
    {
        return Err(message.into());
    }
    Ok(())
}

impl EzeeApp {
    /// Exercise every Add Modifier catalog route through the editor dispatcher.
    /// Boolean is kept as its explicit staged operand workflow; all other
    /// choices are checked for one-step history, replay and persistence.
    pub(crate) fn smoke_modifier_catalog(&mut self) -> SmokeResult {
        let capture = self
            .options
            .smoke
            .clone()
            .ok_or("Modifier catalog smoke requires a --smoke capture path")?;
        let original_profile = self.profile;
        let original_modeling = self.modeling.clone();
        let original_auto_key = self.auto_key;
        self.cancel_operation();
        self.auto_key = false;
        let catalog = modifier_catalog::entries();
        if catalog.len() != CHOICES.len()
            || CHOICES
                .iter()
                .any(|choice| !catalog.iter().any(|entry| entry.choice == *choice))
        {
            return Err("Modifier catalog inventory does not cover the nine native routes".into());
        }
        let directory = tempfile::tempdir()?;
        let mut records = Vec::new();
        let mut cases = 0usize;
        let mut boolean_cases = 0usize;

        for profile in 0..self.profiles.len() {
            self.profile = profile;

            // A pending transform draft must block the same route that the
            // native Add Modifier menu uses, without consuming the draft.
            self.scene = cube_scene("Pending draft source", 2.0)?;
            self.mode = SelectionMode::Object;
            self.sync_draft();
            let before = self.scene.summary()?;
            let journal = serde_json::to_value(self.scene.command_log_file()?)?;
            self.draft = Transform {
                translation: [0.25, 0.0, 0.0],
                ..Default::default()
            };
            self.draft_dirty = true;
            let draft_before = self.draft.clone();
            self.add_modifier_choice(ObjectId(1), modifier_catalog::ModifierChoice::Mirror);
            unchanged(
                &self.scene,
                &before,
                &journal,
                "Add Modifier route consumed a pending transform draft",
            )?;
            if !self.draft_dirty || self.draft != draft_before {
                return Err(
                    "Add Modifier route did not preserve the pending transform draft".into(),
                );
            }
            records.push(json!({
                "profile": self.profiles[profile].name,
                "phase": "pending_draft_blocked",
                "choice": "mirror",
                "scene_unchanged": true,
                "draft_preserved": true,
            }));
            self.draft_dirty = false;
            self.sync_draft();

            for choice in CHOICES {
                if choice == modifier_catalog::ModifierChoice::Boolean {
                    continue;
                }
                self.scene = cube_scene("Modifier catalog source", 2.0)?;
                self.mode = SelectionMode::Object;
                self.sync_draft();
                self.modeling = crate::operation_panel::OperationParameters::default();
                let base = self.scene.digest()?;
                let source_mesh = self.scene.object(ObjectId(1))?.mesh.clone();
                source_mesh.validate()?;
                let history = self.scene.undo_labels().len();

                // Force the dedicated BevelOptions creation branch and prove
                // its authored UI settings survive the route.
                if choice == modifier_catalog::ModifierChoice::Bevel {
                    self.modeling.bevel_miter = ezee_core::MiterMode::Patch;
                    self.modeling.bevel_clamp_overlap = true;
                }
                self.add_modifier_choice(ObjectId(1), choice);
                let object = self.scene.object(ObjectId(1))?;
                let modifier = object
                    .modifiers
                    .last()
                    .cloned()
                    .ok_or("Add Modifier route did not create a modifier")?;
                if modifier_type(&modifier) != choice.type_id() {
                    return Err(format!(
                        "{} route created {} instead of {}",
                        choice.type_id(),
                        modifier_type(&modifier),
                        choice.type_id()
                    )
                    .into());
                }
                if object.mesh != source_mesh {
                    return Err(format!(
                        "{} catalog route modified its editable source cage",
                        choice.type_id()
                    )
                    .into());
                }
                if !default_settings_match(&modifier, &self.modeling) {
                    return Err(format!(
                        "{} catalog route changed its native defaults",
                        choice.type_id()
                    )
                    .into());
                }
                let expected_command = if choice == modifier_catalog::ModifierChoice::Bevel {
                    "modifier.add_bevel_options"
                } else {
                    choice.command_name()
                };
                if self.status != expected_command {
                    return Err(format!(
                        "{} catalog route used unexpected command {}",
                        choice.type_id(),
                        self.status
                    )
                    .into());
                }
                if choice == modifier_catalog::ModifierChoice::Bevel {
                    let Modifier::Bevel(bevel) = &modifier else {
                        unreachable!()
                    };
                    if bevel.miter != ezee_core::MiterMode::Patch || !bevel.clamp_overlap {
                        return Err(
                            "Bevel catalog route dropped the configured miter/clamp settings"
                                .into(),
                        );
                    }
                }
                let committed = self.scene.digest()?;
                if self.scene.undo_labels().len() != history + 1 {
                    return Err(format!(
                        "{} route did not create one history step",
                        choice.type_id()
                    )
                    .into());
                }
                let path = directory
                    .path()
                    .join(format!("catalog-{profile}-{}.ezee", choice.type_id()));
                if !self.save_to(path.clone())
                    || self.has_pending_drafts()
                    || self.scene.undo_labels().len() != history + 1
                    || Scene::open(&path)?.digest()? != committed
                {
                    return Err(
                        format!("{} route failed save/reopen parity", choice.type_id()).into(),
                    );
                }
                let replay = self.scene.command_log_file()?.replay()?;
                if replay.digest()? != committed {
                    return Err(
                        format!("{} route failed command replay parity", choice.type_id()).into(),
                    );
                }
                self.action(Action::Undo);
                if self.scene.digest()? != base {
                    return Err(format!(
                        "{} route Undo did not restore the source",
                        choice.type_id()
                    )
                    .into());
                }
                self.action(Action::Redo);
                if self.scene.digest()? != committed {
                    return Err(format!(
                        "{} route Redo did not restore the modifier",
                        choice.type_id()
                    )
                    .into());
                }
                let evaluated = self
                    .scene
                    .evaluate_object_at(
                        ObjectId(1),
                        EvaluationTarget::Viewport,
                        self.scene.current_frame,
                    )
                    .map_err(|error| {
                        format!(
                            "Modifier catalog {} profile {} viewport evaluation failed: {error}",
                            choice.type_id(),
                            self.profiles[profile].name
                        )
                    })?;
                // Subdivision may intentionally produce nonplanar quads.
                // Use the evaluated-mesh contract shared by scene.evaluate
                // and the renderer, while keeping the authored source strict.
                evaluated.validate_renderable().map_err(|error| format!(
                    "Modifier catalog {} profile {} evaluated renderable validation failed: {error}",
                    choice.type_id(), self.profiles[profile].name))?;
                self.scene.object(ObjectId(1))?.mesh.validate()?;
                if self.scene.object(ObjectId(1))?.mesh != source_mesh {
                    return Err(format!(
                        "{} evaluation or lifecycle changed its source cage",
                        choice.type_id()
                    )
                    .into());
                }
                if evaluated.faces.is_empty() {
                    return Err(
                        format!("{} route evaluated to an empty mesh", choice.type_id()).into(),
                    );
                }
                records.push(json!({
                    "profile": self.profiles[profile].name,
                    "phase": "committed",
                    "choice": choice.type_id(),
                    "command": expected_command,
                    "modifier_type": modifier_type(&modifier),
                    "one_step_history": true,
                    "native_defaults": true,
                    "source_cage_unchanged_and_editable": true,
                    "renderable_validation": true,
                    "undo_redo": true,
                    "save_reopen": true,
                    "journal_replay": true,
                    "evaluated_faces": evaluated.faces.len(),
                    "bevel_options_route": choice == modifier_catalog::ModifierChoice::Bevel,
                }));
                cases += 1;
            }

            // Boolean has an explicit panel because it cannot be safely added
            // without an operand. Opening that panel must remain disposable.
            self.scene = cube_scene("Boolean target", 2.0)?;
            self.mode = SelectionMode::Object;
            self.sync_draft();
            let before_open = self.scene.summary()?;
            let journal_open = serde_json::to_value(self.scene.command_log_file()?)?;
            self.add_modifier_choice(ObjectId(1), modifier_catalog::ModifierChoice::Boolean);
            if !self.boolean_add.open || self.boolean_add.dirty() {
                return Err("Boolean catalog route did not open a clean operand draft".into());
            }
            unchanged(
                &self.scene,
                &before_open,
                &journal_open,
                "Opening Boolean Add Modifier changed the scene/history",
            )?;
            self.scene.execute(Command::CreateCube {
                name: "Boolean overlapping operand".into(),
                size: 2.0,
            })?;
            self.scene.execute(Command::Transform {
                object_id: ObjectId(2),
                transform: Transform {
                    translation: [0.25, 0.375, 0.5],
                    ..Default::default()
                },
            })?;
            self.boolean_add.operand_object_id = Some(ObjectId(2));
            self.boolean_add.operation = ezee_core::GeneralBooleanResultOperation::Difference;
            let add = self.boolean_add.add_command(&self.scene, ObjectId(1))?;
            let before_boolean = self.scene.digest()?;
            let boolean_history = self.scene.undo_labels().len();
            self.execute(add);
            let boolean_committed = self.scene.digest()?;
            if self.scene.undo_labels().len() != boolean_history + 1 {
                return Err("Boolean catalog commit did not create one history step".into());
            }
            let result = self.scene.evaluate_object_at(
                ObjectId(1),
                EvaluationTarget::Viewport,
                self.scene.current_frame,
            )?;
            let result_volume = signed_volume(&result)?;
            let expected_volume = 8.0 - 1.75 * 1.625 * 1.5;
            if result.validate()?.boundary_edges != 0
                || result.faces.is_empty()
                || (result_volume - expected_volume).abs() > 2.0e-6
            {
                return Err(
                    "Boolean catalog route did not evaluate a closed overlapping-cube result"
                        .into(),
                );
            }
            self.action(Action::Undo);
            if self.scene.digest()? != before_boolean {
                return Err(
                    "Boolean catalog Undo did not restore the pre-modifier operand scene".into(),
                );
            }
            self.action(Action::Redo);
            if self.scene.digest()? != boolean_committed {
                return Err("Boolean catalog Redo did not restore the committed modifier".into());
            }
            let boolean_path = directory
                .path()
                .join(format!("catalog-{profile}-boolean.ezee"));
            if !self.save_to(boolean_path.clone())
                || self.scene.undo_labels().len() != boolean_history + 1
                || Scene::open(&boolean_path)?.digest()? != boolean_committed
                || self.scene.command_log_file()?.replay()?.digest()? != boolean_committed
            {
                return Err("Boolean catalog route failed save/reopen or replay parity".into());
            }
            records.push(json!({
                "profile": self.profiles[profile].name,
                "phase": "boolean_commit",
                "choice": "boolean",
                "operand": 2,
                "translated_overlap": [0.25, 0.375, 0.5],
                "result_volume": result_volume,
                "expected_volume": expected_volume,
                "open_unchanged": true,
                "one_step_history": true,
                "undo_redo": true,
                "save_reopen": true,
                "journal_replay": true,
                "evaluated_faces": result.faces.len(),
            }));
            boolean_cases += 1;
        }

        self.profile = original_profile;
        self.modeling = original_modeling;
        self.auto_key = original_auto_key;
        self.scene = cube_scene("Modifier catalog ready", 2.0)?;
        self.mode = SelectionMode::Object;
        self.sync_draft();
        self.frame_all();
        std::fs::write(
            capture.with_extension("modifier-catalog.json"),
            serde_json::to_vec_pretty(&json!({
                "profiles": self.profiles.len(),
                "choices": CHOICES.iter().map(|choice| choice.type_id()).collect::<Vec<_>>(),
                "case_count": cases + boolean_cases,
                "record_count": records.len(),
                "modifier_case_count": cases + boolean_cases,
                "immediate_case_count": cases,
                "boolean_case_count": boolean_cases,
                "records": records,
                "pending_draft_blocked": true,
                "bevel_options_verified": true,
                "os_input_acceptance": false,
                "screen_reader_acceptance": false,
            }))?,
        )?;
        self.status = format!(
            "Modifier catalog: {cases} typed routes + {boolean_cases} Boolean workflows verified"
        );
        Ok(())
    }
}
