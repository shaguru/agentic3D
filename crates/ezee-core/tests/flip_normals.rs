use ezee_core::{Command, CommandResult, ComponentId as Id, Mesh, ObjectId, Scene};

#[test]
fn flip_normals_wire_contract_round_trips() {
    let command: Command = serde_json::from_value(serde_json::json!({
        "command": "mesh.flip_normals",
        "args": {"object_id": 7, "face_ids": [9, 10]}
    }))
    .unwrap();
    assert!(matches!(
        command.clone(),
        Command::FlipNormals {
            object_id: ObjectId(7),
            face_ids,
        } if face_ids == vec![Id(9), Id(10)]
    ));
    let encoded = serde_json::to_value(command).unwrap();
    assert_eq!(encoded["command"], "mesh.flip_normals");
    assert_eq!(encoded["args"]["face_ids"], serde_json::json!([9, 10]));
}

#[test]
fn mesh_flip_normals_reverses_winding_normals_and_uv_corner_order() {
    let mut mesh = Mesh::plane("flip", 2.0, 2.0, 1, 1).unwrap();
    let face_id = mesh.faces[0].id;
    let original_vertices = mesh.faces[0].vertices.clone();
    let original_normal = mesh.normal(&mesh.faces[0]).unwrap();
    mesh.uv0.insert(
        face_id,
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    );
    let original_uv = mesh.uv0[&face_id].clone();
    mesh.weighted_normals().unwrap();
    let component_ids = (
        mesh.vertices
            .iter()
            .map(|vertex| vertex.id)
            .collect::<Vec<_>>(),
        mesh.faces.iter().map(|face| face.id).collect::<Vec<_>>(),
    );

    let selected = mesh.flip_normals(&[face_id]).unwrap();
    assert_eq!(selected, vec![face_id]);
    assert_eq!(
        mesh.faces[0].vertices,
        original_vertices.into_iter().rev().collect::<Vec<_>>()
    );
    assert_eq!(
        mesh.uv0[&face_id],
        original_uv.into_iter().rev().collect::<Vec<_>>()
    );
    assert!((mesh.normal(&mesh.faces[0]).unwrap() + original_normal).length() < 1.0e-6);
    assert!(mesh.corner_normals.is_empty());
    assert_eq!(
        (
            mesh.vertices
                .iter()
                .map(|vertex| vertex.id)
                .collect::<Vec<_>>(),
            mesh.faces.iter().map(|face| face.id).collect::<Vec<_>>(),
        ),
        component_ids
    );
    mesh.validate().unwrap();
}

#[test]
fn scene_flip_normals_is_typed_undoable_and_selects_faces() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "flip".into(),
            size: 2.0,
        })
        .unwrap();
    let object_id = ObjectId(1);
    let face_ids: Vec<_> = scene
        .object(object_id)
        .unwrap()
        .mesh
        .faces
        .iter()
        .map(|face| face.id)
        .collect();
    let before = scene.digest().unwrap();
    let result = scene
        .execute(Command::FlipNormals {
            object_id,
            face_ids: face_ids.clone(),
        })
        .unwrap();
    assert!(matches!(
        result.results.as_slice(),
        [CommandResult::GeometryChanged { object_id: id, vertex_ids, face_ids: ids, pivot }] if *id == object_id && vertex_ids.is_empty() && ids == &face_ids && *pivot == [0.0; 3]
    ));
    assert_eq!(scene.selection().faces, face_ids);
    assert_ne!(scene.digest().unwrap(), before);
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before);
    scene.redo().unwrap();
    assert_eq!(scene.selection().faces, face_ids);
}

#[test]
fn partial_shared_region_flip_rejects_atomically() {
    let mut mesh = Mesh::cube("atomic", 2.0).unwrap();
    let before = mesh.clone();
    assert!(mesh.flip_normals(&[Id(9)]).is_err());
    assert_eq!(mesh, before);
    assert!(mesh.flip_normals(&[]).is_err());
    assert_eq!(mesh, before);
    assert!(mesh.flip_normals(&[Id(9), Id(9)]).is_err());
    assert_eq!(mesh, before);
    assert!(mesh.flip_normals(&[Id(999)]).is_err());
    assert_eq!(mesh, before);
}

#[test]
fn plane_region_flip_can_reverse_every_face_without_changing_ids() {
    let mut mesh = Mesh::plane("grid", 4.0, 2.0, 2, 1).unwrap();
    let ids: Vec<_> = mesh.faces.iter().map(|face| face.id).collect();
    let normals: Vec<_> = mesh
        .faces
        .iter()
        .map(|face| mesh.normal(face).unwrap())
        .collect();
    let vertices: Vec<_> = mesh
        .vertices
        .iter()
        .map(|vertex| (vertex.id, vertex.position))
        .collect();
    mesh.flip_normals(&ids).unwrap();
    for (face, normal) in mesh.faces.iter().zip(normals) {
        assert!((mesh.normal(face).unwrap() + normal).length() < 1.0e-6);
    }
    assert_eq!(
        mesh.vertices
            .iter()
            .map(|vertex| (vertex.id, vertex.position))
            .collect::<Vec<_>>(),
        vertices
    );
    mesh.validate().unwrap();
}
