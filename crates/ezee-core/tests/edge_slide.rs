use ezee_core::{
    Command, CommandResult, ComponentId as Id, EdgeRef, EvaluationTarget, EzeeError, Interpolation,
    Mesh, Modifier, Object, ObjectId, Scene, ShapeKeyVertex,
};

fn closed_loop() -> (Mesh, Vec<EdgeRef>) {
    let mut mesh = Mesh::cube("Slide loop", 2.0).unwrap();
    let change = mesh
        .loop_cut(EdgeRef::new(Id(1), Id(2)).unwrap(), 0.5)
        .unwrap();
    (mesh, change.selected_edges)
}

fn open_grid() -> (Mesh, Vec<EdgeRef>) {
    let mesh = Mesh::plane("Open slide", 4.0, 2.0, 2, 2).unwrap();
    let edges = mesh
        .edges()
        .unwrap()
        .into_iter()
        .filter(|entry| {
            entry.faces.len() == 2
                && [entry.edge.from, entry.edge.to]
                    .into_iter()
                    .all(|id| mesh.vertex(id).unwrap().position[0].abs() < 1.0e-6)
        })
        .map(|entry| entry.edge)
        .collect();
    (mesh, edges)
}

fn scene_with_loop() -> (Scene, Vec<EdgeRef>) {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Scene slide".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::LoopCut {
            object_id: ObjectId(1),
            edge: EdgeRef::new(Id(1), Id(2)).unwrap(),
            position: 0.5,
        })
        .unwrap();
    let edges = scene.selection().edges.clone();
    (scene, edges)
}

fn sparse_shape_grid() -> (Object, Vec<EdgeRef>) {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreatePlane {
            name: "Sparse rails".into(),
            width: 4.0,
            length: 2.0,
            segments_x: 2,
            segments_y: 2,
        })
        .unwrap();
    for (name, targets) in [
        (
            "Selected and both rails",
            vec![
                (2, [0.0, -1.0, 1.0]),
                (4, [-2.0, 0.0, 0.4]),
                (9, [2.0, 1.0, 0.8]),
            ],
        ),
        (
            "Opposite rails only",
            vec![
                (3, [2.0, -1.0, 0.6]),
                (6, [2.0, 0.0, 0.6]),
                (9, [2.0, 1.0, 0.6]),
            ],
        ),
        ("Empty target", vec![]),
    ] {
        scene
            .execute(Command::AddShapeKey {
                object_id: ObjectId(1),
                name: name.into(),
            })
            .unwrap();
        let key = scene
            .object(ObjectId(1))
            .unwrap()
            .shape_keys
            .last()
            .unwrap()
            .id;
        scene
            .execute(Command::SetShapeKeyVertices {
                object_id: ObjectId(1),
                shape_key_id: key,
                vertices: targets
                    .into_iter()
                    .map(|(id, position)| ShapeKeyVertex {
                        vertex_id: Id(id),
                        position,
                    })
                    .collect(),
            })
            .unwrap();
        for (frame, weight, interpolation) in [
            (0.0, 0.0, Interpolation::Step),
            (20.0, 0.75, Interpolation::Linear),
        ] {
            scene
                .execute(Command::SetShapeKeyKeyframe {
                    object_id: ObjectId(1),
                    shape_key_id: key,
                    frame,
                    weight,
                    interpolation,
                })
                .unwrap();
        }
    }
    scene
        .execute(Command::AddSubdivision {
            object_id: ObjectId(1),
            name: "Retained stack".into(),
            levels: 1,
            render_levels: 1,
        })
        .unwrap();
    let mut object = scene.object(ObjectId(1)).unwrap().clone();
    object.mesh.weighted_normals().unwrap();
    (
        object,
        vec![
            EdgeRef::new(Id(2), Id(5)).unwrap(),
            EdgeRef::new(Id(5), Id(8)).unwrap(),
        ],
    )
}

fn close_position(actual: [f32; 3], expected: [f32; 3]) {
    for (actual, expected) in actual.into_iter().zip(expected) {
        assert!((actual - expected).abs() < 1.0e-6, "{actual} != {expected}");
    }
}

#[test]
fn closed_loop_slide_preserves_topology_uv_materials_and_allocation_ids() {
    let (source, edges) = closed_loop();
    let mut plus = source.clone();
    let mut minus = source.clone();
    let (vertices, faces, pivot) = plus.slide_edges(&edges, 0.5).unwrap();
    minus.slide_edges(&edges, -0.5).unwrap();
    assert_eq!(vertices.len(), 4);
    assert_eq!(faces.len(), 8);
    assert_eq!(pivot, [0.0; 3]);
    assert_eq!(plus.faces, source.faces);
    assert_eq!(plus.uv0, source.uv0);
    assert_eq!(plus.edges().unwrap().len(), source.edges().unwrap().len());
    assert_eq!(plus.validate().unwrap().boundary_edges, 0);
    for id in &vertices {
        let a = plus.vertex(*id).unwrap().position;
        let b = minus.vertex(*id).unwrap().position;
        assert!((a[0].abs() - 0.5).abs() < 1.0e-6);
        assert!((a[0] + b[0]).abs() < 1.0e-6);
        assert_eq!(&a[1..], &b[1..]);
    }
    for vertex in &source.vertices {
        if !vertices.contains(&vertex.id) {
            assert_eq!(plus.vertex(vertex.id).unwrap(), vertex);
        }
    }
    let original = serde_json::to_value(&source).unwrap();
    assert_eq!(
        serde_json::to_value(&plus).unwrap()["next_component_id"],
        original["next_component_id"]
    );
    let mut zero = source.clone();
    zero.slide_edges(&edges, 0.0).unwrap();
    assert_eq!(zero, source);
}

#[test]
fn edge_order_and_endpoint_direction_do_not_change_slide_direction() {
    for (source, edges) in [closed_loop(), open_grid()] {
        let reversed: Vec<_> = edges
            .iter()
            .rev()
            .map(|edge| EdgeRef {
                from: edge.to,
                to: edge.from,
            })
            .collect();
        let mut a = source.clone();
        let mut b = source;
        assert_eq!(
            a.slide_edges(&edges, 0.35).unwrap(),
            b.slide_edges(&reversed, 0.35).unwrap()
        );
        assert_eq!(a, b);
    }
}

#[test]
fn open_chain_ends_at_boundaries_and_interpolates_adjacent_rails() {
    let (mut mesh, edges) = open_grid();
    assert_eq!(edges.len(), 2);
    let before = mesh.clone();
    let (vertices, faces, _) = mesh.slide_edges(&edges, 0.25).unwrap();
    assert_eq!(vertices.len(), 3);
    assert_eq!(faces.len(), 4);
    assert_eq!(mesh.validate().unwrap().boundary_edges, 8);
    for id in vertices {
        let position = mesh.vertex(id).unwrap().position;
        assert!((position[0].abs() - 0.5).abs() < 1.0e-6);
        assert_eq!(position[1], before.vertex(id).unwrap().position[1]);
    }
}

#[test]
fn invalid_factor_partial_loop_branches_and_missing_edges_are_atomic() {
    let (source, edges) = closed_loop();
    for factor in [-1.0, 1.0, f32::INFINITY, f32::NAN] {
        let mut mesh = source.clone();
        assert!(mesh.slide_edges(&edges, factor).is_err());
        assert_eq!(mesh, source);
    }
    for invalid in [
        vec![],
        vec![edges[0]],
        vec![edges[0], edges[0]],
        vec![EdgeRef::new(Id(900), Id(901)).unwrap()],
    ] {
        let mut mesh = source.clone();
        assert!(mesh.slide_edges(&invalid, 0.2).is_err());
        assert_eq!(mesh, source);
    }
    let (grid, mut cross) = open_grid();
    cross.extend(
        grid.edges()
            .unwrap()
            .into_iter()
            .filter(|entry| {
                entry.faces.len() == 2
                    && [entry.edge.from, entry.edge.to]
                        .into_iter()
                        .all(|id| grid.vertex(id).unwrap().position[1].abs() < 1.0e-6)
            })
            .map(|entry| entry.edge),
    );
    let mut candidate = grid.clone();
    assert!(candidate.slide_edges(&cross, 0.2).is_err());
    assert_eq!(candidate, grid);
    let mut cube = Mesh::cube("Interior endpoints", 2.0).unwrap();
    let before = cube.clone();
    let error = cube
        .slide_edges(&[EdgeRef::new(Id(1), Id(2)).unwrap()], 0.2)
        .unwrap_err();
    assert!(error.to_string().contains("end at mesh boundaries"));
    assert_eq!(cube, before);
}

#[test]
fn neighboring_multicut_loops_share_rails_and_slide_coherently_from_one_source_pose() {
    for count in [2, 3] {
        let mut source = Mesh::cube("Adjacent", 2.0).unwrap();
        let change = source
            .loop_cut_multiple(EdgeRef::new(Id(1), Id(2)).unwrap(), count, 0.0)
            .unwrap();
        let reversed: Vec<_> = change
            .selected_edges
            .iter()
            .rev()
            .map(|edge| EdgeRef {
                from: edge.to,
                to: edge.from,
            })
            .collect();
        for factor in [0.35, -0.35, 0.99, -0.99] {
            let mut mesh = source.clone();
            let mut reordered = source.clone();
            let result = mesh.slide_edges(&change.selected_edges, factor).unwrap();
            assert_eq!(result, reordered.slide_edges(&reversed, factor).unwrap());
            assert_eq!(mesh, reordered);
            assert_eq!(result.0.len(), count as usize * 4);
            assert_eq!(mesh.faces, source.faces);
            assert_eq!(mesh.uv0, source.uv0);
            assert_eq!(mesh.validate().unwrap().boundary_edges, 0);
            let first = result.0[0];
            let shift =
                mesh.vertex(first).unwrap().position[0] - source.vertex(first).unwrap().position[0];
            assert!((shift.abs() - factor.abs() * 2.0 / (count + 1) as f32).abs() < 1.0e-6);
            for vertex in &source.vertices {
                let expected = if result.0.contains(&vertex.id) {
                    [
                        vertex.position[0] + shift,
                        vertex.position[1],
                        vertex.position[2],
                    ]
                } else {
                    vertex.position
                };
                close_position(mesh.vertex(vertex.id).unwrap().position, expected);
            }
        }
    }
}

#[test]
fn closed_path_turning_between_quad_rails_is_rejected_atomically() {
    let mut mesh = Mesh::plane("Conflicting rails", 4.0, 4.0, 4, 4).unwrap();
    let edges: Vec<_> = mesh
        .edges()
        .unwrap()
        .into_iter()
        .filter(|entry| {
            let a = mesh.vertex(entry.edge.from).unwrap().position;
            let b = mesh.vertex(entry.edge.to).unwrap().position;
            (a[0].abs() == 1.0 && b[0] == a[0] && a[1].abs() <= 1.0 && b[1].abs() <= 1.0)
                || (a[1].abs() == 1.0 && b[1] == a[1] && a[0].abs() <= 1.0 && b[0].abs() <= 1.0)
        })
        .map(|entry| entry.edge)
        .collect();
    assert_eq!(edges.len(), 8);
    let before = mesh.clone();
    assert!(mesh
        .slide_edges(&edges, 0.2)
        .unwrap_err()
        .to_string()
        .contains("rails"));
    assert_eq!(mesh, before);
}

#[test]
fn command_preserves_selection_sets_and_round_trips_dry_run_history_save_and_replay() {
    let (mut scene, edges) = scene_with_loop();
    scene
        .execute(Command::UvBoxProject {
            object_id: ObjectId(1),
            tiles_per_meter: 1.0,
        })
        .unwrap();
    scene
        .execute(Command::SaveSelectionSet {
            name: "Slide loop".into(),
        })
        .unwrap();
    scene
        .execute(Command::SelectVertices {
            object_id: ObjectId(1),
            vertex_ids: vec![edges[0].from],
        })
        .unwrap();
    scene
        .execute(Command::SaveSelectionSet {
            name: "Loop vertex".into(),
        })
        .unwrap();
    let face = scene.object(ObjectId(1)).unwrap().mesh.faces[0].id;
    scene
        .execute(Command::SelectFaces {
            object_id: ObjectId(1),
            face_ids: vec![face],
        })
        .unwrap();
    scene
        .execute(Command::SaveSelectionSet {
            name: "Source face".into(),
        })
        .unwrap();
    scene
        .execute(Command::AddSubdivision {
            object_id: ObjectId(1),
            name: "Live subdivision".into(),
            levels: 1,
            render_levels: 2,
        })
        .unwrap();
    let before = scene.summary().unwrap();
    let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    let source = scene.object(ObjectId(1)).unwrap().clone();
    let selection = scene.selection().clone();
    let sets = scene.selection_sets().clone();
    let command = Command::SlideEdges {
        object_id: ObjectId(1),
        edges: edges.clone(),
        factor: 0.35,
    };
    assert_eq!(
        serde_json::to_value(&command).unwrap()["command"],
        "mesh.slide_edges"
    );
    let dry = scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![command.clone()],
            true,
        )
        .unwrap();
    assert_eq!(scene.summary().unwrap(), before);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        journal
    );
    let preview = scene.preview_commands(vec![command.clone()]).unwrap();
    let actual = scene.execute(command.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(&actual.results).unwrap(),
        serde_json::to_value(dry.results).unwrap()
    );
    assert_eq!(actual.changed_ids, vec![ObjectId(1)]);
    let CommandResult::GeometryChanged {
        object_id,
        vertex_ids,
        face_ids,
        pivot,
    } = &actual.results[0]
    else {
        panic!("geometry result")
    };
    assert_eq!(*object_id, ObjectId(1));
    assert_eq!(vertex_ids.len(), 4);
    assert_eq!(face_ids.len(), 8);
    assert_eq!(*pivot, [0.0; 3]);
    assert!(vertex_ids.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(face_ids.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(
        scene.object(ObjectId(1)).unwrap(),
        preview.object(ObjectId(1)).unwrap()
    );
    assert_eq!(
        scene.object(ObjectId(1)).unwrap().mesh.faces,
        source.mesh.faces
    );
    assert_eq!(scene.object(ObjectId(1)).unwrap().mesh.uv0, source.mesh.uv0);
    assert_eq!(
        scene.object(ObjectId(1)).unwrap().modifiers,
        source.modifiers
    );
    assert_eq!(scene.selection(), &selection);
    assert_eq!(scene.selection_sets(), &sets);
    let digest = scene.digest().unwrap();
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before["digest"]);
    assert_eq!(scene.object(ObjectId(1)).unwrap(), &source);
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), digest);
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("edge-slide.ezee");
    scene.save(&path).unwrap();
    let reopened = Scene::open(&path).unwrap();
    assert_eq!(reopened.digest().unwrap(), digest);
    assert_eq!(reopened.selection(), &selection);
    assert_eq!(reopened.selection_sets(), &sets);
    for target in [EvaluationTarget::Viewport, EvaluationTarget::Render] {
        assert_eq!(
            scene.object(ObjectId(1)).unwrap().evaluate(target).unwrap(),
            reopened
                .object(ObjectId(1))
                .unwrap()
                .evaluate(target)
                .unwrap()
        );
    }
    let replayed = scene.command_log_file().unwrap().replay().unwrap();
    assert_eq!(replayed.digest().unwrap(), digest);
    assert_eq!(replayed.selection(), &selection);
    assert_eq!(replayed.selection_sets(), &sets);
    let snapshot = scene.summary().unwrap();
    assert!(matches!(
        scene.execute_batch(scene.project_id, scene.revision - 1, vec![command], false),
        Err(EzeeError::RevisionConflict { .. })
    ));
    assert_eq!(scene.summary().unwrap(), snapshot);
}

#[test]
fn invalid_scene_commands_preserve_document_journal_allocators_and_redo() {
    let (mut scene, edges) = scene_with_loop();
    scene
        .execute(Command::SaveSelectionSet {
            name: "Retained loop".into(),
        })
        .unwrap();
    scene
        .execute(Command::Rename {
            object_id: ObjectId(1),
            name: "Redo survives".into(),
        })
        .unwrap();
    scene.undo().unwrap();
    let mut commands: Vec<_> = [-1.0, 1.0, f32::INFINITY, f32::NAN]
        .into_iter()
        .map(|factor| Command::SlideEdges {
            object_id: ObjectId(1),
            edges: edges.clone(),
            factor,
        })
        .collect();
    for invalid in [
        vec![],
        vec![edges[0]],
        vec![edges[0], edges[0]],
        vec![EdgeRef::new(Id(900), Id(901)).unwrap()],
    ] {
        commands.push(Command::SlideEdges {
            object_id: ObjectId(1),
            edges: invalid,
            factor: 0.25,
        });
    }
    commands.push(Command::SlideEdges {
        object_id: ObjectId(999),
        edges,
        factor: 0.25,
    });
    for command in commands {
        let document = serde_json::to_value(&scene).unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        assert!(scene
            .execute_batch(
                scene.project_id,
                scene.revision,
                vec![
                    Command::Rename {
                        object_id: ObjectId(1),
                        name: "Must roll back".into()
                    },
                    command
                ],
                false
            )
            .is_err());
        assert_eq!(serde_json::to_value(&scene).unwrap(), document);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        assert!(scene.can_redo());
    }
    scene.redo().unwrap();
    assert_eq!(scene.object(ObjectId(1)).unwrap().name, "Redo survives");
}

#[test]
fn sparse_shape_targets_interpolate_selected_and_chosen_rails_for_both_directions() {
    let (source, edges) = sparse_shape_grid();
    for factor in [0.25, -0.25] {
        let mut object = source.clone();
        object.slide_edges(&edges, factor).unwrap();
        assert_eq!(object.modifiers, source.modifiers);
        assert_eq!(object.mesh.faces, source.mesh.faces);
        assert_eq!(object.mesh.uv0, source.mesh.uv0);
        assert!(object.mesh.corner_normals.is_empty());
        for (after, before) in object.shape_keys.iter().zip(&source.shape_keys) {
            assert_eq!(after.id, before.id);
            assert_eq!(after.name, before.name);
            assert_eq!(after.keyframes, before.keyframes);
        }
        for id in [Id(2), Id(5), Id(8)] {
            let before = source.mesh.vertex(id).unwrap().position;
            close_position(
                object.mesh.vertex(id).unwrap().position,
                [-factor * 2.0, before[1], 0.0],
            );
        }
        let first = &object.shape_keys[0];
        let ids: Vec<_> = first
            .vertices
            .iter()
            .map(|target| target.vertex_id)
            .collect();
        assert_eq!(
            ids,
            if factor > 0.0 {
                vec![Id(2), Id(4), Id(5), Id(9)]
            } else {
                vec![Id(2), Id(4), Id(8), Id(9)]
            }
        );
        let cage = object.shape_key_cage_mesh(first.id).unwrap();
        close_position(
            cage.vertex(Id(2)).unwrap().position,
            [-factor * 2.0, -1.0, 0.75],
        );
        close_position(
            cage.vertex(Id(5)).unwrap().position,
            [-factor * 2.0, 0.0, if factor > 0.0 { 0.1 } else { 0.0 }],
        );
        close_position(
            cage.vertex(Id(8)).unwrap().position,
            [-factor * 2.0, 1.0, if factor < 0.0 { 0.2 } else { 0.0 }],
        );
        assert_eq!(
            first
                .vertices
                .iter()
                .find(|v| v.vertex_id == Id(4))
                .unwrap(),
            &source.shape_keys[0].vertices[1]
        );
        assert_eq!(
            first
                .vertices
                .iter()
                .find(|v| v.vertex_id == Id(9))
                .unwrap(),
            &source.shape_keys[0].vertices[2]
        );
        let opposite = &object.shape_keys[1];
        if factor > 0.0 {
            assert_eq!(opposite, &source.shape_keys[1]);
        } else {
            assert_eq!(opposite.vertices.len(), 6);
            let cage = object.shape_key_cage_mesh(opposite.id).unwrap();
            for id in [Id(2), Id(5), Id(8)] {
                close_position(
                    cage.vertex(id).unwrap().position,
                    [0.5, source.mesh.vertex(id).unwrap().position[1], 0.15],
                );
            }
        }
        assert_eq!(object.shape_keys[2], source.shape_keys[2]);
        for target in [EvaluationTarget::Viewport, EvaluationTarget::Render] {
            for frame in [0.0, 10.0, 20.0] {
                object
                    .evaluate_at(target, frame)
                    .unwrap()
                    .validate_renderable()
                    .unwrap();
            }
        }
    }
    let mut zero = source.clone();
    zero.slide_edges(&edges, 0.0).unwrap();
    assert_eq!(zero, source);
    assert!(!zero.mesh.corner_normals.is_empty());
}

#[test]
fn object_rolls_back_basis_and_all_keys_when_a_target_cage_is_invalid() {
    let (source, edges) = sparse_shape_grid();
    let mut object = source.clone();
    object.shape_keys[1].vertices = vec![ShapeKeyVertex {
        vertex_id: Id(5),
        position: [-2.0, 0.0, 0.0],
    }];
    let before = object.clone();
    assert!(object.slide_edges(&edges, 0.25).is_err());
    assert_eq!(object, before);
}

#[test]
fn render_only_modifier_failure_rolls_back_slide_and_history() {
    let (mut scene, edges) = scene_with_loop();
    scene
        .execute(Command::AddBevel {
            object_id: ObjectId(1),
            name: "Render corner".into(),
            width: 0.2,
            segments: 1,
            profile: 0.5,
            edge_mask: vec![],
            vertex_mask: vec![Id(1)],
        })
        .unwrap();
    let mut modifier = scene.object(ObjectId(1)).unwrap().modifiers[0].clone();
    let Modifier::Bevel(bevel) = &mut modifier else {
        panic!("bevel")
    };
    bevel.show_viewport = false;
    scene
        .execute(Command::SetModifier {
            object_id: ObjectId(1),
            modifier,
        })
        .unwrap();
    scene
        .execute(Command::Rename {
            object_id: ObjectId(1),
            name: "Redo modifier".into(),
        })
        .unwrap();
    scene.undo().unwrap();
    let mut probe = scene.object(ObjectId(1)).unwrap().mesh.clone();
    let (vertices, _, _) = probe.slide_edges(&edges, 0.5).unwrap();
    let factor = if probe.vertex(vertices[0]).unwrap().position[0] < 0.0 {
        0.99
    } else {
        -0.99
    };
    let mut source_only = scene.object(ObjectId(1)).unwrap().mesh.clone();
    assert!(source_only.slide_edges(&edges, factor).is_ok());
    let before = serde_json::to_value(&scene).unwrap();
    let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    let error = scene
        .execute(Command::SlideEdges {
            object_id: ObjectId(1),
            edges,
            factor,
        })
        .unwrap_err();
    assert_eq!(error.info().code, "modifier_evaluation_failed");
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        journal
    );
    assert!(scene.can_redo());
    assert!(scene
        .object(ObjectId(1))
        .unwrap()
        .evaluate(EvaluationTarget::Render)
        .is_ok());
}
