use ezee_core::{
    Command, Interpolation, Modifier, ObjectId, Scene, SceneSnapshotParams, SceneSnapshotTarget,
    SceneSummaryParams, ShapeKeyVertex, SnapshotIdSpace, Transform,
};
use serde_json::json;

fn cube_scene() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Snapshot target".into(),
            size: 2.0,
        })
        .unwrap();
    scene
}

fn assert_stats_equal(left: &ezee_core::MeshStats, right: &ezee_core::MeshStats) {
    assert_eq!(left.vertices, right.vertices);
    assert_eq!(left.edges, right.edges);
    assert_eq!(left.faces, right.faces);
    assert_eq!(left.triangles, right.triangles);
    assert_eq!(left.boundary_edges, right.boundary_edges);
}

#[test]
fn source_summary_and_wireframe_keep_the_evaluated_contract_without_modifiers() {
    let scene = cube_scene();
    let source = scene
        .compact_summary(&SceneSummaryParams {
            target: SceneSnapshotTarget::Source,
            ..Default::default()
        })
        .unwrap();
    let viewport = scene
        .compact_summary(&SceneSummaryParams {
            target: SceneSnapshotTarget::Viewport,
            ..Default::default()
        })
        .unwrap();
    let render = scene
        .compact_summary(&SceneSummaryParams {
            target: SceneSnapshotTarget::Render,
            ..Default::default()
        })
        .unwrap();

    assert_stats_equal(&source.mesh, &viewport.mesh);
    assert_stats_equal(&viewport.mesh, &render.mesh);
    assert_stats_equal(&source.objects[0].source_mesh, &source.objects[0].mesh);
    assert_stats_equal(&viewport.objects[0].source_mesh, &viewport.objects[0].mesh);
    assert_eq!(source.bounds, viewport.bounds);
    assert_eq!(viewport.bounds, render.bounds);

    let snapshot = scene
        .wireframe_snapshot(&SceneSnapshotParams {
            target: SceneSnapshotTarget::Source,
            max_vertices: 4,
            max_edges: 2,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(snapshot.summary.target, source.target);
    assert_eq!(snapshot.summary.bounds, source.bounds);
    assert_stats_equal(&snapshot.summary.mesh, &source.mesh);
    assert_eq!(snapshot.summary.objects.len(), source.objects.len());
    assert_eq!(
        serde_json::to_value(&snapshot.summary).unwrap(),
        serde_json::to_value(&source).unwrap()
    );
    assert_eq!(snapshot.wireframes[0].id_space, SnapshotIdSpace::Source);
    assert_eq!(snapshot.returned_vertices, 4);
    assert_eq!(snapshot.returned_edges, 2);
}

#[test]
fn source_target_keeps_source_stats_when_evaluation_changes_with_modifiers() {
    let mut scene = cube_scene();
    scene
        .execute(Command::AddArray {
            object_id: ObjectId(1),
            name: "Render copies".into(),
            count: 3,
            offset: [2.0, 0.0, 0.0],
            object_offset: Transform::default(),
        })
        .unwrap();
    let Modifier::Array(mut array) = scene.object(ObjectId(1)).unwrap().modifiers[0].clone() else {
        panic!("expected Array modifier");
    };
    array.show_viewport = false;
    scene
        .execute(Command::SetModifier {
            object_id: ObjectId(1),
            modifier: Modifier::Array(array),
        })
        .unwrap();

    let source = scene
        .compact_summary(&SceneSummaryParams {
            target: SceneSnapshotTarget::Source,
            ..Default::default()
        })
        .unwrap();
    let viewport = scene
        .compact_summary(&SceneSummaryParams {
            target: SceneSnapshotTarget::Viewport,
            ..Default::default()
        })
        .unwrap();
    let render = scene
        .compact_summary(&SceneSummaryParams {
            target: SceneSnapshotTarget::Render,
            ..Default::default()
        })
        .unwrap();

    assert_eq!(source.mesh.vertices, 8);
    assert_eq!(viewport.mesh.vertices, 8);
    assert_eq!(render.mesh.vertices, 24);
    assert_eq!(source.objects[0].source_mesh.vertices, 8);
    assert_eq!(render.objects[0].source_mesh.vertices, 8);
    assert_ne!(render.bounds, source.bounds);
}

#[test]
fn source_summary_rejects_invalid_meshes_and_preserves_global_caps() {
    let mut scene = cube_scene();
    scene
        .execute(Command::Duplicate {
            object_id: ObjectId(1),
        })
        .unwrap();
    let capped = scene
        .wireframe_snapshot(&SceneSnapshotParams {
            target: SceneSnapshotTarget::Source,
            max_objects: 1,
            max_vertices: 0,
            max_edges: 0,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(capped.summary.matching_object_count, 2);
    assert_eq!(capped.summary.returned_object_count, 1);
    assert_eq!(capped.summary.mesh.vertices, 16);
    assert_eq!(capped.returned_vertices, 0);
    assert_eq!(capped.omitted_vertices, 16);
    assert!(capped.truncated);

    let mut value = serde_json::to_value(&scene).unwrap();
    value["contents"]["objects"]["2"]["mesh"]["faces"][0]["vertices"][0] = json!(999_999_u64);
    let invalid: Scene = serde_json::from_value(value).unwrap();
    assert!(invalid
        .compact_summary(&SceneSummaryParams {
            target: SceneSnapshotTarget::Source,
            max_objects: 1,
            ..Default::default()
        })
        .is_err());
    assert!(invalid
        .compact_summary(&SceneSummaryParams {
            target: SceneSnapshotTarget::Viewport,
            max_objects: 1,
            ..Default::default()
        })
        .is_err());
}

#[test]
fn source_borrow_does_not_sample_shapes_or_change_frame_digest_or_history() {
    let mut scene = cube_scene();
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
        .map(|vertex| ShapeKeyVertex {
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
    let before = serde_json::to_value(&scene).unwrap();
    let before_digest = scene.digest().unwrap();
    let before_log = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    for (target, expected_height) in [
        (SceneSnapshotTarget::Source, 1.0),
        (SceneSnapshotTarget::Viewport, 2.0),
        (SceneSnapshotTarget::Render, 2.0),
    ] {
        let snapshot = scene
            .wireframe_snapshot(&SceneSnapshotParams {
                target,
                frame: Some(5.0),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(snapshot.summary.bounds.unwrap().max[2], expected_height);
        assert_eq!(snapshot.summary.mesh.vertices, 8);
        assert_eq!(snapshot.summary.objects[0].source_mesh.vertices, 8);
        assert_eq!(snapshot.summary.digest, before_digest);
        assert_eq!(
            snapshot.wireframes[0]
                .vertices
                .iter()
                .map(|(_, position)| position[2])
                .fold(f32::NEG_INFINITY, f32::max),
            expected_height
        );
    }
    assert_eq!(scene.digest().unwrap(), before_digest);
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        before_log
    );
}
