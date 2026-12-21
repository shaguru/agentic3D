use ezee_core::{
    Command, CommandLogFile, CommandResult, ComponentId as Id, EdgeRef, Mesh, ObjectId, Scene,
};
use serde_json::json;

fn boundary(mesh: &Mesh) -> Vec<EdgeRef> {
    mesh.edges()
        .unwrap()
        .into_iter()
        .filter(|e| e.faces.len() == 1)
        .map(|e| e.edge)
        .collect()
}

fn tube(points: &[[f32; 2]]) -> Mesh {
    let n = points.len();
    let vertices: Vec<_> = [0.0, 1.0]
        .into_iter()
        .enumerate()
        .flat_map(|(layer, z)| {
            points
                .iter()
                .enumerate()
                .map(move |(i, p)| json!({"id":layer*n+i+1,"position":[p[0],p[1],z]}))
        })
        .collect();
    let faces: Vec<_> = (0..n)
        .map(|i| {
            let j = (i + 1) % n;
            json!({"id":2*n+i+1,"vertices":[i+1,j+1,j+n+1,i+n+1]})
        })
        .collect();
    let mesh: Mesh = serde_json::from_value(
        json!({"name":"Tube","vertices":vertices,"faces":faces,"next_component_id":3*n+1}),
    )
    .unwrap();
    mesh.validate().unwrap();
    mesh
}

fn top(mesh: &Mesh) -> Vec<EdgeRef> {
    boundary(mesh)
        .into_iter()
        .filter(|e| {
            mesh.vertex(e.from).unwrap().position[2] == 1.0
                && mesh.vertex(e.to).unwrap().position[2] == 1.0
        })
        .collect()
}

fn connect_fixture() -> Mesh {
    let mut mesh: Mesh = serde_json::from_value(json!({
        "name": "Connect fixture",
        "vertices": [
            {"id": 1, "position": [-1.0, 0.0, 0.0]},
            {"id": 2, "position": [1.0, 0.0, 0.0]},
            {"id": 3, "position": [1.0, 1.0, 0.0]},
            {"id": 4, "position": [-1.0, 1.0, 0.0]},
            {"id": 5, "position": [-1.0, 0.0, 1.0]},
            {"id": 6, "position": [1.0, 0.0, 1.0]},
            {"id": 7, "position": [1.0, 1.0, 1.0]},
            {"id": 8, "position": [-1.0, 1.0, 1.0]}
        ],
        "faces": [
            {"id": 9, "vertices": [1, 2, 3, 4], "material_slot": 0},
            {"id": 10, "vertices": [8, 7, 6, 5], "material_slot": 0}
        ],
        "next_component_id": 11
    }))
    .unwrap();
    mesh.validate().unwrap();
    mesh.project_uv0_box(1.0).unwrap();
    for face in mesh.faces.clone() {
        let normal = mesh.normal(&face).unwrap().to_array();
        mesh.corner_normals
            .insert(face.id, vec![normal; face.vertices.len()]);
    }
    mesh.validate().unwrap();
    mesh
}

fn connect_edges() -> [EdgeRef; 2] {
    [
        EdgeRef::new(Id(1), Id(2)).unwrap(),
        EdgeRef::new(Id(5), Id(6)).unwrap(),
    ]
}

#[test]
fn connects_two_boundary_edges_with_deterministic_quad_and_attribute_lineage() {
    let mut mesh = connect_fixture();
    let source = mesh.clone();
    let edges = connect_edges();
    let change = mesh.connect_boundary_edges(&edges).unwrap();
    assert_eq!(change.created_faces, vec![Id(11)]);
    assert_eq!(change.selected_faces, vec![Id(11)]);
    assert_eq!(mesh.validate().unwrap().boundary_edges, 8);
    assert_eq!(
        mesh.face(Id(11)).unwrap().vertices,
        vec![Id(2), Id(1), Id(5), Id(6)]
    );
    assert_eq!(mesh.uv0[&Id(11)].len(), 4);
    assert_eq!(
        mesh.uv0[&Id(11)],
        vec![
            source.uv0[&Id(9)][1],
            source.uv0[&Id(9)][0],
            source.uv0[&Id(10)][3],
            source.uv0[&Id(10)][2],
        ]
    );
    assert_eq!(mesh.corner_normals[&Id(11)].len(), 4);
    assert_eq!(&mesh.faces[..2], &source.faces[..2]);
    let mut reordered = connect_fixture();
    let reversed = [edges[1], edges[0]];
    reordered.connect_boundary_edges(&reversed).unwrap();
    assert_eq!(reordered, mesh);
}

#[test]
fn connect_command_is_dry_run_undo_redo_and_replay_stable() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Open connect shell".into(),
            size: 2.0,
        })
        .unwrap();
    let object_id = ObjectId(1);
    scene
        .execute(Command::DeleteFaces {
            object_id,
            face_ids: vec![Id(11), Id(12), Id(13), Id(14)],
        })
        .unwrap();
    let boundary_edges = boundary(&scene.object(object_id).unwrap().mesh);
    let lower = boundary_edges
        .iter()
        .copied()
        .find(|edge| {
            scene
                .object(object_id)
                .unwrap()
                .mesh
                .vertex(edge.from)
                .unwrap()
                .position[2]
                < 0.0
        })
        .unwrap();
    let upper = boundary_edges
        .iter()
        .copied()
        .find(|edge| {
            scene
                .object(object_id)
                .unwrap()
                .mesh
                .vertex(edge.from)
                .unwrap()
                .position[2]
                > 0.0
        })
        .unwrap();
    let command = Command::ConnectBoundaryEdges {
        object_id,
        edges: vec![lower, upper],
    };
    let before = scene.digest().unwrap();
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
    scene.execute(command).unwrap();
    let digest = scene.digest().unwrap();
    assert_eq!(scene.object(object_id).unwrap().mesh.faces.len(), 3);
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before);
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), digest);
    let log = scene.command_log_file().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().join("base.ezee");
    std::fs::write(&base, serde_json::to_vec(&log.base).unwrap()).unwrap();
    let mut replay = Scene::open(base).unwrap();
    replay.replay_command_log(&log, false).unwrap();
    assert_eq!(replay.digest().unwrap(), digest);
}

#[test]
fn connect_rejects_unsupported_pairs_atomically() {
    let base = connect_fixture();
    let mut malformed = base.clone();
    let before = malformed.clone();
    assert!(malformed
        .connect_boundary_edges(&[connect_edges()[0]])
        .is_err());
    assert_eq!(malformed, before);
    let mut malformed = base.clone();
    assert!(malformed
        .connect_boundary_edges(&[
            EdgeRef::new(Id(1), Id(2)).unwrap(),
            EdgeRef::new(Id(2), Id(3)).unwrap()
        ])
        .is_err());
    assert_eq!(malformed, base);

    let mut nonplanar = base.clone();
    nonplanar
        .vertices
        .iter_mut()
        .find(|vertex| vertex.id == Id(6))
        .unwrap()
        .position[2] = 2.0;
    let before = nonplanar.clone();
    assert!(nonplanar.connect_boundary_edges(&connect_edges()).is_err());
    assert_eq!(nonplanar, before);

    let mut incomplete_uv = base.clone();
    incomplete_uv.uv0.remove(&Id(10));
    let before = incomplete_uv.clone();
    assert!(incomplete_uv
        .connect_boundary_edges(&connect_edges())
        .is_err());
    assert_eq!(incomplete_uv, before);

    let mut mismatched_materials = base.clone();
    mismatched_materials
        .faces
        .iter_mut()
        .find(|face| face.id == Id(10))
        .unwrap()
        .material_slot = Some(1);
    let before = mismatched_materials.clone();
    assert!(mismatched_materials
        .connect_boundary_edges(&connect_edges())
        .is_err());
    assert_eq!(mismatched_materials, before);
}

#[test]
fn fills_disjoint_loops_with_outward_winding_stable_ids_and_attributes() {
    for triangles in [false, true] {
        let mut mesh = Mesh::cube("Two holes", 2.0).unwrap();
        mesh.delete_faces(&[Id(9), Id(10)]).unwrap();
        mesh.project_uv0_box(1.0).unwrap();
        let source = mesh.clone();
        let edges = boundary(&mesh);
        let change = mesh.fill_holes(&edges, triangles, Some(0)).unwrap();
        assert_eq!(change.created_faces.len(), if triangles { 4 } else { 2 });
        assert_eq!(change.selected_faces, change.created_faces);
        assert_eq!(mesh.validate().unwrap().boundary_edges, 0);
        assert_eq!(mesh.vertices, source.vertices);
        assert!(change.removed_vertices.is_empty() && change.removed_faces.is_empty());
        for face in &source.faces {
            assert_eq!(mesh.face(face.id).unwrap(), face);
            assert_eq!(mesh.uv0[&face.id], source.uv0[&face.id]);
        }
        for id in &change.created_faces {
            let face = mesh.face(*id).unwrap();
            let normal = mesh.normal(face).unwrap();
            assert!(normal.dot(mesh.positions(face).unwrap()[0]) > 0.99);
            assert_eq!(face.material_slot, Some(0));
            assert_eq!(mesh.uv0[id].len(), face.vertices.len());
        }
        let mut reordered = source;
        let reversed: Vec<_> = edges
            .into_iter()
            .rev()
            .map(|e| EdgeRef {
                from: e.to,
                to: e.from,
            })
            .collect();
        reordered.fill_holes(&reversed, triangles, Some(0)).unwrap();
        assert_eq!(reordered, mesh);
    }
}

#[test]
fn concave_and_collinear_boundary_caps_are_triangulated_without_losing_vertices() {
    for points in [
        vec![[0., 0.], [2., 0.], [2., 1.], [1., 1.], [1., 2.], [0., 2.]],
        vec![[0., 0.], [1., 0.], [2., 0.], [2., 2.], [0., 2.]],
    ] {
        let mut mesh = tube(&points);
        let edges = top(&mesh);
        let change = mesh.fill_holes(&edges, false, None).unwrap();
        assert_eq!(change.created_faces.len(), points.len() - 2);
        assert_eq!(mesh.validate().unwrap().boundary_edges, points.len());
        let area: f32 = change
            .created_faces
            .iter()
            .map(|id| {
                let f = mesh.face(*id).unwrap();
                assert_eq!(f.vertices.len(), 3);
                assert!(mesh.normal(f).unwrap().z > 0.99);
                let p = mesh.positions(f).unwrap();
                (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5
            })
            .sum();
        assert!((area - if points.len() == 6 { 3.0 } else { 4.0 }).abs() < 1.0e-5);
        let used: std::collections::BTreeSet<_> = change
            .created_faces
            .iter()
            .flat_map(|id| mesh.face(*id).unwrap().vertices.clone())
            .collect();
        assert_eq!(used.len(), points.len());
    }
}

#[test]
fn invalid_incomplete_duplicate_nonplanar_and_overlapping_fills_are_atomic() {
    let mut mesh = Mesh::cube("Hole", 2.0).unwrap();
    mesh.delete_faces(&[Id(10)]).unwrap();
    let edges = boundary(&mesh);
    for bad in [
        vec![],
        edges[..3].to_vec(),
        vec![edges[0]; 4],
        vec![EdgeRef::new(Id(1), Id(2)).unwrap(); 3],
    ] {
        let before = mesh.clone();
        assert!(mesh.fill_holes(&bad, false, None).is_err());
        assert_eq!(mesh, before);
    }
    let mut warped = tube(&[[0., 0.], [2., 0.], [2., 2.], [0., 2.]]);
    let edges = top(&warped);
    warped.vertices[4].position[2] = 1.5;
    warped.validate().unwrap();
    let before = warped.clone();
    assert!(warped
        .fill_holes(&edges, false, None)
        .unwrap_err()
        .to_string()
        .contains("planar"));
    assert_eq!(warped, before);
    let mut sheet: Mesh = serde_json::from_value(json!({"name":"Sheet","vertices":[
        {"id":1,"position":[0,0,0]},{"id":2,"position":[1,0,0]},
        {"id":3,"position":[1,1,0]},{"id":4,"position":[0,1,0]}],
        "faces":[{"id":5,"vertices":[1,2,3,4]}],"next_component_id":6}))
    .unwrap();
    let before = sheet.clone();
    assert!(sheet
        .fill_holes(&boundary(&sheet), false, None)
        .unwrap_err()
        .to_string()
        .contains("overlap"));
    assert_eq!(sheet, before);
    let mut full = serde_json::to_value(mesh).unwrap();
    full["next_component_id"] = json!(u64::MAX);
    let mut exhausted: Mesh = serde_json::from_value(full).unwrap();
    let before = exhausted.clone();
    assert!(exhausted
        .fill_holes(&boundary(&exhausted), false, None)
        .is_err());
    assert_eq!(exhausted, before);
}

#[test]
fn nested_coplanar_loops_are_rejected_instead_of_creating_overlapping_caps() {
    let mut outer = tube(&[[-2., -2.], [2., -2.], [2., 2.], [-2., 2.]]);
    let inner = tube(&[[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]]);
    let mut data = serde_json::to_value(&inner).unwrap();
    for v in data["vertices"].as_array_mut().unwrap() {
        v["id"] = json!(v["id"].as_u64().unwrap() + 100);
    }
    for f in data["faces"].as_array_mut().unwrap() {
        f["id"] = json!(f["id"].as_u64().unwrap() + 100);
        for v in f["vertices"].as_array_mut().unwrap() {
            *v = json!(v.as_u64().unwrap() + 100);
        }
    }
    let mut combined = serde_json::to_value(&outer).unwrap();
    combined["vertices"]
        .as_array_mut()
        .unwrap()
        .extend(data["vertices"].as_array().unwrap().clone());
    combined["faces"]
        .as_array_mut()
        .unwrap()
        .extend(data["faces"].as_array().unwrap().clone());
    combined["next_component_id"] = json!(200);
    outer = serde_json::from_value(combined).unwrap();
    outer.validate().unwrap();
    let before = outer.clone();
    assert!(outer
        .fill_holes(&top(&outer), false, None)
        .unwrap_err()
        .to_string()
        .contains("nested"));
    assert_eq!(outer, before);
}

#[test]
fn triangulation_matches_render_diagonals_and_preserves_uv_normals_materials() {
    let mut mesh = Mesh::cube("Triangulate", 2.0).unwrap();
    mesh.project_uv0_box(1.0).unwrap();
    mesh.weighted_normals().unwrap();
    mesh.faces[1].material_slot = Some(2);
    let before = mesh.clone();
    let change = mesh.triangulate_faces(&[Id(10), Id(9)]).unwrap();
    assert_eq!(change.removed_faces, vec![Id(9), Id(10)]);
    assert_eq!(change.created_faces.len(), 4);
    assert_eq!(mesh.validate().unwrap().boundary_edges, 0);
    for (old, children) in change.face_remap {
        for (i, id) in children.into_iter().enumerate() {
            let indices = [0, i + 1, i + 2];
            let face = mesh.face(id).unwrap();
            assert_eq!(
                face.vertices,
                indices.map(|i| before.face(old).unwrap().vertices[i])
            );
            assert_eq!(face.material_slot, before.face(old).unwrap().material_slot);
            assert_eq!(mesh.uv0[&id], indices.map(|i| before.uv0[&old][i]));
            assert_eq!(
                mesh.corner_normals[&id],
                indices.map(|i| before.corner_normals[&old][i])
            );
        }
    }
    let current = mesh.clone();
    for ids in [vec![], vec![Id(11), Id(11)], vec![Id(11), Id(999)]] {
        assert!(mesh.triangulate_faces(&ids).is_err());
        assert_eq!(mesh, current);
    }
    let existing = mesh
        .faces
        .iter()
        .find(|f| f.vertices.len() == 3)
        .unwrap()
        .id;
    assert!(mesh
        .triangulate_faces(&[existing])
        .unwrap()
        .created_faces
        .is_empty());
    assert_eq!(mesh, current);
}

#[test]
fn commands_preserve_dry_run_history_named_sets_save_and_journal_replay() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Cap test".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::DeleteFaces {
            object_id: ObjectId(1),
            face_ids: vec![Id(10)],
        })
        .unwrap();
    let command = Command::FillHoles {
        object_id: ObjectId(1),
        edges: boundary(&scene.object(ObjectId(1)).unwrap().mesh),
        triangulate: false,
        material_slot: None,
    };
    let before = scene.summary().unwrap();
    let dry = scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![command.clone()],
            true,
        )
        .unwrap();
    assert_eq!(scene.summary().unwrap(), before);
    let actual = scene.execute(command).unwrap();
    assert_eq!(
        serde_json::to_value(&dry.results[0]).unwrap(),
        serde_json::to_value(&actual.results[0]).unwrap()
    );
    let CommandResult::TopologyChanged { change, .. } = actual.results.into_iter().next().unwrap()
    else {
        panic!()
    };
    scene
        .execute(Command::SaveSelectionSet { name: "cap".into() })
        .unwrap();
    let filled = scene.digest().unwrap();
    scene
        .execute(Command::TriangulateFaces {
            object_id: ObjectId(1),
            face_ids: change.created_faces,
        })
        .unwrap();
    assert!(scene.selection_sets().is_empty());
    let triangles = scene.digest().unwrap();
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), filled);
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), triangles);
    let log: CommandLogFile = scene.command_log_file().unwrap();
    assert_eq!(log.replay().unwrap().digest().unwrap(), triangles);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("caps.ezee");
    scene.save(&path).unwrap();
    assert_eq!(Scene::open(path).unwrap().digest().unwrap(), triangles);
}

#[test]
fn shape_keys_material_slots_failed_batches_and_render_only_modifiers_guard_topology() {
    let object_id = ObjectId(1);
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Guard".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::DeleteFaces {
            object_id,
            face_ids: vec![Id(10)],
        })
        .unwrap();
    let fill = Command::FillHoles {
        object_id,
        edges: boundary(&scene.object(object_id).unwrap().mesh),
        triangulate: false,
        material_slot: Some(0),
    };
    let before = scene.summary().unwrap();
    assert!(scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![
                Command::Rename {
                    object_id,
                    name: "Rolled back".into()
                },
                fill.clone()
            ],
            false
        )
        .is_err());
    assert_eq!(scene.summary().unwrap(), before);
    scene
        .execute(Command::AddShapeKey {
            object_id,
            name: "Basis guard".into(),
        })
        .unwrap();
    let before = scene.summary().unwrap();
    let mut fill = fill;
    if let Command::FillHoles { material_slot, .. } = &mut fill {
        *material_slot = None;
    }
    for command in [
        fill,
        Command::TriangulateFaces {
            object_id,
            face_ids: vec![Id(9)],
        },
    ] {
        assert!(scene
            .execute(command)
            .unwrap_err()
            .to_string()
            .contains("shape keys"));
        assert_eq!(scene.summary().unwrap(), before);
    }
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Render modifier".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::AddBevel {
            object_id,
            name: "Rounded".into(),
            width: 0.1,
            segments: 2,
            profile: 0.5,
            edge_mask: vec![],
            vertex_mask: vec![],
        })
        .unwrap();
    let mut modifier = scene.object(object_id).unwrap().modifiers[0].clone();
    if let ezee_core::Modifier::Bevel(bevel) = &mut modifier {
        bevel.show_viewport = false;
    }
    scene
        .execute(Command::SetModifier {
            object_id,
            modifier,
        })
        .unwrap();
    let before = scene.summary().unwrap();
    assert!(scene
        .execute(Command::TriangulateFaces {
            object_id,
            face_ids: vec![Id(10)]
        })
        .is_err());
    assert_eq!(scene.summary().unwrap(), before);
    let mut crossed = tube(&[[0., 0.], [2., 2.], [0., 2.], [2., 0.]]);
    let before = crossed.clone();
    assert!(crossed.fill_holes(&top(&crossed), false, None).is_err());
    assert_eq!(crossed, before);
}

#[test]
#[ignore = "manual release performance measurement: topology_edit_benchmark -- --ignored --nocapture"]
fn topology_edit_benchmark() {
    let points: Vec<_> = (0..1024)
        .map(|i| {
            let a = i as f32 * std::f32::consts::TAU / 1024.0;
            [a.cos() * 10.0, a.sin() * 10.0]
        })
        .collect();
    let mut mesh = tube(&points);
    let edges = top(&mesh);
    let started = std::time::Instant::now();
    let change = mesh.fill_holes(&edges, false, None).unwrap();
    let fill = started.elapsed();
    let started = std::time::Instant::now();
    let triangles = mesh.triangulate_faces(&change.created_faces).unwrap();
    let triangulate = started.elapsed();
    assert_eq!(triangles.created_faces.len(), 1022);
    println!("1024-edge cap on a 2048-vertex / 1024-wall mesh: fill={fill:?}; triangulate={triangulate:?}");
}
