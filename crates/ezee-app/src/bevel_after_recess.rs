//! Native acceptance for the original selected-edge bevel after inset/recess.
//! Source commands and ID selection are scripted; egui keys are synthetic.
use crate::{
    egui,
    interaction::SelectionMode,
    keymap::{Action, Profile},
    operation_panel::{OperationKind, OperationParameters},
    EzeeApp,
};
use ezee_core::{Command, Scene};
use serde_json::{json, Value};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

const FIXTURE_SOURCE: &str = include_str!("../../../examples/bevel-after-recess.json");
const SOURCE_DIGEST: &str = "4a64006b2bbc92cd45d88ce63f60c5742e9afa5d61ac3a11cf10101284710928";

struct Fixture {
    source: Scene,
    bevel: Command,
    selection: Command,
    parameters: OperationParameters,
}

fn fixture() -> Result<Fixture> {
    let commands: Vec<Command> = serde_json::from_str(FIXTURE_SOURCE)?;
    if commands.len() != 5
        || commands.iter().map(Command::name).collect::<Vec<_>>()
            != [
                "scene.create_cube",
                "mesh.transform_components",
                "mesh.inset",
                "mesh.extrude",
                "mesh.bevel_edges",
            ]
    {
        return Err("bevel-after-recess must retain the exact five-command repro".into());
    }
    let bevel = commands[4].clone();
    let Command::BevelEdges {
        object_id,
        edges,
        width,
        segments,
        profile,
    } = &bevel
    else {
        return Err("bevel-after-recess must finish with selected outer edges".into());
    };
    if edges.len() != 12 || *width != 0.06 || *segments != 3 || *profile != 0.5 {
        return Err(
            "bevel-after-recess changed its original edge count or numeric settings".into(),
        );
    }
    let selection = Command::SelectEdges {
        object_id: *object_id,
        edges: edges.clone(),
    };
    let parameters = OperationParameters {
        bevel_width: *width,
        bevel_segments: *segments,
        bevel_profile: *profile,
        ..Default::default()
    };
    let mut source = Scene::default();
    for command in commands.into_iter().take(4) {
        source.execute(command)?;
    }
    if source.digest()? != SOURCE_DIGEST {
        return Err("bevel-after-recess changed the original four-command source".into());
    }
    Ok(Fixture {
        source,
        bevel,
        selection,
        parameters,
    })
}

fn invalid_parameters(valid: &OperationParameters) -> Vec<(&'static str, OperationParameters)> {
    [
        (
            "zero_width",
            OperationParameters {
                bevel_width: 0.0,
                ..valid.clone()
            },
        ),
        (
            "zero_segments",
            OperationParameters {
                bevel_segments: 0,
                ..valid.clone()
            },
        ),
        (
            "out_of_range_profile",
            OperationParameters {
                bevel_profile: 1.0,
                ..valid.clone()
            },
        ),
    ]
    .into_iter()
    .collect()
}

fn journal(scene: &Scene) -> Result<Value> {
    Ok(serde_json::to_value(scene.command_log_file()?)?)
}

fn unchanged(scene: &Scene, summary: &Value, history: &Value, context: &str) -> Result<()> {
    if &scene.summary()? != summary || &journal(scene)? != history {
        return Err(
            format!("bevel-after-recess {context} changed source content or history").into(),
        );
    }
    Ok(())
}

/// Resolve the shipped binding through an egui frame, without native OS input.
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
        |context| resolved = context.input(|input| profile.action(input, mesh_mode)),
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

impl EzeeApp {
    fn recess_key(&mut self, action: Action) -> Result<()> {
        let resolved = profile_key(
            &self.profiles[self.profile],
            action,
            self.mode != SelectionMode::Object,
        )?;
        self.action(resolved);
        Ok(())
    }

    fn recess_activate(&mut self, parameters: &OperationParameters) -> Result<()> {
        self.mode = SelectionMode::Edge;
        self.sync_draft();
        self.modeling = parameters.clone();
        self.recess_key(Action::Bevel)?;
        if self.operation != Some(OperationKind::Bevel) {
            return Err("bevel-after-recess key did not open Bevel selection".into());
        }
        self.refresh_modeling_preview();
        Ok(())
    }

    pub(crate) fn smoke_bevel_after_recess(&mut self) -> Result<()> {
        let fixture = fixture()?;
        let mut direct = fixture.source.clone();
        direct.execute(fixture.bevel.clone())?;
        let direct_digest = direct.digest()?;
        let directory = tempfile::tempdir()?;
        let original_profile = self.profile;
        let mut cases = Vec::new();
        for profile in 0..self.profiles.len() {
            self.profile = profile;
            self.cancel_operation();
            self.scene = fixture.source.clone();
            self.scene.execute(fixture.selection.clone())?;
            self.mode = SelectionMode::Edge;
            self.sync_draft();
            let before = self.scene.summary()?;
            let history = journal(&self.scene)?;
            let mut key_events = 0;

            self.recess_activate(&fixture.parameters)?;
            key_events += 1;
            let preview_digest = self
                .modeling_preview
                .scene
                .as_ref()
                .ok_or_else(|| {
                    format!(
                        "bevel-after-recess preview failed: {:?}",
                        self.modeling_preview.error
                    )
                })?
                .digest()?;
            if preview_digest != direct_digest {
                return Err(
                    "bevel-after-recess preview differs from the direct core result".into(),
                );
            }
            unchanged(&self.scene, &before, &history, "preview")?;
            if self.save_to(directory.path().join("missing/preview.ezee"))
                || self.operation != Some(OperationKind::Bevel)
                || self
                    .modeling_preview
                    .scene
                    .as_ref()
                    .map(Scene::digest)
                    .transpose()?
                    .as_deref()
                    != Some(direct_digest.as_str())
            {
                return Err("bevel-after-recess failed Save consumed its valid preview".into());
            }
            unchanged(&self.scene, &before, &history, "failed Save")?;
            self.cancel_operation();
            if self.operation.is_some() || self.modeling_preview.scene.is_some() {
                return Err("bevel-after-recess Cancel left its preview active".into());
            }
            unchanged(&self.scene, &before, &history, "Cancel")?;

            let mut invalid_drafts = Vec::new();
            for (label, invalid) in invalid_parameters(&fixture.parameters) {
                self.recess_activate(&invalid)?;
                key_events += 1;
                let preview_error = self
                    .modeling_preview
                    .error
                    .clone()
                    .ok_or("invalid bevel-after-recess draft did not report a preview error")?;
                if self.modeling_preview.scene.is_some() {
                    return Err("invalid bevel-after-recess draft retained a stale preview".into());
                }
                unchanged(&self.scene, &before, &history, "invalid preview")?;
                self.apply_operation();
                let apply_error = self
                    .operation_error
                    .clone()
                    .ok_or("invalid bevel-after-recess Apply did not report an error")?;
                if self.operation != Some(OperationKind::Bevel) {
                    return Err("invalid bevel-after-recess Apply consumed the draft".into());
                }
                unchanged(&self.scene, &before, &history, "invalid Apply")?;
                let path = directory
                    .path()
                    .join(format!("invalid-{profile}-{label}.ezee"));
                if self.save_to(path.clone()) || path.exists() {
                    return Err("invalid bevel-after-recess Save wrote a document".into());
                }
                unchanged(&self.scene, &before, &history, "invalid Save")?;
                invalid_drafts.push(json!({
                    "case":label,"preview_error":preview_error,"apply_error":apply_error,
                    "save_error":self.status,"content_and_history_preserved":true,"file_written":false
                }));
                self.cancel_operation();
                unchanged(&self.scene, &before, &history, "invalid Cancel")?;
            }

            self.recess_activate(&fixture.parameters)?;
            key_events += 1;
            self.apply_operation();
            if self.operation.is_some()
                || self.scene.digest()? != direct_digest
                || self.scene.revision
                    != before["revision"]
                        .as_u64()
                        .ok_or("missing source revision")?
                        + 1
            {
                return Err(format!("bevel-after-recess Apply failed: {}", self.status).into());
            }
            self.recess_key(Action::Undo)?;
            key_events += 1;
            if self.scene.summary()?["digest"] != before["digest"] {
                return Err("bevel-after-recess Undo failed to restore the selected source".into());
            }
            self.recess_key(Action::Redo)?;
            key_events += 1;
            if self.scene.digest()? != direct_digest {
                return Err("bevel-after-recess Redo differs from the direct core result".into());
            }
            let path = directory
                .path()
                .join(format!("bevel-after-recess-{profile}.ezee"));
            self.path = path.to_string_lossy().into_owned();
            self.recess_key(Action::Save)?;
            key_events += 1;
            if self.is_dirty()
                || self.has_pending_drafts()
                || Scene::open(&path)?.digest()? != direct_digest
            {
                return Err("bevel-after-recess Save/reopen changed the applied result".into());
            }
            cases.push(json!({
                "fixture_id":"bevel-after-recess","profile":self.profiles[profile].name,
                "source_digest":SOURCE_DIGEST,"selected_source_digest":before["digest"],
                "direct_digest":direct_digest,"preview_digest":preview_digest,"digest":self.scene.digest()?,
                "parameters":{"width":fixture.parameters.bevel_width,"segments":fixture.parameters.bevel_segments,"profile":fixture.parameters.bevel_profile},
                "selected_outer_edges":12,"scripted_source_commands":4,"scripted_selection_commands":1,
                "activation":"egui_profile_key_to_native_bevel_selection_action","egui_key_events":key_events,
                "cancel_verified":true,"failed_save_preserves_preview":true,"invalid_drafts_verified":true,
                "invalid_drafts":invalid_drafts,"apply_verified":true,"apply_revision_delta":1,
                "undo_redo_verified":true,"save_reopen_verified":true,"summary":self.scene.summary()?
            }));
        }
        self.profile = original_profile;
        self.mode = SelectionMode::Object;
        self.sync_draft();
        self.frame_all();
        let capture = self
            .options
            .smoke
            .as_ref()
            .ok_or("bevel-after-recess smoke requires a capture path")?;
        let report_path = capture.with_extension("bevel-after-recess.json");
        if let Some(parent) = report_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let report = json!({
            "schema_version":1,"fixture_id":"bevel-after-recess","canonical_digest":direct_digest,
            "input_coverage":{"egui_key_events":true,"native_os_input":false,
                "source_setup":"scripted exact first four fixture commands",
                "selection_setup":"scripted explicit twelve original outer-edge IDs",
                "numeric_parameters":"OperationParameters","apply":"native apply_operation handler",
                "cancel":"native cancel_operation handler"},
            "cases":cases
        });
        std::fs::write(&report_path, serde_json::to_vec_pretty(&report)?)?;
        self.status = format!("Bevel after recess: {} profiles · preview/Cancel/invalid drafts/Apply/history/Save verified", self.profiles.len());
        eprintln!("EZEE bevel-after-recess report: {}", report_path.display());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{keymap, operation_panel::ModelingPreview};

    #[test]
    fn bevel_after_recess_native_parameters_match_core_across_profiles() {
        let fixture = fixture().unwrap();
        let mut direct = fixture.source.clone();
        direct.execute(fixture.bevel.clone()).unwrap();
        let expected = direct.digest().unwrap();
        let directory = tempfile::tempdir().unwrap();
        for (index, profile) in keymap::presets().into_iter().enumerate() {
            let mut scene = fixture.source.clone();
            scene.execute(fixture.selection.clone()).unwrap();
            let before = scene.summary().unwrap();
            let history = journal(&scene).unwrap();
            assert_eq!(
                profile_key(&profile, Action::Bevel, true).unwrap(),
                Action::Bevel
            );
            let command = fixture
                .parameters
                .command(OperationKind::Bevel, SelectionMode::Edge, scene.selection())
                .unwrap();
            let mut preview = ModelingPreview::default();
            preview.update(&scene, Some(command.clone()), false);
            assert_eq!(preview.scene.as_ref().unwrap().digest().unwrap(), expected);
            unchanged(&scene, &before, &history, "parameter preview").unwrap();
            preview.clear();
            unchanged(&scene, &before, &history, "parameter Cancel").unwrap();

            let failed_path = directory.path().join("missing/preview.ezee");
            assert!(
                crate::session::save_document(&mut scene, vec![command.clone()], &failed_path)
                    .is_err()
            );
            unchanged(&scene, &before, &history, "parameter failed Save").unwrap();
            for (label, invalid) in invalid_parameters(&fixture.parameters) {
                let invalid = invalid
                    .command(OperationKind::Bevel, SelectionMode::Edge, scene.selection())
                    .unwrap();
                preview.update(&scene, Some(invalid.clone()), false);
                assert!(preview.scene.is_none(), "{label}");
                assert!(preview.error.is_some(), "{label}");
                assert!(scene.execute(invalid.clone()).is_err(), "{label}");
                let path = directory
                    .path()
                    .join(format!("invalid-{index}-{label}.ezee"));
                assert!(crate::session::save_document(&mut scene, vec![invalid], &path).is_err());
                assert!(!path.exists());
                unchanged(&scene, &before, &history, label).unwrap();
            }
            preview.update(&scene, Some(command.clone()), false);
            assert_eq!(preview.scene.as_ref().unwrap().digest().unwrap(), expected);
            scene
                .execute_batch_from(
                    scene.project_id,
                    scene.revision,
                    vec![command],
                    false,
                    ezee_core::CommandOrigin::new("native-test", "bevel-after-recess.parameters"),
                )
                .unwrap();
            assert_eq!(scene.digest().unwrap(), expected);
            assert_eq!(scene.revision, before["revision"].as_u64().unwrap() + 1);
            assert_eq!(
                profile_key(&profile, Action::Undo, true).unwrap(),
                Action::Undo
            );
            scene.undo().unwrap();
            assert_eq!(scene.summary().unwrap()["digest"], before["digest"]);
            assert_eq!(
                profile_key(&profile, Action::Redo, true).unwrap(),
                Action::Redo
            );
            scene.redo().unwrap();
            assert_eq!(scene.digest().unwrap(), expected);
            assert_eq!(
                profile_key(&profile, Action::Save, true).unwrap(),
                Action::Save
            );
            let path = directory
                .path()
                .join(format!("bevel-after-recess-{index}.ezee"));
            crate::session::save_document(&mut scene, Vec::new(), &path).unwrap();
            assert_eq!(Scene::open(&path).unwrap().digest().unwrap(), expected);
        }
    }
}
