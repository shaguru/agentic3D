use ezee_core::{
    Command, ComponentId, EdgeRef, EzeeError, Material, Mesh, ObjectId, Scene, Transform,
};

fn cube(scene: &mut Scene) {
    scene
        .execute(Command::CreateCube {
            name: "Cube".into(),
            size: 2.0,
        })
        .unwrap();
}

#[test]
fn cube_has_outward_winding_and_complete_half_edge_twins() {
    let mesh = Mesh::cube("Cube", 2.0).unwrap();
    let stats = mesh.validate().unwrap();
    assert_eq!(
        (
            stats.vertices,
            stats.edges,
            stats.faces,
            stats.boundary_edges
        ),
        (8, 12, 6, 0)
    );
    for face in &mesh.faces {
        let center = mesh
            .positions(face)
            .unwrap()
            .into_iter()
            .sum::<glam::Vec3>()
            / 4.0;
        assert!(mesh.normal(face).unwrap().dot(center) > 0.0);
    }
    let edges = mesh.half_edges().unwrap();
    for (i, e) in edges.iter().enumerate() {
        assert_eq!(edges[e.twin.unwrap()].twin, Some(i));
        assert_eq!(edges[e.next].previous, i);
    }
    assert_eq!(mesh.triangles().unwrap().len(), 12);
}

#[test]
fn extrude_replaces_cap_and_preserves_closed_manifold() {
    let mut mesh = Mesh::cube("Cube", 2.0).unwrap();
    let change = mesh.extrude_faces(&[ComponentId(10)], 0.4).unwrap();
    let stats = mesh.validate().unwrap();
    assert_eq!(
        (
            stats.vertices,
            stats.edges,
            stats.faces,
            stats.boundary_edges
        ),
        (12, 20, 10, 0)
    );
    assert!(mesh.face(ComponentId(10)).is_err());
    assert_eq!(change.selected_faces.len(), 1);
    for id in &change.created_vertices {
        assert!((mesh.vertex(*id).unwrap().position[2] - 1.4).abs() < 1e-5);
    }
}

#[test]
fn connected_planar_region_extrudes_without_an_internal_wall() {
    let mut mesh = Mesh::cube("Cube", 2.0).unwrap();
    let inset = mesh.inset_faces(&[ComponentId(10)], 0.2).unwrap();
    let result = mesh.extrude_faces(&inset.created_faces, 0.5).unwrap();
    assert_eq!(result.created_vertices.len(), 8);
    assert_eq!(result.created_faces.len(), 9); // 5 caps, 4 boundary walls
    assert_eq!(mesh.validate().unwrap().boundary_edges, 0);
}

#[test]
fn inset_is_a_distance_and_rejects_collapsed_results_atomically() {
    let mut mesh = Mesh::cube("Cube", 4.0).unwrap();
    let change = mesh.inset_faces(&[ComponentId(10)], 0.25).unwrap();
    for id in &change.created_vertices {
        let p = mesh.vertex(*id).unwrap().position;
        assert!((p[0].abs() - 1.75).abs() < 1e-5 && (p[1].abs() - 1.75).abs() < 1e-5);
    }
    assert_eq!(mesh.validate().unwrap().boundary_edges, 0);
    let before = mesh.clone();
    assert!(mesh.inset_faces(&change.selected_faces, 20.0).is_err());
    assert_eq!(mesh, before);
}

#[test]
fn component_deletion_cleans_topology_and_is_undoable() {
    let mut mesh = Mesh::cube("Cube", 2.0).unwrap();
    let change = mesh.delete_faces(&[ComponentId(10)]).unwrap();
    assert_eq!(change.removed_faces, vec![ComponentId(10)]);
    assert!(change.removed_vertices.is_empty());
    assert!(mesh.face(ComponentId(10)).is_err());
    assert_eq!(mesh.validate().unwrap().boundary_edges, 4);

    let mut edge_mesh = Mesh::cube("Cube", 2.0).unwrap();
    let edge_change = edge_mesh
        .delete_edges(&[EdgeRef::new(ComponentId(1), ComponentId(2)).unwrap()])
        .unwrap();
    assert!(!edge_change.removed_faces.is_empty());
    assert!(edge_mesh.validate().is_ok());

    let mut vertex_mesh = Mesh::cube("Cube", 2.0).unwrap();
    let vertex_change = vertex_mesh.delete_vertices(&[ComponentId(1)]).unwrap();
    assert!(vertex_change.removed_faces.len() >= 3);
    assert!(vertex_mesh.vertex(ComponentId(1)).is_err());
    assert!(vertex_mesh.validate().is_ok());

    let mut scene = Scene::default();
    cube(&mut scene);
    scene
        .execute(Command::SelectFaces {
            object_id: ObjectId(1),
            face_ids: vec![ComponentId(10)],
        })
        .unwrap();
    let before = scene.digest().unwrap();
    scene
        .execute(Command::DeleteFaces {
            object_id: ObjectId(1),
            face_ids: vec![ComponentId(10)],
        })
        .unwrap();
    assert!(scene.selection().faces.is_empty());
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before);
}

#[test]
fn failed_transaction_rolls_back_all_commands_and_ids() {
    let mut scene = Scene::default();
    let before = serde_json::to_value(&scene).unwrap();
    let result = scene.execute_batch(
        scene.project_id,
        scene.revision,
        vec![
            Command::CreateCube {
                name: "temporary".into(),
                size: 1.0,
            },
            Command::Extrude {
                object_id: ObjectId(1),
                face_ids: vec![ComponentId(999)],
                distance: 0.3,
            },
        ],
        false,
    );
    assert!(matches!(result, Err(EzeeError::FaceNotFound(999))));
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    assert!(!scene.can_undo());
}

#[test]
fn history_survives_multiple_undo_redo_steps_and_revisions_never_go_back() {
    let mut scene = Scene::default();
    let empty = scene.digest().unwrap();
    cube(&mut scene);
    let cube_digest = scene.digest().unwrap();
    scene
        .execute(Command::Extrude {
            object_id: ObjectId(1),
            face_ids: vec![ComponentId(10)],
            distance: 0.5,
        })
        .unwrap();
    let extruded = scene.digest().unwrap();
    scene
        .execute(Command::Rename {
            object_id: ObjectId(1),
            name: "Edited".into(),
        })
        .unwrap();
    for expected in [Some(extruded), Some(cube_digest), Some(empty)] {
        let rev = scene.revision;
        scene.undo().unwrap();
        assert_eq!(scene.revision, rev + 1);
        assert_eq!(scene.digest().unwrap(), expected.unwrap());
    }
    for _ in 0..3 {
        let revision = scene.revision;
        scene.redo().unwrap();
        assert_eq!(scene.revision, revision + 1);
    }
    assert_eq!(scene.object(ObjectId(1)).unwrap().name, "Edited");
}

#[test]
fn branch_after_undo_does_not_reuse_object_or_component_ids() {
    let mut scene = Scene::default();
    cube(&mut scene);
    scene
        .execute(Command::Extrude {
            object_id: ObjectId(1),
            face_ids: vec![ComponentId(10)],
            distance: 0.5,
        })
        .unwrap();
    let first_cap = scene.selection().faces[0];
    scene.undo().unwrap();
    scene
        .execute(Command::Extrude {
            object_id: ObjectId(1),
            face_ids: vec![ComponentId(10)],
            distance: 0.2,
        })
        .unwrap();
    assert!(scene.selection().faces[0].0 > first_cap.0);
    scene
        .execute(Command::Duplicate {
            object_id: ObjectId(1),
        })
        .unwrap();
    scene.undo().unwrap();
    cube(&mut scene);
    assert!(scene.objects().contains_key(&ObjectId(3)));
    assert!(!scene.can_redo());
}

#[test]
fn dry_run_and_revision_conflict_leave_everything_unchanged() {
    let mut scene = Scene::default();
    cube(&mut scene);
    let before = serde_json::to_value(&scene).unwrap();
    scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![Command::Delete {
                object_id: ObjectId(1),
            }],
            true,
        )
        .unwrap();
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    assert!(matches!(
        scene.execute_batch(
            scene.project_id,
            0,
            vec![Command::Delete {
                object_id: ObjectId(1)
            }],
            false
        ),
        Err(EzeeError::RevisionConflict { .. })
    ));
}

#[test]
fn save_reopen_preserves_digest_and_backup_recovers_previous_save() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fixture.ezee");
    let mut scene = Scene::default();
    cube(&mut scene);
    scene.save(&path).unwrap();
    let digest = scene.digest().unwrap();
    scene
        .execute(Command::Rename {
            object_id: ObjectId(1),
            name: "Second".into(),
        })
        .unwrap();
    scene.save(&path).unwrap();
    let reopened = Scene::open(&path).unwrap();
    assert_eq!(reopened.digest().unwrap(), scene.digest().unwrap());
    assert!(!reopened.can_undo());
    assert_eq!(
        Scene::open(dir.path().join("fixture.ezee.bak"))
            .unwrap()
            .digest()
            .unwrap(),
        digest
    );
}

#[test]
fn material_transform_duplicate_hide_delete_and_selection_work() {
    let mut scene = Scene::default();
    cube(&mut scene);
    scene
        .execute(Command::CreateMaterial {
            material: Material {
                name: "Blue".into(),
                base_color: [0.1, 0.2, 0.3, 1.0],
                metallic: 0.1,
                roughness: 0.5,
                ..Default::default()
            },
        })
        .unwrap();
    scene
        .execute(Command::AssignMaterial {
            object_id: ObjectId(1),
            material: "Blue".into(),
        })
        .unwrap();
    scene
        .execute(Command::Transform {
            object_id: ObjectId(1),
            transform: Transform {
                translation: [2.0, 0.0, 0.0],
                ..Transform::default()
            },
        })
        .unwrap();
    scene
        .execute(Command::Duplicate {
            object_id: ObjectId(1),
        })
        .unwrap();
    scene
        .execute(Command::Hide {
            object_id: ObjectId(2),
            hidden: true,
        })
        .unwrap();
    assert!(scene.object(ObjectId(2)).unwrap().hidden);
    assert_eq!(
        scene.object(ObjectId(2)).unwrap().material.as_deref(),
        Some("Blue")
    );
    scene
        .execute(Command::SelectFaces {
            object_id: ObjectId(1),
            face_ids: vec![ComponentId(10)],
        })
        .unwrap();
    assert_eq!(scene.selection().faces, vec![ComponentId(10)]);
    scene
        .execute(Command::Delete {
            object_id: ObjectId(1),
        })
        .unwrap();
    // Deleting the active object promotes the surviving selected object so
    // object-mode selection remains usable after topology cleanup.
    assert_eq!(scene.selection().active_object, Some(ObjectId(2)));
    assert_eq!(scene.selected_objects(), &[ObjectId(2)]);
    scene.validate().unwrap();
}

#[test]
fn malformed_files_and_non_manifold_meshes_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("future.ezee");
    std::fs::write(&path, r#"{"schema_version":42}"#).unwrap();
    assert!(matches!(
        Scene::open(path),
        Err(EzeeError::UnsupportedSchema(42))
    ));
    let mut mesh = Mesh::cube("Cube", 2.0).unwrap();
    let mut extra = mesh.faces[0].clone();
    extra.id = ComponentId(15);
    mesh.faces.push(extra);
    let mut data = serde_json::to_value(mesh).unwrap();
    data["next_component_id"] = serde_json::json!(16);
    let mesh: Mesh = serde_json::from_value(data).unwrap();
    assert!(mesh
        .validate()
        .unwrap_err()
        .to_string()
        .contains("non-manifold"));
}

#[test]
fn self_intersecting_polygon_and_bow_tie_vertex_are_rejected() {
    let points: Vec<_> = (0..5)
        .map(|i| {
            let angle = i as f32 * std::f32::consts::TAU / 5.0;
            ezee_core::Vertex {
                id: ComponentId(i + 1),
                position: [angle.cos(), angle.sin(), 0.0],
            }
        })
        .collect();
    let star: Mesh = serde_json::from_value(serde_json::json!({
        "name":"star","vertices":points,
        "faces":[{"id":6,"vertices":[1,3,5,2,4]}],"next_component_id":7
    }))
    .unwrap();
    assert!(star.validate().is_err());
    let positions = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, -1.0, 0.0],
    ];
    let vertices: Vec<_> = positions
        .into_iter()
        .enumerate()
        .map(|(i, p)| ezee_core::Vertex {
            id: ComponentId(i as u64 + 1),
            position: p,
        })
        .collect();
    let bow_tie: Mesh = serde_json::from_value(serde_json::json!({
        "name":"bow-tie","vertices":vertices,
        "faces":[{"id":6,"vertices":[1,2,3]},{"id":7,"vertices":[1,4,5]}],"next_component_id":8
    }))
    .unwrap();
    assert!(bow_tie
        .validate()
        .unwrap_err()
        .to_string()
        .contains("non-manifold vertex"));
}

#[test]
fn allocator_exhaustion_is_an_error_not_a_panic() {
    let mut scene = Scene::default();
    cube(&mut scene);
    let mut data = serde_json::to_value(&scene).unwrap();
    data["revision"] = serde_json::json!(u64::MAX);
    let mut exhausted: Scene = serde_json::from_value(data).unwrap();
    assert!(exhausted.execute(Command::ClearSelection).is_err());
    let mut mesh_data = serde_json::to_value(&scene.object(ObjectId(1)).unwrap().mesh).unwrap();
    mesh_data["next_component_id"] = serde_json::json!(u64::MAX);
    let mut mesh: Mesh = serde_json::from_value(mesh_data).unwrap();
    assert!(mesh.extrude_faces(&[ComponentId(10)], 0.2).is_err());
    scene.execute(Command::ClearSelection).unwrap();
    assert!(scene.selection().active_object.is_none());
}

#[test]
fn modeling_invariants_hold_across_sizes_and_distances() {
    for size in [0.05, 0.5, 1.0, 2.0, 10.0, 100.0] {
        for fraction in [0.02, 0.1, 0.25, 0.4] {
            let mut mesh = Mesh::cube("sweep", size).unwrap();
            let inset = mesh
                .inset_faces(&[ComponentId(10)], size * fraction)
                .unwrap();
            mesh.extrude_faces(&inset.selected_faces, size * 0.3)
                .unwrap();
            let stats = mesh.validate().unwrap();
            assert_eq!(
                stats.vertices as isize - stats.edges as isize + stats.faces as isize,
                2
            );
            assert_eq!(stats.boundary_edges, 0);
        }
    }
}

#[test]
fn rpc_rejects_stale_writes_and_survives_bad_json() {
    let mut scene = Scene::default();
    cube(&mut scene);
    let request = serde_json::json!({"jsonrpc":"2.0","id":"r1","method":"command.execute","params":{
        "project_id":scene.project_id,"expected_revision":0,
        "commands":[{"command":"scene.delete","args":{"object_id":1}}]
    }});
    let response = ezee_core::protocol::handle_line(&mut scene, &request.to_string());
    assert_eq!(response.error.unwrap().data.code, "revision_conflict");
    assert!(ezee_core::protocol::handle_line(&mut scene, "bad json")
        .error
        .is_some());
    assert!(ezee_core::protocol::handle_line(
        &mut scene,
        r#"{"jsonrpc":"2.0","id":3,"method":"scene.inspect"}"#
    )
    .result
    .is_some());
}
