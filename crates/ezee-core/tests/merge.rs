use ezee_core::{Command, ComponentId, Mesh, ObjectId, Scene};

#[test]
fn merge_vertices_keeps_lowest_id_and_preserves_uv_corners() {
    let mut mesh = Mesh::cube("Merge", 2.0).unwrap();
    mesh.project_uv0_box(1.0).unwrap();
    let before_faces = mesh.faces.len();
    let change = mesh
        .merge_vertices(&[ComponentId(1), ComponentId(2)], 2.01)
        .unwrap();

    assert_eq!(change.selected_vertices, vec![ComponentId(1)]);
    assert_eq!(change.removed_vertices, vec![ComponentId(2)]);
    assert!(change.removed_faces.contains(&ComponentId(14)));
    assert!(change.face_remap.contains_key(&ComponentId(14)));
    assert!(mesh.vertex(ComponentId(2)).is_err());
    assert!(mesh.faces.len() >= before_faces - 1);
    for face in &mesh.faces {
        assert_eq!(mesh.uv0.get(&face.id).unwrap().len(), face.vertices.len());
    }
    mesh.validate().unwrap();
}

#[test]
fn merge_rejects_no_match_and_duplicate_ids_without_mutation() {
    let mesh = Mesh::cube("Merge", 2.0).unwrap();
    let original = serde_json::to_value(&mesh).unwrap();
    let mut no_match = mesh.clone();
    assert!(no_match
        .merge_vertices(&[ComponentId(1), ComponentId(7)], 0.01)
        .is_err());
    assert_eq!(serde_json::to_value(&no_match).unwrap(), original);
    let mut duplicate = mesh;
    assert!(duplicate
        .merge_vertices(&[ComponentId(1), ComponentId(1)], 0.1)
        .is_err());
    assert_eq!(serde_json::to_value(&duplicate).unwrap(), original);
}

#[test]
fn merge_command_is_transactional_undoable_and_rejects_shape_keys() {
    let mut scene = Scene::default();
    let object_id = match scene
        .execute(Command::CreateCube {
            name: "Merge".into(),
            size: 2.0,
        })
        .unwrap()
        .results[0]
        .clone()
    {
        ezee_core::CommandResult::ObjectCreated { id } => id,
        result => panic!("unexpected result: {result:?}"),
    };
    let before = scene.digest().unwrap();
    let preview = scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![Command::MergeVertices {
                object_id,
                vertex_ids: vec![ComponentId(1), ComponentId(2)],
                distance: 2.01,
            }],
            true,
        )
        .unwrap();
    assert!(preview.dry_run);
    assert_eq!(scene.digest().unwrap(), before);
    scene
        .execute(Command::AddShapeKey {
            object_id,
            name: "Shape".into(),
        })
        .unwrap();
    assert!(scene
        .execute(Command::MergeVertices {
            object_id,
            vertex_ids: vec![ComponentId(1), ComponentId(2)],
            distance: 2.01,
        })
        .is_err());
    scene.undo().unwrap();
    scene
        .execute(Command::MergeVertices {
            object_id,
            vertex_ids: vec![ComponentId(1), ComponentId(2)],
            distance: 2.01,
        })
        .unwrap();
    assert!(scene.can_undo());
    scene.undo().unwrap();
    assert_eq!(scene.object(ObjectId(1)).unwrap().mesh.vertices.len(), 8);
}
