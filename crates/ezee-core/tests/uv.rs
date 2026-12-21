use ezee_core::{Command, ComponentId, EdgeRef, FaceUv, Mesh, ObjectId, Scene};
use serde_json::json;

fn affine(p: [f32; 3], face: ComponentId) -> [f32; 2] {
    [
        p[0] + 2.0 * p[1] + 3.0 * p[2] + face.0 as f32 * 10.0,
        2.0 * p[0] - p[1] + p[2] - face.0 as f32 * 2.0,
    ]
}

fn mapped_cube() -> Mesh {
    let mut mesh = Mesh::cube("Seams", 2.0).unwrap();
    let uv: Vec<_> = mesh
        .faces
        .iter()
        .map(|f| FaceUv {
            face_id: f.id,
            corners: f
                .vertices
                .iter()
                .map(|id| affine(mesh.vertex(*id).unwrap().position, f.id))
                .collect(),
        })
        .collect();
    mesh.set_uv0(&uv).unwrap();
    mesh
}

fn near(a: [f32; 2], b: [f32; 2]) {
    for i in 0..2 {
        assert!((a[i] - b[i]).abs() < 0.0001, "{a:?} != {b:?}");
    }
}

fn face_matches_source(mesh: &Mesh, face: ComponentId, source: ComponentId) {
    for (vertex, uv) in mesh
        .face(face)
        .unwrap()
        .vertices
        .iter()
        .zip(&mesh.uv0[&face])
    {
        near(*uv, affine(mesh.vertex(*vertex).unwrap().position, source));
    }
}

#[test]
fn loop_cut_interpolates_each_side_of_seams_with_reversed_seed_equivalence() {
    let source = mapped_cube();
    let edge = EdgeRef::new(ComponentId(1), ComponentId(5)).unwrap();
    let mut mesh = source.clone();
    let change = mesh.loop_cut(edge, 0.2).unwrap();
    let mut reverse = source.clone();
    reverse
        .loop_cut(
            EdgeRef {
                from: edge.to,
                to: edge.from,
            },
            0.2,
        )
        .unwrap();
    assert_eq!(mesh, reverse);
    assert_eq!(mesh.uv0.len(), mesh.faces.len());
    for (old, children) in change.face_remap {
        for new in children {
            face_matches_source(&mesh, new, old);
        }
        assert!(!mesh.uv0.contains_key(&old));
    }
    for face in &source.faces {
        if mesh.faces.iter().any(|f| f.id == face.id) {
            assert_eq!(mesh.uv0[&face.id], source.uv0[&face.id]);
        }
    }
    assert!(mesh.triangles().unwrap().iter().all(|t| t.uv0.is_some()));
}

#[test]
fn inset_interpolates_ring_and_cap_without_losing_unchanged_faces() {
    let mut mesh = mapped_cube();
    let change = mesh.inset_faces(&[ComponentId(10)], 0.2).unwrap();
    assert_eq!(mesh.uv0.len(), mesh.faces.len());
    for new in &change.face_remap[&ComponentId(10)] {
        face_matches_source(&mesh, *new, ComponentId(10));
    }
    assert!(!mesh.uv0.contains_key(&ComponentId(10)));
}

#[test]
fn extrude_preserves_cap_uvs_and_unfolds_walls_at_source_edge_density() {
    for distance in [0.4, -0.2] {
        let mut mesh = mapped_cube();
        let source = mesh.clone();
        let top = ComponentId(10);
        let change = mesh.extrude_faces(&[top], distance).unwrap();
        let cap = change.selected_faces[0];
        assert_eq!(mesh.uv0[&cap], source.uv0[&top]);
        assert_eq!(mesh.uv0.len(), mesh.faces.len());
        for new in change.created_faces.into_iter().filter(|f| *f != cap) {
            let face = mesh.face(new).unwrap();
            let a = face.vertices[0];
            let b = face.vertices[1];
            let old = source.face(top).unwrap();
            let i = old.vertices.iter().position(|v| *v == a).unwrap();
            let j = old.vertices.iter().position(|v| *v == b).unwrap();
            let length = glam::Vec3::from(source.vertex(a).unwrap().position)
                .distance(glam::Vec3::from(source.vertex(b).unwrap().position));
            let width = glam::Vec2::from(source.uv0[&top][i])
                .distance(glam::Vec2::from(source.uv0[&top][j]));
            near(mesh.uv0[&new][2], [width, distance.abs() * width / length]);
        }
    }
}

#[test]
fn bevel_inherits_original_islands_and_maps_new_faces_without_mutating_source() {
    let mesh = mapped_cube();
    let original = mesh.clone();
    let evaluated = mesh.bevel_all_edges(0.1, 1, 0.5).unwrap();
    assert_eq!(mesh, original);
    assert_eq!(evaluated.uv0.len(), evaluated.faces.len());
    for (old, new) in mesh.faces.iter().zip(&evaluated.faces) {
        face_matches_source(&evaluated, new.id, old.id);
    }
    assert!(evaluated
        .triangles()
        .unwrap()
        .iter()
        .all(|t| t.uv0.is_some()));
}

#[test]
fn uv_edits_are_atomic_undoable_and_survive_save_and_modifier_apply() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Mapped".into(),
            size: 2.0,
        })
        .unwrap();
    let project = Command::UvBoxProject {
        object_id: ObjectId(1),
        tiles_per_meter: 2.0,
    };
    let before = scene.summary().unwrap();
    scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![project.clone()],
            true,
        )
        .unwrap();
    assert_eq!(scene.summary().unwrap(), before);
    scene.execute(project).unwrap();
    let mapped = scene.digest().unwrap();
    let key = scene
        .object(ObjectId(1))
        .unwrap()
        .evaluation_key(ezee_core::EvaluationTarget::Viewport)
        .unwrap();
    scene
        .execute(Command::UvClear {
            object_id: ObjectId(1),
        })
        .unwrap();
    assert!(scene.object(ObjectId(1)).unwrap().mesh.uv0.is_empty());
    assert_ne!(
        scene
            .object(ObjectId(1))
            .unwrap()
            .evaluation_key(ezee_core::EvaluationTarget::Viewport)
            .unwrap(),
        key
    );
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), mapped);
    scene
        .execute(Command::AddBevel {
            object_id: ObjectId(1),
            name: "Bevel".into(),
            width: 0.1,
            segments: 1,
            profile: 0.5,
            edge_mask: vec![],
            vertex_mask: vec![],
        })
        .unwrap();
    let evaluated = scene.object(ObjectId(1)).unwrap().evaluated_mesh().unwrap();
    scene
        .execute(Command::ApplyModifier {
            object_id: ObjectId(1),
            modifier_id: ezee_core::ModifierId(1),
            target: ezee_core::EvaluationTarget::Viewport,
        })
        .unwrap();
    assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, evaluated);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mapped.ezee");
    scene.save_as(&path).unwrap();
    let reopened = Scene::open(&path).unwrap();
    assert_eq!(scene.digest().unwrap(), reopened.digest().unwrap());
    assert_eq!(
        reopened.object(ObjectId(1)).unwrap().mesh.uv0,
        evaluated.uv0
    );
}

#[test]
fn malformed_uvs_and_failed_batches_leave_content_history_and_allocators_unchanged() {
    let mut mesh = mapped_cube();
    for corners in [
        vec![],
        vec![[0.0, 0.0]; 3],
        vec![[f32::NAN, 0.0]; 4],
        vec![[1.0e7, 0.0]; 4],
    ] {
        let before = mesh.clone();
        assert!(mesh
            .set_uv0(&[FaceUv {
                face_id: ComponentId(10),
                corners
            }])
            .is_err());
        assert_eq!(mesh, before);
    }
    let original = mesh.clone();
    let face = FaceUv {
        face_id: ComponentId(10),
        corners: vec![[0.0; 2]; 4],
    };
    assert!(mesh.set_uv0(&[face.clone(), face]).is_err());
    assert_eq!(mesh, original);
    assert!(mesh
        .set_uv0(&[FaceUv {
            face_id: ComponentId(999),
            corners: vec![[0.0; 2]; 4]
        }])
        .is_err());
    for scale in [0.0, f32::INFINITY, -1.0, 1001.0] {
        assert!(mesh.project_uv0_box(scale).is_err());
        assert_eq!(mesh, original);
    }
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Cube".into(),
            size: 2.0,
        })
        .unwrap();
    let before = serde_json::to_value(&scene).unwrap();
    assert!(scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![
                Command::UvBoxProject {
                    object_id: ObjectId(1),
                    tiles_per_meter: 1.0
                },
                Command::UvSet {
                    object_id: ObjectId(1),
                    faces: vec![FaceUv {
                        face_id: ComponentId(10),
                        corners: vec![]
                    }]
                }
            ],
            false
        )
        .is_err());
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    assert_eq!(scene.undo_label(), Some("scene.create_cube"));
}

#[test]
fn uv_transform_composes_scale_rotation_pivot_and_translation_without_merging_seams() {
    let mut mesh = mapped_cube();
    let normals: Vec<_> = mesh
        .faces
        .iter()
        .map(|face| {
            (
                face.id,
                vec![mesh.normal(face).unwrap().to_array(); face.vertices.len()],
            )
        })
        .collect();
    for (face_id, normals) in normals {
        mesh.corner_normals.insert(face_id, normals);
    }
    mesh.faces[0].material_slot = Some(3);
    let source = mesh.clone();
    let face = ComponentId(10);
    let args = ([1.25, -0.75], 90.0, [2.0, -0.5], [0.25, -0.5]);
    mesh.transform_uv0(&[face], args.0, args.1, args.2, args.3)
        .unwrap();
    for (before, after) in source.uv0[&face].iter().zip(&mesh.uv0[&face]) {
        let u = (f64::from(before[0]) - f64::from(args.3[0])) * f64::from(args.2[0]);
        let v = (f64::from(before[1]) - f64::from(args.3[1])) * f64::from(args.2[1]);
        let expected = [
            f64::from(args.3[0]) - v + f64::from(args.0[0]),
            f64::from(args.3[1]) + u + f64::from(args.0[1]),
        ];
        near(*after, [expected[0] as f32, expected[1] as f32]);
    }
    for id in source.uv0.keys().filter(|id| **id != face) {
        assert_eq!(mesh.uv0[id], source.uv0[id]);
    }
    let mut attributes = mesh.clone();
    attributes.uv0 = source.uv0.clone();
    assert_eq!(attributes, source, "non-UV mesh attributes changed");

    let mut forward = source.clone();
    let ids: Vec<_> = source.uv0.keys().copied().collect();
    forward
        .transform_uv0(&ids, args.0, args.1, args.2, args.3)
        .unwrap();
    let mut reverse = source;
    let reversed: Vec<_> = ids.into_iter().rev().collect();
    reverse
        .transform_uv0(&reversed, args.0, args.1, args.2, args.3)
        .unwrap();
    assert_eq!(forward, reverse);
}

#[test]
fn uv_transform_defaults_target_all_mapped_faces_and_preserves_partial_mapping() {
    let mut mesh = Mesh::cube("Partial", 2.0).unwrap();
    let mapped = mesh.faces[0].id;
    let unmapped = mesh.faces[1].id;
    mesh.set_uv0(&[FaceUv {
        face_id: mapped,
        corners: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    }])
    .unwrap();
    let before = mesh.clone();
    assert!(mesh
        .transform_uv0(&[unmapped], [0.0; 2], 0.0, [1.0; 2], [0.0; 2])
        .is_err());
    assert_eq!(mesh, before);
    mesh.transform_uv0(&[], [2.0, -3.0], 0.0, [-1.0, 1.0], [0.0; 2])
        .unwrap();
    assert_eq!(mesh.uv0.len(), 1);
    assert_eq!(
        mesh.uv0[&mapped],
        vec![[2.0, -3.0], [1.0, -3.0], [1.0, -2.0], [2.0, -2.0]]
    );
}

#[test]
fn uv_transform_rejects_invalid_or_overflowing_inputs_atomically() {
    let mut mesh = mapped_cube();
    let before = mesh.clone();
    let face = mesh.faces[0].id;
    for (translation, rotation, scale, pivot) in [
        ([1_000_001.0, 0.0], 0.0, [1.0, 1.0], [0.0, 0.0]),
        ([0.0, f32::NAN], 0.0, [1.0, 1.0], [0.0, 0.0]),
        ([0.0, 0.0], 36_001.0, [1.0, 1.0], [0.0, 0.0]),
        ([0.0, 0.0], -36_001.0, [1.0, 1.0], [0.0, 0.0]),
        ([0.0, 0.0], f32::INFINITY, [1.0, 1.0], [0.0, 0.0]),
        ([0.0, 0.0], 0.0, [0.0, 1.0], [0.0, 0.0]),
        ([0.0, 0.0], 0.0, [1.0, 0.0000001], [0.0, 0.0]),
        ([0.0, 0.0], 0.0, [1.0, -10001.0], [0.0, 0.0]),
        ([0.0, 0.0], 0.0, [f32::NAN, 1.0], [0.0, 0.0]),
        ([0.0, 0.0], 0.0, [1.0, 1.0], [1_000_001.0, 0.0]),
        ([0.0, 0.0], 0.0, [1.0, 1.0], [0.0, f32::INFINITY]),
        ([1_000_000.0, 0.0], 0.0, [1.0, 1.0], [0.0, 0.0]),
    ] {
        assert!(mesh
            .transform_uv0(&[face], translation, rotation, scale, pivot)
            .is_err());
        assert_eq!(mesh, before);
    }
    assert!(mesh
        .transform_uv0(&[face, face], [0.0; 2], 0.0, [1.0; 2], [0.0; 2])
        .is_err());
    assert_eq!(mesh, before);
    assert!(mesh
        .transform_uv0(&[ComponentId(999)], [0.0; 2], 0.0, [1.0; 2], [0.0; 2])
        .is_err());
    assert_eq!(mesh, before);
    let mut empty = Mesh::cube("Empty", 2.0).unwrap();
    assert!(empty
        .transform_uv0(&[], [0.0; 2], 0.0, [1.0; 2], [0.0; 2])
        .is_err());
}

#[test]
fn planar_unwrap_projects_only_selected_mapped_faces_and_rejects_bad_scope() {
    let mut mesh = mapped_cube();
    let mapped = mesh.faces[0].id;
    let other = mesh.faces[1].id;
    let original_other = mesh.uv0[&other].clone();
    let projection = mesh.planar_unwrap_uv0(&[mapped]).unwrap();
    assert_eq!(projection.len(), 1);
    assert_eq!(projection[0].face_id, mapped);
    assert_eq!(
        projection[0].corners.len(),
        mesh.face(mapped).unwrap().vertices.len()
    );

    mesh.set_uv0(&projection).unwrap();
    assert_eq!(mesh.uv0[&other], original_other);
    assert!(mesh.planar_unwrap_uv0(&[]).is_err());
    assert!(mesh.planar_unwrap_uv0(&[mapped, mapped]).is_err());
    let unmapped = mesh.faces[2].id;
    mesh.uv0.remove(&unmapped);
    let before = mesh.clone();
    assert!(mesh.planar_unwrap_uv0(&[unmapped]).is_err());
    assert_eq!(mesh, before);
}

#[test]
fn authored_uv_seam_is_deterministic_explicit_and_undoable() {
    let mut mesh = Mesh::plane("Seam", 2.0, 1.0, 2, 1).unwrap();
    let edge = EdgeRef::new(ComponentId(2), ComponentId(5)).unwrap();
    let source = mesh.clone();
    let faces = mesh.author_uv0_seams(&[edge]).unwrap();
    assert_eq!(faces.len(), 1);
    let target = faces[0].face_id;
    assert_eq!(target, mesh.faces[1].id);
    mesh.set_uv0(&faces).unwrap();
    assert_ne!(mesh.uv0[&target], source.uv0[&target]);
    assert_eq!(
        mesh.uv0[&source.faces[0].id],
        source.uv0[&source.faces[0].id]
    );
    assert!(mesh.author_uv0_seams(&[edge]).is_err());
    assert!(source.author_uv0_seams(&[edge, edge]).is_err());
    let boundary = EdgeRef::new(ComponentId(1), ComponentId(2)).unwrap();
    assert!(source.author_uv0_seams(&[boundary]).is_err());
    let mut unmapped = source.clone();
    unmapped.uv0.remove(&target);
    assert!(unmapped.author_uv0_seams(&[edge]).is_err());

    let mut scene = Scene::default();
    scene
        .execute(Command::CreatePlane {
            name: "Seam scene".into(),
            width: 2.0,
            length: 1.0,
            segments_x: 2,
            segments_y: 1,
        })
        .unwrap();
    let object = ObjectId(1);
    let before = scene.digest().unwrap();
    let payload = scene
        .object(object)
        .unwrap()
        .mesh
        .author_uv0_seams(&[edge])
        .unwrap();
    scene
        .execute(Command::UvSet {
            object_id: object,
            faces: payload,
        })
        .unwrap();
    let committed = scene.digest().unwrap();
    assert_ne!(committed, before);
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before);
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), committed);
}

#[test]
fn authored_uv_seam_clear_reverses_only_the_bounded_contract_atomically() {
    let mut mesh = Mesh::plane("Seam clear", 2.0, 1.0, 2, 1).unwrap();
    let edge = EdgeRef::new(ComponentId(2), ComponentId(5)).unwrap();
    let source = mesh.clone();
    let authored = mesh.author_uv0_seams(&[edge]).unwrap();
    mesh.set_uv0(&authored).unwrap();
    let cleared = mesh.clear_uv0_seams(&[edge]).unwrap();
    mesh.set_uv0(&cleared).unwrap();
    assert_eq!(mesh, source);
    assert!(mesh.clear_uv0_seams(&[edge]).is_err());

    let mut arbitrary = source.clone();
    let right = arbitrary.faces[1].id;
    arbitrary.uv0.get_mut(&right).unwrap()[0][0] += 0.25;
    let before = arbitrary.clone();
    assert!(arbitrary.clear_uv0_seams(&[edge]).is_err());
    assert_eq!(arbitrary, before);
}

#[test]
fn unwrap_uv0_islands_is_stable_connected_and_scope_bounded() {
    let mesh = Mesh::plane("Unwrap", 3.0, 1.0, 3, 1).unwrap();
    let selected = vec![mesh.faces[1].id, mesh.faces[0].id];
    let first = mesh.unwrap_uv0_islands(&selected).unwrap();
    let reversed = mesh
        .unwrap_uv0_islands(&selected.iter().copied().rev().collect::<Vec<_>>())
        .unwrap();
    assert_eq!(first, reversed);
    assert_eq!(
        first.iter().map(|face| face.face_id).collect::<Vec<_>>(),
        selected
            .iter()
            .copied()
            .min()
            .into_iter()
            .chain(selected.iter().copied().max())
            .collect::<Vec<_>>()
    );
    assert_eq!(first.len(), 2);
    let shared = mesh
        .edges()
        .unwrap()
        .into_iter()
        .find(|entry| entry.faces == vec![mesh.faces[0].id, mesh.faces[1].id])
        .unwrap()
        .edge;
    let left = first
        .iter()
        .find(|face| face.face_id == mesh.faces[0].id)
        .unwrap();
    let right = first
        .iter()
        .find(|face| face.face_id == mesh.faces[1].id)
        .unwrap();
    for vertex in [shared.from, shared.to] {
        let left_index = mesh
            .face(left.face_id)
            .unwrap()
            .vertices
            .iter()
            .position(|id| *id == vertex)
            .unwrap();
        let right_index = mesh
            .face(right.face_id)
            .unwrap()
            .vertices
            .iter()
            .position(|id| *id == vertex)
            .unwrap();
        assert_eq!(left.corners[left_index], right.corners[right_index]);
    }
    let source_unselected = mesh.uv0[&mesh.faces[2].id].clone();
    let mut candidate = mesh.clone();
    candidate.set_uv0(&first).unwrap();
    assert_eq!(candidate.uv0[&mesh.faces[2].id], source_unselected);
}

#[test]
fn unwrap_uv0_islands_preserves_authored_seam_chart_boundaries_and_rejects_bad_scope() {
    let mut mesh = Mesh::plane("Unwrap seams", 2.0, 1.0, 2, 1).unwrap();
    let edge = EdgeRef::new(ComponentId(2), ComponentId(5)).unwrap();
    let seam = mesh.author_uv0_seams(&[edge]).unwrap();
    mesh.set_uv0(&seam).unwrap();
    let result = mesh.unwrap_uv0_islands(&[]).unwrap();
    assert_eq!(result.len(), 2);
    let left_face = mesh.faces[0].id;
    let right_face = mesh.faces[1].id;
    let left = result
        .iter()
        .find(|face| face.face_id == left_face)
        .unwrap();
    let right = result
        .iter()
        .find(|face| face.face_id == right_face)
        .unwrap();
    let left_index = mesh
        .face(left_face)
        .unwrap()
        .vertices
        .iter()
        .position(|id| *id == edge.from)
        .unwrap();
    let right_index = mesh
        .face(right_face)
        .unwrap()
        .vertices
        .iter()
        .position(|id| *id == edge.from)
        .unwrap();
    assert!((right.corners[right_index][0] - left.corners[left_index][0]).abs() >= 1.9);
    let before = mesh.clone();
    assert!(mesh.unwrap_uv0_islands(&[left_face, left_face]).is_err());
    assert_eq!(mesh, before);
    assert!(mesh.unwrap_uv0_islands(&[ComponentId(999)]).is_err());
    let mut partial = mesh.clone();
    partial.uv0.remove(&right_face);
    assert!(partial.unwrap_uv0_islands(&[right_face]).is_err());
}

#[test]
fn uv_transform_command_defaults_are_wire_compatible() {
    let command: Command = serde_json::from_value(json!({
        "command": "mesh.uv_transform",
        "args": {"object_id": 1}
    }))
    .unwrap();
    match command {
        Command::UvTransform {
            object_id,
            face_ids,
            translation,
            rotation_degrees,
            scale,
            pivot,
        } => {
            assert_eq!(object_id, ObjectId(1));
            assert!(face_ids.is_empty());
            assert_eq!(translation, [0.0; 2]);
            assert_eq!(rotation_degrees, 0.0);
            assert_eq!(scale, [1.0; 2]);
            assert_eq!(pivot, [0.0; 2]);
        }
        other => panic!("unexpected command: {other:?}"),
    }
    let discovery = ezee_core::discover_commands(Some("mesh.uv_transform"), false).unwrap();
    let entry = &discovery["commands"][0];
    assert_eq!(entry["result"], "Changed");
    let schema = &entry["input_schema"];
    assert_eq!(schema["required"], json!(["object_id"]));
    assert_eq!(
        schema["properties"]["translation"]["default"],
        json!([0.0, 0.0])
    );
    assert_eq!(schema["properties"]["scale"]["default"], json!([1.0, 1.0]));
    assert_eq!(
        schema["properties"]["rotation_degrees"]["maximum"]
            .as_f64()
            .unwrap(),
        36000.0
    );
    assert!(serde_json::from_value::<Command>(json!({
        "command": "mesh.uv_transform",
        "args": {"object_id": 1, "unexpected": true}
    }))
    .is_err());
}

#[test]
fn uv_grid_pack_command_defaults_and_scene_lifecycle_are_wire_compatible() {
    let command: Command = serde_json::from_value(json!({
        "command": "mesh.uv_pack_grid",
        "args": {"object_id": 1}
    }))
    .unwrap();
    match command {
        Command::UvPackGrid {
            object_id,
            face_ids,
            padding,
        } => {
            assert_eq!(object_id, ObjectId(1));
            assert!(face_ids.is_empty());
            assert!((padding - 0.04).abs() < f32::EPSILON);
        }
        other => panic!("unexpected command: {other:?}"),
    }

    let discovery = ezee_core::discover_commands(Some("mesh.uv_pack_grid"), false).unwrap();
    let entry = &discovery["commands"][0];
    assert_eq!(entry["result"], json!("Changed"));
    assert_eq!(entry["input_schema"]["required"], json!(["object_id"]));
    assert!(
        (entry["input_schema"]["properties"]["padding"]["default"]
            .as_f64()
            .unwrap()
            - 0.04)
            .abs()
            < 1.0e-6
    );

    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Pack command".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::UvBoxProject {
            object_id: ObjectId(1),
            tiles_per_meter: 1.0,
        })
        .unwrap();
    let before = scene.digest().unwrap();
    let execution = scene
        .execute(Command::UvPackGrid {
            object_id: ObjectId(1),
            face_ids: vec![],
            padding: 0.04,
        })
        .unwrap();
    assert_eq!(execution.changed_ids, vec![ObjectId(1)]);
    assert_ne!(scene.digest().unwrap(), before);
    assert!(scene
        .object(ObjectId(1))
        .unwrap()
        .mesh
        .uv0
        .values()
        .flatten()
        .all(|uv| uv.iter().all(|value| (0.0..=1.0).contains(value))));
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before);
}

#[test]
fn uv_transform_dry_run_failed_batch_undo_redo_save_and_journal_replay() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "UV lifecycle".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::UvBoxProject {
            object_id: ObjectId(1),
            tiles_per_meter: 1.0,
        })
        .unwrap();
    let mapped = scene.object(ObjectId(1)).unwrap().mesh.clone();
    let before = serde_json::to_value(&scene).unwrap();
    let before_journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    let transform = Command::UvTransform {
        object_id: ObjectId(1),
        face_ids: vec![],
        translation: [0.25, -0.75],
        rotation_degrees: -30.0,
        scale: [-2.0, 0.5],
        pivot: [0.5, 0.5],
    };
    let dry_run = scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![transform.clone()],
            true,
        )
        .unwrap();
    assert!(dry_run.dry_run);
    assert_eq!(dry_run.changed_ids, vec![ObjectId(1)]);
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        before_journal
    );
    assert!(scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![
                transform.clone(),
                Command::UvTransform {
                    object_id: ObjectId(1),
                    face_ids: vec![ComponentId(999)],
                    translation: [0.0; 2],
                    rotation_degrees: 0.0,
                    scale: [1.0; 2],
                    pivot: [0.0; 2],
                },
            ],
            false,
        )
        .is_err());
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        before_journal
    );
    assert_eq!(scene.undo_label(), Some("mesh.uv_box_project"));
    let key = scene
        .object(ObjectId(1))
        .unwrap()
        .evaluation_key(ezee_core::EvaluationTarget::Viewport)
        .unwrap();
    let execution = scene.execute(transform).unwrap();
    assert_eq!(execution.changed_ids, vec![ObjectId(1)]);
    let transformed = scene.object(ObjectId(1)).unwrap().mesh.clone();
    assert_ne!(mapped.uv0, transformed.uv0);
    assert_ne!(
        scene
            .object(ObjectId(1))
            .unwrap()
            .evaluation_key(ezee_core::EvaluationTarget::Viewport)
            .unwrap(),
        key
    );
    scene.undo().unwrap();
    assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, mapped);
    scene.redo().unwrap();
    assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, transformed);
    let log: ezee_core::CommandLogFile =
        serde_json::from_slice(&serde_json::to_vec(&scene.command_log_file().unwrap()).unwrap())
            .unwrap();
    let replayed = log.replay().unwrap();
    assert_eq!(
        serde_json::to_value(&scene).unwrap(),
        serde_json::to_value(&replayed).unwrap()
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("uv_transform.ezee");
    scene.save_as(&path).unwrap();
    let reopened = Scene::open(path).unwrap();
    assert_eq!(reopened.schema_version, 22);
    assert_eq!(reopened.digest().unwrap(), scene.digest().unwrap());
    assert_eq!(reopened.object(ObjectId(1)).unwrap().mesh, transformed);
}

#[test]
fn uv_transform_accepts_inclusive_limits_and_exact_full_or_quarter_turns() {
    let mut mesh = Mesh::cube("UV limits", 2.0).unwrap();
    let face = mesh.faces[0].id;
    mesh.set_uv0(&[FaceUv {
        face_id: face,
        corners: vec![[1_000_000.0, 1_000_000.0]; 4],
    }])
    .unwrap();
    mesh.transform_uv0(&[], [0.0; 2], 90.0, [1.0; 2], [0.0; 2])
        .unwrap();
    assert_eq!(mesh.uv0[&face], vec![[-1_000_000.0, 1_000_000.0]; 4]);
    let before = mesh.clone();
    mesh.transform_uv0(&[], [0.0; 2], -36000.0, [1.0; 2], [0.0; 2])
        .unwrap();
    assert_eq!(mesh, before);
    mesh.set_uv0(&[FaceUv {
        face_id: face,
        corners: vec![[1_000_000.0, -1_000_000.0]; 4],
    }])
    .unwrap();
    mesh.transform_uv0(
        &[],
        [-1_000_000.0, 1_000_000.0],
        36000.0,
        [-1.0e-6, 10000.0],
        [1_000_000.0, -1_000_000.0],
    )
    .unwrap();
    assert_eq!(mesh.uv0[&face], vec![[0.0; 2]; 4]);
}

#[test]
fn uv_transform_preserves_renderable_nonplanar_source_geometry() {
    let mut mesh = Mesh::plane("Applied deformation", 2.0, 2.0, 1, 1).unwrap();
    mesh.vertices[0].position[2] = 0.25;
    assert!(mesh.validate().is_err());
    mesh.validate_renderable().unwrap();
    let before = mesh.clone();
    mesh.transform_uv0(&[], [0.25, 0.5], 90.0, [1.0; 2], [0.0; 2])
        .unwrap();
    assert_ne!(mesh.uv0, before.uv0);
    mesh.uv0 = before.uv0.clone();
    assert_eq!(mesh, before);
}

#[test]
fn uv_grid_pack_is_deterministic_bounded_and_preserves_source_attributes() {
    let source = mapped_cube();
    let ids: Vec<_> = source.uv0.keys().copied().collect();
    let mut packed = source.clone();
    packed.pack_uv0_grid(&[], 0.05).unwrap();
    let mut reversed = source.clone();
    let mut reversed_ids = ids.clone();
    reversed_ids.reverse();
    reversed.pack_uv0_grid(&reversed_ids, 0.05).unwrap();
    assert_eq!(packed, reversed, "face order must not change the layout");
    assert_eq!(packed.faces, source.faces);
    assert_eq!(packed.vertices, source.vertices);

    let columns = (ids.len() as f32).sqrt().ceil() as usize;
    let rows = ids.len().div_ceil(columns);
    let cell_width = 1.0 / columns as f32;
    let cell_height = 1.0 / rows as f32;
    for (index, id) in ids.iter().enumerate() {
        let column = index % columns;
        let row = index / columns;
        let min_u = column as f32 * cell_width + 0.05 * cell_width - 1.0e-5;
        let max_u = (column as f32 + 1.0) * cell_width - 0.05 * cell_width + 1.0e-5;
        let min_v = 1.0 - (row as f32 + 1.0) * cell_height + 0.05 * cell_height - 1.0e-5;
        let max_v = 1.0 - row as f32 * cell_height - 0.05 * cell_height + 1.0e-5;
        for uv in &packed.uv0[id] {
            assert!((min_u..=max_u).contains(&uv[0]), "{id:?}: {uv:?}");
            assert!((min_v..=max_v).contains(&uv[1]), "{id:?}: {uv:?}");
        }
    }
}

#[test]
fn uv_grid_pack_supports_partial_mapping_and_rejects_invalid_inputs_atomically() {
    let mut mesh = Mesh::cube("Partial pack", 2.0).unwrap();
    let mapped = mesh.faces[0].id;
    let untouched = mesh.faces[1].id;
    mesh.set_uv0(&[FaceUv {
        face_id: mapped,
        corners: vec![[-4.0, -2.0], [2.0, -2.0], [2.0, 5.0], [-4.0, 5.0]],
    }])
    .unwrap();
    let before_unmapped = mesh.clone();
    mesh.pack_uv0_grid(&[mapped], 0.1).unwrap();
    assert!(mesh.uv0[&mapped]
        .iter()
        .all(|uv| { uv.iter().all(|value| (0.0..=1.0).contains(value)) }));
    assert!(!mesh.uv0.contains_key(&untouched));
    for (padding, ids) in [
        (-0.01, vec![mapped]),
        (0.5, vec![mapped]),
        (f32::NAN, vec![mapped]),
        (0.1, vec![untouched]),
        (0.1, vec![mapped, mapped]),
    ] {
        let mut candidate = mesh.clone();
        assert!(candidate.pack_uv0_grid(&ids, padding).is_err());
        assert_eq!(candidate, mesh);
    }

    let mut degenerate = before_unmapped;
    degenerate
        .set_uv0(&[FaceUv {
            face_id: mapped,
            corners: vec![[1.0, 1.0]; 4],
        }])
        .unwrap();
    let before = degenerate.clone();
    assert!(degenerate.pack_uv0_grid(&[mapped], 0.1).is_err());
    assert_eq!(degenerate, before);
}

fn two_connected_uv_charts() -> Mesh {
    let mut mesh = Mesh::plane("Two UV charts", 4.0, 1.0, 4, 1).unwrap();
    for face in &mesh.faces[2..] {
        for uv in mesh.uv0.get_mut(&face.id).unwrap() {
            uv[0] += 10.0;
        }
    }
    mesh.validate_renderable().unwrap();
    mesh
}

#[test]
fn uv_island_pack_keeps_connected_faces_as_affine_units_in_stable_padded_cells() {
    let source = two_connected_uv_charts();
    let mut packed = source.clone();
    packed.pack_uv0_islands(&[], 0.04).unwrap();
    let mut reversed = source.clone();
    let ids = source
        .faces
        .iter()
        .rev()
        .map(|face| face.id)
        .collect::<Vec<_>>();
    reversed.pack_uv0_islands(&ids, 0.04).unwrap();
    assert_eq!(packed, reversed);
    assert_eq!(packed.vertices, source.vertices);
    assert_eq!(packed.faces, source.faces);
    assert_eq!(packed.corner_normals, source.corner_normals);
    for (chart_index, faces) in source.faces.chunks(2).enumerate() {
        let original = source.uv0[&faces[0].id][0];
        let translated = packed.uv0[&faces[0].id][0];
        for face in faces {
            for (uv, result) in source.uv0[&face.id].iter().zip(&packed.uv0[&face.id]) {
                for axis in 0..2 {
                    assert!(
                        (result[axis] - translated[axis] - (uv[axis] - original[axis]) * 0.92)
                            .abs()
                            < 2.0e-6
                    );
                }
                assert!((chart_index as f32 * 0.5 + 0.02 - 1.0e-6
                    ..=chart_index as f32 * 0.5 + 0.48 + 1.0e-6)
                    .contains(&result[0]));
                assert!((0.04 - 1.0e-6..=0.96 + 1.0e-6).contains(&result[1]));
            }
        }
        let mut partial = packed.clone();
        assert!(
            partial.pack_uv0_islands(&[faces[0].id], 0.04).is_err(),
            "connected faces remain one island after packing"
        );
        assert_eq!(partial, packed);
    }
    let mut face_grid = source.clone();
    face_grid.pack_uv0_grid(&[], 0.04).unwrap();
    assert_ne!(
        packed.uv0, face_grid.uv0,
        "legacy face-grid packing remains a separate operation"
    );
}

#[test]
fn uv_island_pack_scope_preserves_unselected_and_unmapped_faces_and_rejects_partial_charts() {
    let mut source = two_connected_uv_charts();
    let selected = source.faces[..2]
        .iter()
        .map(|face| face.id)
        .collect::<Vec<_>>();
    let unmapped = source.faces[3].id;
    source.uv0.remove(&unmapped);
    let untouched = source.faces[2].id;
    let mut packed = source.clone();
    packed.pack_uv0_islands(&selected, 0.1).unwrap();
    assert_eq!(packed.uv0[&untouched], source.uv0[&untouched]);
    assert!(!packed.uv0.contains_key(&unmapped));
    assert_eq!(packed.vertices, source.vertices);
    assert_eq!(packed.faces, source.faces);
    for (ids, padding) in [
        (vec![selected[0]], 0.04),
        (vec![selected[0], selected[0]], 0.04),
        (vec![ComponentId(999)], 0.04),
        (vec![unmapped], 0.04),
        (selected.clone(), -0.01),
        (selected.clone(), 0.5),
        (selected.clone(), f32::NAN),
        (selected.clone(), f32::INFINITY),
    ] {
        let mut rejected = source.clone();
        assert!(rejected.pack_uv0_islands(&ids, padding).is_err());
        assert_eq!(rejected, source);
    }
    let mut empty = source.clone();
    empty.uv0.clear();
    let before = empty.clone();
    assert!(empty.pack_uv0_islands(&[], 0.04).is_err());
    assert_eq!(empty, before);
}

#[test]
fn uv_island_pack_handles_extreme_and_subnormal_ranges_and_rejects_degenerate_precision() {
    for magnitude in [1.0e6, f32::from_bits(1)] {
        let mut mesh = Mesh::plane("UV range", 1.0, 1.0, 1, 1).unwrap();
        let id = mesh.faces[0].id;
        mesh.set_uv0(&[FaceUv {
            face_id: id,
            corners: vec![
                [-magnitude, -magnitude],
                [magnitude, -magnitude],
                [magnitude, magnitude],
                [-magnitude, magnitude],
            ],
        }])
        .unwrap();
        mesh.pack_uv0_islands(&[], 0.0).unwrap();
        assert_eq!(
            mesh.uv0[&id],
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
        );
    }
    for corners in [
        vec![[0.0, 0.0]; 4],
        vec![[0.0, 0.0], [1.0e-30, 0.0], [1.0, 1.0], [0.0, 1.0]],
    ] {
        let mut mesh = Mesh::plane("UV precision", 1.0, 1.0, 1, 1).unwrap();
        mesh.set_uv0(&[FaceUv {
            face_id: mesh.faces[0].id,
            corners,
        }])
        .unwrap();
        let before = mesh.clone();
        assert!(mesh.pack_uv0_islands(&[], 0.04).is_err());
        assert_eq!(mesh, before);
    }
    let mut invalid = two_connected_uv_charts();
    let id = invalid.faces[0].id;
    invalid.uv0.get_mut(&id).unwrap()[0][0] = f32::INFINITY;
    let before = invalid.clone();
    assert!(invalid.pack_uv0_islands(&[], 0.04).is_err());
    assert_eq!(invalid, before);
}

#[test]
fn uv_island_pack_preserves_continuity_tolerance_or_rejects_without_welding() {
    let source = Mesh::plane("Near UV continuity", 2.0, 1.0, 2, 1).unwrap();
    for (size, discrepancy, padding, succeeds) in [
        (0.001, 0.5e-6, 0.04, false),
        (1.0, 0.5e-6, 0.04, true),
        (1.0e6, 2.0e-6, 0.0, false),
    ] {
        let mut mesh = source.clone();
        let left = mesh.faces[0].id;
        let right = mesh.faces[1].id;
        mesh.set_uv0(&[
            FaceUv {
                face_id: left,
                corners: vec![
                    [0.0, 0.0],
                    [size * 0.5, 0.0],
                    [size * 0.5, size],
                    [0.0, size],
                ],
            },
            FaceUv {
                face_id: right,
                corners: vec![
                    [size * 0.5, discrepancy],
                    [size, 0.0],
                    [size, size],
                    [size * 0.5, size + discrepancy],
                ],
            },
        ])
        .unwrap();
        let before = mesh.clone();
        let outcome = mesh.pack_uv0_islands(&[], padding);
        if succeeds {
            outcome.unwrap();
            assert_ne!(
                mesh.uv0[&left][1], mesh.uv0[&right][0],
                "near-continuous corners must never be welded"
            );
        } else {
            assert!(outcome.is_err());
            assert_eq!(mesh, before);
        }
    }
}

#[test]
fn uv_island_pack_command_defaults_dry_run_failed_batch_history_reopen_and_replay() {
    let command: Command =
        serde_json::from_value(json!({"command":"mesh.uv_pack_islands","args":{"object_id":1}}))
            .unwrap();
    assert!(
        matches!(command, Command::UvPackIslands { object_id:ObjectId(1), ref face_ids, padding } if face_ids.is_empty() && padding == 0.04)
    );
    let discovery = ezee_core::discover_commands(Some("mesh.uv_pack_islands"), false).unwrap();
    let entry = &discovery["commands"][0];
    assert_eq!(entry["category"], "uv");
    assert_eq!(entry["result"], "Changed");
    assert_eq!(entry["input_schema"]["required"], json!(["object_id"]));
    assert!(
        (entry["input_schema"]["properties"]["padding"]["default"]
            .as_f64()
            .unwrap()
            - 0.04)
            .abs()
            < 1.0e-6
    );
    assert!(serde_json::from_value::<Command>(
        json!({"command":"mesh.uv_pack_islands","args":{"object_id":1,"unexpected":true}})
    )
    .is_err());
    let mut scene = Scene::default();
    scene
        .execute(Command::CreatePlane {
            name: "Packed chart".into(),
            width: 2.0,
            length: 1.0,
            segments_x: 2,
            segments_y: 1,
        })
        .unwrap();
    let before = scene.digest().unwrap();
    let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    let dry = scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![command.clone()],
            true,
        )
        .unwrap();
    assert!(dry.dry_run);
    assert_eq!(scene.digest().unwrap(), before);
    assert!(scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![
                command.clone(),
                Command::UvPackIslands {
                    object_id: ObjectId(1),
                    face_ids: vec![],
                    padding: 0.5
                }
            ],
            false
        )
        .is_err());
    assert_eq!(scene.digest().unwrap(), before);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        journal
    );
    let candidate = scene
        .preview_commands(vec![command.clone()])
        .unwrap()
        .digest()
        .unwrap();
    scene.execute(command).unwrap();
    assert_eq!(scene.digest().unwrap(), candidate);
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before);
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), candidate);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("island-pack.ezee");
    scene.save_as(&path).unwrap();
    assert_eq!(Scene::open(path).unwrap().digest().unwrap(), candidate);
    assert_eq!(
        scene
            .command_log_file()
            .unwrap()
            .replay()
            .unwrap()
            .digest()
            .unwrap(),
        candidate
    );
}
