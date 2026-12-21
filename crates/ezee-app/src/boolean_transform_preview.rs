//! Disposable object-transform scenes for live Boolean dependency evaluation.
//! The legacy model-matrix preview cannot update a cutter's dependent geometry.
use crate::{keymap::Action, object_transform_edit_command};
use ezee_core::{Modifier, ObjectId, Scene, Transform};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Key {
    project: uuid::Uuid,
    revision: u64,
    frame: u32,
    active: ObjectId,
    selected: Vec<ObjectId>,
    auto_key: bool,
    tool: Action,
    translation: [u32; 3],
    rotation: [u32; 3],
    scale: [u32; 3],
}

#[derive(Default)]
pub(crate) struct BooleanTransformPreview {
    key: Option<Key>,
    scene: Option<Scene>,
    error: Option<String>,
    #[cfg(test)]
    builds: usize,
}

impl BooleanTransformPreview {
    pub fn reset(&mut self) {
        self.key = None;
        self.scene = None;
        self.error = None;
    }

    /// Pass None outside Object mode. Idle Auto-key is not a transform edit.
    pub fn refresh(
        &mut self,
        source: &Scene,
        transform: Option<&Transform>,
        dirty: bool,
        auto_key: bool,
        tool: Action,
    ) {
        let Some((transform, active)) =
            transform.zip(source.selection().active_object).filter(|_| {
                dirty
                    && source.objects().values().any(|object| {
                        object
                            .modifiers
                            .iter()
                            .any(|modifier| matches!(modifier, Modifier::Boolean(_)))
                    })
            })
        else {
            self.reset();
            return;
        };
        let key = Key {
            project: source.project_id,
            revision: source.revision,
            frame: source.current_frame.to_bits(),
            active,
            selected: source.selected_objects().to_vec(),
            auto_key,
            tool,
            translation: transform.translation.map(f32::to_bits),
            rotation: transform.rotation_degrees.map(f32::to_bits),
            scale: transform.scale.map(f32::to_bits),
        };
        if self.key.as_ref() == Some(&key) {
            return;
        }
        // Failures are cached too. Never leave a previous valid scene paired
        // with a newer invalid draft or fall back to the matrix-only override.
        self.key = Some(key);
        self.scene = None;
        self.error = None;
        #[cfg(test)]
        {
            self.builds += 1;
        }
        let command =
            object_transform_edit_command(source, active, transform.clone(), auto_key, tool);
        match command.and_then(|command| source.preview_commands(vec![command])) {
            Ok(candidate) => self.scene = Some(candidate),
            Err(error) => self.error = Some(format!("Boolean transform preview: {error}")),
        }
    }

    pub fn scene(&self) -> Option<&Scene> {
        self.scene.as_ref()
    }

    /// Suppress the old model-matrix override whenever this path owns the
    /// draft, including errors that display the committed source instead.
    pub fn active(&self) -> bool {
        self.key.is_some()
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{selected_object_transform_command, transform_edit_command};
    use ezee_core::{
        Command, EvaluationTarget, GeneralBooleanResultOperation, Interpolation, TransformKeyframe,
    };

    fn fixture() -> Scene {
        let mut scene = Scene::default();
        for (name, size) in [("Target", 4.0), ("Cutter", 1.0)] {
            scene
                .execute(Command::CreateCube {
                    name: name.into(),
                    size,
                })
                .unwrap();
        }
        scene
            .execute(Command::AddBoolean {
                object_id: ObjectId(1),
                name: "Live cut".into(),
                operand_object_id: ObjectId(2),
                operation: GeneralBooleanResultOperation::Difference,
                operand_material_slot: None,
            })
            .unwrap();
        scene
            .execute(Command::SelectObject { id: ObjectId(2) })
            .unwrap();
        scene
    }

    fn evaluated(scene: &Scene, id: ObjectId) -> ezee_core::Mesh {
        scene
            .evaluate_object_at(id, EvaluationTarget::Viewport, scene.current_frame)
            .unwrap()
    }

    fn same_geometry(actual: &Scene, expected: &Scene) {
        for object in expected.objects().values() {
            assert_eq!(
                actual
                    .object(object.id)
                    .unwrap()
                    .transform_at(actual.current_frame)
                    .unwrap(),
                object.transform_at(expected.current_frame).unwrap()
            );
            assert_eq!(evaluated(actual, object.id), evaluated(expected, object.id));
        }
    }

    #[test]
    fn moving_cutter_or_target_reevaluates_dependency_and_matches_the_commit_command() {
        for moving in [ObjectId(1), ObjectId(2)] {
            let mut source = fixture();
            source
                .execute(Command::SelectObject { id: moving })
                .unwrap();
            let before = source.summary().unwrap();
            let journal = serde_json::to_value(source.command_log_file().unwrap()).unwrap();
            let original_result = evaluated(&source, ObjectId(1));
            let transform = Transform {
                translation: [0.5, 0.25, 0.125],
                ..Default::default()
            };
            let mut preview = BooleanTransformPreview::default();
            preview.refresh(&source, Some(&transform), true, false, Action::Move);
            assert!(
                preview.active() && preview.error().is_none(),
                "{:?}",
                preview.error()
            );
            let candidate = preview.scene().unwrap();
            assert_ne!(evaluated(candidate, ObjectId(1)), original_result);
            let mut committed = source.clone();
            committed
                .execute(transform_edit_command(&source, moving, transform, false))
                .unwrap();
            same_geometry(candidate, &committed);
            assert_eq!(source.summary().unwrap(), before);
            assert_eq!(
                serde_json::to_value(source.command_log_file().unwrap()).unwrap(),
                journal
            );
            assert_eq!(candidate.project_id, source.project_id);
            assert_eq!(candidate.revision, source.revision);
        }
    }

    #[test]
    fn auto_key_preview_edits_only_active_current_pose_and_keeps_base_and_other_keys() {
        let mut source = fixture();
        for (frame, x) in [(0.0, 0.0), (10.0, 0.5)] {
            source
                .execute(Command::SetTransformKeyframe {
                    object_id: ObjectId(2),
                    keyframe: TransformKeyframe {
                        frame,
                        transform: Transform {
                            translation: [x, 0.0, 0.0],
                            ..Default::default()
                        },
                        interpolation: Interpolation::Linear,
                    },
                })
                .unwrap();
        }
        source.execute(Command::SetFrame { frame: 5.0 }).unwrap();
        let original = source.object(ObjectId(2)).unwrap().clone();
        let transform = Transform {
            translation: [0.75, 0.25, 0.125],
            ..Default::default()
        };
        let mut preview = BooleanTransformPreview::default();
        preview.refresh(&source, Some(&transform), true, true, Action::Move);
        let candidate = preview.scene().unwrap();
        let object = candidate.object(ObjectId(2)).unwrap();
        assert_eq!(object.transform, original.transform);
        assert_eq!(object.transform_at(5.0).unwrap(), transform);
        assert_eq!(object.transform_keyframes.len(), 3);
        assert_eq!(
            object.transform_keyframes[0],
            original.transform_keyframes[0]
        );
        assert_eq!(
            object.transform_keyframes[2],
            original.transform_keyframes[1]
        );
        let mut committed = source.clone();
        committed
            .execute(transform_edit_command(
                &source,
                ObjectId(2),
                transform,
                true,
            ))
            .unwrap();
        same_geometry(candidate, &committed);
        assert_eq!(source.object(ObjectId(2)).unwrap(), &original);
    }

    #[test]
    fn multiselection_uses_shared_commit_helper_for_move_rotate_and_scale() {
        let mut source = fixture();
        source
            .execute(Command::SelectObjects {
                object_ids: vec![ObjectId(1), ObjectId(2)],
                operation: ezee_core::ObjectSelectionOperation::Replace,
                active_object: Some(ObjectId(2)),
            })
            .unwrap();
        for tool in [Action::Move, Action::Rotate, Action::Scale] {
            let transform = match tool {
                Action::Move => Transform {
                    translation: [0.5, 0.25, 0.125],
                    ..Default::default()
                },
                Action::Rotate => Transform {
                    rotation_degrees: [0.0, 0.0, 15.0],
                    ..Default::default()
                },
                _ => Transform {
                    scale: [1.25, 1.5, 0.75],
                    ..Default::default()
                },
            };
            let mut preview = BooleanTransformPreview::default();
            preview.refresh(&source, Some(&transform), true, false, tool);
            assert!(preview.error().is_none(), "{:?}", preview.error());
            let candidate = preview.scene().unwrap();
            let mut committed = source.clone();
            committed
                .execute(
                    selected_object_transform_command(&source, ObjectId(2), transform, tool)
                        .unwrap(),
                )
                .unwrap();
            same_geometry(candidate, &committed);
            assert_eq!(candidate.selected_objects(), source.selected_objects());
        }
    }

    #[test]
    fn saving_selected_target_and_cutter_matches_preview_and_reopen() {
        let mut source = fixture();
        source
            .execute(Command::SelectObjects {
                object_ids: vec![ObjectId(1), ObjectId(2)],
                operation: ezee_core::ObjectSelectionOperation::Replace,
                active_object: Some(ObjectId(1)),
            })
            .unwrap();
        let original = source.clone();
        let transform = Transform {
            translation: [0.5, -0.25, 0.125],
            ..Default::default()
        };
        let mut preview = BooleanTransformPreview::default();
        preview.refresh(&source, Some(&transform), true, false, Action::Move);
        let command =
            object_transform_edit_command(&source, ObjectId(1), transform, false, Action::Move)
                .unwrap();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("selected-boolean.ezee");
        let undo = source.undo_labels().len();
        crate::session::save_document(&mut source, vec![command], &path).unwrap();
        same_geometry(&source, preview.scene().unwrap());
        same_geometry(&Scene::open(&path).unwrap(), &source);
        assert_eq!(
            source.object(ObjectId(2)).unwrap().transform.translation,
            [0.5, -0.25, 0.125]
        );
        assert_eq!(source.undo_labels().len(), undo + 1);
        source.undo().unwrap();
        same_geometry(&source, &original);
    }

    #[test]
    fn invalid_preview_suppresses_matrix_override_and_caches_failure_until_input_changes() {
        let source = fixture();
        let original = source.summary().unwrap();
        let mut preview = BooleanTransformPreview::default();
        // A cutter larger than its target leaves an empty Difference.
        let invalid = Transform {
            scale: [10.0; 3],
            ..Default::default()
        };
        preview.refresh(&source, Some(&invalid), true, false, Action::Scale);
        assert!(preview.active() && preview.scene().is_none() && preview.error().is_some());
        assert_eq!(preview.builds, 1);
        for _ in 0..5 {
            preview.refresh(&source, Some(&invalid), true, false, Action::Scale);
        }
        assert_eq!(preview.builds, 1);
        assert_eq!(source.summary().unwrap(), original);
        preview.refresh(
            &source,
            Some(&Transform::default()),
            true,
            false,
            Action::Scale,
        );
        assert_eq!(preview.builds, 2);
        assert!(preview.scene().is_some() && preview.error().is_none());
    }

    #[test]
    fn exact_draft_cancel_and_idle_auto_key_clear_disposable_scene_without_source_history() {
        let source = fixture();
        let before = source.summary().unwrap();
        let journal = serde_json::to_value(source.command_log_file().unwrap()).unwrap();
        let undo = source.undo_labels().map(str::to_owned).collect::<Vec<_>>();
        let transform = Transform {
            translation: [0.13, -0.27, 0.39],
            ..Default::default()
        };
        let mut preview = BooleanTransformPreview::default();
        preview.refresh(&source, Some(&transform), true, false, Action::Move);
        for _ in 0..5 {
            preview.refresh(&source, Some(&transform), true, false, Action::Move);
        }
        assert_eq!(preview.builds, 1);
        preview.refresh(&source, Some(&transform), false, true, Action::Move);
        assert!(!preview.active() && preview.scene().is_none() && preview.error().is_none());
        assert_eq!(preview.builds, 1, "idle Auto-key must not evaluate");
        preview.refresh(&source, Some(&transform), true, false, Action::Move);
        preview.refresh(&source, None, true, false, Action::Move);
        assert!(!preview.active() && preview.scene().is_none());
        assert_eq!(source.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(source.command_log_file().unwrap()).unwrap(),
            journal
        );
        assert_eq!(
            source.undo_labels().collect::<Vec<_>>(),
            undo.iter().map(String::as_str).collect::<Vec<_>>()
        );
    }

    #[test]
    fn source_frame_selection_tool_auto_key_and_transform_bits_invalidate_cache() {
        let mut source = fixture();
        let mut transform = Transform::default();
        let mut preview = BooleanTransformPreview::default();
        preview.refresh(&source, Some(&transform), true, false, Action::Move);
        assert_eq!(preview.builds, 1);
        transform.translation[0] = -0.0;
        preview.refresh(&source, Some(&transform), true, false, Action::Move);
        assert_eq!(preview.builds, 2);
        for cause in [
            "project",
            "revision",
            "frame",
            "selection",
            "tool",
            "auto_key",
        ] {
            let mut changed = source.clone();
            let mut tool = Action::Move;
            let mut auto_key = false;
            match cause {
                "project" => changed.project_id = uuid::Uuid::new_v4(),
                "revision" => changed.revision += 1,
                "frame" => changed.current_frame = 1.0,
                "selection" => {
                    changed
                        .execute(Command::SelectObject { id: ObjectId(1) })
                        .unwrap();
                }
                "tool" => tool = Action::Rotate,
                "auto_key" => auto_key = true,
                _ => unreachable!(),
            }
            let before = preview.builds;
            preview.refresh(&changed, Some(&transform), true, auto_key, tool);
            assert_eq!(preview.builds, before + 1, "{cause}");
            preview.refresh(&source, Some(&transform), true, false, Action::Move);
        }
        source
            .execute(Command::RemoveModifier {
                object_id: ObjectId(1),
                modifier_id: source.object(ObjectId(1)).unwrap().modifiers[0].id(),
            })
            .unwrap();
        preview.refresh(&source, Some(&transform), true, false, Action::Move);
        assert!(!preview.active());
    }
}
