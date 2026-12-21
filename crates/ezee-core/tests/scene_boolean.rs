use ezee_core::{
    boolean_general_mesh, BooleanModifier, Command, EvaluationTarget,
    GeneralBooleanMeshCandidateLimits, GeneralBooleanResultOperation as Operation, Interpolation,
    Material, Mesh, Modifier, ModifierId, ObjectId, Scene, Transform, TransformKeyframe,
};
use glam::Vec3;
use serde_json::json;

fn cubes(count: u64) -> Scene {
    let mut scene = Scene::default();
    for index in 0..count {
        scene
            .execute(Command::CreateCube {
                name: format!("Solid {index}"),
                size: 2.0,
            })
            .unwrap();
        scene
            .execute(Command::Transform {
                object_id: ObjectId(index + 1),
                transform: Transform {
                    translation: [index as f32 * 5.0, 0.0, 0.0],
                    ..Default::default()
                },
            })
            .unwrap();
    }
    scene
}

fn add(scene: &mut Scene, target: u64, operand: u64, operation: Operation) -> ModifierId {
    scene
        .execute(Command::AddBoolean {
            object_id: ObjectId(target),
            name: "Live CSG".into(),
            operand_object_id: ObjectId(operand),
            operation,
            operand_material_slot: None,
        })
        .unwrap();
    scene
        .object(ObjectId(target))
        .unwrap()
        .modifiers
        .last()
        .unwrap()
        .id()
}

fn evaluated(scene: &Scene, id: u64, frame: f32) -> Mesh {
    scene
        .evaluate_object_at(ObjectId(id), EvaluationTarget::Viewport, frame)
        .unwrap()
}

fn key(scene: &Scene, id: u64, frame: f32) -> String {
    scene
        .evaluation_key_at(ObjectId(id), EvaluationTarget::Viewport, frame)
        .unwrap()
}

fn assert_same_derived_geometry(actual: &Mesh, expected: &Mesh) {
    // Undo intentionally retains allocation high-water marks. A fresh Boolean
    // result therefore receives new derived IDs while its geometry and corner
    // attributes must still match. Never apply this relaxation to source data.
    assert_eq!(actual.vertices.len(), expected.vertices.len());
    assert_eq!(actual.faces.len(), expected.faces.len());
    for (a, b) in actual.vertices.iter().zip(&expected.vertices) {
        assert_eq!(a.position, b.position);
    }
    for (a, b) in actual.faces.iter().zip(&expected.faces) {
        let positions = |mesh: &Mesh, ids: &[ezee_core::ComponentId]| {
            ids.iter()
                .map(|id| {
                    mesh.vertices
                        .iter()
                        .find(|vertex| vertex.id == *id)
                        .unwrap()
                        .position
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            positions(actual, &a.vertices),
            positions(expected, &b.vertices)
        );
        assert_eq!(a.material_slot, b.material_slot);
        assert_eq!(actual.uv0.get(&a.id), expected.uv0.get(&b.id));
        assert_eq!(
            actual.corner_normals.get(&a.id),
            expected.corner_normals.get(&b.id)
        );
    }
}

fn tetrahedron(offset: f32) -> Mesh {
    let positions = [
        [offset, offset, offset],
        [offset + 2.0, offset, offset],
        [offset, offset + 2.0, offset],
        [offset, offset, offset + 2.0],
    ];
    let faces = [[1, 3, 2], [1, 2, 4], [1, 4, 3], [2, 3, 4]];
    serde_json::from_value(json!({
        "name": "Independent tetrahedron",
        "vertices": positions.iter().enumerate().map(|(i,p)| json!({"id":i+1,"position":p})).collect::<Vec<_>>(),
        "faces": faces.iter().enumerate().map(|(i,v)| json!({"id":i+5,"vertices":v})).collect::<Vec<_>>(),
        "next_component_id": 9
    }))
    .unwrap()
}

fn tetra_scene() -> Scene {
    let scene = cubes(2);
    let mut value = serde_json::to_value(scene).unwrap();
    for (id, offset) in [("1", 0.0), ("2", 0.25)] {
        let mut mesh = serde_json::to_value(tetrahedron(offset)).unwrap();
        mesh["next_component_id"] =
            value["contents"]["objects"][id]["mesh"]["next_component_id"].clone();
        value["contents"]["objects"][id]["mesh"] = mesh;
        value["contents"]["objects"][id]["transform"] =
            serde_json::to_value(Transform::default()).unwrap();
    }
    let scene: Scene = serde_json::from_value(value).unwrap();
    scene.validate().unwrap();
    scene
}

fn raw_boolean(scene: Scene, target: u64, operand: u64, enabled: bool) -> Scene {
    let mut value = serde_json::to_value(scene).unwrap();
    let object = &mut value["contents"]["objects"][target.to_string()];
    let modifiers = object["modifiers"].as_array_mut().unwrap();
    let id = modifiers.len() as u64 + 1;
    modifiers.push(
        serde_json::to_value(Modifier::Boolean(BooleanModifier {
            id: ModifierId(id),
            name: "Untrusted reference".into(),
            operand_object_id: ObjectId(operand),
            operation: Operation::Union,
            operand_material_slot: None,
            enabled,
            show_viewport: false,
            show_render: false,
        }))
        .unwrap(),
    );
    object["next_modifier_id"] = json!(id + 1);
    serde_json::from_value(value).unwrap()
}

fn assert_failed_atomically(scene: &mut Scene, command: Command) -> String {
    let bytes = serde_json::to_vec(scene).unwrap();
    let digest = scene.digest().unwrap();
    let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    let error = scene.execute(command).unwrap_err().to_string();
    assert_eq!(serde_json::to_vec(scene).unwrap(), bytes);
    assert_eq!(scene.digest().unwrap(), digest);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        journal
    );
    error
}

#[test]
fn ordinary_scene_branches_preserve_exact_object_mesh_key_info_and_cache() {
    let mut scene = cubes(1);
    scene
        .execute(Command::AddTransform {
            object_id: ObjectId(1),
            name: "Existing XForm".into(),
            transform: Transform {
                translation: [0.25, 0.5, 0.75],
                ..Default::default()
            },
        })
        .unwrap();
    let bytes = serde_json::to_vec(&scene).unwrap();
    let object = scene.object(ObjectId(1)).unwrap();
    for frame in [0.0, 6.0, 24.0] {
        for target in [EvaluationTarget::Viewport, EvaluationTarget::Render] {
            assert_eq!(
                scene
                    .evaluate_object_at(ObjectId(1), target, frame)
                    .unwrap(),
                object.evaluate_at(target, frame).unwrap()
            );
            assert_eq!(
                scene.evaluation_key_at(ObjectId(1), target, frame).unwrap(),
                object.evaluation_key_at(target, frame).unwrap()
            );
        }
        assert_eq!(
            serde_json::to_value(scene.evaluation_info_at(ObjectId(1), frame).unwrap()).unwrap(),
            serde_json::to_value(object.evaluation_info_at(frame).unwrap()).unwrap()
        );
    }
    assert!(object.evaluation_cache_stats().hits > 0);
    assert_eq!(serde_json::to_vec(&scene).unwrap(), bytes);
}

#[test]
fn all_three_operations_produce_real_geometry_without_source_or_history_changes() {
    for operation in [
        Operation::Union,
        Operation::Intersection,
        Operation::Difference,
    ] {
        let mut scene = tetra_scene();
        let target_source = scene.object(ObjectId(1)).unwrap().mesh.clone();
        let operand_source = scene.object(ObjectId(2)).unwrap().mesh.clone();
        add(&mut scene, 1, 2, operation);
        let bytes = serde_json::to_vec(&scene).unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let mesh = evaluated(&scene, 1, 0.0);
        let expected = boolean_general_mesh(
            &target_source,
            &operand_source,
            operation,
            GeneralBooleanMeshCandidateLimits::default(),
        )
        .unwrap();
        assert_eq!(mesh, expected);
        assert_eq!(mesh.validate().unwrap().boundary_edges, 0);
        assert!(!mesh.faces.is_empty());
        assert_ne!(mesh, target_source);
        assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, target_source);
        assert_eq!(scene.object(ObjectId(2)).unwrap().mesh, operand_source);
        assert_eq!(serde_json::to_vec(&scene).unwrap(), bytes);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        assert!(scene
            .object(ObjectId(1))
            .unwrap()
            .evaluate_at(EvaluationTarget::Viewport, 0.0)
            .unwrap_err()
            .to_string()
            .contains("scene"));
    }
}

#[test]
fn transitive_operand_transform_and_geometry_changes_invalidate_cached_root() {
    let mut scene = cubes(3);
    add(&mut scene, 2, 3, Operation::Union);
    add(&mut scene, 1, 2, Operation::Union);
    let original = evaluated(&scene, 1, 0.0);
    assert_eq!(original.faces.len(), 36);
    let original_key = key(&scene, 1, 0.0);
    let before = scene.object(ObjectId(1)).unwrap().evaluation_cache_stats();
    assert_eq!(evaluated(&scene, 1, 0.0), original);
    assert!(
        scene
            .object(ObjectId(1))
            .unwrap()
            .evaluation_cache_stats()
            .hits
            > before.hits
    );
    scene
        .execute(Command::Transform {
            object_id: ObjectId(3),
            transform: Transform {
                translation: [12.0, 0.25, 0.5],
                ..Default::default()
            },
        })
        .unwrap();
    assert_ne!(key(&scene, 1, 0.0), original_key);
    assert_ne!(evaluated(&scene, 1, 0.0), original);
    let translated_key = key(&scene, 1, 0.0);
    let translated = evaluated(&scene, 1, 0.0);
    scene
        .execute(Command::AddTransform {
            object_id: ObjectId(3),
            name: "Operand geometry".into(),
            transform: Transform {
                scale: [0.5, 0.5, 0.5],
                ..Default::default()
            },
        })
        .unwrap();
    assert_ne!(key(&scene, 1, 0.0), translated_key);
    assert_ne!(evaluated(&scene, 1, 0.0), translated);
    let fresh: Scene = serde_json::from_slice(&serde_json::to_vec(&scene).unwrap()).unwrap();
    assert_eq!(evaluated(&scene, 1, 0.0), evaluated(&fresh, 1, 0.0));
    assert_eq!(key(&scene, 1, 0.0), key(&fresh, 1, 0.0));
}

#[test]
fn shared_operand_dag_is_evaluated_once_per_top_level_request() {
    let mut scene = cubes(4);
    // The remote tool subtracts nothing from either disjoint branch. Sharing
    // it must not duplicate its evaluation or duplicate geometry in the root.
    add(&mut scene, 2, 4, Operation::Difference);
    add(&mut scene, 3, 4, Operation::Difference);
    add(&mut scene, 1, 2, Operation::Union);
    add(&mut scene, 1, 3, Operation::Union);
    let fresh: Scene = serde_json::from_slice(&serde_json::to_vec(&scene).unwrap()).unwrap();
    assert_eq!(
        fresh
            .object(ObjectId(4))
            .unwrap()
            .evaluation_cache_stats()
            .entries,
        0
    );
    let result = evaluated(&fresh, 1, 0.0);
    assert_eq!(result.faces.len(), 36);
    let shared = fresh.object(ObjectId(4)).unwrap().evaluation_cache_stats();
    assert_eq!(shared.misses, 1, "shared operand must evaluate once");
    assert_eq!(
        shared.hits, 0,
        "second branch should use the per-call memo directly"
    );
}

#[test]
fn relative_transform_and_explicit_frames_include_target_and_operand_animation() {
    let mut scene = cubes(2);
    for (id, starts, ends) in [
        (1, [0.0, 0.0, 0.0], [1.0, 0.5, 0.0]),
        (2, [5.0, 0.0, 0.0], [7.0, 1.0, 0.0]),
    ] {
        for (frame, translation) in [(0.0, starts), (24.0, ends)] {
            scene
                .execute(Command::SetTransformKeyframe {
                    object_id: ObjectId(id),
                    keyframe: TransformKeyframe {
                        frame,
                        transform: Transform {
                            translation,
                            rotation_degrees: if id == 1 {
                                [0.0, 0.0, 15.0]
                            } else {
                                [10.0, 5.0, 0.0]
                            },
                            scale: if id == 1 {
                                [1.2, 0.8, 1.1]
                            } else {
                                [0.6, 0.7, 0.8]
                            },
                        },
                        interpolation: Interpolation::Linear,
                    },
                })
                .unwrap();
        }
    }
    let target_source = scene.object(ObjectId(1)).unwrap().mesh.clone();
    add(&mut scene, 1, 2, Operation::Union);
    let bytes = serde_json::to_vec(&scene).unwrap();
    let mut keys = Vec::new();
    for frame in [0.0, 12.0, 24.0] {
        let target = scene
            .object(ObjectId(1))
            .unwrap()
            .transform_at(frame)
            .unwrap()
            .matrix();
        let operand = scene.object(ObjectId(2)).unwrap();
        let relative = target.inverse() * operand.transform_at(frame).unwrap().matrix();
        let mut transformed = operand.mesh.clone();
        for vertex in &mut transformed.vertices {
            vertex.position = relative
                .transform_point3(Vec3::from(vertex.position))
                .to_array();
        }
        let expected = boolean_general_mesh(
            &target_source,
            &transformed,
            Operation::Union,
            GeneralBooleanMeshCandidateLimits::default(),
        )
        .unwrap();
        assert_eq!(evaluated(&scene, 1, frame), expected);
        keys.push(key(&scene, 1, frame));
    }
    assert!(keys.windows(2).all(|pair| pair[0] != pair[1]));
    assert_eq!(serde_json::to_vec(&scene).unwrap(), bytes);
    assert_eq!(scene.current_frame, 0.0);
}

#[test]
fn boolean_in_mixed_stack_applies_prefix_and_keeps_operand_editable() {
    let mut scene = cubes(2);
    scene
        .execute(Command::AddTransform {
            object_id: ObjectId(1),
            name: "Before CSG".into(),
            transform: Transform {
                scale: [0.5, 0.5, 0.5],
                ..Default::default()
            },
        })
        .unwrap();
    let boolean_id = add(&mut scene, 1, 2, Operation::Union);
    let prefix = evaluated(&scene, 1, 0.0);
    scene
        .execute(Command::AddTransform {
            object_id: ObjectId(1),
            name: "After CSG".into(),
            transform: Transform {
                translation: [0.0, 2.0, 0.0],
                ..Default::default()
            },
        })
        .unwrap();
    let full = evaluated(&scene, 1, 0.0);
    assert_ne!(full, prefix);
    let operand = scene.object(ObjectId(2)).unwrap().clone();
    scene
        .execute(Command::ApplyModifier {
            object_id: ObjectId(1),
            modifier_id: boolean_id,
            target: EvaluationTarget::Viewport,
        })
        .unwrap();
    assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, prefix);
    assert_eq!(scene.object(ObjectId(1)).unwrap().modifiers.len(), 1);
    assert_eq!(evaluated(&scene, 1, 0.0), full);
    assert_eq!(*scene.object(ObjectId(2)).unwrap(), operand);
    scene.undo().unwrap();
    assert_same_derived_geometry(&evaluated(&scene, 1, 0.0), &full);
    assert_eq!(scene.object(ObjectId(1)).unwrap().modifiers.len(), 3);
    scene.redo().unwrap();
    assert_eq!(evaluated(&scene, 1, 0.0), full);
}

#[test]
fn material_mapping_uses_target_slot_or_fallback_and_keeps_corner_uvs() {
    let mut scene = cubes(2);
    for name in ["Target", "Cut", "Operand"] {
        scene
            .execute(Command::CreateMaterial {
                material: Material {
                    name: name.into(),
                    ..Default::default()
                },
            })
            .unwrap();
    }
    for (id, material) in [(1, "Target"), (1, "Cut"), (2, "Operand")] {
        scene
            .execute(Command::AddMaterialSlot {
                object_id: ObjectId(id),
                material: material.into(),
            })
            .unwrap();
    }
    for id in [1, 2] {
        let faces = scene
            .object(ObjectId(id))
            .unwrap()
            .mesh
            .faces
            .iter()
            .map(|face| face.id)
            .collect();
        scene
            .execute(Command::AssignFaceMaterial {
                object_id: ObjectId(id),
                face_ids: faces,
                slot: 0,
            })
            .unwrap();
    }
    let mut value = serde_json::to_value(&scene).unwrap();
    for id in ["1", "2"] {
        let mesh = &mut value["contents"]["objects"][id]["mesh"];
        let mut uvs = serde_json::Map::new();
        for face in mesh["faces"].as_array().unwrap() {
            uvs.insert(
                face["id"].as_u64().unwrap().to_string(),
                json!([[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]),
            );
        }
        mesh["uv0"] = json!(uvs);
    }
    let mut scene: Scene = serde_json::from_value(value).unwrap();
    scene
        .execute(Command::AddBoolean {
            object_id: ObjectId(1),
            name: "Mapped CSG".into(),
            operand_object_id: ObjectId(2),
            operation: Operation::Union,
            operand_material_slot: Some(1),
        })
        .unwrap();
    let mapped = evaluated(&scene, 1, 0.0);
    assert!(mapped
        .faces
        .iter()
        .any(|face| face.material_slot == Some(0)));
    assert!(mapped
        .faces
        .iter()
        .any(|face| face.material_slot == Some(1)));
    assert_eq!(mapped.uv0.len(), mapped.faces.len());
    assert!(mapped.corner_normals.is_empty());
    let Modifier::Boolean(mut boolean) = scene.object(ObjectId(1)).unwrap().modifiers[0].clone()
    else {
        panic!()
    };
    let mapped_key = key(&scene, 1, 0.0);
    boolean.operand_material_slot = None;
    scene
        .execute(Command::SetModifier {
            object_id: ObjectId(1),
            modifier: Modifier::Boolean(boolean.clone()),
        })
        .unwrap();
    let fallback = evaluated(&scene, 1, 0.0);
    assert_ne!(key(&scene, 1, 0.0), mapped_key);
    assert!(fallback
        .faces
        .iter()
        .any(|face| face.material_slot.is_none()));
    assert!(!fallback
        .faces
        .iter()
        .any(|face| face.material_slot == Some(1)));
    boolean.operand_material_slot = Some(2);
    assert!(assert_failed_atomically(
        &mut scene,
        Command::SetModifier {
            object_id: ObjectId(1),
            modifier: Modifier::Boolean(boolean)
        }
    )
    .contains("material slot"));
}

#[test]
fn viewport_render_flags_are_independent_and_do_not_reuse_bare_object_cache() {
    let mut scene = cubes(2);
    add(&mut scene, 1, 2, Operation::Union);
    let enabled = evaluated(&scene, 1, 0.0);
    let Modifier::Boolean(mut boolean) = scene.object(ObjectId(1)).unwrap().modifiers[0].clone()
    else {
        panic!()
    };
    boolean.show_viewport = false;
    scene
        .execute(Command::SetModifier {
            object_id: ObjectId(1),
            modifier: Modifier::Boolean(boolean.clone()),
        })
        .unwrap();
    assert_eq!(
        evaluated(&scene, 1, 0.0),
        scene.object(ObjectId(1)).unwrap().mesh
    );
    assert_eq!(
        scene
            .evaluate_object_at(ObjectId(1), EvaluationTarget::Render, 0.0)
            .unwrap(),
        enabled
    );
    boolean.enabled = false;
    scene
        .execute(Command::SetModifier {
            object_id: ObjectId(1),
            modifier: Modifier::Boolean(boolean),
        })
        .unwrap();
    assert_eq!(
        scene
            .evaluate_object_at(ObjectId(1), EvaluationTarget::Render, 0.0)
            .unwrap(),
        scene.object(ObjectId(1)).unwrap().mesh
    );
}

#[test]
fn cycle_missing_self_and_operand_delete_reject_atomically_including_muted_edges() {
    let mut scene = cubes(3);
    add(&mut scene, 1, 2, Operation::Union);
    add(&mut scene, 2, 3, Operation::Union);
    let error = assert_failed_atomically(
        &mut scene,
        Command::AddBoolean {
            object_id: ObjectId(3),
            name: "Cycle".into(),
            operand_object_id: ObjectId(1),
            operation: Operation::Union,
            operand_material_slot: None,
        },
    );
    assert!(
        error.contains("cycle") && error.contains("1 -> 2 -> 3 -> 1"),
        "{error}"
    );
    assert!(assert_failed_atomically(
        &mut scene,
        Command::Delete {
            object_id: ObjectId(3)
        }
    )
    .contains("missing operand"));
    for operand in [1, 999] {
        assert_failed_atomically(
            &mut scene,
            Command::AddBoolean {
                object_id: ObjectId(1),
                name: "Invalid".into(),
                operand_object_id: ObjectId(operand),
                operation: Operation::Union,
                operand_material_slot: None,
            },
        );
    }
    // Object 1 leads into the loop but is not itself part of this cycle.
    let error = raw_boolean(scene.clone(), 3, 2, false)
        .validate()
        .unwrap_err()
        .to_string();
    assert!(
        error.ends_with("Boolean dependency cycle: 2 -> 3 -> 2"),
        "{error}"
    );
    let muted_cycle = raw_boolean(scene.clone(), 3, 1, false);
    assert!(muted_cycle
        .validate()
        .unwrap_err()
        .to_string()
        .contains("cycle"));
    assert!(muted_cycle
        .evaluate_object_at(ObjectId(1), EvaluationTarget::Viewport, 0.0)
        .unwrap_err()
        .to_string()
        .contains("cycle"));
    let mut raw = raw_boolean(cubes(1), 1, 999, false);
    assert!(raw
        .validate()
        .unwrap_err()
        .to_string()
        .contains("missing operand"));
    // A prefix apply cannot delete/skip an invalid authored reference first.
    assert!(raw
        .execute(Command::ApplyModifier {
            object_id: ObjectId(1),
            modifier_id: ModifierId(1),
            target: EvaluationTarget::Viewport
        })
        .is_err());
}

#[test]
fn save_reopen_undo_redo_replay_and_remove_keep_live_references_consistent() {
    let mut scene = cubes(2);
    let original = scene.digest().unwrap();
    let id = add(&mut scene, 1, 2, Operation::Union);
    let mesh = evaluated(&scene, 1, 0.0);
    let digest = scene.digest().unwrap();
    let dependency = key(&scene, 1, 0.0);
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), original);
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), digest);
    assert_eq!(evaluated(&scene, 1, 0.0), mesh);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("live-boolean.ezee");
    scene.save(&path).unwrap();
    let reopened = Scene::open(&path).unwrap();
    assert_eq!(reopened.digest().unwrap(), digest);
    assert_eq!(key(&reopened, 1, 0.0), dependency);
    assert_eq!(evaluated(&reopened, 1, 0.0), mesh);
    let replayed = scene.command_log_file().unwrap().replay().unwrap();
    assert_eq!(replayed.digest().unwrap(), digest);
    assert_eq!(evaluated(&replayed, 1, 0.0), mesh);
    scene
        .execute(Command::RemoveModifier {
            object_id: ObjectId(1),
            modifier_id: id,
        })
        .unwrap();
    scene
        .execute(Command::Delete {
            object_id: ObjectId(2),
        })
        .unwrap();
    assert_eq!(scene.objects().len(), 1);
}

#[test]
fn malformed_reference_graphs_enforce_depth_and_total_edge_budgets_before_geometry() {
    let mut scene = cubes(65);
    // Raw fixtures make all references inactive, isolating graph qualification
    // from geometric growth and ensuring disabled edges still consume limits.
    for id in 1..65 {
        scene = raw_boolean(scene, id, id + 1, false);
    }
    let error = scene.validate().unwrap_err().to_string();
    assert!(error.contains("depth exceeds 64"), "{error}");
    let mut value = serde_json::to_value(cubes(2)).unwrap();
    let modifier = serde_json::to_value(Modifier::Boolean(BooleanModifier {
        id: ModifierId(1),
        name: "Reference budget".into(),
        operand_object_id: ObjectId(2),
        operation: Operation::Union,
        operand_material_slot: None,
        enabled: false,
        show_viewport: false,
        show_render: false,
    }))
    .unwrap();
    let object = &mut value["contents"]["objects"]["1"];
    object["modifiers"] = json!((1..=4097)
        .map(|id| {
            let mut item = modifier.clone();
            item["data"]["id"] = json!(id);
            item
        })
        .collect::<Vec<_>>());
    object["next_modifier_id"] = json!(4098);
    let scene: Scene = serde_json::from_value(value).unwrap();
    let error = scene.validate().unwrap_err().to_string();
    assert!(error.contains("4096 authored references"), "{error}");
}

#[test]
fn defaults_and_invalid_frame_errors_keep_modifier_contract_explicit() {
    let boolean: BooleanModifier =
        serde_json::from_value(json!({"id":1,"name":"CSG","operand_object_id":2,
        "operation":"difference"}))
        .unwrap();
    assert!(boolean.active(EvaluationTarget::Viewport) && boolean.active(EvaluationTarget::Render));
    assert_eq!(boolean.operand_material_slot, None);
    let mut scene = cubes(2);
    add(&mut scene, 1, 2, Operation::Union);
    for frame in [f32::NAN, f32::INFINITY, -1.0, 1_000_001.0] {
        assert!(scene
            .evaluate_object_at(ObjectId(1), EvaluationTarget::Viewport, frame)
            .is_err());
        assert!(scene
            .evaluation_key_at(ObjectId(1), EvaluationTarget::Viewport, frame)
            .is_err());
        assert!(scene.evaluation_info_at(ObjectId(1), frame).is_err());
    }
}
