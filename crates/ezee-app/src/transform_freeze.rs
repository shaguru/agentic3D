use crate::{keymap::Action, EzeeApp};
use eframe::egui;
use ezee_core::{Command, Modifier, ObjectId, Scene, Transform};

impl EzeeApp {
    pub(crate) fn transform_modifier_controls(
        &mut self,
        ui: &mut egui::Ui,
        object_id: ObjectId,
        index: usize,
        modifier: &Modifier,
        modifier_count: usize,
    ) -> bool {
        let Modifier::Transform(transform) = modifier else {
            return false;
        };
        let mut edited = self
            .transform_modifier_drafts
            .get(&(object_id, transform.id))
            .cloned()
            .unwrap_or_else(|| transform.clone());
        let mut command = None;
        egui::CollapsingHeader::new(format!("{}  (#{})", edited.name, edited.id.0))
            .id_salt((object_id, edited.id, "xform"))
            .default_open(true)
            .show(ui, |ui| {
                ui.small("Editable final XForm. Freeze transforms adds this modifier while returning the object transform to identity.");
                for (label, values, speed) in [
                    ("Translation", &mut edited.transform.translation, 0.05),
                    ("Rotation (°)", &mut edited.transform.rotation_degrees, 1.0),
                    ("Scale", &mut edited.transform.scale, 0.01),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(label);
                        for value in values {
                            ui.add(egui::DragValue::new(value).speed(speed));
                        }
                    });
                }
                ui.checkbox(&mut edited.enabled, "Enabled");
                ui.checkbox(&mut edited.show_viewport, "Viewport");
                ui.checkbox(&mut edited.show_render, "Render");
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(edited != *transform, egui::Button::new("Update settings")).clicked() {
                        command = Some(Command::SetModifier { object_id, modifier: Modifier::Transform(edited.clone()) });
                    }
                    if ui.add_enabled(edited != *transform, egui::Button::new("Reset settings")).clicked() {
                        edited = transform.clone();
                    }
                });
                ui.small("Update settings or Save commits one undo step. Reset settings discards the draft. Scale must stay positive.");
                let settled = edited == *transform;
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(settled && index > 0, egui::Button::new("Move up")).clicked() {
                        command = Some(Command::MoveModifier { object_id, modifier_id: edited.id, index: index - 1 });
                    }
                    if ui.add_enabled(settled && index + 1 < modifier_count, egui::Button::new("Move down")).clicked() {
                        command = Some(Command::MoveModifier { object_id, modifier_id: edited.id, index: index + 1 });
                    }
                    if ui.add_enabled(settled, egui::Button::new("Apply through")).clicked() {
                        command = Some(Command::ApplyModifier {
                            object_id,
                            modifier_id: edited.id,
                            target: ezee_core::EvaluationTarget::Viewport,
                        });
                    }
                    if ui.add_enabled(settled, egui::Button::new("Remove")).clicked() {
                        command = Some(Command::RemoveModifier {
                            object_id,
                            modifier_id: edited.id,
                        });
                    }
                });
            });
        if edited != *transform {
            self.transform_modifier_drafts
                .insert((object_id, edited.id), edited);
        } else {
            self.transform_modifier_drafts
                .remove(&(object_id, transform.id));
        }
        if let Some(command) = command {
            self.execute(command);
        }
        true
    }

    pub(crate) fn smoke_transform_channels(
        &mut self,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        use crate::interaction::SelectionMode;
        use crate::operation_panel::OperationKind;
        use ezee_core::TransformChannels;
        let directory = tempfile::tempdir()?;
        let original_profile = self.profile;
        let mut cases = 0;
        for profile in 0..self.profiles.len() {
            self.profile = profile;
            for mask in 1..=7 {
                let channels = TransformChannels {
                    translation: mask & 1 != 0,
                    rotation: mask & 2 != 0,
                    scale: mask & 4 != 0,
                };
                for (operation, action) in [
                    (OperationKind::FreezeTransforms, Action::FreezeTransforms),
                    (OperationKind::ResetTransforms, Action::ResetTransforms),
                ] {
                    self.cancel_operation();
                    self.scene = transform_fixture(false)?;
                    self.mode = SelectionMode::Object;
                    self.sync_draft();
                    self.modeling.freeze_channels = channels;
                    self.modeling.reset_channels = channels;
                    self.modeling.freeze_bake_animation = false;
                    self.modeling.reset_clear_animation = false;
                    let original = self.scene.object(ObjectId(1))?.transform.clone();
                    let original_world = world_positions(&self.scene)?;
                    let path = directory
                        .path()
                        .join(format!("{profile}-{mask}-{operation:?}.ezee"));
                    self.smoke_object_combine_lifecycle(
                        operation,
                        SelectionMode::Object,
                        action,
                        &path,
                    )?;
                    let preview = self
                        .modeling_preview
                        .scene
                        .as_ref()
                        .ok_or("missing channel preview")?;
                    let actual = &preview.object(ObjectId(1))?.transform;
                    let expected = Transform {
                        translation: if channels.translation {
                            [0.0; 3]
                        } else {
                            original.translation
                        },
                        rotation_degrees: if channels.rotation {
                            [0.0; 3]
                        } else {
                            original.rotation_degrees
                        },
                        scale: if channels.scale {
                            [1.0; 3]
                        } else {
                            original.scale
                        },
                    };
                    if *actual != expected {
                        return Err("Selective native transform changed retained channels".into());
                    }
                    if operation == OperationKind::FreezeTransforms {
                        compare_world_positions(&original_world, &world_positions(preview)?)?;
                    }
                    cases += 1;
                }
            }
        }
        self.profile = original_profile;
        self.cancel_operation();
        self.scene = transform_fixture(false)?;
        self.mode = SelectionMode::Object;
        self.sync_draft();
        self.modeling.freeze_channels = TransformChannels {
            translation: false,
            rotation: true,
            scale: false,
        };
        self.activate_operation(OperationKind::FreezeTransforms);
        self.frame_all();
        self.status = format!("{cases} selective Freeze/Reset cases: retained channels, world pose, preview/Cancel/Apply, Save/reopen, failed Save, history and agent guards verified");
        if let Some(capture) = &self.options.smoke {
            std::fs::write(
                capture.with_extension("transform-channels.json"),
                serde_json::to_vec_pretty(&serde_json::json!({
                    "cases": cases, "profiles": self.profiles.len(), "channel_masks": 7, "status": self.status,
                }))?,
            )?;
        }
        Ok(())
    }

    pub(crate) fn smoke_transform_freeze(
        &mut self,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let directory = tempfile::tempdir()?;
        let original_profile = self.profile;
        let mut cases = 0;
        for profile in 0..self.profiles.len() {
            self.profile = profile;
            for animated in [false, true] {
                for (operation, action) in [
                    (
                        crate::operation_panel::OperationKind::FreezeTransforms,
                        Action::FreezeTransforms,
                    ),
                    (
                        crate::operation_panel::OperationKind::ResetTransforms,
                        Action::ResetTransforms,
                    ),
                ] {
                    self.cancel_operation();
                    self.scene = transform_fixture(animated)?;
                    self.mode = crate::interaction::SelectionMode::Object;
                    self.sync_draft();
                    self.modeling.freeze_bake_animation = false;
                    self.modeling.reset_clear_animation = false;
                    if animated {
                        let before = self.scene.summary()?;
                        let journal = serde_json::to_value(self.scene.command_log_file()?)?;
                        self.action(action);
                        if self.modeling_preview.scene.is_some()
                            || self.modeling_preview.error.is_none()
                        {
                            return Err(
                                "Animated Freeze/Reset did not require the explicit opt-in".into(),
                            );
                        }
                        self.apply_operation();
                        if self.scene.summary()? != before
                            || serde_json::to_value(self.scene.command_log_file()?)? != journal
                            || self.operation.is_none()
                        {
                            return Err("Rejected animated Freeze/Reset changed source or lost the operation".into());
                        }
                        self.modeling.freeze_bake_animation = true;
                        self.modeling.reset_clear_animation = true;
                        self.cancel_operation();
                    }
                    let original_world = world_positions(&self.scene)?;
                    let path = directory
                        .path()
                        .join(format!("profile-{profile}-{operation:?}-{animated}.ezee"));
                    self.smoke_object_combine_lifecycle(
                        operation,
                        crate::interaction::SelectionMode::Object,
                        action,
                        &path,
                    )?;
                    if operation == crate::operation_panel::OperationKind::FreezeTransforms {
                        let preview = self
                            .modeling_preview
                            .scene
                            .as_ref()
                            .ok_or("missing Freeze preview")?;
                        compare_world_positions(&original_world, &world_positions(preview)?)?;
                        if preview.object(ObjectId(1))?.transform != Transform::default() {
                            return Err("Freeze preview retained object transform".into());
                        }
                    }
                    cases += 1;
                }
            }
        }
        self.profile = original_profile;
        self.cancel_operation();
        self.scene = transform_fixture(false)?;
        self.mode = crate::interaction::SelectionMode::Object;
        self.sync_draft();
        self.scene.execute(Command::FreezeTransforms {
            object_id: ObjectId(1),
            bake_animation: false,
        })?;
        self.sync_draft();
        let original = self
            .scene
            .object(ObjectId(1))?
            .modifiers
            .last()
            .ok_or("missing frozen XForm")?
            .clone();
        let Modifier::Transform(mut edited) = original else {
            return Err("Freeze did not append XForm".into());
        };
        let source = self.scene.summary()?;
        edited.transform.translation[2] += 0.4;
        self.transform_modifier_drafts
            .insert((ObjectId(1), edited.id), edited.clone());
        if !self.has_pending_drafts() || !self.is_dirty() {
            return Err(
                "XForm settings draft did not guard agents or mark the document dirty".into(),
            );
        }
        let expected = self
            .scene
            .preview_commands(vec![Command::SetModifier {
                object_id: ObjectId(1),
                modifier: Modifier::Transform(edited.clone()),
            }])?
            .digest()?;
        let journal = serde_json::to_value(self.scene.command_log_file()?)?;
        if self.save_to(directory.path().join("missing-xform-parent/failed.ezee"))
            || self.scene.summary()? != source
            || serde_json::to_value(self.scene.command_log_file()?)? != journal
            || self
                .transform_modifier_drafts
                .get(&(ObjectId(1), edited.id))
                != Some(&edited)
        {
            return Err(
                "Failed XForm settings Save changed source/history or lost the draft".into(),
            );
        }
        let settings_path = directory.path().join("xform-settings.ezee");
        if !self.save_to(settings_path.clone())
            || self.scene.digest()? != expected
            || Scene::open(settings_path)?.digest()? != expected
            || !self.transform_modifier_drafts.is_empty()
        {
            return Err("XForm settings Save/reopen differs from the pending settings".into());
        }
        self.action(Action::Undo);
        if self.scene.summary()?["digest"] != source["digest"] {
            return Err("XForm settings Undo did not restore the previous settings".into());
        }
        self.action(Action::Redo);
        if self.scene.digest()? != expected {
            return Err("XForm settings Redo did not restore the settings".into());
        }
        self.scene = transform_fixture(true)?;
        self.cancel_operation();
        self.sync_draft();
        self.modeling.freeze_bake_animation = true;
        self.activate_operation(crate::operation_panel::OperationKind::FreezeTransforms);
        self.frame_all();
        self.status = format!("{cases} Freeze/Reset cases: world pose, animation opt-ins, preview/Cancel/Apply, history, Save/reopen, failed Save and agent guards verified; XForm settings Save verified");
        Ok(())
    }
}

fn transform_fixture(animated: bool) -> Result<Scene, ezee_core::EzeeError> {
    let mut scene = Scene::default();
    let object_id = ObjectId(1);
    scene.execute(Command::CreateCube {
        name: "Freeze/Reset with editable XForm".into(),
        size: 2.0,
    })?;
    scene.execute(Command::UvBoxProject {
        object_id,
        tiles_per_meter: 1.0,
    })?;
    scene.execute(Command::AddBevel {
        object_id,
        name: "Bevel before XForm".into(),
        width: 0.14,
        segments: 2,
        profile: 0.5,
        edge_mask: vec![],
        vertex_mask: vec![],
    })?;
    scene.execute(Command::AddSubdivision {
        object_id,
        name: "Target-specific surface".into(),
        levels: 0,
        render_levels: 1,
    })?;
    let transform = Transform {
        translation: [1.5, -0.25, 0.5],
        rotation_degrees: [15.0, 30.0, 12.0],
        scale: [1.2, 0.8, 1.1],
    };
    scene.execute(Command::Transform {
        object_id,
        transform: transform.clone(),
    })?;
    if animated {
        for (frame, translation) in [(0.0, [0.0, 0.0, 0.0]), (20.0, [2.0, 1.0, 0.5])] {
            scene.execute(Command::SetTransformKeyframe {
                object_id,
                keyframe: ezee_core::TransformKeyframe {
                    frame,
                    transform: Transform {
                        translation,
                        ..transform.clone()
                    },
                    interpolation: ezee_core::Interpolation::Linear,
                },
            })?;
        }
        scene.execute(Command::SetFrame { frame: 10.0 })?;
    }
    Ok(scene)
}

type WorldPositions = Vec<(
    ezee_core::EvaluationTarget,
    Vec<(ezee_core::ComponentId, glam::Vec3)>,
)>;

fn world_positions(scene: &Scene) -> Result<WorldPositions, ezee_core::EzeeError> {
    let object = scene.object(ObjectId(1))?;
    let matrix = object.transform_at(scene.current_frame)?.matrix();
    [
        ezee_core::EvaluationTarget::Viewport,
        ezee_core::EvaluationTarget::Render,
    ]
    .into_iter()
    .map(|target| {
        let mesh = scene.evaluate_object_at(object.id, target, scene.current_frame)?;
        Ok((
            target,
            mesh.vertices
                .iter()
                .map(|vertex| {
                    (
                        vertex.id,
                        matrix.transform_point3(glam::Vec3::from(vertex.position)),
                    )
                })
                .collect(),
        ))
    })
    .collect()
}

fn compare_world_positions(
    before: &WorldPositions,
    after: &WorldPositions,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    if before.len() != after.len() {
        return Err("Freeze changed evaluation target count".into());
    }
    for ((before_target, before_vertices), (after_target, after_vertices)) in
        before.iter().zip(after)
    {
        if before_target != after_target || before_vertices.len() != after_vertices.len() {
            return Err("Freeze changed evaluated topology".into());
        }
        for ((before_id, before_position), (after_id, after_position)) in
            before_vertices.iter().zip(after_vertices)
        {
            if before_id != after_id || before_position.distance(*after_position) > 1e-4 {
                return Err("Freeze changed current-frame world placement".into());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        interaction::SelectionMode,
        operation_panel::{ModelingPreview, OperationKind, OperationParameters},
    };

    #[test]
    fn freeze_reset_native_commands_are_object_only_and_animation_is_explicit() {
        let scene = transform_fixture(true).unwrap();
        let mut parameters = OperationParameters::default();
        assert!(matches!(
            parameters.command(
                OperationKind::FreezeTransforms,
                SelectionMode::Object,
                scene.selection()
            ),
            Ok(Command::FreezeTransforms {
                bake_animation: false,
                ..
            })
        ));
        assert!(matches!(
            parameters.command(
                OperationKind::ResetTransforms,
                SelectionMode::Object,
                scene.selection()
            ),
            Ok(Command::ResetTransforms {
                clear_animation: false,
                ..
            })
        ));
        for mode in [
            SelectionMode::Vertex,
            SelectionMode::Edge,
            SelectionMode::Face,
        ] {
            for operation in [
                OperationKind::FreezeTransforms,
                OperationKind::ResetTransforms,
            ] {
                assert!(parameters
                    .command(operation, mode, scene.selection())
                    .is_err());
            }
        }
        parameters.freeze_bake_animation = true;
        parameters.reset_clear_animation = true;
        assert!(matches!(
            parameters.command(
                OperationKind::FreezeTransforms,
                SelectionMode::Object,
                scene.selection()
            ),
            Ok(Command::FreezeTransforms {
                bake_animation: true,
                ..
            })
        ));
        assert!(matches!(
            parameters.command(
                OperationKind::ResetTransforms,
                SelectionMode::Object,
                scene.selection()
            ),
            Ok(Command::ResetTransforms {
                clear_animation: true,
                ..
            })
        ));
    }

    #[test]
    fn freeze_preview_keeps_world_pose_and_source_history_for_both_evaluation_targets() {
        let scene = transform_fixture(false).unwrap();
        let before = scene.summary().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let mut preview = ModelingPreview::default();
        preview.update(
            &scene,
            Some(Command::FreezeTransforms {
                object_id: ObjectId(1),
                bake_animation: false,
            }),
            false,
        );
        let shown = preview.scene.as_ref().unwrap();
        compare_world_positions(
            &world_positions(&scene).unwrap(),
            &world_positions(shown).unwrap(),
        )
        .unwrap();
        assert!(preview.feedback.contains("World pose retained"));
        assert_eq!(
            shown.object(ObjectId(1)).unwrap().transform,
            Transform::default()
        );
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        preview.clear();
        assert!(preview.scene.is_none());
        assert_eq!(scene.summary().unwrap(), before);
    }

    #[test]
    fn native_animation_rejections_clear_stale_preview_and_preserve_committed_data() {
        let scene = transform_fixture(true).unwrap();
        let before = scene.summary().unwrap();
        let mut preview = ModelingPreview::default();
        preview.update(
            &scene,
            Some(Command::FreezeTransforms {
                object_id: ObjectId(1),
                bake_animation: true,
            }),
            false,
        );
        assert!(preview.scene.is_some());
        preview.update(
            &scene,
            Some(Command::FreezeTransforms {
                object_id: ObjectId(1),
                bake_animation: false,
            }),
            false,
        );
        assert!(preview.scene.is_none());
        assert!(preview.error.is_some());
        preview.update(
            &scene,
            Some(Command::ResetTransforms {
                object_id: ObjectId(1),
                clear_animation: true,
            }),
            false,
        );
        assert!(preview.scene.is_some());
        preview.update(
            &scene,
            Some(Command::ResetTransforms {
                object_id: ObjectId(1),
                clear_animation: false,
            }),
            false,
        );
        assert!(preview.scene.is_none());
        assert!(preview.error.is_some());
        assert_eq!(scene.summary().unwrap(), before);
    }

    #[test]
    fn xform_settings_save_is_atomic_and_reopens_with_target_flags_and_transform() {
        let mut scene = transform_fixture(false).unwrap();
        scene
            .execute(Command::FreezeTransforms {
                object_id: ObjectId(1),
                bake_animation: false,
            })
            .unwrap();
        let Modifier::Transform(mut edited) = scene
            .object(ObjectId(1))
            .unwrap()
            .modifiers
            .last()
            .unwrap()
            .clone()
        else {
            panic!("missing XForm")
        };
        edited.transform.translation = [0.25, 0.5, 0.75];
        edited.show_render = false;
        let source = scene.summary().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let command = Command::SetModifier {
            object_id: ObjectId(1),
            modifier: Modifier::Transform(edited.clone()),
        };
        assert!(crate::session::save_document(
            &mut scene,
            vec![command.clone()],
            &directory.path().join("missing-parent/failed.ezee")
        )
        .is_err());
        assert_eq!(scene.summary().unwrap(), source);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        let path = directory.path().join("settings.ezee");
        crate::session::save_document(&mut scene, vec![command], &path).unwrap();
        assert_eq!(
            Scene::open(path).unwrap().digest().unwrap(),
            scene.digest().unwrap()
        );
        assert_eq!(
            scene.object(ObjectId(1)).unwrap().modifiers.last(),
            Some(&Modifier::Transform(edited))
        );
        scene.undo().unwrap();
        assert_eq!(scene.digest().unwrap(), source["digest"].as_str().unwrap());
    }

    #[test]
    fn xform_invalid_numeric_draft_rolls_back_save_and_settings_remain_correctable() {
        let mut scene = transform_fixture(false).unwrap();
        scene
            .execute(Command::AddTransform {
                object_id: ObjectId(1),
                name: "Editable XForm".into(),
                transform: Transform::default(),
            })
            .unwrap();
        let Modifier::Transform(mut draft) = scene
            .object(ObjectId(1))
            .unwrap()
            .modifiers
            .last()
            .unwrap()
            .clone()
        else {
            panic!("missing XForm")
        };
        let source = scene.summary().unwrap();
        draft.transform.scale[1] = 0.0;
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("invalid.ezee");
        assert!(crate::session::save_document(
            &mut scene,
            vec![Command::SetModifier {
                object_id: ObjectId(1),
                modifier: Modifier::Transform(draft.clone())
            }],
            &path
        )
        .is_err());
        assert_eq!(scene.summary().unwrap(), source);
        assert!(!path.exists());
        draft.transform.scale[1] = 0.8;
        crate::session::save_document(
            &mut scene,
            vec![Command::SetModifier {
                object_id: ObjectId(1),
                modifier: Modifier::Transform(draft),
            }],
            &path,
        )
        .unwrap();
        assert_eq!(
            Scene::open(path).unwrap().digest().unwrap(),
            scene.digest().unwrap()
        );
    }
}
