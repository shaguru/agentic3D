use ezee_core::{Command, CommandResult, ComponentId as Id, EdgeRef, Mesh, ObjectId, Scene};
use glam::Vec3;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

fn edge(a: u64, b: u64) -> EdgeRef {
    EdgeRef::new(Id(a), Id(b)).unwrap()
}

fn ring() -> Vec<EdgeRef> {
    vec![edge(1, 5), edge(2, 6), edge(3, 7), edge(4, 8)]
}

fn mesh_json(mesh: &Mesh) -> serde_json::Value {
    serde_json::to_value(mesh).unwrap()
}

fn face_area(mesh: &Mesh, id: Id) -> f64 {
    let points = mesh.positions(mesh.face(id).unwrap()).unwrap();
    (1..points.len() - 1)
        .map(|index| {
            (points[index].as_dvec3() - points[0].as_dvec3())
                .cross(points[index + 1].as_dvec3() - points[0].as_dvec3())
                .length()
                * 0.5
        })
        .sum()
}

fn authored_cube() -> Mesh {
    let mut mesh = Mesh::cube("Authored Connect", 2.0).unwrap();
    for (index, face) in mesh.faces.clone().into_iter().enumerate() {
        mesh.faces[index].material_slot = Some(index as u32);
        // Deliberately non-affine UVs ensure interpolation follows source-edge
        // corners rather than a new projection or a neighboring face's seam.
        mesh.uv0.insert(
            face.id,
            vec![[0.0, index as f32], [2.0, 0.3], [1.3, 2.1], [-0.2, 1.0]],
        );
        let normal = mesh.normal(&face).unwrap();
        mesh.corner_normals.insert(
            face.id,
            [0.0_f32, 0.1, -0.08, 0.16]
                .map(|offset| {
                    (normal + Vec3::new(offset, offset * 0.5, offset * 0.3))
                        .normalize()
                        .to_array()
                })
                .to_vec(),
        );
    }
    mesh.validate().unwrap();
    mesh
}

#[test]
fn closed_ring_segments_slide_and_corner_lineage_are_continuous_and_order_invariant() {
    let source = authored_cube();
    for segments in [1, 3, 8, 64] {
        for slide in [-0.99, -0.7, 0.0, 0.6, 0.99] {
            let mut mesh = source.clone();
            let change = mesh.connect_edges(&ring(), segments, slide).unwrap();
            let stats = mesh.validate().unwrap();
            assert_eq!(stats.vertices, 8 + 4 * segments as usize);
            assert_eq!(stats.faces, 2 + 4 * (segments as usize + 1));
            assert_eq!(stats.boundary_edges, 0);
            assert_eq!(change.selected_edges.len(), 4 * segments as usize);
            assert_eq!(change.removed_edges, ring());
            assert!(change.selected_faces.is_empty());
            assert!(change.removed_vertices.is_empty());
            assert_eq!(mesh.face(Id(9)).unwrap(), source.face(Id(9)).unwrap());
            assert_eq!(mesh.face(Id(10)).unwrap(), source.face(Id(10)).unwrap());
            assert_eq!(mesh.uv0[&Id(9)], source.uv0[&Id(9)]);
            assert_eq!(mesh.corner_normals[&Id(10)], source.corner_normals[&Id(10)]);

            let mut split_source = BTreeMap::new();
            for split in &change.split_edges {
                split_source.insert(split.vertex, split.original);
            }
            for chain in &change.edge_chains {
                let positions: Vec<_> = chain
                    .vertices
                    .iter()
                    .map(|id| mesh.vertex(*id).unwrap().position)
                    .collect();
                let a = Vec3::from(source.vertex(chain.original.from).unwrap().position);
                let b = Vec3::from(source.vertex(chain.original.to).unwrap().position);
                let mut last = 0.0;
                for (id, p) in chain.vertices.iter().zip(positions) {
                    split_source.insert(*id, chain.original);
                    let t = (Vec3::from(p) - a).dot(b - a) / (b - a).length_squared();
                    assert!(t > last && t < 1.0);
                    last = t;
                }
                assert_eq!(chain.replacements.len(), segments as usize + 1);
            }
            let expected_z: Vec<_> = (1..=segments)
                .map(|index| -1.0 + 2.0 * (index as f32 + slide) / (segments as f32 + 1.0))
                .collect();
            for vertex in &change.created_vertices {
                assert!(expected_z
                    .iter()
                    .any(|z| (mesh.vertex(*vertex).unwrap().position[2] - z).abs() < 1.0e-6));
            }
            for (old_id, children) in &change.face_remap {
                let old = source.face(*old_id).unwrap();
                assert_eq!(children.len(), segments as usize + 1);
                assert!(
                    (children.iter().map(|id| face_area(&mesh, *id)).sum::<f64>()
                        - face_area(&source, *old_id))
                    .abs()
                        < 1.0e-5
                );
                for child in children {
                    let face = mesh.face(*child).unwrap();
                    assert_eq!(face.material_slot, old.material_slot);
                    assert!(mesh.normal(face).unwrap().dot(source.normal(old).unwrap()) > 0.9999);
                    for (corner, vertex) in face.vertices.iter().enumerate() {
                        if let Some(index) = old.vertices.iter().position(|id| id == vertex) {
                            assert_eq!(mesh.uv0[child][corner], source.uv0[old_id][index]);
                            assert_eq!(
                                mesh.corner_normals[child][corner],
                                source.corner_normals[old_id][index]
                            );
                            continue;
                        }
                        let split = split_source[vertex];
                        let a_index = old
                            .vertices
                            .iter()
                            .position(|id| *id == split.from)
                            .unwrap();
                        let b_index = old.vertices.iter().position(|id| *id == split.to).unwrap();
                        let a = Vec3::from(source.vertex(split.from).unwrap().position).as_dvec3();
                        let b = Vec3::from(source.vertex(split.to).unwrap().position).as_dvec3();
                        let p = Vec3::from(mesh.vertex(*vertex).unwrap().position).as_dvec3();
                        let t = (p - a).dot(b - a) / (b - a).length_squared();
                        let uv_a = source.uv0[old_id][a_index];
                        let uv_b = source.uv0[old_id][b_index];
                        for axis in 0..2 {
                            let expected =
                                f64::from(uv_a[axis]) * (1.0 - t) + f64::from(uv_b[axis]) * t;
                            assert!(
                                (f64::from(mesh.uv0[child][corner][axis]) - expected).abs()
                                    < 1.0e-6
                            );
                        }
                        let expected = (Vec3::from(source.corner_normals[old_id][a_index])
                            .as_dvec3()
                            * (1.0 - t)
                            + Vec3::from(source.corner_normals[old_id][b_index]).as_dvec3() * t)
                            .normalize();
                        assert!(
                            Vec3::from(mesh.corner_normals[child][corner])
                                .as_dvec3()
                                .distance(expected)
                                < 1.0e-6
                        );
                    }
                }
            }
            let mut reverse = source.clone();
            let reordered: Vec<_> = ring()
                .into_iter()
                .rev()
                .map(|edge| EdgeRef {
                    from: edge.to,
                    to: edge.from,
                })
                .collect();
            let reverse_change = reverse.connect_edges(&reordered, segments, slide).unwrap();
            assert_eq!(mesh, reverse);
            assert_eq!(
                serde_json::to_value(&change).unwrap(),
                serde_json::to_value(reverse_change).unwrap()
            );
        }
    }
}

#[test]
fn local_interior_pair_does_not_traverse_to_unselected_edges_and_closes_endpoint_faces() {
    let source = Mesh::cube("Local Connect", 2.0).unwrap();
    let selected = [edge(1, 5), edge(2, 6)];
    let mut mesh = source.clone();
    let change = mesh.connect_edges(&selected, 2, 0.35).unwrap();
    assert_eq!(change.created_vertices.len(), 4);
    assert_eq!(
        change
            .edge_chains
            .iter()
            .map(|chain| chain.original)
            .collect::<Vec<_>>(),
        selected
    );
    assert_eq!(change.selected_edges.len(), 2);
    assert_eq!(
        change.face_remap.keys().copied().collect::<Vec<_>>(),
        [Id(11), Id(13), Id(14)]
    );
    assert_eq!(mesh.validate().unwrap().boundary_edges, 0);
    for untouched in [9, 10, 12] {
        assert_eq!(
            mesh.face(Id(untouched)).unwrap(),
            source.face(Id(untouched)).unwrap()
        );
    }
    for endpoint in [Id(13), Id(14)] {
        assert_eq!(change.face_remap[&endpoint].len(), 4);
        for child in &change.face_remap[&endpoint] {
            assert_eq!(mesh.face(*child).unwrap().vertices.len(), 3);
        }
    }
    let inventory = mesh.edges().unwrap();
    assert!(inventory.iter().all(|entry| entry.faces.len() == 2));
    assert!(inventory.iter().any(|entry| entry.edge == edge(3, 7)));
    assert!(inventory.iter().any(|entry| entry.edge == edge(4, 8)));
}

#[test]
fn connected_and_disconnected_selected_sets_remain_explicit_and_preserve_unmapped_faces() {
    for selected in [
        vec![edge(2, 10), edge(3, 11), edge(4, 12)],
        vec![edge(1, 9), edge(2, 10), edge(6, 14), edge(7, 15)],
    ] {
        let mut mesh = Mesh::plane("Explicit sets", 7.0, 2.0, 7, 1).unwrap();
        mesh.uv0.clear();
        let source = mesh.clone();
        let source_boundary = source.validate().unwrap().boundary_edges;
        let change = mesh.connect_edges(&selected, 2, -0.2).unwrap();
        assert_eq!(change.created_vertices.len(), selected.len() * 2);
        assert_eq!(change.selected_edges.len(), 4);
        assert!(mesh.uv0.is_empty() && mesh.corner_normals.is_empty());
        // Only selected boundary edges can alter the boundary-edge count.
        let boundary_splits = source
            .edges()
            .unwrap()
            .iter()
            .filter(|entry| entry.faces.len() == 1 && selected.contains(&entry.edge))
            .count();
        assert_eq!(
            mesh.validate().unwrap().boundary_edges,
            source_boundary + 2 * boundary_splits
        );
        for face in &source.faces {
            if !change.removed_faces.contains(&face.id) {
                assert_eq!(mesh.face(face.id).unwrap(), face);
            }
        }
    }
}

#[test]
fn side_orientation_crosses_scrambled_ids_and_disconnected_sets_independently() {
    // Alternating IDs make canonical endpoint order point in opposite physical
    // directions along neighboring edges. The command must propagate its side.
    let bottom = [1, 6, 3, 8, 9, 14];
    let top = [5, 2, 7, 4, 13, 10];
    let vertices: Vec<_> = (0..6)
        .flat_map(|index| {
            [
                json!({"id":bottom[index],"position":[index as f32,0.0,0.0]}),
                json!({"id":top[index],"position":[index as f32,1.0,0.0]}),
            ]
        })
        .collect();
    let faces: Vec<_> = (0..5)
        .map(|index| json!({"id":20+index,"vertices":[bottom[index],bottom[index+1],top[index+1],top[index]]}))
        .collect();
    let source: Mesh = serde_json::from_value(json!({
        "name":"Scrambled Connect", "vertices":vertices,"faces":faces,"next_component_id":25
    }))
    .unwrap();
    source.validate().unwrap();
    let selected = [
        edge(1, 5),
        edge(2, 6),
        edge(3, 7),
        edge(9, 13),
        edge(10, 14),
    ];
    for slide in [-0.6, 0.4] {
        let mut mesh = source.clone();
        let change = mesh.connect_edges(&selected, 3, slide).unwrap();
        assert_eq!(change.created_vertices.len(), 15);
        assert_eq!(change.selected_edges.len(), 9);
        for vertex in &change.created_vertices {
            let y = mesh.vertex(*vertex).unwrap().position[1];
            assert!((1..=3).any(|index| (y - (index as f32 + slide) / 4.0).abs() < 1.0e-6));
        }
        for chord in &change.selected_edges {
            assert!(
                (mesh.vertex(chord.from).unwrap().position[1]
                    - mesh.vertex(chord.to).unwrap().position[1])
                    .abs()
                    < 1.0e-6
            );
        }
        let mut reverse = source.clone();
        let reverse_selected: Vec<_> = selected
            .iter()
            .rev()
            .map(|edge| EdgeRef {
                from: edge.to,
                to: edge.from,
            })
            .collect();
        reverse.connect_edges(&reverse_selected, 3, slide).unwrap();
        assert_eq!(mesh, reverse);
        assert!(mesh
            .edges()
            .unwrap()
            .iter()
            .any(|entry| entry.edge == edge(4, 8)));
    }
}

#[test]
fn triangles_and_convex_ngons_support_adjacent_and_separated_edge_pairs() {
    for count in [3, 5, 6, 9] {
        let vertices: Vec<_> = (0..count).map(|index| {
            let angle = index as f64 * std::f64::consts::TAU / count as f64;
            json!({"id":index+1,"position":[angle.cos() as f32 * 3.0, angle.sin() as f32 * 3.0,0.0]})
        }).collect();
        let source: Mesh = serde_json::from_value(json!({
            "name":"Convex ngon", "vertices":vertices,
            "faces":[{"id":count+1,"vertices":(1..=count).collect::<Vec<_>>()}],
            "next_component_id":count+2
        }))
        .unwrap();
        source.validate().unwrap();
        for pair in [
            [edge(1, 2), edge(2, 3)],
            [edge(1, 2), edge(count / 2 + 1, count / 2 + 2)],
        ] {
            for segments in [1, 3] {
                let mut mesh = source.clone();
                let change = mesh.connect_edges(&pair, segments, 0.4).unwrap();
                assert_eq!(change.created_faces.len(), segments as usize + 1);
                assert_eq!(change.selected_edges.len(), segments as usize);
                assert!(
                    (change
                        .created_faces
                        .iter()
                        .map(|id| face_area(&mesh, *id))
                        .sum::<f64>()
                        - face_area(&source, Id(count + 1)))
                    .abs()
                        < 2.0e-5
                );
                assert_eq!(
                    mesh.validate().unwrap().boundary_edges,
                    count as usize + 2 * segments as usize
                );
            }
        }
    }
}

#[test]
fn selection_numeric_branching_and_allocator_failures_are_atomic() {
    let source = Mesh::cube("Invalid Connect", 2.0).unwrap();
    for (selected, segments, slide) in [
        (vec![], 1, 0.0),
        (vec![edge(1, 5)], 1, 0.0),
        (vec![edge(1, 5); 2049], 1, 0.0),
        (
            vec![
                EdgeRef {
                    from: Id(1),
                    to: Id(1),
                },
                edge(2, 6),
            ],
            1,
            0.0,
        ),
        (vec![edge(1, 5), edge(1, 5)], 1, 0.0),
        (vec![edge(1, 5), edge(2, 999)], 1, 0.0),
        (vec![edge(1, 5), edge(3, 7)], 1, 0.0),
        (vec![edge(1, 2), edge(2, 6), edge(1, 5)], 1, 0.0),
        (ring(), 0, 0.0),
        (ring(), 65, 0.0),
        (ring(), 1, -1.0),
        (ring(), 1, 1.0),
        (ring(), 1, f32::NAN),
        (ring(), 1, f32::INFINITY),
    ] {
        let mut mesh = source.clone();
        assert!(mesh.connect_edges(&selected, segments, slide).is_err());
        assert_eq!(mesh, source);
    }
    for next in [u64::MAX, u64::MAX - 3, u64::MAX - 10] {
        let mut data = mesh_json(&source);
        data["next_component_id"] = json!(next);
        let mut exhausted: Mesh = serde_json::from_value(data).unwrap();
        let before = exhausted.clone();
        assert!(exhausted.connect_edges(&ring(), 2, 0.2).is_err());
        assert_eq!(exhausted, before);
    }
    let mut nonplanar = source.clone();
    nonplanar.vertices[0].position[0] -= 0.2;
    let before = nonplanar.clone();
    assert!(nonplanar.connect_edges(&ring(), 1, 0.0).is_err());
    assert_eq!(nonplanar, before);
    let mut inconsistent = source.clone();
    inconsistent.faces[0].vertices.reverse();
    let before = inconsistent.clone();
    assert!(inconsistent.connect_edges(&ring(), 1, 0.0).is_err());
    assert_eq!(inconsistent, before);
    let mut tiny = Mesh::cube("Precision collapse", 0.001).unwrap();
    let before = tiny.clone();
    assert!(tiny.connect_edges(&ring(), 64, 0.99).is_err());
    assert_eq!(tiny, before);
}

#[test]
fn corner_normal_cancellation_rejects_and_partial_mapping_stays_partial() {
    let mut mesh = Mesh::cube("Cancel normals", 2.0).unwrap();
    mesh.corner_normals.insert(
        Id(11),
        vec![
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -1.0],
            [0.0, 0.0, -1.0],
        ],
    );
    let before = mesh.clone();
    assert!(mesh
        .connect_edges(&ring(), 1, 0.0)
        .unwrap_err()
        .to_string()
        .contains("normal cancels"));
    assert_eq!(mesh, before);
    let mut mesh = Mesh::cube("Partial mapping", 2.0).unwrap();
    mesh.uv0
        .insert(Id(11), vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
    let change = mesh.connect_edges(&ring(), 1, 0.0).unwrap();
    assert_eq!(
        mesh.uv0.keys().copied().collect::<BTreeSet<_>>(),
        change.face_remap[&Id(11)].iter().copied().collect()
    );
}

fn cube_scene() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Command Connect".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::UvBoxProject {
            object_id: ObjectId(1),
            tiles_per_meter: 1.0,
        })
        .unwrap();
    scene
}

#[test]
fn command_defaults_selection_preview_history_save_and_replay_agree() {
    let decoded: Command = serde_json::from_value(json!({
        "command":"mesh.connect_edges", "args":{"object_id":1,"edges":ring()}
    }))
    .unwrap();
    assert!(matches!(
        decoded,
        Command::ConnectEdges {
            segments: 1,
            slide: 0.0,
            ..
        }
    ));
    let mut scene = cube_scene();
    scene
        .execute(Command::SelectEdges {
            object_id: ObjectId(1),
            edges: ring(),
        })
        .unwrap();
    let command = Command::ConnectEdges {
        object_id: ObjectId(1),
        edges: ring(),
        segments: 3,
        slide: -0.4,
    };
    let before = scene.digest().unwrap();
    let before_summary = scene.summary().unwrap();
    let before_selection = scene.selection().clone();
    let revision = scene.revision;
    let preview = scene.preview_commands(vec![command.clone()]).unwrap();
    let dry = scene
        .execute_batch(scene.project_id, revision, vec![command.clone()], true)
        .unwrap();
    assert!(dry.dry_run);
    assert_eq!(scene.digest().unwrap(), before);
    assert_eq!(scene.summary().unwrap(), before_summary);
    assert_eq!(scene.selection(), &before_selection);
    assert_eq!(scene.revision, revision);
    let execution = scene.execute(command).unwrap();
    let CommandResult::TopologyChanged { change, .. } = &execution.results[0] else {
        panic!("expected topology result")
    };
    assert_eq!(scene.selection().edges, change.selected_edges);
    assert!(scene.selection().vertices.is_empty() && scene.selection().faces.is_empty());
    assert_eq!(
        scene.object(ObjectId(1)).unwrap(),
        preview.object(ObjectId(1)).unwrap()
    );
    let digest = scene.digest().unwrap();
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before);
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), digest);
    let directory = tempfile::tempdir().unwrap();
    let saved = directory.path().join("connect.ezee");
    scene.save(&saved).unwrap();
    assert_eq!(Scene::open(saved).unwrap().digest().unwrap(), digest);
    let log = scene.command_log_file().unwrap();
    let base = directory.path().join("base.ezee");
    std::fs::write(&base, serde_json::to_vec(&log.base).unwrap()).unwrap();
    let mut replay = Scene::open(base).unwrap();
    replay.replay_command_log(&log, false).unwrap();
    assert_eq!(replay.digest().unwrap(), digest);
    assert_eq!(replay.selection(), scene.selection());
}

#[test]
fn failed_batches_and_shape_key_guard_leave_scene_state_and_history_unchanged() {
    let mut scene = cube_scene();
    scene.undo().unwrap();
    assert!(scene.can_redo());
    let command = Command::ConnectEdges {
        object_id: ObjectId(1),
        edges: vec![edge(1, 5), edge(2, 6), edge(1, 2)],
        segments: 1,
        slide: 0.0,
    };
    let before = scene.summary().unwrap();
    let log = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    assert!(scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![
                Command::Rename {
                    object_id: ObjectId(1),
                    name: "Rollback".into()
                },
                command
            ],
            false
        )
        .is_err());
    assert_eq!(scene.summary().unwrap(), before);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        log
    );
    assert!(scene.can_redo());
    scene.redo().unwrap();
    scene
        .execute(Command::AddShapeKey {
            object_id: ObjectId(1),
            name: "Guard".into(),
        })
        .unwrap();
    let before = scene.summary().unwrap();
    assert!(scene
        .execute(Command::ConnectEdges {
            object_id: ObjectId(1),
            edges: ring(),
            segments: 1,
            slide: 0.0
        })
        .unwrap_err()
        .to_string()
        .contains("shape keys"));
    assert_eq!(scene.summary().unwrap(), before);
}
