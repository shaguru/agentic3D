use ezee_core::{
    Command, CommandResult, ComponentId, EvaluationTarget, Interpolation, Material,
    MaterialProperty, Modifier, ModifierProperty, Object, ObjectId, PropertyKeyframe,
    PropertyTarget, PropertyValue, Scene, ShapeKeyId, ShapeKeyVertex, Transform, TransformChannels,
    TransformKeyframe,
};
use glam::{DMat4, DVec3, Vec3};

const OBJECT: ObjectId = ObjectId(1);

fn channels(mask: u8) -> TransformChannels {
    TransformChannels {
        translation: mask & 1 != 0,
        rotation: mask & 2 != 0,
        scale: mask & 4 != 0,
    }
}

fn pose() -> Transform {
    Transform {
        translation: [3.0, -2.0, 1.5],
        rotation_degrees: [17.0, 31.0, -23.0],
        scale: [1.8, 0.7, 1.2],
    }
}

fn retained(previous: &Transform, selected: TransformChannels) -> Transform {
    Transform {
        translation: if selected.translation {
            [0.0; 3]
        } else {
            previous.translation
        },
        rotation_degrees: if selected.rotation {
            [0.0; 3]
        } else {
            previous.rotation_degrees
        },
        scale: if selected.scale {
            [1.0; 3]
        } else {
            previous.scale
        },
    }
}

fn freeze(selected: TransformChannels, bake_animation: bool) -> Command {
    Command::FreezeTransformChannels {
        object_id: OBJECT,
        channels: selected,
        bake_animation,
    }
}

fn reset(selected: TransformChannels, clear_animation: bool) -> Command {
    Command::ResetTransformChannels {
        object_id: OBJECT,
        channels: selected,
        clear_animation,
    }
}

fn fixture() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Selective transform fixture".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::UvBoxProject {
            object_id: OBJECT,
            tiles_per_meter: 0.75,
        })
        .unwrap();
    scene
        .execute(Command::AddWeightedNormal {
            object_id: OBJECT,
            name: "Authored normal fixture".into(),
            strength: 0.75,
        })
        .unwrap();
    let normal_id = scene.object(OBJECT).unwrap().modifiers[0].id();
    scene
        .execute(Command::ApplyModifier {
            object_id: OBJECT,
            modifier_id: normal_id,
            target: EvaluationTarget::Viewport,
        })
        .unwrap();
    scene
        .execute(Command::AddTransform {
            object_id: OBJECT,
            name: "Different render stack".into(),
            transform: Transform {
                translation: [0.3, 0.1, -0.2],
                rotation_degrees: [-12.0, 9.0, 3.0],
                scale: [1.2, 0.85, 1.05],
            },
        })
        .unwrap();
    let mut modifier = scene.object(OBJECT).unwrap().modifiers[0].clone();
    let Modifier::Transform(settings) = &mut modifier else {
        panic!("XForm fixture")
    };
    settings.show_viewport = false;
    scene
        .execute(Command::SetModifier {
            object_id: OBJECT,
            modifier,
        })
        .unwrap();
    scene
        .execute(Command::CreateMaterial {
            material: Material {
                name: "Preserved material".into(),
                metallic: 0.2,
                ..Material::default()
            },
        })
        .unwrap();
    scene
        .execute(Command::AssignMaterial {
            object_id: OBJECT,
            material: "Preserved material".into(),
        })
        .unwrap();
    scene
        .execute(Command::AddMaterialSlot {
            object_id: OBJECT,
            material: "Preserved material".into(),
        })
        .unwrap();
    let face = scene.object(OBJECT).unwrap().mesh.faces[0].id;
    scene
        .execute(Command::AssignFaceMaterial {
            object_id: OBJECT,
            face_ids: vec![face],
            slot: 0,
        })
        .unwrap();
    scene
        .execute(Command::SelectFaces {
            object_id: OBJECT,
            face_ids: vec![face],
        })
        .unwrap();
    scene
}

fn state(scene: &Scene) -> serde_json::Value {
    serde_json::to_value(scene).unwrap()
}

fn journal(scene: &Scene) -> serde_json::Value {
    serde_json::to_value(scene.command_log_file().unwrap()).unwrap()
}

fn assert_near(a: DVec3, b: DVec3, relative: f64) {
    assert!(
        a.distance(b) <= relative * a.length().max(1.0),
        "{a:?} != {b:?}; distance {}",
        a.distance(b)
    );
}

// This compares independently evaluated geometry in world space, including
// authored inverse-transpose normals. It never decomposes the compensation.
fn assert_world_equal(before: &Object, after: &Object, frame: f32) {
    let old_matrix = before.transform_at(frame).unwrap().matrix();
    let new_matrix = after.transform_at(frame).unwrap().matrix();
    let old_normal = old_matrix.inverse().transpose();
    let new_normal = new_matrix.inverse().transpose();
    for target in [EvaluationTarget::Viewport, EvaluationTarget::Render] {
        let old = before.evaluate_at(target, frame).unwrap();
        let new = after.evaluate_at(target, frame).unwrap();
        assert_eq!(old.faces, new.faces);
        assert_eq!(old.uv0, new.uv0);
        assert_eq!(old.vertices.len(), new.vertices.len());
        for (a, b) in old.vertices.iter().zip(&new.vertices) {
            assert_eq!(a.id, b.id);
            assert_near(
                old_matrix
                    .transform_point3(Vec3::from(a.position))
                    .as_dvec3(),
                new_matrix
                    .transform_point3(Vec3::from(b.position))
                    .as_dvec3(),
                3.0e-5,
            );
        }
        assert!(!old.corner_normals.is_empty());
        assert_eq!(old.corner_normals.len(), new.corner_normals.len());
        for (face, normals) in &old.corner_normals {
            for (a, b) in normals.iter().zip(&new.corner_normals[face]) {
                assert_near(
                    old_normal
                        .transform_vector3(Vec3::from(*a))
                        .normalize()
                        .as_dvec3(),
                    new_normal
                        .transform_vector3(Vec3::from(*b))
                        .normalize()
                        .as_dvec3(),
                    3.0e-5,
                );
            }
        }
    }
}

fn assert_compensation_matrix(before: &Object, after: &Object, frame: f32) {
    let mut compensation = DMat4::IDENTITY;
    for modifier in &after.modifiers[before.modifiers.len()..] {
        let Modifier::Transform(settings) = modifier else {
            panic!("freeze must use existing XForms")
        };
        assert!(settings.enabled && settings.show_viewport && settings.show_render);
        compensation = settings.transform.matrix().as_dmat4() * compensation;
    }
    let old = before.transform_at(frame).unwrap().matrix().as_dmat4();
    let new = after.transform_at(frame).unwrap().matrix().as_dmat4() * compensation;
    for (expected, actual) in old.to_cols_array().into_iter().zip(new.to_cols_array()) {
        assert!(
            (expected - actual).abs() < 3.0e-5 * expected.abs().max(1.0),
            "matrix entry {expected} != {actual}"
        );
    }
    for (expected, actual) in old
        .inverse()
        .transpose()
        .to_cols_array()
        .into_iter()
        .zip(new.inverse().transpose().to_cols_array())
    {
        assert!((expected - actual).abs() < 3.0e-5 * expected.abs().max(1.0));
    }
}

fn assert_preserved(before: &Object, after: &Object) {
    assert_eq!(after.mesh, before.mesh);
    assert_eq!(after.shape_keys, before.shape_keys);
    assert_eq!(after.material, before.material);
    assert_eq!(after.material_slots, before.material_slots);
    assert_eq!(
        after.modifier_property_tracks,
        before.modifier_property_tracks
    );
    assert_eq!(
        &after.modifiers[..before.modifiers.len()],
        before.modifiers.as_slice()
    );
}

#[test]
fn all_seven_freeze_masks_preserve_world_geometry_normals_source_and_existing_stack() {
    let base = fixture();
    for mask in 1..=7 {
        let mut scene = base.clone();
        scene
            .execute(Command::Transform {
                object_id: OBJECT,
                transform: pose(),
            })
            .unwrap();
        let before = scene.object(OBJECT).unwrap().clone();
        let selection = serde_json::to_value(scene.selection()).unwrap();
        let materials = scene.materials().clone();
        let selected = channels(mask);
        let result = scene.execute(freeze(selected, false)).unwrap();
        let CommandResult::TransformChannelsFrozen {
            object_id,
            channels: reported,
            modifier_ids,
            animation_baked,
        } = &result.results[0]
        else {
            panic!("selective freeze result")
        };
        assert_eq!(*object_id, OBJECT);
        assert_eq!(*reported, selected);
        assert!(!animation_baked);
        assert_eq!(result.changed_ids, [OBJECT]);
        let after = scene.object(OBJECT).unwrap();
        assert_eq!(after.transform, retained(&pose(), selected));
        assert_preserved(&before, after);
        assert_eq!(scene.materials(), &materials);
        assert_eq!(serde_json::to_value(scene.selection()).unwrap(), selection);
        let appended = &after.modifiers[before.modifiers.len()..];
        assert_eq!(
            modifier_ids,
            &appended.iter().map(Modifier::id).collect::<Vec<_>>()
        );
        assert_eq!(appended.len(), if mask == 2 || mask == 3 { 2 } else { 1 });
        assert_compensation_matrix(&before, after, 0.0);
        assert_world_equal(&before, after, 0.0);
    }
}

#[test]
fn randomized_positive_nonuniform_trs_preserve_every_mask_in_both_evaluations() {
    let base = fixture();
    let mut seed = 0x79b2_ef15_u32;
    let mut sample = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        f64::from(seed) / f64::from(u32::MAX)
    };
    for _ in 0..16 {
        let transform = Transform {
            translation: std::array::from_fn(|_| (sample() * 20.0 - 10.0) as f32),
            rotation_degrees: std::array::from_fn(|_| (sample() * 340.0 - 170.0) as f32),
            scale: std::array::from_fn(|_| (0.3 + sample() * 3.7) as f32),
        };
        for mask in 1..=7 {
            let mut scene = base.clone();
            scene
                .execute(Command::Transform {
                    object_id: OBJECT,
                    transform: transform.clone(),
                })
                .unwrap();
            let before = scene.object(OBJECT).unwrap().clone();
            scene.execute(freeze(channels(mask), false)).unwrap();
            let after = scene.object(OBJECT).unwrap();
            assert_eq!(after.transform, retained(&transform, channels(mask)));
            assert_compensation_matrix(&before, after, 0.0);
            assert_world_equal(&before, after, 0.0);
        }
    }
}

#[test]
fn rotation_freeze_retaining_nonuniform_scale_expresses_shear_with_two_trs_factors() {
    let mut scene = fixture();
    let transform = Transform {
        translation: [2.0, 3.0, -4.0],
        rotation_degrees: [0.0, 0.0, 45.0],
        scale: [2.0, 0.5, 1.2],
    };
    scene
        .execute(Command::Transform {
            object_id: OBJECT,
            transform: transform.clone(),
        })
        .unwrap();
    let before = scene.object(OBJECT).unwrap().clone();
    let required = retained(&transform, channels(2)).matrix().inverse() * transform.matrix();
    // A single rotation times diagonal scale has orthogonal basis columns.
    assert!(
        required
            .x_axis
            .truncate()
            .dot(required.y_axis.truncate())
            .abs()
            > 0.5
    );
    scene.execute(freeze(channels(2), false)).unwrap();
    let after = scene.object(OBJECT).unwrap();
    assert_eq!(after.modifiers.len(), before.modifiers.len() + 2);
    assert_eq!(after.transform.translation, transform.translation);
    assert_eq!(after.transform.scale, transform.scale);
    assert_compensation_matrix(&before, after, 0.0);
    assert_world_equal(&before, after, 0.0);
}

#[test]
fn all_seven_reset_masks_only_change_selected_object_fields() {
    let base = fixture();
    for mask in 1..=7 {
        let mut scene = base.clone();
        scene
            .execute(Command::Transform {
                object_id: OBJECT,
                transform: pose(),
            })
            .unwrap();
        let before = scene.object(OBJECT).unwrap().clone();
        let result = scene.execute(reset(channels(mask), false)).unwrap();
        assert!(matches!(
            result.results[0],
            CommandResult::TransformChannelsReset {
                object_id: OBJECT,
                animation_cleared: false,
                ..
            }
        ));
        assert_eq!(result.changed_ids, [OBJECT]);
        let after = scene.object(OBJECT).unwrap();
        assert_eq!(after.transform, retained(&pose(), channels(mask)));
        assert_preserved(&before, after);
        assert_eq!(after.modifiers, before.modifiers);
        for target in [EvaluationTarget::Viewport, EvaluationTarget::Render] {
            assert_eq!(
                before.evaluate_at(target, 0.0).unwrap(),
                after.evaluate_at(target, 0.0).unwrap()
            );
        }
    }
}

fn add_animation(scene: &mut Scene) {
    scene
        .execute(Command::AddShapeKey {
            object_id: OBJECT,
            name: "Preserved lift".into(),
        })
        .unwrap();
    scene
        .execute(Command::SetShapeKeyVertices {
            object_id: OBJECT,
            shape_key_id: ShapeKeyId(1),
            vertices: vec![ShapeKeyVertex {
                vertex_id: ComponentId(7),
                position: [1.0, 1.0, 1.6],
            }],
        })
        .unwrap();
    let modifier_id = scene.object(OBJECT).unwrap().modifiers[0].id();
    for (frame, weight, x, roughness, transform) in [
        (0.0, 0.0, 0.1, 0.2, Transform::default()),
        (10.0, 1.0, 0.8, 0.7, pose()),
    ] {
        scene
            .execute(Command::SetShapeKeyKeyframe {
                object_id: OBJECT,
                shape_key_id: ShapeKeyId(1),
                frame,
                weight,
                interpolation: Interpolation::Linear,
            })
            .unwrap();
        for (target, value) in [
            (
                PropertyTarget::Modifier {
                    object_id: OBJECT,
                    modifier_id,
                    property: ModifierProperty::TransformTranslationX,
                },
                x,
            ),
            (
                PropertyTarget::Material {
                    material: "Preserved material".into(),
                    property: MaterialProperty::Roughness,
                },
                roughness,
            ),
        ] {
            scene
                .execute(Command::SetPropertyKeyframe {
                    target,
                    keyframe: PropertyKeyframe {
                        frame,
                        value: PropertyValue::Scalar(value),
                        interpolation: Interpolation::Linear,
                    },
                })
                .unwrap();
        }
        scene
            .execute(Command::SetTransformKeyframe {
                object_id: OBJECT,
                keyframe: TransformKeyframe {
                    frame,
                    transform,
                    interpolation: Interpolation::Linear,
                },
            })
            .unwrap();
    }
    scene.execute(Command::SetFrame { frame: 3.5 }).unwrap();
}

#[test]
fn animated_selective_commands_require_explicit_gates_and_retain_sampled_unselected_groups() {
    let mut base = fixture();
    add_animation(&mut base);
    for selected in [channels(2), channels(5)] {
        for freeze_operation in [true, false] {
            let mut scene = base.clone();
            let before_state = state(&scene);
            let before_log = journal(&scene);
            let command = if freeze_operation {
                freeze(selected, false)
            } else {
                reset(selected, false)
            };
            let error = scene.execute(command).unwrap_err().to_string();
            assert!(error.contains(if freeze_operation {
                "bake_animation=true"
            } else {
                "clear_animation=true"
            }));
            assert_eq!(state(&scene), before_state);
            assert_eq!(journal(&scene), before_log);
            let before = scene.object(OBJECT).unwrap().clone();
            let sampled = before.transform_at(3.5).unwrap();
            let property_tracks = scene.property_tracks();
            let result = scene
                .execute(if freeze_operation {
                    freeze(selected, true)
                } else {
                    reset(selected, true)
                })
                .unwrap();
            let after = scene.object(OBJECT).unwrap();
            assert_eq!(after.transform, retained(&sampled, selected));
            assert!(after.transform_keyframes.is_empty());
            assert_preserved(&before, after);
            assert_eq!(scene.property_tracks(), property_tracks);
            if freeze_operation {
                assert!(matches!(
                    result.results[0],
                    CommandResult::TransformChannelsFrozen {
                        animation_baked: true,
                        ..
                    }
                ));
                assert_world_equal(&before, after, 3.5);
                assert_compensation_matrix(&before, after, 3.5);
                // Shape and modifier property animation continue under a static
                // current-frame object pose after the transform track is baked.
                let mut sampled_before = before.clone();
                sampled_before.transform = sampled;
                sampled_before.transform_keyframes.clear();
                for frame in [0.0, 2.0, 7.5, 10.0] {
                    assert_world_equal(&sampled_before, after, frame);
                }
            } else {
                assert!(matches!(
                    result.results[0],
                    CommandResult::TransformChannelsReset {
                        animation_cleared: true,
                        ..
                    }
                ));
                assert_eq!(after.modifiers, before.modifiers);
            }
        }
    }
}

#[test]
fn all_channel_operations_delegate_legacy_stack_and_allocator_behavior_exactly() {
    for identity in [true, false] {
        let mut base = fixture();
        if !identity {
            base.execute(Command::Transform {
                object_id: OBJECT,
                transform: pose(),
            })
            .unwrap();
        }
        for freeze_operation in [true, false] {
            let mut legacy = base.clone();
            let mut selective = base.clone();
            let legacy_result = legacy
                .execute(if freeze_operation {
                    Command::FreezeTransforms {
                        object_id: OBJECT,
                        bake_animation: false,
                    }
                } else {
                    Command::ResetTransforms {
                        object_id: OBJECT,
                        clear_animation: false,
                    }
                })
                .unwrap();
            let selective_result = selective
                .execute(if freeze_operation {
                    freeze(TransformChannels::default(), false)
                } else {
                    reset(TransformChannels::default(), false)
                })
                .unwrap();
            assert_eq!(state(&legacy), state(&selective));
            assert_eq!(legacy.digest().unwrap(), selective.digest().unwrap());
            if freeze_operation {
                let CommandResult::TransformsFrozen {
                    modifier_id,
                    animation_baked,
                    ..
                } = legacy_result.results[0]
                else {
                    panic!()
                };
                let CommandResult::TransformChannelsFrozen {
                    modifier_ids,
                    animation_baked: selected_baked,
                    ..
                } = &selective_result.results[0]
                else {
                    panic!()
                };
                assert_eq!(modifier_ids, &modifier_id.into_iter().collect::<Vec<_>>());
                assert_eq!(*selected_baked, animation_baked);
            }
        }
    }
    assert_eq!(
        serde_json::to_string(&Command::FreezeTransforms {
            object_id: OBJECT,
            bake_animation: false
        })
        .unwrap(),
        r#"{"command":"scene.freeze_transforms","args":{"object_id":1,"bake_animation":false}}"#
    );
}

#[test]
fn identity_selected_channels_do_not_allocate_compensation_and_empty_masks_reject_atomically() {
    let base = fixture();
    for mask in 1..=7 {
        let mut scene = base.clone();
        let before = scene.object(OBJECT).unwrap().clone();
        let result = scene.execute(freeze(channels(mask), false)).unwrap();
        let CommandResult::TransformChannelsFrozen { modifier_ids, .. } = &result.results[0] else {
            panic!()
        };
        assert!(modifier_ids.is_empty());
        assert_eq!(*scene.object(OBJECT).unwrap(), before);
    }
    let mut selected_identity = base.clone();
    selected_identity
        .execute(Command::Transform {
            object_id: OBJECT,
            transform: Transform {
                scale: [2.0, 0.5, 3.0],
                ..Transform::default()
            },
        })
        .unwrap();
    let before = selected_identity.object(OBJECT).unwrap().clone();
    selected_identity
        .execute(freeze(channels(3), false))
        .unwrap();
    assert_eq!(*selected_identity.object(OBJECT).unwrap(), before);
    for command in [freeze(channels(0), false), reset(channels(0), false)] {
        let mut scene = base.clone();
        let before = state(&scene);
        let log = journal(&scene);
        assert!(scene
            .execute(command)
            .unwrap_err()
            .to_string()
            .contains("at least one transform channel"));
        assert_eq!(state(&scene), before);
        assert_eq!(journal(&scene), log);
    }
    assert!(TransformChannels::default().is_all());
    assert!(channels(0).is_empty());
    assert_eq!(
        serde_json::from_str::<TransformChannels>("{}").unwrap(),
        TransformChannels::default()
    );
    assert_eq!(
        serde_json::from_str::<TransformChannels>(r#"{"translation":false}"#).unwrap(),
        channels(6)
    );
    assert!(serde_json::from_str::<TransformChannels>(r#"{"shear":true}"#).is_err());
}

#[test]
fn selective_dry_run_history_save_replay_and_branch_allocation_are_exact() {
    let mut scene = fixture();
    scene
        .execute(Command::Transform {
            object_id: OBJECT,
            transform: pose(),
        })
        .unwrap();
    let command = freeze(channels(3), false);
    let before = state(&scene);
    let log = journal(&scene);
    let dry = scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![command.clone()],
            true,
        )
        .unwrap();
    assert_eq!(state(&scene), before);
    assert_eq!(journal(&scene), log);
    let applied = scene.execute(command.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(&dry.results).unwrap(),
        serde_json::to_value(&applied.results).unwrap()
    );
    assert_eq!(dry.changed_ids, [OBJECT]);
    let frozen = scene.digest().unwrap();
    scene.undo().unwrap();
    assert_eq!(scene.object(OBJECT).unwrap().transform, pose());
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), frozen);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("selective.ezee");
    scene.save(&path).unwrap();
    assert_eq!(Scene::open(path).unwrap().digest().unwrap(), frozen);
    assert_eq!(
        scene
            .command_log_file()
            .unwrap()
            .replay()
            .unwrap()
            .digest()
            .unwrap(),
        frozen
    );
    let CommandResult::TransformChannelsFrozen {
        modifier_ids: first_ids,
        ..
    } = &applied.results[0]
    else {
        panic!()
    };
    scene.undo().unwrap();
    let result = scene.execute(command).unwrap();
    let CommandResult::TransformChannelsFrozen {
        modifier_ids: next_ids,
        ..
    } = &result.results[0]
    else {
        panic!()
    };
    assert_eq!(first_ids.len(), 2);
    assert_eq!(next_ids.len(), 2);
    assert!(next_ids.iter().all(|id| *id > *first_ids.last().unwrap()));

    let before_reset = scene.digest().unwrap();
    let reset_command = reset(channels(4), false);
    let reset_dry = scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![reset_command.clone()],
            true,
        )
        .unwrap();
    assert_eq!(scene.digest().unwrap(), before_reset);
    let reset_applied = scene.execute(reset_command).unwrap();
    assert_eq!(
        serde_json::to_value(reset_dry.results).unwrap(),
        serde_json::to_value(reset_applied.results).unwrap()
    );
    let reset_digest = scene.digest().unwrap();
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before_reset);
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), reset_digest);
    assert_eq!(
        scene
            .command_log_file()
            .unwrap()
            .replay()
            .unwrap()
            .digest()
            .unwrap(),
        reset_digest
    );
}

#[test]
fn second_factor_allocator_failure_and_unrepresentable_bounds_leave_all_state_unchanged() {
    let mut base = fixture();
    base.execute(Command::Transform {
        object_id: OBJECT,
        transform: pose(),
    })
    .unwrap();
    for next_id in [u64::MAX, u64::MAX - 1] {
        let mut value = state(&base);
        value["contents"]["objects"]["1"]["next_modifier_id"] = serde_json::json!(next_id);
        let mut scene: Scene = serde_json::from_value(value).unwrap();
        scene.validate().unwrap();
        let before = state(&scene);
        let log = journal(&scene);
        assert!(scene
            .execute(freeze(channels(2), false))
            .unwrap_err()
            .to_string()
            .contains("modifier ID space exhausted"));
        assert_eq!(state(&scene), before);
        assert_eq!(journal(&scene), log);
    }
    let mut scene = fixture();
    scene
        .execute(Command::Transform {
            object_id: OBJECT,
            transform: Transform {
                scale: [2.0e-6, 1.0e20, 1.0],
                ..pose()
            },
        })
        .unwrap();
    let before = state(&scene);
    let log = journal(&scene);
    assert!(scene
        .execute(freeze(channels(2), false))
        .unwrap_err()
        .to_string()
        .contains("finite existing XForm bounds"));
    assert_eq!(state(&scene), before);
    assert_eq!(journal(&scene), log);
    for command in [
        Command::FreezeTransformChannels {
            object_id: ObjectId(999),
            channels: channels(2),
            bake_animation: false,
        },
        Command::ResetTransformChannels {
            object_id: ObjectId(999),
            channels: channels(4),
            clear_animation: false,
        },
    ] {
        assert!(scene.execute(command).is_err());
        assert_eq!(state(&scene), before);
        assert_eq!(journal(&scene), log);
    }
}

#[test]
fn uniform_retained_scale_uses_one_factor_and_reciprocal_scale_can_be_balanced() {
    for scale in [[3.5; 3], [1.0e7, 1.0e5, 2.0e6]] {
        let mut scene = fixture();
        scene
            .execute(Command::Transform {
                object_id: OBJECT,
                transform: Transform { scale, ..pose() },
            })
            .unwrap();
        let before = scene.object(OBJECT).unwrap().clone();
        let result = scene.execute(freeze(channels(2), false)).unwrap();
        let CommandResult::TransformChannelsFrozen { modifier_ids, .. } = &result.results[0] else {
            panic!()
        };
        assert_eq!(modifier_ids.len(), if scale[0] == scale[1] { 1 } else { 2 });
        let after = scene.object(OBJECT).unwrap();
        assert_compensation_matrix(&before, after, 0.0);
        assert_world_equal(&before, after, 0.0);
        for modifier in &after.modifiers[before.modifiers.len()..] {
            let Modifier::Transform(settings) = modifier else {
                panic!()
            };
            assert!(settings.transform.scale.iter().all(|value| *value > 1.0e-6));
        }
    }
}
