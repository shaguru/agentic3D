use ezee_core::{Command, CommandResult, ComponentId as Id, Mesh, ObjectId, Scene};
use serde_json::json;

fn ids(mesh: &Mesh) -> Vec<Id> {
    mesh.faces.iter().map(|face| face.id).collect()
}

fn grid(columns: u32) -> Mesh {
    let mut mesh = Mesh::plane("Tris to Quads", 2.0 * columns as f32, 2.0, columns, 1).unwrap();
    mesh.weighted_normals().unwrap();
    mesh.triangulate_faces(&ids(&mesh)).unwrap();
    mesh
}

fn two_triangles(points: [[f32; 3]; 4]) -> Mesh {
    let vertices: Vec<_> = points
        .into_iter()
        .enumerate()
        .map(|(index, point)| json!({"id": index + 1, "position": point}))
        .collect();
    let mesh: Mesh = serde_json::from_value(json!({
        "name": "Pair", "vertices": vertices,
        "faces": [{"id":5,"vertices":[1,2,3]}, {"id":6,"vertices":[1,3,4]}],
        "next_component_id":7
    }))
    .unwrap();
    mesh.validate_renderable().unwrap();
    mesh
}

fn scene() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreatePlane {
            name: "Tris to Quads".into(),
            width: 4.0,
            length: 2.0,
            segments_x: 2,
            segments_y: 1,
        })
        .unwrap();
    let face_ids = ids(&scene.object(ObjectId(1)).unwrap().mesh);
    scene
        .execute(Command::TriangulateFaces {
            object_id: ObjectId(1),
            face_ids,
        })
        .unwrap();
    scene
}

fn command(scene: &Scene) -> Command {
    Command::QuadrangulateFaces {
        object_id: ObjectId(1),
        face_ids: ids(&scene.object(ObjectId(1)).unwrap().mesh),
    }
}

#[test]
fn quads_preserve_winding_corners_original_diagonal_and_both_parent_lineages() {
    let mut mesh = grid(1);
    for face in &mut mesh.faces {
        face.material_slot = Some(2);
    }
    let source = mesh.clone();
    let parents = ids(&mesh);
    let diagonal = mesh
        .edges()
        .unwrap()
        .into_iter()
        .find(|edge| edge.faces.len() == 2)
        .unwrap()
        .edge;
    let change = mesh.quadrangulate_faces(&parents).unwrap();
    assert_eq!(mesh.vertices, source.vertices);
    assert_eq!(mesh.faces.len(), 1);
    assert_eq!(change.removed_faces, parents);
    assert_eq!(change.removed_edges, vec![diagonal]);
    assert!(change.created_vertices.is_empty() && change.removed_vertices.is_empty());
    let quad = &mesh.faces[0];
    assert_eq!(quad.material_slot, Some(2));
    assert_eq!(quad.vertices[0], diagonal.from);
    assert_eq!(quad.vertices[2], diagonal.to);
    assert_eq!(quad.vertices.len(), 4);
    assert!(mesh.normal(quad).unwrap().z > 0.99);
    assert_eq!(change.created_faces, vec![quad.id]);
    assert_eq!(change.selected_faces, vec![quad.id]);
    for parent in parents {
        assert_eq!(change.face_remap[&parent], vec![quad.id]);
    }
    for (index, vertex) in quad.vertices.iter().enumerate() {
        let (parent, corner) = source
            .faces
            .iter()
            .find_map(|face| {
                face.vertices
                    .iter()
                    .position(|id| id == vertex)
                    .map(|corner| (face, corner))
            })
            .unwrap();
        assert_eq!(mesh.uv0[&quad.id][index], source.uv0[&parent.id][corner]);
        assert_eq!(
            mesh.corner_normals[&quad.id][index],
            source.corner_normals[&parent.id][corner]
        );
    }
    let triangles = |mesh: &Mesh| {
        let mut triangles: Vec<_> = mesh
            .triangles()
            .unwrap()
            .into_iter()
            .map(|triangle| {
                let mut corners: Vec<_> = triangle
                    .positions
                    .into_iter()
                    .zip(triangle.uv0.unwrap())
                    .zip(triangle.normals)
                    .map(|((position, uv), normal)| {
                        (
                            position.map(f32::to_bits),
                            uv.map(f32::to_bits),
                            normal.map(f32::to_bits),
                        )
                    })
                    .collect();
                corners.sort_unstable();
                corners
            })
            .collect();
        triangles.sort_unstable();
        triangles
    };
    assert_eq!(triangles(&mesh), triangles(&source));
}

#[test]
fn quality_prefers_rectangles_and_input_order_does_not_change_pairing_or_ids() {
    let source = grid(3);
    let selected = ids(&source);
    let mut mesh = source.clone();
    let change = mesh.quadrangulate_faces(&selected).unwrap();
    assert_eq!(change.created_faces.len(), 3);
    assert!(mesh.faces.iter().all(|face| face.vertices.len() == 4));
    for face in &mesh.faces {
        let points: Vec<_> = face
            .vertices
            .iter()
            .map(|id| glam::Vec3::from(mesh.vertex(*id).unwrap().position))
            .collect();
        for index in 0..4 {
            assert!(
                (points[(index + 3) % 4] - points[index])
                    .dot(points[(index + 1) % 4] - points[index])
                    .abs()
                    < 1e-6
            );
        }
    }
    for offset in 0..selected.len() {
        let mut order = selected.clone();
        order.rotate_left(offset);
        if offset % 2 == 0 {
            order.reverse();
        }
        let mut reordered = source.clone();
        let actual = reordered.quadrangulate_faces(&order).unwrap();
        assert_eq!(reordered, mesh);
        assert_eq!(
            serde_json::to_value(actual).unwrap(),
            serde_json::to_value(&change).unwrap()
        );
    }
}

#[test]
fn unmatched_and_unselected_faces_remain_unchanged_and_unmatched_stay_selected() {
    let mut mesh = grid(2);
    let source = mesh.clone();
    let all = ids(&mesh);
    let selected = &all[..3];
    let change = mesh.quadrangulate_faces(selected).unwrap();
    assert_eq!(change.created_faces.len(), 1);
    assert_eq!(change.selected_faces.len(), 2);
    assert_eq!(mesh.vertices, source.vertices);
    for id in all.iter().filter(|id| !change.removed_faces.contains(id)) {
        assert_eq!(mesh.face(*id).unwrap(), source.face(*id).unwrap());
        assert_eq!(mesh.uv0.get(id), source.uv0.get(id));
        assert_eq!(mesh.corner_normals.get(id), source.corner_normals.get(id));
    }
    let unmatched = selected
        .iter()
        .find(|id| !change.removed_faces.contains(id))
        .unwrap();
    assert!(change.selected_faces.contains(unmatched));
    assert!(!change.selected_faces.contains(&all[3]));
}

#[test]
fn material_uv_and_normal_seams_are_skipped_without_erasing_any_authored_values() {
    for mutation in 0..7 {
        let mut mesh = grid(1);
        let parents = ids(&mesh);
        let shared = mesh.faces[0]
            .vertices
            .iter()
            .find(|id| mesh.faces[1].vertices.contains(id))
            .copied()
            .unwrap();
        let corner = mesh.faces[1]
            .vertices
            .iter()
            .position(|id| *id == shared)
            .unwrap();
        match mutation {
            0 => mesh.faces[1].material_slot = Some(0),
            1 => mesh.uv0.get_mut(&parents[1]).unwrap()[corner][0] += 1e-7,
            2 => {
                mesh.uv0.remove(&parents[1]);
            }
            3 => mesh.corner_normals.get_mut(&parents[1]).unwrap()[corner] = [0.0, 1.0, 0.0],
            4 => {
                mesh.corner_normals.remove(&parents[1]);
            }
            5 => {
                mesh.uv0.get_mut(&parents[1]).unwrap()[corner][0] =
                    f32::from_bits(mesh.uv0[&parents[1]][corner][0].to_bits() + 1)
            }
            _ => {
                let value = mesh.corner_normals[&parents[1]][corner][0];
                mesh.corner_normals.get_mut(&parents[1]).unwrap()[corner][0] =
                    f32::from_bits(value.to_bits() ^ 0x80000000);
            }
        }
        mesh.validate_renderable().unwrap();
        let before = mesh.clone();
        assert!(
            mesh.quadrangulate_faces(&parents).is_err(),
            "protected discontinuity {mutation}"
        );
        assert_eq!(
            serde_json::to_value(&mesh).unwrap(),
            serde_json::to_value(before).unwrap()
        );
    }
    let mut mesh = grid(2);
    let all = ids(&mesh);
    mesh.faces[1].material_slot = Some(0);
    let source = mesh.clone();
    let change = mesh.quadrangulate_faces(&all).unwrap();
    assert_eq!(change.created_faces.len(), 1);
    assert!(!change.removed_faces.contains(&all[0]));
    assert!(!change.removed_faces.contains(&all[1]));
    assert_eq!(mesh.face(all[1]).unwrap(), source.face(all[1]).unwrap());
}

#[test]
fn bent_concave_and_collinear_pairs_are_skipped_and_reversed_winding_is_preserved() {
    for points in [
        [[0., 0., 0.], [2., 0., 0.], [2., 2., 0.], [0., 2., 0.5]],
        [[0., 0., 0.], [2., 0., 0.], [0.5, 0.5, 0.], [0., 2., 0.]],
        [[0., 0., 0.], [1., 0., 0.], [2., 0., 0.], [0., 2., 0.]],
    ] {
        // The collinear candidate is made from individually nondegenerate triangles.
        let mut mesh = if points[2] == [2., 0., 0.] {
            let mut value = serde_json::to_value(two_triangles([
                [0., 0., 0.],
                [2., 0., 0.],
                [2., 2., 0.],
                [0., 2., 0.],
            ]))
            .unwrap();
            for (index, point) in points.into_iter().enumerate() {
                value["vertices"][index]["position"] = json!(point);
            }
            value["faces"][0]["vertices"] = json!([1, 2, 4]);
            value["faces"][1]["vertices"] = json!([2, 3, 4]);
            serde_json::from_value::<Mesh>(value).unwrap()
        } else {
            two_triangles(points)
        };
        mesh.validate_renderable().unwrap();
        let source = mesh.clone();
        assert!(mesh.quadrangulate_faces(&ids(&mesh)).is_err());
        assert_eq!(mesh, source);
    }
    let mut mesh = two_triangles([[0., 0., 0.], [2., 0., 0.], [2., 2., 0.], [0., 2., 0.]]);
    for face in &mut mesh.faces {
        face.vertices.reverse();
    }
    mesh.quadrangulate_faces(&ids(&mesh)).unwrap();
    assert!(mesh.normal(&mesh.faces[0]).unwrap().z < -0.99);
}

#[test]
fn invalid_scope_source_and_allocator_exhaustion_are_atomic() {
    let source = grid(1);
    let all = ids(&source);
    for selection in [
        vec![],
        vec![all[0]],
        vec![all[0], all[0]],
        vec![all[0], Id(999)],
    ] {
        let mut mesh = source.clone();
        assert!(mesh.quadrangulate_faces(&selection).is_err());
        assert_eq!(mesh, source);
    }
    let mut quad = Mesh::plane("Quad", 2., 2., 2, 1).unwrap();
    let source_quad = quad.clone();
    assert!(quad.quadrangulate_faces(&ids(&quad)).is_err());
    assert_eq!(quad, source_quad);
    for watermark in [u64::MAX, u64::MAX - 1] {
        let mut exhausted = serde_json::to_value(grid(2)).unwrap();
        exhausted["next_component_id"] = json!(watermark);
        let mut exhausted: Mesh = serde_json::from_value(exhausted).unwrap();
        let before = exhausted.clone();
        assert!(exhausted.quadrangulate_faces(&ids(&exhausted)).is_err());
        assert_eq!(exhausted, before);
    }
    let mut invalid = source;
    invalid.uv0.get_mut(&all[0]).unwrap()[0] = [f32::NAN, 0.];
    let before = invalid.clone();
    assert!(invalid.quadrangulate_faces(&all).is_err());
    assert_eq!(
        serde_json::to_value(&invalid).unwrap()["next_component_id"],
        serde_json::to_value(&before).unwrap()["next_component_id"]
    );
    assert!(invalid.uv0[&all[0]][0][0].is_nan());
}

#[test]
fn command_dry_run_history_persistence_replay_and_failed_batches_are_atomic() {
    let mut scene = scene();
    let command = command(&scene);
    let before = scene.summary().unwrap();
    let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    let execution = scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![command.clone()],
            true,
        )
        .unwrap();
    assert!(
        matches!(&execution.results[0], CommandResult::TopologyChanged { change, .. } if change.created_faces.len() == 2)
    );
    assert_eq!(scene.summary().unwrap(), before);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        journal
    );
    assert!(scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![
                command.clone(),
                Command::DeleteFaces {
                    object_id: ObjectId(1),
                    face_ids: vec![Id(999)]
                }
            ],
            false
        )
        .is_err());
    assert_eq!(scene.summary().unwrap(), before);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        journal
    );
    scene.execute(command).unwrap();
    let expected = scene.digest().unwrap();
    assert_eq!(scene.selection().faces.len(), 2);
    assert!(scene.selection().edges.is_empty() && scene.selection().vertices.is_empty());
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before["digest"].as_str().unwrap());
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), expected);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("quads.ezee");
    scene.save(&path).unwrap();
    assert_eq!(Scene::open(path).unwrap().digest().unwrap(), expected);
    assert_eq!(
        scene
            .command_log_file()
            .unwrap()
            .replay()
            .unwrap()
            .digest()
            .unwrap(),
        expected
    );
    assert_eq!(
        serde_json::from_value::<Command>(
            json!({"command":"mesh.quadrangulate_faces","args":{"object_id":1,"face_ids":[1,2]}})
        )
        .unwrap()
        .name(),
        "mesh.quadrangulate_faces"
    );
    assert!(serde_json::from_value::<Command>(
        json!({"command":"mesh.quadrangulate_faces","args":{"object_id":1}})
    )
    .is_err());
}

#[test]
fn shape_keys_guard_even_position_preserving_topology_edits() {
    let mut scene = scene();
    scene
        .execute(Command::AddShapeKey {
            object_id: ObjectId(1),
            name: "Keep topology".into(),
        })
        .unwrap();
    let before = scene.summary().unwrap();
    let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    let error = scene.execute(command(&scene)).unwrap_err().to_string();
    assert!(error.contains("shape keys"));
    assert_eq!(scene.summary().unwrap(), before);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        journal
    );
}
