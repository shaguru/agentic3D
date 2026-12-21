use ezee_core::{
    Command, ComponentId as Id, ComponentSelectionMode as Mode, ComponentTargets as Targets,
    EdgeRef, Mesh, ObjectId, Scene, SelectionOperation as Op,
};
use serde_json::json;

fn edge(a: u64, b: u64) -> EdgeRef {
    EdgeRef::new(Id(a), Id(b)).unwrap()
}

fn grid() -> Mesh {
    let vertices: Vec<_> = (0..5)
        .flat_map(|y| {
            (0..5).map(move |x| {
                json!({
                    "id":y*5+x+1, "position":[x as f32,y as f32,0.0]
                })
            })
        })
        .chain([json!({"id":100,"position":[10.0,10.0,0.0]})])
        .collect();
    let faces: Vec<_> = (0..4)
        .flat_map(|y| {
            (0..4).map(move |x| {
                let a = y * 5 + x + 1;
                json!({"id":26+y*4+x,"vertices":[a,a+1,a+6,a+5]})
            })
        })
        .collect();
    let mesh: Mesh = serde_json::from_value(json!({
        "name":"Selection grid", "vertices":vertices, "faces":faces, "next_component_id":101
    }))
    .unwrap();
    mesh.validate().unwrap();
    mesh
}

fn modify(mesh: &Mesh, mode: Mode, op: Op, seeds: Targets) -> Targets {
    mesh.modified_selection(mode, op, &seeds).unwrap()
}

#[test]
fn graph_selection_handles_every_component_mode_and_loose_vertices() {
    let mesh = grid();
    let before = serde_json::to_value(&mesh).unwrap();
    for (mode, seeds, count, grown) in [
        (
            Mode::Vertex,
            Targets {
                vertices: vec![Id(13)],
                ..Default::default()
            },
            26,
            5,
        ),
        (
            Mode::Face,
            Targets {
                faces: vec![Id(31)],
                ..Default::default()
            },
            16,
            5,
        ),
        (
            Mode::Edge,
            Targets {
                edges: vec![edge(12, 13)],
                ..Default::default()
            },
            40,
            7,
        ),
    ] {
        let size = |t: &Targets| t.vertices.len() + t.edges.len() + t.faces.len();
        let all = modify(&mesh, mode, Op::All, Targets::default());
        assert_eq!(size(&all), count);
        assert_eq!(size(&modify(&mesh, mode, Op::None, seeds.clone())), 0);
        assert_eq!(
            size(&modify(&mesh, mode, Op::Invert, seeds.clone())),
            count - 1
        );
        assert_eq!(
            modify(
                &mesh,
                mode,
                Op::Invert,
                modify(&mesh, mode, Op::Invert, seeds.clone())
            ),
            seeds
        );
        let grown_set = modify(&mesh, mode, Op::Grow, seeds.clone());
        assert_eq!(size(&grown_set), grown);
        assert_eq!(modify(&mesh, mode, Op::Shrink, grown_set), seeds);
        assert_eq!(modify(&mesh, mode, Op::Shrink, all.clone()), all);
    }
    let linked = modify(
        &mesh,
        Mode::Vertex,
        Op::Linked,
        Targets {
            vertices: vec![Id(13)],
            ..Default::default()
        },
    );
    assert_eq!(linked.vertices.len(), 25);
    assert!(!linked.vertices.contains(&Id(100)));
    assert_eq!(serde_json::to_value(&mesh).unwrap(), before);
}

#[test]
fn loops_rings_and_boundaries_are_sorted_stop_at_poles_and_ignore_seed_order() {
    let mesh = grid();
    let seeds = |e| Targets {
        edges: vec![e],
        ..Default::default()
    };
    let ring = modify(&mesh, Mode::Edge, Op::Ring, seeds(edge(1, 2)));
    assert_eq!(
        ring.edges,
        vec![
            edge(1, 2),
            edge(6, 7),
            edge(11, 12),
            edge(16, 17),
            edge(21, 22)
        ]
    );
    let along = modify(&mesh, Mode::Edge, Op::Loop, seeds(edge(12, 13)));
    assert_eq!(
        along.edges,
        vec![edge(11, 12), edge(12, 13), edge(13, 14), edge(14, 15)]
    );
    let border = modify(&mesh, Mode::Edge, Op::Boundary, seeds(edge(1, 2)));
    assert_eq!(border.edges.len(), 16);
    assert_eq!(
        modify(&mesh, Mode::Edge, Op::Boundary, Targets::default()),
        border
    );
    assert_eq!(
        modify(&mesh, Mode::Edge, Op::Loop, seeds(edge(1, 2))),
        border
    );
    assert_eq!(
        modify(&mesh, Mode::Edge, Op::Linked, seeds(edge(1, 2)))
            .edges
            .len(),
        40
    );
    let reversed = Targets {
        edges: vec![edge(21, 22), edge(1, 2)],
        ..Default::default()
    };
    assert_eq!(modify(&mesh, Mode::Edge, Op::Ring, reversed), ring);
    let cube = Mesh::cube("Pole", 2.0).unwrap();
    assert_eq!(
        modify(&cube, Mode::Edge, Op::Loop, seeds(edge(1, 2))).edges,
        vec![edge(1, 2)]
    );
    assert_eq!(
        modify(&cube, Mode::Edge, Op::Ring, seeds(edge(1, 2)))
            .edges
            .len(),
        4
    );
}

#[test]
fn malformed_and_stale_seeds_fail_without_mutating_mesh() {
    let mesh = grid();
    let before = serde_json::to_value(&mesh).unwrap();
    for (mode, op, seeds) in [
        (
            Mode::Vertex,
            Op::All,
            Targets {
                vertices: vec![Id(999)],
                ..Default::default()
            },
        ),
        (
            Mode::Vertex,
            Op::All,
            Targets {
                vertices: vec![Id(1), Id(1)],
                ..Default::default()
            },
        ),
        (Mode::Vertex, Op::Loop, Targets::default()),
        (
            Mode::Face,
            Op::All,
            Targets {
                edges: vec![edge(1, 2)],
                ..Default::default()
            },
        ),
        (
            Mode::Edge,
            Op::All,
            Targets {
                edges: vec![
                    edge(1, 2),
                    EdgeRef {
                        from: Id(2),
                        to: Id(1),
                    },
                ],
                ..Default::default()
            },
        ),
        (
            Mode::Edge,
            Op::All,
            Targets {
                edges: vec![edge(1, 25)],
                ..Default::default()
            },
        ),
        (
            Mode::Edge,
            Op::Boundary,
            Targets {
                edges: vec![edge(12, 13)],
                ..Default::default()
            },
        ),
    ] {
        assert!(mesh.modified_selection(mode, op, &seeds).is_err());
        assert_eq!(serde_json::to_value(&mesh).unwrap(), before);
    }
}

#[test]
fn command_is_atomic_dry_run_undoable_persistent_and_journal_replayable() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Selection".into(),
            size: 2.0,
        })
        .unwrap();
    let base = scene.clone();
    let command = Command::ModifyComponentSelection {
        object_id: ObjectId(1),
        mode: Mode::Edge,
        operation: Op::Ring,
        seeds: Targets {
            edges: vec![edge(1, 2)],
            ..Default::default()
        },
    };
    scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![command.clone()],
            true,
        )
        .unwrap();
    assert_eq!(scene.summary().unwrap(), base.summary().unwrap());
    scene.execute(command).unwrap();
    assert_eq!(scene.selection().edges.len(), 4);
    let selected = scene.digest().unwrap();
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), base.digest().unwrap());
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), selected);
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("selection.ezee");
    scene.save(&path).unwrap();
    assert_eq!(Scene::open(path).unwrap().digest().unwrap(), selected);
    let log = scene.command_log_file().unwrap();
    let mut replay: Scene = serde_json::from_value(log.base.clone()).unwrap();
    replay.replay_command_log(&log, false).unwrap();
    assert_eq!(replay.digest().unwrap(), selected);
    let state = scene.summary().unwrap();
    let bad = Command::ModifyComponentSelection {
        object_id: ObjectId(1),
        mode: Mode::Face,
        operation: Op::All,
        seeds: Targets {
            faces: vec![Id(999)],
            ..Default::default()
        },
    };
    assert!(scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![Command::ClearSelection, bad],
            false
        )
        .is_err());
    assert_eq!(scene.summary().unwrap(), state);
}
