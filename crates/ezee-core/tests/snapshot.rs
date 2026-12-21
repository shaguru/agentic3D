use ezee_core::{
    protocol, Command, Interpolation, Modifier, ObjectId, Scene, SceneSnapshotParams,
    SceneSnapshotTarget, SceneSummaryParams, SnapshotIdSpace, Transform, TransformKeyframe,
};
use serde_json::json;

fn two_cubes() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "First".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::CreateCube {
            name: "Second".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::Transform {
            object_id: ObjectId(2),
            transform: ezee_core::Transform {
                translation: [4.0, 0.0, 0.0],
                ..Default::default()
            },
        })
        .unwrap();
    scene
}

#[test]
fn compact_summary_has_complete_bounds_and_stable_object_order() {
    let mut scene = two_cubes();
    scene
        .execute(Command::Hide {
            object_id: ObjectId(2),
            hidden: true,
        })
        .unwrap();
    let hidden = scene
        .compact_summary(&SceneSummaryParams::default())
        .unwrap();
    assert_eq!(hidden.matching_object_count, 1);
    assert_eq!(hidden.objects[0].id, ObjectId(1));
    assert_eq!(hidden.bounds.unwrap().min, [-1.0, -1.0, -1.0]);
    assert_eq!(hidden.bounds.unwrap().max, [1.0, 1.0, 1.0]);

    let all = scene
        .compact_summary(&SceneSummaryParams {
            include_hidden: true,
            max_objects: 1,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(all.matching_object_count, 2);
    assert_eq!(all.returned_object_count, 1);
    assert_eq!(all.omitted_object_count, 1);
    assert!(all.truncated);
    assert_eq!(all.mesh.vertices, 16);
    assert_eq!(all.bounds.unwrap().min, [-1.0, -1.0, -1.0]);
    assert_eq!(all.bounds.unwrap().max, [5.0, 1.0, 1.0]);
}

#[test]
fn snapshot_filters_selection_and_applies_global_budgets() {
    let mut scene = two_cubes();
    scene
        .execute(Command::SelectObject { id: ObjectId(2) })
        .unwrap();
    let selected = scene
        .compact_summary(&SceneSummaryParams {
            selected_only: true,
            include_hidden: true,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(selected.matching_object_count, 1);
    assert_eq!(selected.objects[0].id, ObjectId(2));
    assert_eq!(selected.selection.active_object, Some(ObjectId(2)));

    let snapshot = scene
        .wireframe_snapshot(&SceneSnapshotParams {
            include_hidden: true,
            max_vertices: 4,
            max_edges: 2,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(snapshot.returned_vertices, 4);
    assert_eq!(snapshot.returned_edges, 2);
    assert_eq!(snapshot.omitted_vertices, 12);
    assert_eq!(snapshot.omitted_edges, 22);
    assert!(snapshot.truncated);
    assert_eq!(snapshot.wireframes[0].id_space, SnapshotIdSpace::Evaluated);
    assert!(snapshot.wireframes.iter().all(|object| {
        object.edges.iter().all(|edge| {
            object.vertices.iter().any(|(id, _)| *id == edge[0])
                && object.vertices.iter().any(|(id, _)| *id == edge[1])
        })
    }));
}

#[test]
fn source_snapshot_uses_source_ids_and_protocol_exposes_methods() {
    let scene = two_cubes();
    let snapshot = scene
        .wireframe_snapshot(&SceneSnapshotParams {
            target: SceneSnapshotTarget::Source,
            object_ids: vec![ObjectId(1)],
            ..Default::default()
        })
        .unwrap();
    assert_eq!(snapshot.wireframes[0].id_space, SnapshotIdSpace::Source);
    assert_eq!(snapshot.wireframes[0].vertices[0].0 .0, 1);

    let mut scene = Scene::default();
    let response = protocol::handle_line(
        &mut scene,
        &json!({"jsonrpc":"2.0","id":1,"method":"scene.snapshot","params":{}}).to_string(),
    );
    assert!(response.error.is_none());
    let response = protocol::handle_line(
        &mut scene,
        &json!({"jsonrpc":"2.0","id":2,"method":"protocol.describe","params":{}}).to_string(),
    );
    let methods = response.result.unwrap()["methods"]
        .as_array()
        .unwrap()
        .clone();
    assert!(methods.iter().any(|method| method == "scene.summary"));
    assert!(methods.iter().any(|method| method == "scene.snapshot"));
}

#[test]
fn protocol_compatibility_exposes_read_only_general_boolean_contract() {
    let contract = protocol::compatibility_document()["general_boolean"].clone();
    assert_eq!(contract["contract_version"], 2);
    assert_eq!(contract["status"], "diagnostic_only");
    assert_eq!(contract["read_only"], true);
    assert_eq!(
        contract["dependency_identity"]["kind"],
        "canonical_transitive_closure"
    );
    assert_eq!(contract["modifier"]["available"], false);
    assert_eq!(contract["apply_plan"]["available"], false);
    assert!(contract["apply_plan"]["guard_fields"]
        .as_array()
        .unwrap()
        .iter()
        .any(|field| field == "candidate_mesh_digest"));
    assert!(contract["effects"]
        .as_object()
        .unwrap()
        .values()
        .all(|value| value == &serde_json::Value::Bool(false)));
}

#[test]
fn snapshot_rejects_out_of_range_budgets_and_frame() {
    let scene = two_cubes();
    assert!(scene
        .compact_summary(&SceneSummaryParams {
            max_objects: 0,
            ..Default::default()
        })
        .is_err());
    assert!(scene
        .wireframe_snapshot(&SceneSnapshotParams {
            max_vertices: 32769,
            ..Default::default()
        })
        .is_err());
    assert!(scene
        .wireframe_snapshot(&SceneSnapshotParams {
            frame: Some(-1.0),
            ..Default::default()
        })
        .is_err());
    assert!(scene
        .compact_summary(&SceneSummaryParams {
            object_ids: vec![ObjectId(999)],
            ..Default::default()
        })
        .is_err());
}

#[test]
fn animated_transform_and_evaluation_branches_have_truthful_bounds() {
    let mut scene = two_cubes();
    scene
        .execute(Command::AddArray {
            object_id: ObjectId(1),
            name: "Render copies".into(),
            count: 2,
            offset: [2.0, 0.0, 0.0],
            object_offset: Transform::default(),
        })
        .unwrap();
    let Modifier::Array(mut array) = scene.object(ObjectId(1)).unwrap().modifiers[0].clone() else {
        panic!("expected array")
    };
    array.show_viewport = false;
    scene
        .execute(Command::SetModifier {
            object_id: ObjectId(1),
            modifier: Modifier::Array(array),
        })
        .unwrap();
    for (frame, transform) in [
        (0.0, Transform::default()),
        (
            10.0,
            Transform {
                translation: [5.0, 3.0, 2.0],
                rotation_degrees: [0.0, 0.0, 90.0],
                scale: [2.0, 1.0, 3.0],
            },
        ),
    ] {
        scene
            .execute(Command::SetTransformKeyframe {
                object_id: ObjectId(1),
                keyframe: TransformKeyframe {
                    frame,
                    transform,
                    interpolation: Interpolation::Linear,
                },
            })
            .unwrap();
    }
    for (target, expected_max_y, expected_vertices) in [
        (SceneSnapshotTarget::Source, 5.0, 8),
        (SceneSnapshotTarget::Viewport, 5.0, 8),
        (SceneSnapshotTarget::Render, 9.0, 16),
    ] {
        let snapshot = scene
            .wireframe_snapshot(&SceneSnapshotParams {
                object_ids: vec![ObjectId(1)],
                target,
                frame: Some(10.0),
                ..Default::default()
            })
            .unwrap();
        let bounds = snapshot.summary.bounds.unwrap();
        for (actual, expected) in bounds
            .min
            .into_iter()
            .zip([4.0, 1.0, -1.0])
            .chain(bounds.max.into_iter().zip([6.0, expected_max_y, 5.0]))
        {
            assert!(
                (actual - expected).abs() < 0.00001,
                "{actual} != {expected}"
            );
        }
        assert_eq!(snapshot.summary.mesh.vertices, expected_vertices);
        let wireframe = &snapshot.wireframes[0];
        assert_eq!(wireframe.vertices.len(), expected_vertices);
        assert_eq!(
            wireframe.id_space == SnapshotIdSpace::Source,
            target == SceneSnapshotTarget::Source
        );
    }
}

#[test]
fn snapshots_preserve_document_history_and_reopen_exactly() {
    let mut scene = two_cubes();
    scene.execute(Command::SetFrame { frame: 5.0 }).unwrap();
    let before = serde_json::to_value(&scene).unwrap();
    let log = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    let expected = serde_json::to_value(
        scene
            .wireframe_snapshot(&SceneSnapshotParams::default())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(expected["summary"]["frame"], 5.0);
    for _ in 0..3 {
        let actual = scene
            .wireframe_snapshot(&SceneSnapshotParams::default())
            .unwrap();
        assert_eq!(serde_json::to_value(actual).unwrap(), expected);
        scene
            .compact_summary(&SceneSummaryParams::default())
            .unwrap();
    }
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        log
    );
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("snapshot.ezee");
    scene.save(&path).unwrap();
    let reopened = Scene::open(path).unwrap();
    assert_eq!(
        serde_json::to_value(
            reopened
                .wireframe_snapshot(&SceneSnapshotParams::default())
                .unwrap()
        )
        .unwrap(),
        expected
    );
}

#[test]
fn budget_sweep_never_emits_dangling_edges_or_exceeds_global_caps() {
    let scene = two_cubes();
    for max_objects in 1..=2 {
        for max_vertices in 0..=17 {
            for max_edges in [0, 1, 5, 12, 13, 24, 25] {
                let snapshot = scene
                    .wireframe_snapshot(&SceneSnapshotParams {
                        max_objects,
                        max_vertices,
                        max_edges,
                        ..Default::default()
                    })
                    .unwrap();
                assert!(snapshot.returned_vertices <= max_vertices);
                assert!(snapshot.returned_edges <= max_edges);
                assert_eq!(snapshot.returned_vertices + snapshot.omitted_vertices, 16);
                assert_eq!(snapshot.returned_edges + snapshot.omitted_edges, 24);
                assert_eq!(snapshot.summary.bounds.unwrap().max, [5.0, 1.0, 1.0]);
                for object in snapshot.wireframes {
                    assert!(object.vertices.windows(2).all(|pair| pair[0].0 < pair[1].0));
                    assert!(object.edges.windows(2).all(|pair| pair[0] < pair[1]));
                    for edge in object.edges {
                        assert!(edge[0] < edge[1]);
                        assert!(edge
                            .iter()
                            .all(|id| object.vertices.iter().any(|(found, _)| found == id)));
                    }
                }
            }
        }
    }
}

#[test]
fn protocol_inputs_are_strict_and_schemas_publish_real_limits() {
    let mut scene = two_cubes();
    for method in ["scene.summary", "scene.snapshot"] {
        for params in [
            json!({"typo":true}),
            json!({"target":"invalid"}),
            json!({"object_ids":[1,1]}),
            json!({"max_objects":1025}),
            json!({"max_objects":0}),
            json!({"frame":1000001}),
            json!({"max_objects":1.5}),
            json!({"object_ids":[999]}),
        ] {
            let before = serde_json::to_value(&scene).unwrap();
            let result = protocol::handle_line(
                &mut scene,
                &json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}).to_string(),
            );
            assert!(result.error.is_some(), "accepted {method} {params}");
            assert_eq!(serde_json::to_value(&scene).unwrap(), before);
        }
    }
    let schema = serde_json::to_value(schemars::schema_for!(SceneSnapshotParams)).unwrap();
    assert_eq!(schema["additionalProperties"], false);
    for (field, min, max, default) in [
        ("max_objects", 1, 1024, 64),
        ("max_vertices", 0, 32768, 4096),
        ("max_edges", 0, 65536, 8192),
    ] {
        assert_eq!(
            schema["properties"][field]["minimum"].as_f64(),
            Some(min as f64)
        );
        assert_eq!(
            schema["properties"][field]["maximum"].as_f64(),
            Some(max as f64)
        );
        assert_eq!(schema["properties"][field]["default"], default);
    }
    assert_eq!(schema["properties"]["frame"]["minimum"], 0.0);
    assert_eq!(schema["properties"]["frame"]["maximum"], 1000000.0);
    assert_eq!(schema["properties"]["object_ids"]["maxItems"], 1024);
    assert_eq!(schema["properties"]["object_ids"]["uniqueItems"], true);
}

#[test]
fn source_bounds_ignore_shape_weights_but_evaluated_bounds_sample_them() {
    let mut scene = two_cubes();
    scene
        .execute(Command::AddShapeKey {
            object_id: ObjectId(1),
            name: "Tall".into(),
        })
        .unwrap();
    let object = scene.object(ObjectId(1)).unwrap();
    let shape_key_id = object.shape_keys[0].id;
    let vertices = object
        .mesh
        .vertices
        .iter()
        .filter(|vertex| vertex.position[2] > 0.0)
        .map(|vertex| ezee_core::ShapeKeyVertex {
            vertex_id: vertex.id,
            position: [vertex.position[0], vertex.position[1], 3.0],
        })
        .collect();
    scene
        .execute(Command::SetShapeKeyVertices {
            object_id: ObjectId(1),
            shape_key_id,
            vertices,
        })
        .unwrap();
    for (frame, weight) in [(0.0, 0.0), (10.0, 1.0)] {
        scene
            .execute(Command::SetShapeKeyKeyframe {
                object_id: ObjectId(1),
                shape_key_id,
                frame,
                weight,
                interpolation: Interpolation::Linear,
            })
            .unwrap();
    }
    for (target, expected_z) in [
        (SceneSnapshotTarget::Source, 1.0),
        (SceneSnapshotTarget::Viewport, 2.0),
        (SceneSnapshotTarget::Render, 2.0),
    ] {
        let result = scene
            .compact_summary(&SceneSummaryParams {
                object_ids: vec![ObjectId(1)],
                target,
                frame: Some(5.0),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(result.bounds.unwrap().max[2], expected_z);
        assert_eq!(result.objects[0].shape_key_count, 1);
    }
}

#[test]
fn empty_filters_and_zero_caps_have_explicit_empty_results() {
    let mut scene = Scene::default();
    let empty = scene
        .wireframe_snapshot(&SceneSnapshotParams::default())
        .unwrap();
    assert!(empty.summary.bounds.is_none());
    assert_eq!(empty.summary.mesh.vertices, 0);
    assert!(empty.wireframes.is_empty());
    assert!(!empty.truncated);
    scene = two_cubes();
    scene.execute(Command::ClearSelection).unwrap();
    let unselected = scene
        .compact_summary(&SceneSummaryParams {
            selected_only: true,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(unselected.matching_object_count, 0);
    assert!(unselected.bounds.is_none());
    let zero = scene
        .wireframe_snapshot(&SceneSnapshotParams {
            max_vertices: 0,
            max_edges: 0,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(zero.returned_vertices, 0);
    assert_eq!(zero.returned_edges, 0);
    assert_eq!(zero.omitted_vertices, 16);
    assert_eq!(zero.omitted_edges, 24);
    assert!(zero.truncated);
}

#[test]
fn nonfinite_frames_and_world_coordinate_overflow_fail_atomically() {
    let mut scene = two_cubes();
    for frame in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(scene
            .compact_summary(&SceneSummaryParams {
                frame: Some(frame),
                ..Default::default()
            })
            .is_err());
    }
    scene
        .execute(Command::Transform {
            object_id: ObjectId(1),
            transform: Transform {
                translation: [f32::MAX; 3],
                scale: [f32::MAX; 3],
                ..Default::default()
            },
        })
        .unwrap();
    let before = serde_json::to_value(&scene).unwrap();
    assert!(scene
        .wireframe_snapshot(&SceneSnapshotParams::default())
        .is_err());
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
}
