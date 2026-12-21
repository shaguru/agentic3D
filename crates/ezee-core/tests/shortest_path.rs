use ezee_core::{Command, ComponentId, EdgeRef, Mesh, ObjectId, Scene, ShortestPathEndpoints};
use serde_json::json;

fn edge(a: u64, b: u64) -> EdgeRef {
    EdgeRef::new(ComponentId(a), ComponentId(b)).unwrap()
}

fn disconnected_mesh(reverse_faces: bool) -> Mesh {
    let mut faces = vec![
        json!({"id": 10, "vertices": [1, 2, 3]}),
        json!({"id": 11, "vertices": [4, 5, 6]}),
    ];
    if reverse_faces {
        faces.reverse();
    }
    serde_json::from_value(json!({
        "name": "Disconnected",
        "vertices": [
            {"id": 1, "position": [0.0, 0.0, 0.0]},
            {"id": 2, "position": [1.0, 0.0, 0.0]},
            {"id": 3, "position": [0.0, 1.0, 0.0]},
            {"id": 4, "position": [5.0, 0.0, 0.0]},
            {"id": 5, "position": [6.0, 0.0, 0.0]},
            {"id": 6, "position": [5.0, 1.0, 0.0]}
        ],
        "faces": faces,
        "next_component_id": 12
    }))
    .unwrap()
}

#[test]
fn shortest_path_wire_contract_round_trips_both_endpoint_kinds() {
    let vertex: Command = serde_json::from_value(json!({
        "command": "selection.shortest_path",
        "args": {
            "object_id": 1,
            "endpoints": {"mode": "vertices", "start": 1, "end": 7}
        }
    }))
    .unwrap();
    assert!(matches!(
        vertex,
        Command::ShortestPath {
            object_id: ObjectId(1),
            endpoints: ShortestPathEndpoints::Vertices { start, end }
        } if start.0 == 1 && end.0 == 7
    ));
    let edge_command: Command = serde_json::from_value(json!({
        "command": "selection.shortest_path",
        "args": {
            "object_id": 1,
            "endpoints": {
                "mode": "edges",
                "start": {"from": 1, "to": 2},
                "end": {"from": 7, "to": 8}
            }
        }
    }))
    .unwrap();
    let encoded = serde_json::to_value(edge_command).unwrap();
    assert_eq!(encoded["command"], "selection.shortest_path");
    assert_eq!(encoded["args"]["endpoints"]["mode"], "edges");
}

#[test]
fn vertex_shortest_path_is_deterministic_and_reversal_invariant() {
    let mesh = Mesh::cube("Path", 2.0).unwrap();
    let forward = mesh
        .shortest_vertex_path(ComponentId(1), ComponentId(7))
        .unwrap();
    let reverse = mesh
        .shortest_vertex_path(ComponentId(7), ComponentId(1))
        .unwrap();
    assert_eq!(forward.len(), 4);
    assert_eq!(forward, reverse.into_iter().rev().collect::<Vec<_>>());
    assert_eq!(
        forward,
        vec![
            ComponentId(1),
            ComponentId(2),
            ComponentId(3),
            ComponentId(7)
        ]
    );
}

#[test]
fn edge_shortest_path_is_endpoint_inclusive_and_reversal_invariant() {
    let mesh = Mesh::cube("Path", 2.0).unwrap();
    let start = edge(1, 2);
    let end = edge(7, 8);
    let forward = mesh.shortest_edge_path(start, end).unwrap();
    let reverse = mesh.shortest_edge_path(end, start).unwrap();
    assert!(forward.len() >= 2);
    assert_eq!(forward.first(), Some(&start));
    assert_eq!(forward.last(), Some(&end));
    assert_eq!(forward, reverse.into_iter().rev().collect::<Vec<_>>());
}

#[test]
fn shortest_path_handles_same_endpoints_and_reversed_edge_input() {
    let mesh = Mesh::cube("Path", 2.0).unwrap();
    assert_eq!(
        mesh.shortest_vertex_path(ComponentId(3), ComponentId(3))
            .unwrap(),
        vec![ComponentId(3)]
    );
    let path = mesh
        .shortest_edge_path(
            EdgeRef {
                from: ComponentId(2),
                to: ComponentId(1),
            },
            edge(7, 8),
        )
        .unwrap();
    assert_eq!(path.first(), Some(&edge(1, 2)));
    assert_eq!(
        mesh.shortest_edge_path(edge(1, 2), edge(2, 1)).unwrap(),
        vec![edge(1, 2)]
    );
}

#[test]
fn disconnected_paths_refuse_without_guessing() {
    let mesh = disconnected_mesh(false);
    assert!(mesh
        .shortest_vertex_path(ComponentId(1), ComponentId(4))
        .is_err());
    assert!(mesh.shortest_edge_path(edge(1, 2), edge(4, 5)).is_err());
}

#[test]
fn path_ties_are_stable_under_face_storage_reordering() {
    let mesh = Mesh::cube("Ties", 2.0).unwrap();
    let mut reordered = mesh.clone();
    reordered.vertices.reverse();
    reordered.faces.reverse();
    for face in &mut reordered.faces {
        face.vertices.rotate_left(1);
    }
    let first = mesh
        .shortest_vertex_path(ComponentId(1), ComponentId(7))
        .unwrap();
    assert_eq!(
        first,
        reordered
            .shortest_vertex_path(ComponentId(1), ComponentId(7))
            .unwrap()
    );
    assert_eq!(
        mesh.shortest_edge_path(edge(1, 2), edge(7, 8)).unwrap(),
        reordered
            .shortest_edge_path(edge(1, 2), edge(7, 8))
            .unwrap()
    );
}

#[test]
fn shortest_path_command_selects_one_kind_and_is_undoable_atomically() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Path".into(),
            size: 2.0,
        })
        .unwrap();
    let before = scene.digest().unwrap();
    scene
        .execute(Command::ShortestPath {
            object_id: ObjectId(1),
            endpoints: ShortestPathEndpoints::Vertices {
                start: ComponentId(1),
                end: ComponentId(7),
            },
        })
        .unwrap();
    assert_eq!(scene.selection().vertices.len(), 4);
    assert!(scene.selection().edges.is_empty());
    let selected = scene.digest().unwrap();
    assert_ne!(selected, before);
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before);
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), selected);
    assert!(scene
        .execute(Command::ShortestPath {
            object_id: ObjectId(1),
            endpoints: ShortestPathEndpoints::Vertices {
                start: ComponentId(1),
                end: ComponentId(999),
            },
        })
        .is_err());
    assert_eq!(scene.digest().unwrap(), selected);
}

#[test]
fn shortest_path_dry_run_save_and_replay_preserve_the_contract() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Path persistence".into(),
            size: 2.0,
        })
        .unwrap();
    let command = Command::ShortestPath {
        object_id: ObjectId(1),
        endpoints: ShortestPathEndpoints::Edges {
            start: edge(2, 1),
            end: edge(7, 8),
        },
    };
    let before = scene.digest().unwrap();
    let before_revision = scene.revision;
    let before_source = scene.object(ObjectId(1)).unwrap().mesh.clone();
    let before_summary = scene.summary().unwrap();
    scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![command.clone()],
            true,
        )
        .unwrap();
    assert_eq!(scene.digest().unwrap(), before);
    assert_eq!(scene.revision, before_revision);
    assert_eq!(scene.summary().unwrap(), before_summary);
    assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, before_source);
    scene.execute(command).unwrap();
    assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, before_source);
    let selected = scene.digest().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("shortest.ezee");
    scene.save(&path).unwrap();
    assert_eq!(Scene::open(&path).unwrap().digest().unwrap(), selected);
    let log = scene.command_log_file().unwrap();
    let mut replay: Scene = serde_json::from_value(log.base.clone()).unwrap();
    replay.replay_command_log(&log, false).unwrap();
    assert_eq!(replay.digest().unwrap(), selected);
}

#[test]
fn invalid_shortest_path_keeps_selection_and_digest_unchanged() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Path atomic".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::SelectVertices {
            object_id: ObjectId(1),
            vertex_ids: vec![ComponentId(1)],
        })
        .unwrap();
    let before = scene.digest().unwrap();
    let before_revision = scene.revision;
    let before_source = scene.object(ObjectId(1)).unwrap().mesh.clone();
    let before_summary = scene.summary().unwrap();
    let error = scene
        .execute(Command::ShortestPath {
            object_id: ObjectId(1),
            endpoints: ShortestPathEndpoints::Vertices {
                start: ComponentId(1),
                end: ComponentId(999),
            },
        })
        .unwrap_err();
    assert_eq!(error.info().code, "invalid_mesh");
    assert_eq!(scene.digest().unwrap(), before);
    assert_eq!(scene.revision, before_revision);
    assert_eq!(scene.summary().unwrap(), before_summary);
    assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, before_source);
    assert_eq!(scene.selection().vertices, vec![ComponentId(1)]);
}

#[test]
fn disconnected_commands_preserve_selection_history_and_allocators() {
    let mut scene = Scene::default();
    scene
        .execute(serde_json::from_value(json!({
            "command": "scene.import_data",
            "args": {"data": {
                "objects": [{
                    "name": "Disconnected",
                    "mesh": disconnected_mesh(false),
                    "transform": {"translation": [0.0, 0.0, 0.0], "rotation_degrees": [0.0, 0.0, 0.0], "scale": [1.0, 1.0, 1.0]},
                    "material": null,
                    "transform_keyframes": []
                }],
                "materials": [],
                "render_camera": null,
                "lights": [],
                "frame_rate": null,
                "current_frame": null
            }}
        })).unwrap())
        .unwrap();
    let before = serde_json::to_value(&scene).unwrap();
    let before_summary = scene.summary().unwrap();
    let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    for endpoints in [
        ShortestPathEndpoints::Vertices {
            start: ComponentId(1),
            end: ComponentId(4),
        },
        ShortestPathEndpoints::Edges {
            start: edge(1, 2),
            end: edge(4, 5),
        },
    ] {
        assert!(scene
            .execute(Command::ShortestPath {
                object_id: ObjectId(1),
                endpoints,
            })
            .is_err());
        assert_eq!(serde_json::to_value(&scene).unwrap(), before);
        assert_eq!(scene.summary().unwrap(), before_summary);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
    }
}
