use ezee_core::{Command, CommandResult, ComponentId as Id, Mesh, ObjectId, Scene};

#[test]
fn recalculate_normals_wire_contract_round_trips() {
    let command: Command = serde_json::from_value(serde_json::json!({
        "command": "mesh.recalculate_normals",
        "args": {"object_id": 7}
    }))
    .unwrap();
    assert!(matches!(
        command,
        Command::RecalculateNormals {
            object_id: ObjectId(7)
        }
    ));
    let encoded = serde_json::to_value(command).unwrap();
    assert_eq!(encoded["command"], "mesh.recalculate_normals");
    assert_eq!(encoded["args"]["object_id"], 7);
}

#[test]
fn mesh_recalculate_normals_rebuilds_authored_corners_without_topology_changes() {
    let mut mesh = Mesh::cube("normals", 2.0).unwrap();
    let face_ids: Vec<_> = mesh.faces.iter().map(|face| face.id).collect();
    let topology = mesh
        .faces
        .iter()
        .map(|face| (face.id, face.vertices.clone(), face.material_slot))
        .collect::<Vec<_>>();
    let vertices = mesh
        .vertices
        .iter()
        .map(|vertex| (vertex.id, vertex.position))
        .collect::<Vec<_>>();
    let next_id = serde_json::to_value(&mesh).unwrap()["next_component_id"].clone();
    mesh.uv0.insert(face_ids[0], vec![[0.0, 0.0]; 4]);
    let uv_before = mesh.uv0.clone();

    let affected = mesh.recalculate_normals().unwrap();

    assert_eq!(affected, face_ids);
    assert_eq!(
        mesh.faces
            .iter()
            .map(|face| (face.id, face.vertices.clone(), face.material_slot))
            .collect::<Vec<_>>(),
        topology
    );
    assert_eq!(
        mesh.vertices
            .iter()
            .map(|vertex| (vertex.id, vertex.position))
            .collect::<Vec<_>>(),
        vertices
    );
    assert_eq!(mesh.uv0, uv_before);
    assert_eq!(
        serde_json::to_value(&mesh).unwrap()["next_component_id"],
        next_id
    );
    assert_eq!(mesh.corner_normals.len(), mesh.faces.len());
    for face in &mesh.faces {
        let normals = mesh.corner_normals.get(&face.id).unwrap();
        assert_eq!(normals.len(), face.vertices.len());
        assert!(normals.iter().all(|normal| {
            let value = glam::Vec3::from(*normal);
            value.is_finite() && (value.length() - 1.0).abs() < 1.0e-5
        }));
    }
    mesh.validate().unwrap();
}

#[test]
fn scene_recalculate_normals_preserves_selection_and_supports_undo_redo() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "normal scene".into(),
            size: 2.0,
        })
        .unwrap();
    let object_id = ObjectId(1);
    let selected = vec![Id(9), Id(10)];
    scene
        .execute(Command::SelectFaces {
            object_id,
            face_ids: selected.clone(),
        })
        .unwrap();
    let selection_before = scene.selection().clone();
    let digest_before = scene.digest().unwrap();

    let execution = scene
        .execute(Command::RecalculateNormals { object_id })
        .unwrap();
    assert!(matches!(
        execution.results.as_slice(),
        [CommandResult::GeometryChanged {
            object_id: id,
            vertex_ids,
            face_ids,
            pivot,
        }] if *id == object_id
            && vertex_ids.is_empty()
            && face_ids == &[Id(9), Id(10), Id(11), Id(12), Id(13), Id(14)]
            && *pivot == [0.0; 3]
    ));
    assert_eq!(scene.selection(), &selection_before);
    assert_eq!(
        scene.object(object_id).unwrap().mesh.corner_normals.len(),
        6
    );
    assert_ne!(scene.digest().unwrap(), digest_before);

    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), digest_before);
    assert_eq!(scene.selection(), &selection_before);
    scene.redo().unwrap();
    assert_eq!(scene.selection(), &selection_before);
    assert_eq!(
        scene.object(object_id).unwrap().mesh.corner_normals.len(),
        6
    );
}

#[test]
fn recalculate_normals_rejects_invalid_mesh_atomically() {
    let mut mesh = Mesh::plane("invalid", 2.0, 2.0, 1, 1).unwrap();
    mesh.faces[0].vertices = vec![Id(1), Id(1), Id(1), Id(1)];
    let before = mesh.clone();
    assert!(mesh.recalculate_normals().is_err());
    assert_eq!(mesh, before);
}
