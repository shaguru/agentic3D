use ezee_core::{Command, ComponentId, EdgeRef, ObjectId, Scene};

fn cube() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Selection sets".into(),
            size: 2.0,
        })
        .unwrap();
    scene
}

#[test]
fn named_component_sets_round_trip_and_apply_atomically() {
    let mut scene = cube();
    scene
        .execute(Command::SelectFaces {
            object_id: ObjectId(1),
            face_ids: vec![ComponentId(10)],
        })
        .unwrap();
    scene
        .execute(Command::SaveSelectionSet {
            name: "front-cap".into(),
        })
        .unwrap();
    assert_eq!(
        scene.selection_sets()["front-cap"].faces,
        vec![ComponentId(10)]
    );

    scene.execute(Command::ClearSelection).unwrap();
    scene
        .execute(Command::ApplySelectionSet {
            name: "front-cap".into(),
        })
        .unwrap();
    assert_eq!(scene.selection().faces, vec![ComponentId(10)]);

    let before = scene.digest().unwrap();
    scene
        .execute(Command::SelectVertices {
            object_id: ObjectId(1),
            vertex_ids: vec![ComponentId(1), ComponentId(2)],
        })
        .unwrap();
    scene
        .execute(Command::SaveSelectionSet {
            name: "front-cap".into(),
        })
        .unwrap();
    assert_eq!(scene.selection_sets()["front-cap"].vertices.len(), 2);
    assert_ne!(scene.digest().unwrap(), before);

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("selection-sets.ezee");
    scene.save(&path).unwrap();
    let reopened = Scene::open(&path).unwrap();
    assert_eq!(reopened.selection_sets(), scene.selection_sets());
}

#[test]
fn topology_edits_retire_stale_sets_and_undo_restores_them() {
    let mut scene = cube();
    scene
        .execute(Command::SelectFaces {
            object_id: ObjectId(1),
            face_ids: vec![ComponentId(10)],
        })
        .unwrap();
    scene
        .execute(Command::SaveSelectionSet {
            name: "face-to-delete".into(),
        })
        .unwrap();
    let revision = scene.revision;
    scene
        .execute(Command::DeleteFaces {
            object_id: ObjectId(1),
            face_ids: vec![ComponentId(10)],
        })
        .unwrap();
    assert!(scene.selection_sets().is_empty());

    scene.undo().unwrap();
    assert_eq!(
        scene.selection_sets()["face-to-delete"].faces,
        vec![ComponentId(10)]
    );
    assert!(scene.revision > revision);

    scene
        .execute(Command::SelectEdges {
            object_id: ObjectId(1),
            edges: vec![EdgeRef::new(ComponentId(1), ComponentId(2)).unwrap()],
        })
        .unwrap();
    scene
        .execute(Command::SaveSelectionSet {
            name: "edge-cut".into(),
        })
        .unwrap();
    scene
        .execute(Command::LoopCut {
            object_id: ObjectId(1),
            edge: EdgeRef::new(ComponentId(1), ComponentId(2)).unwrap(),
            position: 0.5,
        })
        .unwrap();
    assert!(!scene.selection_sets().contains_key("edge-cut"));
}

#[test]
fn missing_or_empty_sets_fail_without_mutating_selection() {
    let mut scene = cube();
    let before = scene.summary().unwrap();
    assert!(scene
        .execute(Command::ApplySelectionSet {
            name: "missing".into(),
        })
        .is_err());
    assert_eq!(scene.summary().unwrap(), before);
    assert!(scene
        .execute(Command::SaveSelectionSet {
            name: "empty".into(),
        })
        .is_err());
    assert!(scene.selection_sets().is_empty());
}
