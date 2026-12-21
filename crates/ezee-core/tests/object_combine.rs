use ezee_core::{
    Command, CommandResult, ComponentId as Id, EvaluationTarget, GeneralBooleanResultOperation,
    Interpolation, ObjectId, Scene, ShapeKeyId, ShapeKeyVertex, Transform, TransformKeyframe,
};
use glam::Vec3;

fn plane(scene: &mut Scene, name: &str) -> ObjectId {
    scene
        .execute(Command::CreatePlane {
            name: name.into(),
            width: 2.0,
            length: 2.0,
            segments_x: 1,
            segments_y: 1,
        })
        .unwrap();
    scene.selection().active_object.unwrap()
}

fn boolean_combine_fixture() -> Scene {
    let mut scene = Scene::default();
    for index in 0..3 {
        scene
            .execute(Command::CreateCube {
                name: format!("Boolean combine {index}"),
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
        .execute(Command::AddBoolean {
            object_id: ObjectId(1),
            name: "Live union".into(),
            operand_object_id: ObjectId(2),
            operation: GeneralBooleanResultOperation::Union,
            operand_material_slot: None,
        })
        .unwrap();
    scene
}

#[test]
fn detach_closed_source_copy_keeps_live_boolean_reference_and_rejects_open_partial() {
    let mut scene = boolean_combine_fixture();
    let expected = scene
        .evaluate_object_at(ObjectId(1), EvaluationTarget::Viewport, 0.0)
        .unwrap();
    let source = scene.object(ObjectId(1)).unwrap().clone();
    let tool = scene.object(ObjectId(2)).unwrap().clone();
    let faces = source.mesh.faces.iter().map(|face| face.id).collect();
    let result = scene
        .execute(Command::DetachFaces {
            object_id: ObjectId(1),
            face_ids: faces,
            name: "Live detached copy".into(),
            copy: true,
        })
        .unwrap();
    let CommandResult::ObjectDetached {
        object_id: detached,
        ..
    } = result.results[0]
    else {
        panic!()
    };
    assert_eq!(
        scene
            .evaluate_object_at(detached, EvaluationTarget::Viewport, 0.0)
            .unwrap(),
        expected
    );
    assert_eq!(*scene.object(ObjectId(1)).unwrap(), source);
    assert_eq!(*scene.object(ObjectId(2)).unwrap(), tool);
    let bytes = serde_json::to_vec(&scene).unwrap();
    let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    assert!(scene
        .execute(Command::DetachFaces {
            object_id: ObjectId(1),
            face_ids: vec![source.mesh.faces[0].id],
            name: "Invalid open Boolean input".into(),
            copy: true
        })
        .is_err());
    assert_eq!(serde_json::to_vec(&scene).unwrap(), bytes);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        journal
    );
}

#[test]
fn attach_into_live_boolean_validates_final_scene_and_keeps_tool_reference() {
    let mut scene = boolean_combine_fixture();
    let operand = scene.object(ObjectId(2)).unwrap().clone();
    scene
        .execute(Command::AttachObjects {
            target_object_id: ObjectId(1),
            object_ids: vec![ObjectId(3)],
            bake_evaluated: false,
            evaluation_target: EvaluationTarget::Viewport,
        })
        .unwrap();
    let output = scene
        .evaluate_object_at(ObjectId(1), EvaluationTarget::Viewport, 0.0)
        .unwrap();
    assert_eq!(output.validate().unwrap().boundary_edges, 0);
    assert_eq!(output.faces.len(), 36);
    assert_eq!(scene.object(ObjectId(1)).unwrap().modifiers.len(), 1);
    assert_eq!(*scene.object(ObjectId(2)).unwrap(), operand);
    assert!(scene.object(ObjectId(3)).is_err());
    scene.undo().unwrap();
    assert!(scene.object(ObjectId(3)).is_ok());
    scene.redo().unwrap();
    assert_eq!(
        scene
            .evaluate_object_at(ObjectId(1), EvaluationTarget::Viewport, 0.0)
            .unwrap(),
        output
    );
}

#[test]
fn detach_moves_or_copies_faces_with_attributes_and_atomic_history() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Sheet".into(),
            size: 2.0,
        })
        .unwrap();
    let object_id = ObjectId(1);
    scene
        .execute(Command::UvBoxProject {
            object_id,
            tiles_per_meter: 1.0,
        })
        .unwrap();
    let source = scene.object(object_id).unwrap().mesh.clone();
    let execution = scene
        .execute(Command::DetachFaces {
            object_id,
            face_ids: vec![Id(9)],
            name: "Detached patch".into(),
            copy: false,
        })
        .unwrap();
    let CommandResult::ObjectDetached {
        object_id: detached,
        source_removed,
        source_change,
        ..
    } = &execution.results[0]
    else {
        panic!("wrong result")
    };
    assert!(!source_removed);
    assert!(source_change.is_some());
    assert_eq!(scene.object(*detached).unwrap().mesh.faces.len(), 1);
    assert_eq!(scene.object(object_id).unwrap().mesh.faces.len(), 5);
    assert_eq!(scene.object(*detached).unwrap().mesh.uv0.len(), 1);
    assert_eq!(scene.selection().active_object, Some(*detached));
    assert!(scene.can_undo());
    scene.undo().unwrap();
    assert_eq!(scene.object(object_id).unwrap().mesh, source);

    let copied = scene
        .execute(Command::DetachFaces {
            object_id,
            face_ids: vec![Id(9)],
            name: "Copied patch".into(),
            copy: true,
        })
        .unwrap();
    let CommandResult::ObjectDetached {
        object_id: copy_id,
        copied: true,
        source_removed: false,
        ..
    } = copied.results[0]
    else {
        panic!()
    };
    assert_eq!(scene.object(object_id).unwrap().mesh, source);
    assert_eq!(scene.object(copy_id).unwrap().mesh.faces.len(), 1);

    let mut all = Scene::default();
    let only = plane(&mut all, "Only");
    let moved = all
        .execute(Command::DetachFaces {
            object_id: only,
            face_ids: vec![Id(5)],
            name: "All".into(),
            copy: false,
        })
        .unwrap();
    let CommandResult::ObjectDetached {
        source_removed: true,
        ..
    } = moved.results[0]
    else {
        panic!()
    };
    assert!(all.object(only).is_err());
}

#[test]
fn attach_bakes_world_placement_material_fallback_and_removes_sources() {
    let mut scene = Scene::default();
    let target = plane(&mut scene, "Target");
    let source = plane(&mut scene, "Source");
    scene
        .execute(Command::Transform {
            object_id: target,
            transform: Transform {
                translation: [4.0, 0.0, 0.0],
                rotation_degrees: [0.0, 0.0, 35.0],
                scale: [2.0, 1.0, 1.0],
            },
        })
        .unwrap();
    scene
        .execute(Command::Transform {
            object_id: source,
            transform: Transform {
                translation: [-1.0, 2.0, 0.0],
                rotation_degrees: [0.0, 0.0, -20.0],
                scale: [1.0, 3.0, 1.0],
            },
        })
        .unwrap();
    let source_world: Vec<_> = scene
        .object(source)
        .unwrap()
        .mesh
        .vertices
        .iter()
        .map(|vertex| {
            scene
                .object(source)
                .unwrap()
                .transform
                .matrix()
                .transform_point3(Vec3::from(vertex.position))
        })
        .collect();
    let result = scene
        .execute(Command::AttachObjects {
            target_object_id: target,
            object_ids: vec![source],
            bake_evaluated: false,
            evaluation_target: EvaluationTarget::Viewport,
        })
        .unwrap();
    let CommandResult::ObjectsAttached {
        removed_object_ids,
        remaps,
        baked: false,
        ..
    } = &result.results[0]
    else {
        panic!()
    };
    assert_eq!(removed_object_ids, &[source]);
    assert_eq!(remaps.len(), 1);
    assert!(scene.object(source).is_err());
    let target_object = scene.object(target).unwrap();
    let matrix = target_object.transform.matrix();
    for remap in &remaps[0].vertices {
        let source_point = source_world[remap.source_id.0 as usize - 1];
        let local = target_object.mesh.vertex(remap.target_id).unwrap();
        let world = matrix.transform_point3(Vec3::from(local.position));
        assert!((world - source_point).length() < 1.0e-4);
    }
    scene.validate().unwrap();
}

#[test]
fn attach_rejects_animated_sources_without_bake_and_bakes_target_stack() {
    let mut scene = Scene::default();
    let target = plane(&mut scene, "Target");
    let source = plane(&mut scene, "Animated source");
    scene
        .execute(Command::AddShapeKey {
            object_id: source,
            name: "Target".into(),
        })
        .unwrap();
    let before = scene.digest().unwrap();
    assert!(scene
        .execute(Command::AttachObjects {
            target_object_id: target,
            object_ids: vec![source],
            bake_evaluated: false,
            evaluation_target: EvaluationTarget::Viewport,
        })
        .is_err());
    assert_eq!(scene.digest().unwrap(), before);
    let result = scene
        .execute(Command::AttachObjects {
            target_object_id: target,
            object_ids: vec![source],
            bake_evaluated: true,
            evaluation_target: EvaluationTarget::Render,
        })
        .unwrap();
    let CommandResult::ObjectsAttached { baked: true, .. } = result.results[0] else {
        panic!()
    };
    let target_object = scene.object(target).unwrap();
    assert!(target_object.shape_keys.is_empty());
    assert!(target_object.modifiers.is_empty());
    assert!(target_object.transform_keyframes.is_empty());
    scene.validate().unwrap();
}

fn state(scene: &Scene) -> serde_json::Value {
    serde_json::to_value(scene).unwrap()
}

fn log(scene: &Scene) -> serde_json::Value {
    serde_json::to_value(scene.command_log_file().unwrap()).unwrap()
}

fn attach(target: ObjectId, sources: Vec<ObjectId>, bake: bool) -> Command {
    Command::AttachObjects {
        target_object_id: target,
        object_ids: sources,
        bake_evaluated: bake,
        evaluation_target: EvaluationTarget::Viewport,
    }
}

#[test]
fn object_and_component_exhaustion_keep_state_journal_and_allocators_unchanged() {
    let mut base = Scene::default();
    let first = plane(&mut base, "Target");
    let second = plane(&mut base, "Source");
    let mut value = state(&base);
    value["next_object_id"] = serde_json::json!(u64::MAX);
    let mut exhausted: Scene = serde_json::from_value(value).unwrap();
    let before = state(&exhausted);
    let journal = log(&exhausted);
    assert!(exhausted
        .execute(Command::DetachFaces {
            object_id: first,
            face_ids: vec![Id(5)],
            name: "Detached".into(),
            copy: false,
        })
        .is_err());
    assert_eq!(state(&exhausted), before);
    assert_eq!(log(&exhausted), journal);
    let mut value = state(&base);
    value["contents"]["objects"]["1"]["mesh"]["next_component_id"] = serde_json::json!(u64::MAX);
    value["component_watermarks"]["1"] = serde_json::json!(u64::MAX);
    let mut exhausted: Scene = serde_json::from_value(value).unwrap();
    let before = state(&exhausted);
    let journal = log(&exhausted);
    assert!(exhausted
        .execute(attach(first, vec![second], false))
        .is_err());
    assert_eq!(state(&exhausted), before);
    assert_eq!(log(&exhausted), journal);
}

#[test]
fn diagonal_detach_splits_both_vertex_fans_and_duplicates_sparse_shape_positions() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreatePlane {
            name: "Grid".into(),
            width: 2.0,
            length: 2.0,
            segments_x: 2,
            segments_y: 2,
        })
        .unwrap();
    let id = ObjectId(1);
    scene
        .execute(Command::AddShapeKey {
            object_id: id,
            name: "Center".into(),
        })
        .unwrap();
    scene
        .execute(Command::SetShapeKeyVertices {
            object_id: id,
            shape_key_id: ShapeKeyId(1),
            vertices: vec![ShapeKeyVertex {
                vertex_id: Id(5),
                position: [0.0, 0.0, 0.3],
            }],
        })
        .unwrap();
    scene
        .execute(Command::SetTransformKeyframe {
            object_id: id,
            keyframe: TransformKeyframe {
                frame: 0.0,
                transform: Transform {
                    translation: [1.0, 2.0, 3.0],
                    ..Transform::default()
                },
                interpolation: Interpolation::Linear,
            },
        })
        .unwrap();
    let source = scene.object(id).unwrap().clone();
    let result = scene
        .execute(Command::DetachFaces {
            object_id: id,
            face_ids: vec![Id(13), Id(10)],
            name: "Diagonal".into(),
            copy: false,
        })
        .unwrap();
    let CommandResult::ObjectDetached {
        object_id,
        source_vertex_splits,
        detached_vertex_splits,
        source_change: Some(change),
        ..
    } = &result.results[0]
    else {
        panic!()
    };
    assert_eq!(source_vertex_splits.len(), 1);
    assert_eq!(detached_vertex_splits.len(), 1);
    assert_eq!(source_vertex_splits[0].source_id, Id(5));
    assert_eq!(detached_vertex_splits[0].source_id, Id(5));
    assert_eq!(
        change.created_vertices,
        vec![source_vertex_splits[0].target_id]
    );
    for object in [scene.object(id).unwrap(), scene.object(*object_id).unwrap()] {
        object.mesh.validate().unwrap();
        assert_eq!(object.transform_keyframes, source.transform_keyframes);
        assert_eq!(object.shape_keys[0].vertices.len(), 2);
        assert!(object.shape_keys[0]
            .vertices
            .iter()
            .all(|v| v.position == [0.0, 0.0, 0.3]));
    }
}

#[test]
fn raw_attach_keeps_target_animation_shapes_and_current_frame_world_position() {
    let mut scene = Scene::default();
    let target = plane(&mut scene, "Animated target");
    let source = plane(&mut scene, "Static source");
    scene
        .execute(Command::AddShapeKey {
            object_id: target,
            name: "Shape".into(),
        })
        .unwrap();
    scene
        .execute(Command::SetShapeKeyVertices {
            object_id: target,
            shape_key_id: ShapeKeyId(1),
            vertices: vec![ShapeKeyVertex {
                vertex_id: Id(1),
                position: [-1.0, -1.0, 0.4],
            }],
        })
        .unwrap();
    scene
        .execute(Command::SetTransformKeyframe {
            object_id: target,
            keyframe: TransformKeyframe {
                frame: 10.0,
                transform: Transform {
                    translation: [3.0, 2.0, 1.0],
                    rotation_degrees: [10.0, 20.0, 30.0],
                    scale: [2.0, 1.0, 0.5],
                },
                interpolation: Interpolation::Linear,
            },
        })
        .unwrap();
    scene.execute(Command::SetFrame { frame: 10.0 }).unwrap();
    let source_before = scene.object(source).unwrap().clone();
    let target_before = scene.object(target).unwrap().clone();
    let result = scene.execute(attach(target, vec![source], false)).unwrap();
    let CommandResult::ObjectsAttached { remaps, .. } = &result.results[0] else {
        panic!()
    };
    let target_after = scene.object(target).unwrap();
    assert_eq!(
        target_after.transform_keyframes,
        target_before.transform_keyframes
    );
    assert_eq!(target_after.shape_keys, target_before.shape_keys);
    let matrix = target_after.transform_at(10.0).unwrap().matrix();
    for map in &remaps[0].vertices {
        let expected = Vec3::from(source_before.mesh.vertex(map.source_id).unwrap().position);
        let actual = matrix.transform_point3(Vec3::from(
            target_after.mesh.vertex(map.target_id).unwrap().position,
        ));
        assert!((expected - actual).length() < 1e-5);
    }
}

#[test]
fn canonical_attach_named_sets_dry_run_save_and_journal_replay_are_deterministic() {
    let mut base = Scene::default();
    let target = plane(&mut base, "Target");
    let a = plane(&mut base, "A");
    let b = plane(&mut base, "B");
    base.execute(Command::SelectFaces {
        object_id: a,
        face_ids: vec![Id(5)],
    })
    .unwrap();
    base.execute(Command::SaveSelectionSet {
        name: "Source faces".into(),
    })
    .unwrap();
    base.execute(Command::SelectFaces {
        object_id: target,
        face_ids: vec![Id(5)],
    })
    .unwrap();
    base.execute(Command::SaveSelectionSet {
        name: "Target faces".into(),
    })
    .unwrap();
    let mut forward = base.clone();
    let mut reverse = base.clone();
    let before = state(&forward);
    forward
        .execute_batch(
            forward.project_id,
            forward.revision,
            vec![attach(target, vec![a, b], false)],
            true,
        )
        .unwrap();
    assert_eq!(state(&forward), before);
    forward.execute(attach(target, vec![a, b], false)).unwrap();
    reverse.execute(attach(target, vec![b, a], false)).unwrap();
    assert_eq!(forward.digest().unwrap(), reverse.digest().unwrap());
    assert!(!forward.selection_sets().contains_key("Source faces"));
    assert!(forward.selection_sets().contains_key("Target faces"));
    let journal = forward.command_log_file().unwrap();
    assert_eq!(
        journal.replay().unwrap().digest().unwrap(),
        forward.digest().unwrap()
    );
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("attached.ezee");
    forward.save(&path).unwrap();
    assert_eq!(
        Scene::open(&path).unwrap().digest().unwrap(),
        forward.digest().unwrap()
    );
}

#[test]
fn detach_unsafe_render_mask_rejects_without_losing_source_state() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Masked".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::AddBevel {
            object_id: ObjectId(1),
            name: "Mask".into(),
            width: 0.1,
            segments: 1,
            profile: 0.5,
            edge_mask: vec![ezee_core::EdgeRef::new(Id(1), Id(2)).unwrap()],
            vertex_mask: vec![],
        })
        .unwrap();
    let mut modifier = scene.object(ObjectId(1)).unwrap().modifiers[0].clone();
    let ezee_core::Modifier::Bevel(settings) = &mut modifier else {
        panic!()
    };
    settings.show_viewport = false;
    scene
        .execute(Command::SetModifier {
            object_id: ObjectId(1),
            modifier,
        })
        .unwrap();
    let before = state(&scene);
    let journal = log(&scene);
    assert!(scene
        .execute(Command::DetachFaces {
            object_id: ObjectId(1),
            face_ids: vec![Id(10)],
            name: "Unsafe".into(),
            copy: false
        })
        .is_err());
    assert_eq!(state(&scene), before);
    assert_eq!(log(&scene), journal);
}

#[test]
fn detach_split_rejects_generated_mask_id_collision_but_keeps_original_id_masks() {
    let mut scene = Scene::default();
    let id = ObjectId(1);
    scene
        .execute(Command::CreatePlane {
            name: "Grid".into(),
            width: 2.0,
            length: 2.0,
            segments_x: 2,
            segments_y: 2,
        })
        .unwrap();
    scene
        .execute(Command::AddArray {
            object_id: id,
            name: "Copies".into(),
            count: 2,
            offset: [4.0, 0.0, 0.0],
            object_offset: Transform::default(),
        })
        .unwrap();
    // The array first allocates vertex 14. A diagonal source-face split also
    // needs fresh vertex 14, so retaining this mask would silently rebind it.
    scene
        .execute(Command::AddBevelOptions {
            object_id: id,
            name: "Generated vertex".into(),
            width: 0.05,
            segments: 1,
            profile: 0.5,
            miter: ezee_core::MiterMode::Auto,
            clamp_overlap: false,
            profile_curve: None,
            edge_mask: vec![],
            vertex_mask: vec![Id(14)],
            boundary_mode: ezee_core::BevelBoundaryMode::BoundaryVertices,
        })
        .unwrap();
    let before = state(&scene);
    let journal = log(&scene);
    let error = scene
        .execute(Command::DetachFaces {
            object_id: id,
            face_ids: vec![Id(10), Id(13)],
            name: "Collision".into(),
            copy: false,
        })
        .unwrap_err();
    assert!(error.to_string().contains("rebind a bevel mask"));
    assert_eq!(state(&scene), before);
    assert_eq!(log(&scene), journal);

    let mut modifier = scene.object(id).unwrap().modifiers[1].clone();
    let ezee_core::Modifier::Bevel(settings) = &mut modifier else {
        panic!()
    };
    settings.vertex_mask = vec![Id(5)];
    settings.enabled = false;
    scene
        .execute(Command::SetModifier {
            object_id: id,
            modifier: modifier.clone(),
        })
        .unwrap();
    let result = scene
        .execute(Command::DetachFaces {
            object_id: id,
            face_ids: vec![Id(10), Id(13)],
            name: "Explicit ownership".into(),
            copy: false,
        })
        .unwrap();
    let CommandResult::ObjectDetached { object_id, .. } = result.results[0] else {
        panic!()
    };
    assert_eq!(scene.object(id).unwrap().modifiers[1], modifier);
    assert_eq!(scene.object(object_id).unwrap().modifiers[1], modifier);
}

#[test]
fn source_attach_rejects_imported_mask_id_collision_atomically_and_bake_resolves_it() {
    let mut scene = Scene::default();
    let target = ObjectId(1);
    scene
        .execute(Command::CreatePlane {
            name: "Target grid".into(),
            width: 2.0,
            length: 2.0,
            segments_x: 2,
            segments_y: 2,
        })
        .unwrap();
    let source = plane(&mut scene, "Source");
    scene
        .execute(Command::AddArray {
            object_id: target,
            name: "Copies".into(),
            count: 2,
            offset: [4.0, 0.0, 0.0],
            object_offset: Transform::default(),
        })
        .unwrap();
    scene
        .execute(Command::AddBevelOptions {
            object_id: target,
            name: "Generated mask".into(),
            width: 0.05,
            segments: 1,
            profile: 0.5,
            miter: ezee_core::MiterMode::Auto,
            clamp_overlap: false,
            profile_curve: None,
            edge_mask: vec![],
            vertex_mask: vec![Id(14)],
            boundary_mode: ezee_core::BevelBoundaryMode::BoundaryVertices,
        })
        .unwrap();
    for enabled in [true, false] {
        let mut modifier = scene.object(target).unwrap().modifiers[1].clone();
        let ezee_core::Modifier::Bevel(settings) = &mut modifier else {
            panic!()
        };
        settings.enabled = enabled;
        scene
            .execute(Command::SetModifier {
                object_id: target,
                modifier,
            })
            .unwrap();
        let before = state(&scene);
        let journal = log(&scene);
        let error = scene
            .execute(attach(target, vec![source], false))
            .unwrap_err();
        assert!(error.to_string().contains("rebind a bevel mask"));
        assert_eq!(state(&scene), before);
        assert_eq!(log(&scene), journal);
    }
    scene.execute(attach(target, vec![source], true)).unwrap();
    assert!(scene.object(source).is_err());
    assert!(scene.object(target).unwrap().modifiers.is_empty());
}
