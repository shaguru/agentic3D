use ezee_core::{Command, CommandResult, ComponentId as Id, Mesh, ObjectId, Scene};

#[test]
fn align_normals_wire_contract_round_trips() {
    let command: Command = serde_json::from_value(serde_json::json!({
        "command": "mesh.align_normals",
        "args": {"object_id": 7, "face_ids": [10], "reference_face_id": 9}
    }))
    .unwrap();
    assert!(matches!(
        command,
        Command::AlignNormals {
            object_id: ObjectId(7),
            ref face_ids,
            reference_face_id: Id(9)
        } if *face_ids == vec![Id(10)]
    ));
    let encoded = serde_json::to_value(command).unwrap();
    assert_eq!(encoded["command"], "mesh.align_normals");
    assert_eq!(encoded["args"]["reference_face_id"], 9);
}

#[test]
fn mesh_align_normals_reverses_opposed_disconnected_face_and_uvs() {
    let base = Mesh::plane("aligned", 2.0, 2.0, 1, 1).unwrap();
    let mut encoded = serde_json::to_value(&base).unwrap();
    let next_id = encoded["next_component_id"].as_u64().unwrap();
    let source_vertices = encoded["vertices"].as_array().unwrap().clone();
    let source_vertex_count = source_vertices.len() as u64;
    let source_face = encoded["faces"][0].clone();
    let mut duplicate_vertices = source_vertices.clone();
    for mut vertex in source_vertices {
        vertex["id"] = serde_json::json!(vertex["id"].as_u64().unwrap() + next_id);
        duplicate_vertices.push(vertex);
    }
    let mut duplicate_face = source_face;
    duplicate_face["id"] = serde_json::json!(next_id + source_vertex_count + 1);
    let mut reversed = duplicate_face["vertices"].as_array().unwrap().clone();
    for vertex in &mut reversed {
        *vertex = serde_json::json!(vertex.as_u64().unwrap() + next_id);
    }
    reversed.reverse();
    duplicate_face["vertices"] = serde_json::Value::Array(reversed);
    encoded["vertices"] = serde_json::Value::Array(duplicate_vertices);
    encoded["faces"] = serde_json::json!([encoded["faces"][0].clone(), duplicate_face]);
    encoded["next_component_id"] = serde_json::json!(next_id + source_vertex_count + 2);
    let mut mesh: Mesh = serde_json::from_value(encoded).unwrap();
    let reference_face_id = mesh.faces[0].id;
    let target_face_id = mesh.faces[1].id;
    let before_vertices = mesh.faces[1].vertices.clone();
    mesh.uv0.insert(
        target_face_id,
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    );
    let before_uv = mesh.uv0[&target_face_id].clone();
    let next_component_id = serde_json::to_value(&mesh).unwrap()["next_component_id"].clone();

    let affected = mesh
        .align_normals(&[target_face_id], reference_face_id)
        .unwrap();

    assert_eq!(affected, vec![target_face_id]);
    assert_eq!(
        mesh.faces[1].vertices,
        before_vertices.into_iter().rev().collect::<Vec<_>>()
    );
    assert_eq!(
        mesh.uv0[&target_face_id],
        before_uv.into_iter().rev().collect::<Vec<_>>()
    );
    assert_eq!(
        serde_json::to_value(&mesh).unwrap()["next_component_id"],
        next_component_id
    );
    assert!(mesh.corner_normals.is_empty());
    mesh.validate().unwrap();
}

#[test]
fn scene_align_normals_selects_faces_and_supports_undo_redo() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "aligned scene".into(),
            size: 2.0,
        })
        .unwrap();
    let object_id = ObjectId(1);
    let before = scene.digest().unwrap();
    let execution = scene
        .execute(Command::AlignNormals {
            object_id,
            face_ids: vec![Id(9)],
            reference_face_id: Id(9),
        })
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
            && face_ids == &[Id(9)]
            && *pivot == [0.0; 3]
    ));
    assert_eq!(scene.selection().faces, vec![Id(9)]);
    assert_ne!(scene.digest().unwrap(), before);
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before);
    scene.redo().unwrap();
    assert_eq!(scene.selection().faces, vec![Id(9)]);
}

#[test]
fn align_normals_rejects_duplicate_or_stale_faces_atomically() {
    let mut mesh = Mesh::cube("invalid selection", 2.0).unwrap();
    let before = mesh.clone();
    assert!(mesh.align_normals(&[Id(10), Id(10)], Id(9)).is_err());
    assert_eq!(mesh, before);
    assert!(mesh.align_normals(&[Id(999)], Id(9)).is_err());
    assert_eq!(mesh, before);
}
