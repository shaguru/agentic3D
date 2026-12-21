use ezee_core::{Command, ComponentId, EdgeRef, Mesh, ObjectId, Scene};

fn open_box() -> (Scene, ObjectId, Vec<EdgeRef>) {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Open box".into(),
            size: 2.0,
        })
        .unwrap();
    let object = ObjectId(1);
    scene
        .execute(Command::DeleteFaces {
            object_id: object,
            face_ids: vec![
                ComponentId(11),
                ComponentId(12),
                ComponentId(13),
                ComponentId(14),
            ],
        })
        .unwrap();
    let edges = scene
        .object(object)
        .unwrap()
        .mesh
        .edges()
        .unwrap()
        .into_iter()
        .filter(|entry| entry.faces.len() == 1)
        .map(|entry| entry.edge)
        .collect();
    (scene, object, edges)
}

#[test]
fn bridge_caps_two_boundary_loops_and_is_undoable() {
    let (mut scene, object, edges) = open_box();
    assert_eq!(edges.len(), 8);
    let before = scene.digest().unwrap();
    let dry = scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![Command::BridgeEdgeLoops {
                object_id: object,
                edges: edges.clone(),
                spans: 1,
                twist: 0,
                taper: 1.0,
            }],
            true,
        )
        .unwrap();
    assert!(dry.dry_run);
    assert_eq!(scene.digest().unwrap(), before);
    let result = scene
        .execute(Command::BridgeEdgeLoops {
            object_id: object,
            edges: edges.clone(),
            spans: 1,
            twist: 0,
            taper: 1.0,
        })
        .unwrap();
    assert!(matches!(
        result.results[0],
        ezee_core::CommandResult::TopologyChanged { .. }
    ));
    let mesh = &scene.object(object).unwrap().mesh;
    let stats = mesh.validate().unwrap();
    assert_eq!(stats.boundary_edges, 0);
    assert_eq!(mesh.faces.len(), 6);
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before);
    scene.redo().unwrap();
    assert_eq!(
        scene
            .object(object)
            .unwrap()
            .mesh
            .validate()
            .unwrap()
            .boundary_edges,
        0
    );
}

#[test]
fn bridge_supports_twist_spans_taper_and_rejects_invalid_boundaries_atomically() {
    let (mut scene, object, edges) = open_box();
    let before = scene.digest().unwrap();
    assert!(scene
        .execute(Command::BridgeEdgeLoops {
            object_id: object,
            edges: edges[..4].to_vec(),
            spans: 2,
            twist: 1,
            taper: 1.3,
        })
        .is_err());
    assert_eq!(scene.digest().unwrap(), before);
    scene
        .execute(Command::BridgeEdgeLoops {
            object_id: object,
            edges,
            spans: 2,
            twist: 1,
            taper: 1.3,
        })
        .unwrap();
    let mesh = &scene.object(object).unwrap().mesh;
    assert_eq!(mesh.validate().unwrap().boundary_edges, 0);
    assert!(mesh.faces.len() > 6);
}

#[test]
fn bridge_requires_boundary_edges_and_rejects_duplicate_selection() {
    let mesh = Mesh::cube("Closed", 2.0).unwrap();
    let edge = mesh.edges().unwrap()[0].edge;
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Closed".into(),
            size: 2.0,
        })
        .unwrap();
    let before = scene.digest().unwrap();
    for edges in [vec![edge; 8], vec![edge, edge]] {
        assert!(scene
            .execute(Command::BridgeEdgeLoops {
                object_id: ObjectId(1),
                edges,
                spans: 1,
                twist: 0,
                taper: 1.0,
            })
            .is_err());
        assert_eq!(scene.digest().unwrap(), before);
    }
}

fn unequal_caps(n: usize, m: usize) -> Mesh {
    let mut vertices = Vec::new();
    for (count, z) in [(n, -2.0), (m, 2.0)] {
        for i in 0..count {
            let angle = std::f32::consts::TAU * i as f32 / count as f32;
            vertices.push(serde_json::json!({"id":vertices.len()+1,
                "position":[angle.cos(),angle.sin(),z]}));
        }
    }
    let lower: Vec<_> = (1..=n).rev().collect();
    let upper: Vec<_> = (n + 1..=n + m).collect();
    serde_json::from_value(serde_json::json!({
        "name":"Unequal caps", "vertices":vertices,
        "faces":[{"id":n+m+1,"vertices":lower},{"id":n+m+2,"vertices":upper}],
        "next_component_id":n+m+3
    }))
    .unwrap()
}

#[test]
fn unequal_loops_close_without_splitting_source_edges_and_input_order_is_irrelevant() {
    for n in 3..=9 {
        for m in 3..=9 {
            for spans in [1, 3] {
                let mut mesh = unequal_caps(n, m);
                let basis = mesh.clone();
                let edges: Vec<_> = mesh.edges().unwrap().iter().map(|e| e.edge).collect();
                let mut reversed = basis.clone();
                let change = mesh
                    .bridge_edge_loops(&edges, spans, 0, 0.7)
                    .unwrap_or_else(|e| panic!("{n} / {m}, spans {spans}: {e}"));
                let reordered: Vec<_> = edges
                    .iter()
                    .rev()
                    .map(|e| EdgeRef {
                        from: e.to,
                        to: e.from,
                    })
                    .collect();
                reversed
                    .bridge_edge_loops(&reordered, spans, 0, 0.7)
                    .unwrap();
                assert_eq!(mesh, reversed);
                assert_eq!(mesh.validate().unwrap().boundary_edges, 0);
                assert_eq!(&mesh.vertices[..basis.vertices.len()], &basis.vertices);
                assert_eq!(&mesh.faces[..2], &basis.faces);
                assert_eq!(
                    change.created_vertices.len(),
                    (spans as usize - 1) * n.max(m)
                );
                assert!(change.removed_vertices.is_empty());
                assert!(change.removed_faces.is_empty());
            }
        }
    }
}

#[test]
fn bridge_preserves_source_attributes_and_round_trips_history_journal_and_modifiers() {
    let (mut scene, object, edges) = open_box();
    scene
        .execute(Command::UvBoxProject {
            object_id: object,
            tiles_per_meter: 1.0,
        })
        .unwrap();
    scene
        .execute(Command::SelectEdges {
            object_id: object,
            edges: edges.clone(),
        })
        .unwrap();
    scene
        .execute(Command::SaveSelectionSet {
            name: "Borders".into(),
        })
        .unwrap();
    scene
        .execute(Command::AddSubdivision {
            object_id: object,
            name: "Smooth".into(),
            levels: 1,
            render_levels: 1,
        })
        .unwrap();
    let basis = scene.object(object).unwrap().clone();
    let sets = scene.selection_sets().clone();
    let command = Command::BridgeEdgeLoops {
        object_id: object,
        edges,
        spans: 4,
        twist: 1,
        taper: 1.2,
    };
    let predicted = scene.preview_commands(vec![command.clone()]).unwrap();
    scene.execute(command).unwrap();
    let after = scene.object(object).unwrap();
    assert_eq!(after, predicted.object(object).unwrap());
    assert_eq!(after.modifiers, basis.modifiers);
    assert_eq!(scene.selection_sets(), &sets);
    for face in &basis.mesh.faces {
        assert_eq!(after.mesh.face(face.id).unwrap(), face);
        assert_eq!(after.mesh.uv0.get(&face.id), basis.mesh.uv0.get(&face.id));
    }
    assert_eq!(after.mesh.uv0.len(), after.mesh.faces.len());
    let digest = scene.digest().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bridge.ezee");
    scene.save(&path).unwrap();
    assert_eq!(Scene::open(path).unwrap().digest().unwrap(), digest);
    let log = scene.command_log_file().unwrap();
    let base = dir.path().join("base.ezee");
    std::fs::write(&base, serde_json::to_vec(&log.base).unwrap()).unwrap();
    let mut replay = Scene::open(base).unwrap();
    // The public replay path also checks component allocation watermarks.
    replay.replay_command_log(&log, false).unwrap();
    assert_eq!(replay.digest().unwrap(), digest);
}

#[test]
fn bad_numeric_parameters_and_collapsed_twists_keep_mesh_and_allocator_unchanged() {
    let base = unequal_caps(4, 4);
    let edges: Vec<_> = base.edges().unwrap().iter().map(|e| e.edge).collect();
    for (spans, twist, taper) in [
        (0, 0, 1.0),
        (65, 0, 1.0),
        (2, 2, 1.0),
        (2, 0, 0.0),
        (2, 0, f32::NAN),
        (2, 0, f32::INFINITY),
    ] {
        let mut mesh = base.clone();
        assert!(
            mesh.bridge_edge_loops(&edges, spans, twist, taper).is_err(),
            "{spans} {twist} {taper}"
        );
        assert_eq!(mesh, base);
    }
}
