//! Canonical workflow acceptance through native parameters and egui key events.
//! Scripted source selection/setup is reported separately from native handlers.
use crate::{
    egui,
    interaction::SelectionMode,
    keymap::{Action, Profile},
    operation_panel::{OperationKind, OperationParameters},
    EzeeApp,
};
use ezee_core::{Command, Scene, Transform, TransformSpace};
use serde_json::{json, Value};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

const FIXTURES: [(&str, &str); 3] = [
    (
        "beveled-prop",
        include_str!("../../../examples/modeling-fixtures/beveled-prop.json"),
    ),
    (
        "handle",
        include_str!("../../../examples/modeling-fixtures/handle.json"),
    ),
    (
        "chair",
        include_str!("../../../examples/modeling-fixtures/chair.json"),
    ),
];

fn metadata() -> Result<Value> {
    Ok(serde_json::from_str(include_str!(
        "../../../examples/modeling-fixtures/metadata.json"
    ))?)
}

struct NativeStep {
    operation: OperationKind,
    mode: SelectionMode,
    action: Action,
    parameters: OperationParameters,
    selection: Command,
}

struct ComponentStep {
    mode: SelectionMode,
    selection: Command,
    transform: Transform,
    space: TransformSpace,
    pivot: Option<[f32; 3]>,
}

fn component_step(command: &Command) -> Option<ComponentStep> {
    let Command::TransformComponents {
        object_id,
        targets,
        transform,
        space,
        pivot,
    } = command
    else {
        return None;
    };
    let (mode, selection) = if !targets.vertices.is_empty()
        && targets.edges.is_empty()
        && targets.faces.is_empty()
    {
        (
            SelectionMode::Vertex,
            Command::SelectVertices {
                object_id: *object_id,
                vertex_ids: targets.vertices.clone(),
            },
        )
    } else if targets.vertices.is_empty() && !targets.edges.is_empty() && targets.faces.is_empty() {
        (
            SelectionMode::Edge,
            Command::SelectEdges {
                object_id: *object_id,
                edges: targets.edges.clone(),
            },
        )
    } else if targets.vertices.is_empty() && targets.edges.is_empty() && !targets.faces.is_empty() {
        (
            SelectionMode::Face,
            Command::SelectFaces {
                object_id: *object_id,
                face_ids: targets.faces.clone(),
            },
        )
    } else {
        return None;
    };
    Some(ComponentStep {
        mode,
        selection,
        transform: transform.clone(),
        space: *space,
        pivot: *pivot,
    })
}

fn step_for(command: &Command) -> Result<Option<NativeStep>> {
    let value = serde_json::to_value(command)?;
    let name = command.name();
    let args = &value["args"];
    let mut parameters = OperationParameters::default();
    let face_operation = match name {
        "mesh.extrude" | "mesh.extrude_options" => {
            parameters.extrude = serde_json::from_value(args["distance"].clone())?;
            parameters.extrude_individual = args["individual"].as_bool().unwrap_or(false);
            parameters.extrude_use_direction = !args["direction"].is_null();
            if parameters.extrude_use_direction {
                parameters.extrude_direction = serde_json::from_value(args["direction"].clone())?;
            }
            Some((OperationKind::Extrude, Action::Extrude))
        }
        "mesh.inset" | "mesh.inset_options" => {
            parameters.inset = serde_json::from_value(args["amount"].clone())?;
            parameters.inset_percentage = args["percentage"].as_bool().unwrap_or(false);
            parameters.inset_individual = args["individual"].as_bool().unwrap_or(true);
            Some((OperationKind::Inset, Action::Inset))
        }
        "mesh.triangulate_faces" => Some((OperationKind::Triangulate, Action::Triangulate)),
        "mesh.quadrangulate_faces" => Some((OperationKind::Quadrangulate, Action::Quadrangulate)),
        "mesh.knife" => Some((OperationKind::Knife, Action::Knife)),
        "mesh.detach_faces" => {
            parameters.detach_name = serde_json::from_value(args["name"].clone())?;
            parameters.detach_copy = args["copy"].as_bool().unwrap_or(false);
            Some((OperationKind::Detach, Action::DetachFaces))
        }
        _ => None,
    };
    if let Some((operation, action)) = face_operation {
        return Ok(Some(NativeStep {
            operation,
            action,
            mode: SelectionMode::Face,
            parameters,
            selection: Command::SelectFaces {
                object_id: serde_json::from_value(args["object_id"].clone())?,
                face_ids: serde_json::from_value(args["face_ids"].clone())?,
            },
        }));
    }
    let edge_operation = match name {
        "mesh.loop_cut" | "mesh.loop_cut_multiple" | "mesh.loop_cut_offset" => {
            parameters.loop_position = args["position"].as_f64().unwrap_or(0.5) as f32;
            parameters.loop_count = args["count"].as_u64().unwrap_or(1) as u32;
            parameters.loop_slide = args["slide"].as_f64().unwrap_or(0.0) as f32;
            parameters.loop_use_offset = name == "mesh.loop_cut_offset";
            parameters.loop_offset = args["offset"].as_f64().unwrap_or(0.0) as f32;
            Some((
                OperationKind::LoopCut,
                Action::LoopCut,
                vec![serde_json::from_value(args["edge"].clone())?],
            ))
        }
        "mesh.bridge_edge_loops" => {
            parameters.bridge_spans = serde_json::from_value(args["spans"].clone())?;
            parameters.bridge_twist = serde_json::from_value(args["twist"].clone())?;
            parameters.bridge_taper = serde_json::from_value(args["taper"].clone())?;
            Some((
                OperationKind::Bridge,
                Action::Bridge,
                serde_json::from_value(args["edges"].clone())?,
            ))
        }
        "mesh.slide_edges" => {
            parameters.edge_slide_factor = serde_json::from_value(args["factor"].clone())?;
            Some((
                OperationKind::EdgeSlide,
                Action::EdgeSlide,
                serde_json::from_value(args["edges"].clone())?,
            ))
        }
        "mesh.bevel_edges" | "mesh.bevel_edges_options" | "mesh.bevel_edges_open" => {
            parameters.bevel_width = serde_json::from_value(args["width"].clone())?;
            parameters.bevel_segments = serde_json::from_value(args["segments"].clone())?;
            parameters.bevel_profile = serde_json::from_value(args["profile"].clone())?;
            parameters.bevel_miter =
                serde_json::from_value(args["miter"].clone()).unwrap_or_default();
            parameters.bevel_clamp_overlap = args["clamp_overlap"].as_bool().unwrap_or(false);
            parameters.bevel_profile_curve = serde_json::from_value(args["profile_curve"].clone())?;
            if name == "mesh.bevel_edges_open" {
                parameters.bevel_boundary_mode = ezee_core::BevelBoundaryMode::OpenInteriorEdges;
            }
            Some((
                OperationKind::Bevel,
                Action::Bevel,
                serde_json::from_value(args["edges"].clone())?,
            ))
        }
        "mesh.dissolve_edges" => Some((
            OperationKind::Dissolve,
            Action::Dissolve,
            serde_json::from_value(args["edges"].clone())?,
        )),
        "mesh.fill_holes" => {
            parameters.fill_triangulate = args["triangulate"].as_bool().unwrap_or(false);
            parameters.fill_material_slot = serde_json::from_value(args["material_slot"].clone())?;
            Some((
                OperationKind::FillHoles,
                Action::FillHoles,
                serde_json::from_value(args["edges"].clone())?,
            ))
        }
        _ => None,
    };
    if let Some((operation, action, edges)) = edge_operation {
        return Ok(Some(NativeStep {
            operation,
            action,
            mode: SelectionMode::Edge,
            parameters,
            selection: Command::SelectEdges {
                object_id: serde_json::from_value(args["object_id"].clone())?,
                edges,
            },
        }));
    }
    if matches!(name, "mesh.bevel" | "mesh.bevel_options") {
        parameters.bevel_width = serde_json::from_value(args["width"].clone())?;
        parameters.bevel_segments = serde_json::from_value(args["segments"].clone())?;
        parameters.bevel_profile = serde_json::from_value(args["profile"].clone())?;
        parameters.bevel_miter = serde_json::from_value(args["miter"].clone()).unwrap_or_default();
        parameters.bevel_clamp_overlap = args["clamp_overlap"].as_bool().unwrap_or(false);
        parameters.bevel_profile_curve = serde_json::from_value(args["profile_curve"].clone())?;
        return Ok(Some(NativeStep {
            operation: OperationKind::BevelAll,
            action: Action::Bevel,
            mode: SelectionMode::Edge,
            parameters,
            selection: Command::SelectObject {
                id: serde_json::from_value(args["object_id"].clone())?,
            },
        }));
    }
    Ok(None)
}

/// A fresh egui frame delivers the real profile binding; this is not OS input.
fn has_profile_key(profile: &Profile, action: Action, mesh_mode: bool) -> bool {
    profile.bindings.iter().any(|binding| {
        binding.action == action
            && !binding.key.is_empty()
            && (binding.context.as_deref().unwrap_or("any") != "mesh" || mesh_mode)
    })
}

fn profile_key(profile: &Profile, action: Action, mesh_mode: bool) -> Result<Action> {
    let binding = profile
        .bindings
        .iter()
        .find(|binding| {
            binding.action == action
                && !binding.key.is_empty()
                && (binding.context.as_deref().unwrap_or("any") != "mesh" || mesh_mode)
        })
        .ok_or_else(|| format!("{} has no reachable binding for {action:?}", profile.name))?;
    let key = egui::Key::from_name(&binding.key).ok_or("invalid profile key")?;
    let modifiers = egui::Modifiers {
        ctrl: binding.ctrl,
        shift: binding.shift,
        alt: binding.alt,
        ..Default::default()
    };
    let context = egui::Context::default();
    let mut resolved = None;
    let _ = context.run(
        egui::RawInput {
            focused: true,
            modifiers,
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        },
        |context| {
            resolved = context.input(|input| profile.action(input, mesh_mode));
        },
    );
    if resolved != Some(action) {
        return Err(format!(
            "{} delivered {resolved:?}, expected {action:?}",
            profile.name
        )
        .into());
    }
    Ok(action)
}

fn select_for_step(scene: &mut Scene, step: &NativeStep) -> Result<bool> {
    let selected = scene.preview_commands(vec![step.selection.clone()])?;
    if selected.selection() == scene.selection() {
        return Ok(false);
    }
    scene.execute(step.selection.clone())?;
    Ok(true)
}

fn fixture_record<'a>(metadata: &'a Value, id: &str) -> Result<&'a Value> {
    metadata["fixtures"]
        .as_array()
        .and_then(|records| records.iter().find(|record| record["id"] == id))
        .ok_or_else(|| format!("missing workflow metadata for {id}").into())
}

fn checkpoint_evidence(
    record: &Value,
    prefix_commands: usize,
    scene: &Scene,
) -> Result<Vec<Value>> {
    let mut evidence = Vec::new();
    if let Some(checkpoints) = record["checkpoints"].as_array() {
        for checkpoint in checkpoints.iter().filter(|checkpoint| {
            checkpoint["after_command"].as_u64() == Some(prefix_commands as u64)
        }) {
            let digest = scene.digest()?;
            if checkpoint["expected"]["digest"].as_str() != Some(digest.as_str()) {
                return Err(format!(
                    "checkpoint {} digest differs from canonical metadata",
                    checkpoint["label"]
                )
                .into());
            }
            let object = scene.object(serde_json::from_value(checkpoint["object_id"].clone())?)?;
            let stats = |value: Value| json!({"vertices":value["vertices"],"edges":value["edges"],"faces":value["faces"],"triangles":value["triangles"],"boundary_edges":value["boundary_edges"]});
            let source_stats = stats(serde_json::to_value(object.mesh.validate_renderable()?)?);
            let evaluated_stats = stats(serde_json::to_value(
                object
                    .evaluate_at(ezee_core::EvaluationTarget::Viewport, scene.current_frame)?
                    .validate_renderable()?,
            )?);
            if source_stats != checkpoint["expected"]["source_stats"]
                || evaluated_stats != checkpoint["expected"]["evaluated_stats"]
            {
                return Err(format!(
                    "checkpoint {} mesh statistics differ from canonical metadata",
                    checkpoint["label"]
                )
                .into());
            }
            evidence.push(json!({"prefix_commands":prefix_commands,"label":checkpoint["label"],"expect":checkpoint["expected"],"digest":digest,
                "source_stats":source_stats,"evaluated_stats":evaluated_stats,"matches_canonical":true,"summary":scene.summary()?}));
        }
    }
    Ok(evidence)
}

impl EzeeApp {
    fn workflow_stage_components(&mut self, step: &ComponentStep) -> Result<()> {
        self.mode = step.mode;
        self.sync_draft();
        self.workflow_key(Action::Move)?;
        self.components.transform = step.transform.clone();
        self.components.space = step.space;
        self.components.custom_pivot = step.pivot.is_some();
        self.components.pivot = step.pivot.unwrap_or([0.0; 3]);
        self.refresh_component_preview();
        Ok(())
    }

    fn workflow_components(
        &mut self,
        step: &ComponentStep,
        failed_save: &std::path::Path,
    ) -> Result<Value> {
        let selected = self.scene.preview_commands(vec![step.selection.clone()])?;
        let selected_setup = selected.selection() != self.scene.selection();
        if selected_setup {
            self.scene.execute(step.selection.clone())?;
        }
        let before = self.scene.summary()?;
        let journal = serde_json::to_value(self.scene.command_log_file()?)?;
        self.workflow_stage_components(step)?;
        let expected = self
            .components
            .preview
            .as_ref()
            .ok_or_else(|| {
                format!(
                    "component workflow preview failed: {:?}",
                    self.components.error
                )
            })?
            .digest()?;
        if self.scene.summary()? != before
            || self.save_to(failed_save.to_owned())
            || self.scene.summary()? != before
            || !self.components.dirty()
            || serde_json::to_value(self.scene.command_log_file()?)? != journal
        {
            return Err("component workflow preview/failed Save changed source/history".into());
        }
        self.components.reset();
        if self.scene.summary()? != before {
            return Err("component Reset changed source".into());
        }
        self.workflow_stage_components(step)?;
        self.commit_components();
        if self.components.dirty()
            || self.scene.digest()? != expected
            || self.scene.revision
                != before["revision"]
                    .as_u64()
                    .ok_or("missing source revision")?
                    + 1
        {
            return Err("component workflow Apply differed from preview".into());
        }
        self.workflow_key(Action::Undo)?;
        if self.scene.summary()?["digest"] != before["digest"] {
            return Err("component workflow Undo failed".into());
        }
        self.workflow_key(Action::Redo)?;
        if self.scene.digest()? != expected {
            return Err("component workflow Redo failed".into());
        }
        Ok(
            json!({"command":"mesh.transform_components","preview_digest":expected,"cancel_verified":true,"apply_verified":true,"undo_redo_verified":true,
            "activation":"egui_move_key_to_native_component_panel","failed_save_preserves_preview":true,"parameters":"ComponentDraft","selected_setup":selected_setup,"egui_key_events":4}),
        )
    }

    fn workflow_key(&mut self, action: Action) -> Result<()> {
        let action = profile_key(
            &self.profiles[self.profile],
            action,
            self.mode != SelectionMode::Object,
        )?;
        self.action(action);
        Ok(())
    }

    fn workflow_activate(&mut self, step: &NativeStep) -> Result<bool> {
        self.mode = step.mode;
        self.sync_draft();
        self.modeling = step.parameters.clone();
        let key_event = has_profile_key(
            &self.profiles[self.profile],
            step.action,
            self.mode != SelectionMode::Object,
        );
        if key_event {
            self.workflow_key(step.action)?;
        } else {
            self.action(step.action);
        }
        if step.operation == OperationKind::BevelAll {
            // The all-edge choice is the native Operation selector, separate
            // from the Bevel shortcut's selected-component entry point.
            self.activate_operation(OperationKind::BevelAll);
        }
        if self.operation != Some(step.operation) {
            return Err("workflow shortcut did not open the expected operation".into());
        }
        self.refresh_modeling_preview();
        Ok(key_event)
    }

    pub(crate) fn smoke_modeling_workflows(&mut self) -> Result<()> {
        let metadata = metadata()?;
        let directory = tempfile::tempdir()?;
        let original_profile = self.profile;
        let mut reports = Vec::new();
        let mut final_scene = None;
        for profile in 0..self.profiles.len() {
            self.profile = profile;
            for (fixture_id, source) in FIXTURES {
                let record = fixture_record(&metadata, fixture_id)?;
                let commands: Vec<Command> = serde_json::from_str(source)?;
                self.cancel_operation();
                self.scene = Scene::default();
                self.mode = SelectionMode::Object;
                self.sync_draft();
                let mut reference = Scene::default();
                let mut checkpoints = Vec::new();
                let mut native_operations = 0;
                let mut setup_commands = 0;
                let mut key_events = 0;
                let mut operation_reports = Vec::new();
                for (index, command) in commands.iter().enumerate() {
                    reference.execute(command.clone())?;
                    if let Some(step) = component_step(command) {
                        let mut evidence = self.workflow_components(
                            &step,
                            &directory.path().join("missing/component-workflow.ezee"),
                        )?;
                        setup_commands += usize::from(evidence["selected_setup"] == true);
                        key_events += evidence["egui_key_events"].as_u64().unwrap_or(0) as usize;
                        evidence["prefix_commands"] = json!(index + 1);
                        operation_reports.push(evidence);
                        native_operations += 1;
                    } else if let Some(step) = step_for(command)? {
                        if select_for_step(&mut self.scene, &step)? {
                            setup_commands += 1;
                        }
                        let before = self.scene.summary()?;
                        let journal = serde_json::to_value(self.scene.command_log_file()?)?;
                        let activation_egui = self.workflow_activate(&step)?;
                        key_events += usize::from(activation_egui);
                        let expected = self
                            .modeling_preview
                            .scene
                            .as_ref()
                            .ok_or_else(|| {
                                format!(
                                    "{fixture_id} {} preview failed: {:?}",
                                    command.name(),
                                    self.modeling_preview.error
                                )
                            })?
                            .digest()?;
                        if self.scene.summary()? != before {
                            return Err("workflow preview changed live content".into());
                        }
                        if self.save_to(directory.path().join("missing/failed-workflow.ezee"))
                            || self.scene.summary()? != before
                            || self.operation.is_none()
                            || serde_json::to_value(self.scene.command_log_file()?)? != journal
                        {
                            return Err(
                                "failed workflow Save changed source/history or consumed preview"
                                    .into(),
                            );
                        }
                        self.cancel_operation();
                        if self.scene.summary()? != before
                            || serde_json::to_value(self.scene.command_log_file()?)? != journal
                            || self.operation.is_some()
                        {
                            return Err("workflow Cancel changed source/history".into());
                        }
                        key_events += usize::from(self.workflow_activate(&step)?);
                        self.apply_operation();
                        if self.operation.is_some()
                            || self.scene.digest()? != expected
                            || self.scene.revision
                                != before["revision"]
                                    .as_u64()
                                    .ok_or("missing source revision")?
                                    + 1
                        {
                            return Err(format!(
                                "{fixture_id} {} Apply failed: {}",
                                command.name(),
                                self.status
                            )
                            .into());
                        }
                        self.workflow_key(Action::Undo)?;
                        if self.scene.summary()?["digest"] != before["digest"] {
                            return Err("workflow Undo did not restore source".into());
                        }
                        self.workflow_key(Action::Redo)?;
                        key_events += 2;
                        if self.scene.digest()? != expected {
                            return Err("workflow Redo did not restore Apply".into());
                        }
                        native_operations += 1;
                        operation_reports.push(json!({"prefix_commands":index+1,"command":command.name(),"preview_digest":expected,"cancel_verified":true,"apply_verified":true,"undo_redo_verified":true,
                            "activation":if activation_egui {"egui_profile_key_to_native_action"} else {"native_catalog_action_handler_no_input_event"},
                            "failed_save_preserves_preview":true,"parameters":"OperationParameters","all_edge_selector":step.operation == OperationKind::BevelAll}));
                    } else {
                        self.execute(command.clone());
                        setup_commands += 1;
                    }
                    if self.scene.digest()? != reference.digest()? {
                        return Err(format!(
                            "{fixture_id} command {} ({}) diverged from canonical workflow",
                            index + 1,
                            command.name()
                        )
                        .into());
                    }
                    checkpoints.extend(checkpoint_evidence(record, index + 1, &self.scene)?);
                }
                if native_operations == 0 {
                    return Err(format!("{fixture_id} has no native parameter operations").into());
                }
                let digest = self.scene.digest()?;
                let expected_digest = record["expected_digest"]
                    .as_str()
                    .or_else(|| record["digest"].as_str())
                    .ok_or("workflow metadata digest missing")?;
                if digest != expected_digest {
                    return Err(format!(
                        "{fixture_id} final native digest does not match metadata"
                    )
                    .into());
                }
                let path = directory
                    .path()
                    .join(format!("{fixture_id}-{profile}.ezee"));
                self.path = path.to_string_lossy().into_owned();
                self.workflow_key(Action::Save)?;
                key_events += 1;
                if self.is_dirty()
                    || self.has_pending_drafts()
                    || Scene::open(&path)?.digest()? != digest
                {
                    return Err("workflow Save/reopen lost final canonical content".into());
                }
                reports.push(json!({"fixture_id":fixture_id,"profile":self.profiles[profile].name,"digest":digest,"expected_digest":expected_digest,"checkpoints":checkpoints,
                    "native_operations":native_operations,"operations":operation_reports,"cancel_verified":true,"apply_verified":true,"undo_redo_verified":true,"save_reopen_verified":true,
                    "egui_key_events":key_events,"scripted_setup_commands":setup_commands}));
                final_scene = Some(self.scene.clone());
            }
        }
        self.profile = original_profile;
        self.scene = final_scene.ok_or("no workflow scenes")?;
        self.mode = SelectionMode::Object;
        self.sync_draft();
        self.frame_all();
        let capture = self
            .options
            .smoke
            .as_ref()
            .ok_or("workflow smoke needs a capture path")?;
        let report_path = capture.with_extension("workflows.json");
        if let Some(parent) = report_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let report = json!({"schema_version":1,"input_coverage":{"egui_key_events":true,"native_os_input":false,
            "selection_setup":"scripted explicit fixture source IDs","numeric_parameters":"OperationParameters and ComponentDraft","apply":"native apply_operation and commit_components handlers","cancel":"native cancel_operation and ComponentDraft reset handlers"},"cases":reports});
        std::fs::write(&report_path, serde_json::to_vec_pretty(&report)?)?;
        self.status = format!("Modeling workflows: {} fixture/profile cases · egui keys, preview/Apply/Cancel/history/Save verified", report["cases"].as_array().map_or(0, Vec::len));
        eprintln!("EZEE modeling workflow report: {}", report_path.display());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{keymap, operation_panel::ModelingPreview};

    #[test]
    fn canonical_workflows_match_native_parameters_previews_history_and_reopened_files() {
        let metadata = metadata().unwrap();
        let directory = tempfile::tempdir().unwrap();
        for profile in keymap::presets() {
            for (id, source) in FIXTURES {
                let commands: Vec<Command> = serde_json::from_str(source).unwrap();
                let mut scene = Scene::default();
                let mut reference = Scene::default();
                let mut native_operations = 0;
                for (index, command) in commands.into_iter().enumerate() {
                    reference.execute(command.clone()).unwrap();
                    if let Some(step) = component_step(&command) {
                        let selection = scene
                            .preview_commands(vec![step.selection.clone()])
                            .unwrap();
                        if selection.selection() != scene.selection() {
                            scene.execute(step.selection).unwrap();
                        }
                        assert_eq!(
                            profile_key(&profile, Action::Move, true).unwrap(),
                            Action::Move
                        );
                        let mut draft = crate::component_transform::ComponentDraft {
                            transform: step.transform,
                            space: step.space,
                            custom_pivot: step.pivot.is_some(),
                            pivot: step.pivot.unwrap_or([0.0; 3]),
                            ..Default::default()
                        };
                        let before = scene.summary().unwrap();
                        draft.update(&scene, step.mode);
                        let expected = draft.preview.as_ref().unwrap().digest().unwrap();
                        let generated = draft.command(&scene, step.mode).unwrap();
                        draft.reset();
                        assert_eq!(scene.summary().unwrap(), before);
                        scene.execute(generated).unwrap();
                        assert_eq!(scene.digest().unwrap(), expected);
                        scene.undo().unwrap();
                        assert_eq!(scene.summary().unwrap()["digest"], before["digest"]);
                        scene.redo().unwrap();
                        assert_eq!(scene.digest().unwrap(), expected);
                        native_operations += 1;
                    } else if let Some(step) = step_for(&command).unwrap() {
                        select_for_step(&mut scene, &step).unwrap();
                        if has_profile_key(&profile, step.action, true) {
                            assert_eq!(
                                profile_key(&profile, step.action, true).unwrap(),
                                step.action
                            );
                        }
                        let generated = step
                            .parameters
                            .command(step.operation, step.mode, scene.selection())
                            .unwrap();
                        let before = scene.summary().unwrap();
                        let mut preview = ModelingPreview::default();
                        preview.update(&scene, Some(generated.clone()), false);
                        let expected = preview.scene.as_ref().unwrap().digest().unwrap();
                        preview.clear();
                        assert_eq!(scene.summary().unwrap(), before);
                        scene
                            .execute_batch_from(
                                scene.project_id,
                                scene.revision,
                                vec![generated],
                                false,
                                ezee_core::CommandOrigin::new("native-test", "workflow.parameters"),
                            )
                            .unwrap();
                        assert_eq!(scene.digest().unwrap(), expected);
                        assert_eq!(
                            profile_key(&profile, Action::Undo, true).unwrap(),
                            Action::Undo
                        );
                        scene.undo().unwrap();
                        assert_eq!(scene.summary().unwrap()["digest"], before["digest"]);
                        scene.redo().unwrap();
                        assert_eq!(scene.digest().unwrap(), expected);
                        native_operations += 1;
                    } else {
                        scene.execute(command).unwrap();
                    }
                    assert_eq!(
                        scene.digest().unwrap(),
                        reference.digest().unwrap(),
                        "{id}/{}",
                        profile.name
                    );
                    checkpoint_evidence(fixture_record(&metadata, id).unwrap(), index + 1, &scene)
                        .unwrap();
                }
                assert!(native_operations > 0);
                assert_eq!(
                    scene.digest().unwrap(),
                    fixture_record(&metadata, id).unwrap()["expected_digest"]
                        .as_str()
                        .unwrap()
                );
                let path = directory
                    .path()
                    .join(format!("{id}-{}.ezee", profile.navigation));
                crate::session::save_document(&mut scene, Vec::new(), &path).unwrap();
                assert_eq!(
                    Scene::open(path).unwrap().digest().unwrap(),
                    scene.digest().unwrap()
                );
            }
        }
    }
}
