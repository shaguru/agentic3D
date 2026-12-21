use ezee_core::{ComponentId, Mesh};

fn top_face(mesh: &Mesh) -> ComponentId {
    mesh.faces
        .iter()
        .find(|face| {
            mesh.normal(face)
                .map(|normal| normal.z > 0.9)
                .unwrap_or(false)
        })
        .expect("cube has a top face")
        .id
}

#[test]
fn extrudes_one_planar_face_to_the_target_normal_projection() {
    let mut mesh = Mesh::cube("target cube", 2.0).unwrap();
    let face_id = top_face(&mesh);
    let before = mesh.clone();
    let change = mesh
        .extrude_face_to_target(face_id, [0.2, -0.3, 2.0])
        .unwrap();
    assert_eq!(change.removed_faces, vec![face_id]);
    assert_eq!(change.selected_faces.len(), 1);
    let cap = mesh.face(change.selected_faces[0]).unwrap();
    assert_eq!(cap.vertices.len(), 4);
    assert!(cap
        .vertices
        .iter()
        .all(|id| { (mesh.vertex(*id).unwrap().position[2] - 2.0).abs() < 1.0e-6 }));
    assert_eq!(mesh.validate_renderable().unwrap().boundary_edges, 0);
    assert_ne!(mesh, before);
}

#[test]
fn invalid_target_is_atomic_and_non_planar_faces_are_rejected() {
    let mut mesh = Mesh::cube("target cube", 2.0).unwrap();
    let face_id = top_face(&mesh);
    let before = mesh.clone();
    assert!(mesh
        .extrude_face_to_target(face_id, [0.0, 0.0, 1.0])
        .is_err());
    assert_eq!(mesh, before);
    assert!(mesh
        .extrude_face_to_target(face_id, [f32::NAN, 0.0, 2.0])
        .is_err());
    assert_eq!(mesh, before);

    let vertex = mesh
        .faces
        .iter()
        .find(|face| face.id == face_id)
        .unwrap()
        .vertices[0];
    mesh.vertices
        .iter_mut()
        .find(|candidate| candidate.id == vertex)
        .unwrap()
        .position[2] = 1.25;
    let before_non_planar = mesh.clone();
    assert!(mesh
        .extrude_face_to_target(face_id, [0.0, 0.0, 2.0])
        .is_err());
    assert_eq!(mesh, before_non_planar);
}
