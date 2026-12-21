use ezee_core::{Command, CommandResult, ComponentId as Id, EzeeError, Mesh, ObjectId, Scene};
use glam::Vec3;
use std::collections::BTreeSet;

fn faces(mesh: &Mesh) -> Vec<Id> {
    mesh.faces.iter().map(|face| face.id).collect()
}

fn near(a: Vec3, b: Vec3) {
    assert!(a.distance(b) < 2.0e-5, "{a:?} != {b:?}");
}

#[test]
fn option_defaults_preserve_legacy_commands_geometry_ids_and_result() {
    let source = Mesh::cube("Defaults", 2.0).unwrap();
    let mut old = source.clone();
    let mut new = source.clone();
    let old_change = old.extrude_faces(&[Id(10), Id(14)], 0.3).unwrap();
    let new_change = new
        .extrude_faces_with_options(&[Id(10), Id(14)], 0.3, false, None)
        .unwrap();
    assert_eq!(old, new);
    assert_eq!(
        serde_json::to_value(old_change).unwrap(),
        serde_json::to_value(new_change).unwrap()
    );
    let mut old = source.clone();
    let mut new = source;
    let old_change = old.inset_faces(&[Id(10), Id(14)], 0.2).unwrap();
    let new_change = new
        .inset_faces_with_options(&[Id(10), Id(14)], 0.2, false, true)
        .unwrap();
    assert_eq!(old, new);
    assert_eq!(
        serde_json::to_value(old_change).unwrap(),
        serde_json::to_value(new_change).unwrap()
    );
    let command: Command = serde_json::from_value(serde_json::json!({
        "command": "mesh.extrude_options", "args": {"object_id": 1, "face_ids": [10], "distance": 0.2}
    })).unwrap();
    assert!(matches!(
        command,
        Command::ExtrudeOptions {
            individual: false,
            direction: None,
            ..
        }
    ));
    let command: Command = serde_json::from_value(serde_json::json!({
        "command": "mesh.inset_options", "args": {"object_id": 1, "face_ids": [10], "amount": 0.2}
    }))
    .unwrap();
    assert!(matches!(
        command,
        Command::InsetOptions {
            percentage: false,
            individual: true,
            ..
        }
    ));
}

#[test]
fn individual_extrusion_uses_each_face_normal_including_adjacent_faces() {
    for selection in [
        vec![Id(9), Id(10)],
        vec![Id(10), Id(14)],
        (9..=14).map(Id).collect(),
    ] {
        for distance in [0.3, -0.2] {
            let source = Mesh::cube("Individual", 2.0).unwrap();
            let mut mesh = source.clone();
            let change = mesh
                .extrude_faces_with_options(&selection, distance, true, None)
                .unwrap();
            assert_eq!(change.created_vertices.len(), selection.len() * 4);
            assert_eq!(change.created_faces.len(), selection.len() * 5);
            assert_eq!(mesh.validate().unwrap().boundary_edges, 0);
            for (old, cap_id) in selection.iter().zip(&change.selected_faces) {
                let face = source.face(*old).unwrap();
                let normal = source.normal(face).unwrap();
                let cap = mesh.face(*cap_id).unwrap();
                near(mesh.normal(cap).unwrap(), normal);
                for (old, new) in face.vertices.iter().zip(&cap.vertices) {
                    near(
                        Vec3::from(mesh.vertex(*new).unwrap().position),
                        Vec3::from(source.vertex(*old).unwrap().position) + normal * distance,
                    );
                }
                assert_eq!(change.face_remap[old], vec![*cap_id]);
            }
        }
    }
}

#[test]
fn individual_coplanar_extrusion_keeps_separate_caps_and_internal_walls() {
    let mut mesh = Mesh::plane("Two cells", 4.0, 2.0, 2, 1).unwrap();
    let change = mesh
        .extrude_faces_with_options(&faces(&mesh), 0.4, true, None)
        .unwrap();
    assert_eq!(
        (change.created_vertices.len(), change.created_faces.len()),
        (8, 10)
    );
    assert_eq!(mesh.validate().unwrap().boundary_edges, 6);
    let a: BTreeSet<_> = mesh
        .face(change.selected_faces[0])
        .unwrap()
        .vertices
        .iter()
        .copied()
        .collect();
    let b: BTreeSet<_> = mesh
        .face(change.selected_faces[1])
        .unwrap()
        .vertices
        .iter()
        .copied()
        .collect();
    assert!(a.is_disjoint(&b));
}

#[test]
fn explicit_direction_is_normalized_and_preserves_shared_region_caps() {
    for individual in [false, true] {
        let source = Mesh::plane("Direction", 4.0, 2.0, 2, 1).unwrap();
        let mut mesh = source.clone();
        let change = mesh
            .extrude_faces_with_options(&faces(&source), 0.4, individual, Some([3.0, 0.0, 4.0]))
            .unwrap();
        for (face, cap_id) in source.faces.iter().zip(change.selected_faces) {
            for (old, new) in face
                .vertices
                .iter()
                .zip(&mesh.face(cap_id).unwrap().vertices)
            {
                near(
                    Vec3::from(mesh.vertex(*new).unwrap().position),
                    Vec3::from(source.vertex(*old).unwrap().position) + Vec3::new(0.24, 0.0, 0.32),
                );
            }
        }
        assert_eq!(
            change.created_vertices.len(),
            if individual { 8 } else { 6 }
        );
    }
}

#[test]
fn percentage_inset_is_linear_shrink_with_projected_uvs_and_inherited_materials() {
    let mut mesh = Mesh::plane("Percent", 4.0, 2.0, 1, 1).unwrap();
    mesh.faces[0].material_slot = Some(2);
    let old = mesh.faces[0].id;
    let change = mesh
        .inset_faces_with_options(&[old], 0.25, true, true)
        .unwrap();
    for id in &change.created_vertices {
        let point = mesh.vertex(*id).unwrap().position;
        assert!((point[0].abs() - 1.5).abs() < 1.0e-6);
        assert!((point[1].abs() - 0.75).abs() < 1.0e-6);
    }
    assert_eq!(change.face_remap[&old], change.created_faces);
    for id in change.created_faces {
        let face = mesh.face(id).unwrap();
        assert_eq!(face.material_slot, Some(2));
        for (vertex, uv) in face.vertices.iter().zip(&mesh.uv0[&id]) {
            let point = mesh.vertex(*vertex).unwrap().position;
            assert!((uv[0] - (point[0] / 4.0 + 0.5)).abs() < 1.0e-6);
            assert!((uv[1] - (point[1] / 2.0 + 0.5)).abs() < 1.0e-6);
        }
    }
}

#[test]
fn region_inset_keeps_cap_tessellation_and_omits_internal_rings() {
    for percentage in [false, true] {
        let source = Mesh::plane("Grid", 4.0, 2.0, 2, 2).unwrap();
        let mut mesh = source.clone();
        for (i, face) in mesh.faces.iter_mut().enumerate() {
            face.material_slot = Some(i as u32);
        }
        let change = mesh
            .inset_faces_with_options(&faces(&source), 0.25, percentage, false)
            .unwrap();
        assert_eq!(change.created_vertices.len(), 9);
        assert_eq!(change.created_faces.len(), 12); // 8 outside rings, four caps
        assert_eq!(change.selected_faces.len(), 4);
        assert_eq!(change.removed_vertices, vec![Id(5)]); // old interior vertex only
        assert_eq!(mesh.validate().unwrap().boundary_edges, 8);
        assert_eq!(mesh.uv0.len(), mesh.faces.len());
        let extent = if percentage {
            [1.5, 0.75]
        } else {
            [1.75, 0.75]
        };
        for id in &change.created_vertices {
            let point = mesh.vertex(*id).unwrap().position;
            assert!(point[0].abs() <= extent[0] + 1.0e-5 && point[1].abs() <= extent[1] + 1.0e-5);
        }
        for (i, face) in source.faces.iter().enumerate() {
            let children = &change.face_remap[&face.id];
            assert_eq!(children.len(), 3);
            for child in children {
                assert_eq!(mesh.face(*child).unwrap().material_slot, Some(i as u32));
            }
        }
        for face in &mesh.faces {
            for (vertex, uv) in face.vertices.iter().zip(&mesh.uv0[&face.id]) {
                let point = mesh.vertex(*vertex).unwrap().position;
                assert!((uv[0] - (point[0] / 4.0 + 0.5)).abs() < 1.0e-5);
                assert!((uv[1] - (point[1] / 2.0 + 0.5)).abs() < 1.0e-5);
            }
        }
    }
}

#[test]
fn region_inset_accepts_disconnected_coplanar_groups_independently() {
    let mut mesh = Mesh::cube("Separate", 2.0).unwrap();
    let change = mesh
        .inset_faces_with_options(&[Id(9), Id(10)], 0.2, false, false)
        .unwrap();
    assert_eq!(change.selected_faces.len(), 2);
    assert_eq!(mesh.validate().unwrap().boundary_edges, 0);
}

#[test]
fn invalid_extrusion_and_inset_inputs_preserve_mesh_and_allocator() {
    let source = Mesh::cube("Atomic", 2.0).unwrap();
    for individual in [false, true] {
        for direction in [
            Some([0.0; 3]),
            Some([f32::NAN, 0.0, 1.0]),
            Some([1.0, 0.0, 0.0]),
        ] {
            let mut mesh = source.clone();
            assert!(mesh
                .extrude_faces_with_options(&[Id(10)], 0.3, individual, direction)
                .is_err());
            assert_eq!(mesh, source);
        }
        for amount in [0.0, 1.0, -0.2, f32::INFINITY, f32::NAN] {
            let mut mesh = source.clone();
            assert!(mesh
                .inset_faces_with_options(&[Id(10)], amount, true, individual)
                .is_err());
            assert_eq!(mesh, source);
        }
        for ids in [vec![], vec![Id(10), Id(10)], vec![Id(999)]] {
            let mut mesh = source.clone();
            assert!(mesh
                .extrude_faces_with_options(&ids, 0.3, individual, None)
                .is_err());
            assert!(mesh
                .inset_faces_with_options(&ids, 0.2, true, individual)
                .is_err());
            assert_eq!(mesh, source);
        }
    }
    let mut mesh = source.clone();
    assert!(mesh
        .inset_faces_with_options(&[Id(10), Id(14)], 0.2, false, false)
        .is_err());
    assert_eq!(mesh, source);
    let mut grid = Mesh::plane("Limits", 2.0, 2.0, 3, 3).unwrap();
    let original = grid.clone();
    let selected = faces(&grid);
    assert!(grid
        .inset_faces_with_options(&selected, 20.0, false, false)
        .is_err());
    assert_eq!(grid, original);
    let concave = [selected[0], selected[1], selected[3]];
    assert!(grid
        .inset_faces_with_options(&concave, 0.1, false, false)
        .is_err());
    assert_eq!(grid, original);
    let ring: Vec<_> = selected
        .into_iter()
        .enumerate()
        .filter(|(i, _)| *i != 4)
        .map(|(_, id)| id)
        .collect();
    assert!(grid
        .inset_faces_with_options(&ring, 0.1, true, false)
        .is_err());
    assert_eq!(grid, original);
}

fn create_scene() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreatePlane {
            name: "Transactions".into(),
            width: 4.0,
            length: 2.0,
            segments_x: 2,
            segments_y: 2,
        })
        .unwrap();
    scene
}

#[test]
fn commands_preserve_dry_run_history_selection_save_and_public_replay() {
    for percentage in [false, true] {
        for individual in [false, true] {
            let mut scene = create_scene();
            let object_id = ObjectId(1);
            let selection = faces(&scene.object(object_id).unwrap().mesh);
            let inset = Command::InsetOptions {
                object_id,
                face_ids: selection,
                amount: 0.2,
                percentage,
                individual,
            };
            let before = scene.summary().unwrap();
            let dry = scene
                .execute_batch(scene.project_id, scene.revision, vec![inset.clone()], true)
                .unwrap();
            assert_eq!(scene.summary().unwrap(), before);
            let actual = scene.execute(inset).unwrap();
            assert_eq!(
                serde_json::to_value(dry.results).unwrap(),
                serde_json::to_value(actual.results).unwrap()
            );
            let inset_digest = scene.digest().unwrap();
            let extrude = Command::ExtrudeOptions {
                object_id,
                face_ids: scene.selection().faces.clone(),
                distance: 0.5,
                individual,
                direction: Some([1.0, 0.0, 2.0]),
            };
            let dry = scene
                .execute_batch(
                    scene.project_id,
                    scene.revision,
                    vec![extrude.clone()],
                    true,
                )
                .unwrap();
            let result = scene.execute(extrude).unwrap();
            assert_eq!(
                serde_json::to_value(dry.results).unwrap(),
                serde_json::to_value(&result.results).unwrap()
            );
            let CommandResult::TopologyChanged { change, .. } = &result.results[0] else {
                panic!()
            };
            assert_eq!(scene.selection().faces, change.selected_faces);
            assert!(scene.selection().vertices.is_empty() && scene.selection().edges.is_empty());
            let digest = scene.digest().unwrap();
            let stale = scene.execute_batch(
                scene.project_id,
                scene.revision - 1,
                vec![Command::InsetOptions {
                    object_id,
                    face_ids: scene.selection().faces.clone(),
                    amount: 0.1,
                    percentage,
                    individual,
                }],
                false,
            );
            assert!(matches!(stale, Err(EzeeError::RevisionConflict { .. })));
            assert_eq!(scene.digest().unwrap(), digest);
            scene.undo().unwrap();
            assert_eq!(scene.digest().unwrap(), inset_digest);
            scene.redo().unwrap();
            assert_eq!(scene.digest().unwrap(), digest);
            let journal = scene.command_log_file().unwrap();
            assert_eq!(journal.replay().unwrap().digest().unwrap(), digest);
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("options.ezee");
            scene.save(&path).unwrap();
            assert_eq!(Scene::open(path).unwrap().digest().unwrap(), digest);
            let base = dir.path().join("base.ezee");
            std::fs::write(&base, serde_json::to_vec(&journal.base).unwrap()).unwrap();
            let mut replay = Scene::open(base).unwrap();
            replay.replay_command_log(&journal, false).unwrap();
            assert_eq!(replay.digest().unwrap(), digest);
        }
    }
}

#[test]
fn invalid_followup_command_and_shape_keys_guard_new_topology_commands() {
    let mut scene = create_scene();
    let object_id = ObjectId(1);
    let ids = faces(&scene.object(object_id).unwrap().mesh);
    let before = scene.summary().unwrap();
    assert!(scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![
                Command::InsetOptions {
                    object_id,
                    face_ids: ids.clone(),
                    amount: 0.2,
                    percentage: true,
                    individual: false
                },
                Command::ExtrudeOptions {
                    object_id,
                    face_ids: vec![Id(999)],
                    distance: 0.2,
                    individual: true,
                    direction: None
                },
            ],
            false
        )
        .is_err());
    assert_eq!(scene.summary().unwrap(), before);
    scene
        .execute(Command::AddShapeKey {
            object_id,
            name: "Guard".into(),
        })
        .unwrap();
    let before = scene.summary().unwrap();
    for command in [
        Command::InsetOptions {
            object_id,
            face_ids: ids.clone(),
            amount: 0.2,
            percentage: true,
            individual: false,
        },
        Command::ExtrudeOptions {
            object_id,
            face_ids: ids,
            distance: 0.2,
            individual: true,
            direction: None,
        },
    ] {
        assert!(scene.execute(command).is_err());
        assert_eq!(scene.summary().unwrap(), before);
    }
}
