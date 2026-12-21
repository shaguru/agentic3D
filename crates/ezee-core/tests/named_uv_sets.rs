use ezee_core::{ComponentId, EdgeRef, FaceUv, Mesh, NamedUvSet};
use std::collections::BTreeMap;

fn mapped_faces(mesh: &Mesh, offset: f32) -> Vec<FaceUv> {
    mesh.faces
        .iter()
        .map(|face| FaceUv {
            face_id: face.id,
            corners: face
                .vertices
                .iter()
                .enumerate()
                .map(|(index, _)| {
                    let face_offset = offset + face.id.0 as f32 * 100.0;
                    [
                        face_offset + index as f32,
                        face_offset + index as f32 * 0.25,
                    ]
                })
                .collect(),
        })
        .collect()
}

#[test]
fn named_uv_set_round_trips_with_its_own_seams() {
    let mut mesh = Mesh::plane("Named UV", 2.0, 1.0, 2, 1).unwrap();
    let faces = mapped_faces(&mesh, 0.0);
    mesh.set_named_uv_set("lightmap", &faces).unwrap();

    assert_eq!(mesh.named_uv_set_names(), vec!["lightmap"]);
    let set = mesh.named_uv_set("lightmap").unwrap();
    assert_eq!(set.faces.len(), mesh.faces.len());
    assert!(
        !set.seams.is_empty(),
        "the discontinuous per-face chart is a seam"
    );

    let bytes = serde_json::to_vec(&mesh).unwrap();
    let reopened: Mesh = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(reopened, mesh);
    reopened.validate().unwrap();
}

#[test]
fn named_uv_sets_validate_names_values_and_atomic_updates() {
    let mut mesh = Mesh::cube("Named UV validation", 2.0).unwrap();
    let faces = mapped_faces(&mesh, 1.0);
    assert!(mesh.set_named_uv_set("uv0", &faces).is_err());
    assert!(mesh.set_named_uv_set("", &faces).is_err());

    let mut invalid = faces.clone();
    invalid[0].corners.pop();
    let before = serde_json::to_vec(&mesh).unwrap();
    assert!(mesh.set_named_uv_set("lightmap", &invalid).is_err());
    assert_eq!(serde_json::to_vec(&mesh).unwrap(), before);

    mesh.set_named_uv_set("lightmap", &faces).unwrap();
    assert!(mesh.clear_named_uv_set("missing").is_err());
    mesh.clear_named_uv_set("lightmap").unwrap();
    assert!(mesh.named_uv_set("lightmap").is_none());
}

#[test]
fn named_uv_set_schema_accepts_legacy_mesh_without_optional_field() {
    let mesh = Mesh::cube("Legacy", 1.0).unwrap();
    let mut value = serde_json::to_value(&mesh).unwrap();
    value.as_object_mut().unwrap().remove("uv_sets");
    let reopened: Mesh = serde_json::from_value(value).unwrap();
    assert!(reopened.uv_sets.is_empty());
    reopened.validate().unwrap();
}

#[test]
fn named_uv_set_struct_is_serde_and_schema_friendly() {
    let set = NamedUvSet {
        faces: BTreeMap::from([(ComponentId(1), vec![[0.0, 0.0]])]),
        seams: Default::default(),
    };
    let value = serde_json::to_value(&set).unwrap();
    assert_eq!(value["faces"]["1"][0], serde_json::json!([0.0, 0.0]));
}

#[test]
fn topology_edits_prune_retired_named_uv_faces_atomically() {
    let mut mesh = Mesh::cube("Named UV topology", 2.0).unwrap();
    let faces = mapped_faces(&mesh, 0.0);
    mesh.set_named_uv_set("lightmap", &faces).unwrap();
    mesh.loop_cut(EdgeRef::new(ComponentId(1), ComponentId(5)).unwrap(), 0.5)
        .unwrap();
    mesh.validate().unwrap();
    let set = mesh.named_uv_set("lightmap").unwrap();
    assert!(set
        .faces
        .keys()
        .all(|id| mesh.faces.iter().any(|face| face.id == *id)));
}

#[test]
fn named_uv_transform_preserves_unselected_faces_and_seams() {
    let mut mesh = Mesh::plane("Named UV transform", 2.0, 1.0, 2, 1).unwrap();
    let faces = mapped_faces(&mesh, 0.0);
    mesh.set_named_uv_set("lightmap", &faces).unwrap();
    let ids: Vec<_> = mesh
        .named_uv_set("lightmap")
        .unwrap()
        .faces
        .keys()
        .copied()
        .collect();
    let before = mesh.named_uv_set("lightmap").unwrap().clone();
    mesh.transform_named_uv(
        "lightmap",
        &[ids[0]],
        [0.25, -0.5],
        90.0,
        [1.0, 1.0],
        [0.0, 0.0],
    )
    .unwrap();
    let after = mesh.named_uv_set("lightmap").unwrap();
    assert_eq!(after.faces.get(&ids[1]), before.faces.get(&ids[1]));
    assert_ne!(after.faces.get(&ids[0]), before.faces.get(&ids[0]));
    assert_eq!(after.seams.len(), before.seams.len());
    assert!(mesh
        .transform_named_uv(
            "lightmap",
            &[ids[0], ids[0]],
            [0.0, 0.0],
            0.0,
            [1.0, 1.0],
            [0.0, 0.0]
        )
        .is_err());
}
