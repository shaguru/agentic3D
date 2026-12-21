use ezee_core::{
    Command, CommandResult, ComponentId as Id, EdgeRef, EzeeError, Mesh, ObjectId, Scene,
    ShapeKeyVertex,
};
use serde_json::json;
use std::collections::BTreeSet;

fn edge(a: u64, b: u64) -> EdgeRef {
    EdgeRef::new(Id(a), Id(b)).unwrap()
}
fn grid() -> Mesh {
    Mesh::plane("Dissolve grid", 4.0, 2.0, 2, 1).unwrap()
}
fn internal(mesh: &Mesh) -> Vec<EdgeRef> {
    mesh.edges()
        .unwrap()
        .into_iter()
        .filter(|e| e.faces.len() == 2)
        .map(|e| e.edge)
        .collect()
}
fn make_scene() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreatePlane {
            name: "Dissolve".into(),
            width: 4.0,
            length: 2.0,
            segments_x: 2,
            segments_y: 1,
        })
        .unwrap();
    scene
}
fn cmd() -> Command {
    Command::DissolveEdges {
        object_id: ObjectId(1),
        edges: vec![edge(2, 5)],
    }
}

#[test]
fn interior_divisions_dissolve_with_boundary_ids_attributes_and_orientation() {
    let mut source = grid();
    source.weighted_normals().unwrap();
    let mut mesh = source.clone();
    let change = mesh.dissolve_edges(&[edge(2, 5)]).unwrap();
    assert_eq!(mesh.vertices, source.vertices);
    assert_eq!(mesh.faces.len(), 4);
    assert!(mesh.faces.iter().all(|f| f.vertices.len() == 3));
    assert_eq!(mesh.validate().unwrap().boundary_edges, 6);
    assert_eq!(change.removed_edges, vec![edge(2, 5)]);
    assert_eq!(change.removed_faces, vec![Id(7), Id(8)]);
    assert_eq!(change.created_faces, change.selected_faces);
    assert_eq!(change.face_remap[&Id(7)], change.created_faces);
    assert_eq!(change.face_remap[&Id(8)], change.created_faces);
    for face in &mesh.faces {
        assert!(mesh.normal(face).unwrap().z > 0.99);
        for (i, id) in face.vertices.iter().enumerate() {
            let (f, k) = source
                .faces
                .iter()
                .find_map(|f| f.vertices.iter().position(|v| v == id).map(|k| (f, k)))
                .unwrap();
            assert_eq!(mesh.uv0[&face.id][i], source.uv0[&f.id][k]);
            assert_eq!(
                mesh.corner_normals[&face.id][i],
                source.corner_normals[&f.id][k]
            );
        }
    }
    let mut reversed = source;
    reversed
        .dissolve_edges(&[EdgeRef {
            from: Id(5),
            to: Id(2),
        }])
        .unwrap();
    assert_eq!(reversed, mesh);
    let change = mesh.dissolve_vertices(&[Id(5), Id(2)]).unwrap();
    assert_eq!(change.removed_vertices, vec![Id(2), Id(5)]);
    assert_eq!(mesh.vertices.len(), 4);
    assert_eq!(mesh.validate().unwrap().triangles, 2);
}

#[test]
fn triangles_merge_to_ngon_and_interior_fans_remove_only_unused_vertices() {
    let mut quad = Mesh::plane("Quad", 2.0, 2.0, 1, 1).unwrap();
    let face = quad.faces[0].id;
    quad.triangulate_faces(&[face]).unwrap();
    let diagonal = internal(&quad)[0];
    let change = quad.dissolve_edges(&[diagonal]).unwrap();
    assert_eq!(quad.faces.len(), 1);
    assert_eq!(quad.faces[0].vertices.len(), 4);
    assert_eq!(change.selected_faces, change.created_faces);
    let mut fan = Mesh::plane("Fan", 4.0, 4.0, 2, 2).unwrap();
    let original = fan.clone();
    let all = internal(&fan);
    let change = fan.dissolve_edges(&all).unwrap();
    assert_eq!(change.removed_vertices, vec![Id(5)]);
    assert!(fan.vertex(Id(5)).is_err());
    assert_eq!(fan.vertices.len(), 8);
    assert_eq!(fan.validate().unwrap().boundary_edges, 8);
    assert!(all
        .iter()
        .all(|edge| !fan.edges().unwrap().iter().any(|entry| entry.edge == *edge)));
    let mut vertex = original;
    vertex.dissolve_vertices(&[Id(5)]).unwrap();
    assert_eq!(vertex.vertices.len(), 8);
    assert_eq!(vertex.validate().unwrap().boundary_edges, 8);
}

#[test]
fn invalid_targets_materials_and_attribute_seams_rollback_without_allocation() {
    let source = grid();
    for edges in [
        vec![],
        vec![edge(1, 2)],
        vec![edge(2, 5), edge(5, 2)],
        vec![edge(2, 999)],
    ] {
        let mut mesh = source.clone();
        assert!(mesh.dissolve_edges(&edges).is_err());
        assert_eq!(mesh, source);
    }
    for ids in [
        vec![],
        vec![Id(2), Id(2)],
        vec![Id(999)],
        vec![Id(1), Id(2), Id(3), Id(4), Id(5), Id(6)],
    ] {
        let mut mesh = source.clone();
        assert!(mesh.dissolve_vertices(&ids).is_err());
        assert_eq!(mesh, source);
    }
    for kind in 0..4 {
        let mut mesh = source.clone();
        match kind {
            0 => mesh.faces[0].material_slot = Some(0),
            1 => mesh.uv0.get_mut(&Id(7)).unwrap()[1][0] += 0.1,
            2 => {
                mesh.uv0.remove(&Id(7));
            }
            _ => {
                mesh.weighted_normals().unwrap();
                mesh.corner_normals.get_mut(&Id(7)).unwrap()[1] = [1.0, 0.0, 0.0];
            }
        }
        let before = mesh.clone();
        let expected = match kind {
            0 => "material",
            3 => "corner-normal",
            _ => "UV",
        };
        assert!(mesh
            .dissolve_edges(&[edge(2, 5)])
            .unwrap_err()
            .to_string()
            .contains(expected));
        assert_eq!(mesh, before);
    }
    let mut value = serde_json::to_value(&source).unwrap();
    value["next_component_id"] = json!(u64::MAX);
    let mut exhausted: Mesh = serde_json::from_value(value).unwrap();
    let before = exhausted.clone();
    assert!(
        matches!(exhausted.dissolve_edges(&[edge(2,5)]),Err(EzeeError::InvalidMesh(message)) if message.contains("space exhausted"))
    );
    assert_eq!(exhausted, before);
}

#[test]
fn nonplanar_holes_and_unselected_internal_divisions_reject_atomically() {
    let mut cube = Mesh::cube("Fold", 2.0).unwrap();
    let before = cube.clone();
    assert!(cube
        .dissolve_edges(&[edge(1, 2)])
        .unwrap_err()
        .to_string()
        .contains("planar"));
    assert_eq!(cube, before);
    let mut grid = Mesh::plane("Cycle", 4.0, 4.0, 2, 2).unwrap();
    let mut targets = internal(&grid);
    targets.pop();
    let before = grid.clone();
    assert!(grid
        .dissolve_edges(&targets)
        .unwrap_err()
        .to_string()
        .contains("unselected internal"));
    assert_eq!(grid, before);
    let mut ring = Mesh::plane("Hole", 6.0, 6.0, 3, 3).unwrap();
    let center = ring.faces[4].id;
    ring.delete_faces(&[center]).unwrap();
    let targets = internal(&ring);
    let before = ring.clone();
    assert!(ring
        .dissolve_edges(&targets)
        .unwrap_err()
        .to_string()
        .contains("holes"));
    assert_eq!(ring, before);
}

#[test]
fn concave_region_triangulates_and_boundary_resource_limit_rolls_back() {
    let mut l_shape = Mesh::plane("Concave", 3.0, 3.0, 3, 3).unwrap();
    let chosen = [Id(17), Id(18), Id(20)];
    let selected: BTreeSet<_> = chosen.into_iter().collect();
    let edges: Vec<_> = l_shape
        .edges()
        .unwrap()
        .into_iter()
        .filter(|entry| {
            entry.faces.len() == 2 && entry.faces.iter().all(|id| selected.contains(id))
        })
        .map(|entry| entry.edge)
        .collect();
    let before = l_shape.clone();
    let change = l_shape.dissolve_edges(&edges).unwrap();
    assert!(change.created_faces.len() >= 3);
    assert!(l_shape.validate().is_ok());
    assert!(edges.iter().all(|edge| !l_shape
        .edges()
        .unwrap()
        .iter()
        .any(|entry| entry.edge == *edge)));
    assert!(l_shape
        .vertices
        .iter()
        .all(|vertex| before.vertex(vertex.id).is_ok()));
    let area = |mesh: &Mesh, faces: &BTreeSet<Id>| {
        mesh.triangles()
            .unwrap()
            .into_iter()
            .filter(|tri| faces.contains(&tri.face))
            .map(|tri| {
                let p = tri.positions.map(glam::Vec3::from);
                (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5
            })
            .sum::<f32>()
    };
    let output: BTreeSet<_> = change.created_faces.iter().copied().collect();
    assert!((area(&before, &selected) - area(&l_shape, &output)).abs() < 1e-6);
    assert!((area(&l_shape, &output) - 3.0).abs() < 1e-6);
    for face in before
        .faces
        .iter()
        .filter(|face| !selected.contains(&face.id))
    {
        assert_eq!(l_shape.face(face.id).unwrap(), face);
        assert_eq!(l_shape.uv0[&face.id], before.uv0[&face.id]);
    }

    let side = 129usize;
    let mut vertices = vec![
        json!({"id": 1, "position": [0.0, -1.0, 0.0]}),
        json!({"id": 2, "position": [0.0, 1.0, 0.0]}),
    ];
    let mut left = Vec::new();
    let mut right = Vec::new();
    for index in 1..=side {
        let t = index as f32 / (side + 1) as f32;
        let angle = std::f32::consts::FRAC_PI_2 + t * std::f32::consts::PI;
        let id = vertices.len() + 1;
        vertices.push(json!({"id": id, "position": [angle.cos(), angle.sin(), 0.0]}));
        left.push(id);
    }
    for index in 1..=side {
        let t = index as f32 / (side + 1) as f32;
        let angle = -std::f32::consts::FRAC_PI_2 + t * std::f32::consts::PI;
        let id = vertices.len() + 1;
        vertices.push(json!({"id": id, "position": [angle.cos(), angle.sin(), 0.0]}));
        right.push(id);
    }
    let face_a = std::iter::once(1)
        .chain(std::iter::once(2))
        .chain(left.iter().copied())
        .collect::<Vec<_>>();
    let face_b = std::iter::once(2)
        .chain(std::iter::once(1))
        .chain(right.iter().copied())
        .collect::<Vec<_>>();
    let count = vertices.len();
    let huge: Mesh = serde_json::from_value(json!({
        "name": "Large",
        "vertices": vertices,
        "faces": [{"id": count + 1, "vertices": face_a}, {"id": count + 2, "vertices": face_b}],
        "next_component_id": count + 3
    }))
    .unwrap();
    let mut huge = huge;
    let edge = EdgeRef::new(Id(1), Id(2)).unwrap();
    let before = huge.clone();
    let error = huge.dissolve_edges(&[edge]).unwrap_err();
    assert!(error
        .to_string()
        .contains("3–256 retained boundary vertices"));
    assert_eq!(huge, before);
    assert!(huge
        .dissolve_vertices(&[Id(1)])
        .unwrap_err()
        .to_string()
        .contains("3–256 retained boundary vertices"));
    assert_eq!(huge, before);
}

#[test]
fn named_sets_and_modifier_state_are_atomic_across_dissolve_failure() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Guard".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::AddWeightedNormal {
            object_id: ObjectId(1),
            name: "Normals".into(),
            strength: 1.0,
        })
        .unwrap();
    scene
        .execute(Command::SelectEdges {
            object_id: ObjectId(1),
            edges: vec![edge(1, 2)],
        })
        .unwrap();
    scene
        .execute(Command::SaveSelectionSet {
            name: "edge".into(),
        })
        .unwrap();
    let before = serde_json::to_value(&scene).unwrap();
    assert!(scene
        .execute(Command::DissolveEdges {
            object_id: ObjectId(1),
            edges: vec![edge(1, 2)]
        })
        .is_err());
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    assert!(scene.selection_sets().contains_key("edge"));
    assert_eq!(scene.object(ObjectId(1)).unwrap().modifiers.len(), 1);

    let mut valid = make_scene();
    valid
        .execute(Command::SelectEdges {
            object_id: ObjectId(1),
            edges: vec![edge(2, 5)],
        })
        .unwrap();
    valid
        .execute(Command::SaveSelectionSet {
            name: "division".into(),
        })
        .unwrap();
    valid.execute(cmd()).unwrap();
    assert!(valid.selection_sets().is_empty());
    valid.undo().unwrap();
    assert_eq!(valid.selection_sets()["division"].edges, vec![edge(2, 5)]);
}

#[test]
fn viewport_and_render_modifier_failure_after_valid_dissolve_rolls_back_everything() {
    for render_only in [false, true] {
        let mut scene = make_scene();
        scene
            .execute(Command::AddArray {
                object_id: ObjectId(1),
                name: "Near exhausted evaluated IDs".into(),
                count: 2,
                offset: [5.0, 0.0, 0.0],
                object_offset: ezee_core::Transform::default(),
            })
            .unwrap();
        if render_only {
            let mut modifier = scene.object(ObjectId(1)).unwrap().modifiers[0].clone();
            let ezee_core::Modifier::Array(array) = &mut modifier else {
                panic!()
            };
            array.show_viewport = false;
            scene
                .execute(Command::SetModifier {
                    object_id: ObjectId(1),
                    modifier,
                })
                .unwrap();
        }
        scene
            .execute(Command::SelectEdges {
                object_id: ObjectId(1),
                edges: vec![edge(2, 5)],
            })
            .unwrap();
        scene
            .execute(Command::SaveSelectionSet {
                name: "division".into(),
            })
            .unwrap();
        let mut value = serde_json::to_value(&scene).unwrap();
        let watermark = u64::MAX - 10;
        value["contents"]["objects"]["1"]["mesh"]["next_component_id"] = json!(watermark);
        value["component_watermarks"]["1"] = json!(watermark);
        let mut scene: Scene = serde_json::from_value(value).unwrap();
        scene.validate().unwrap();
        let mut bare = scene.object(ObjectId(1)).unwrap().mesh.clone();
        bare.dissolve_edges(&[edge(2, 5)]).unwrap();
        let before = serde_json::to_value(&scene).unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let error = scene.execute(cmd()).unwrap_err();
        assert_eq!(error.info().code, "modifier_evaluation_failed");
        assert_eq!(serde_json::to_value(&scene).unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        assert!(scene.selection_sets().contains_key("division"));
    }
}

#[test]
fn unrelated_nonplanar_renderable_geometry_is_preserved() {
    let mut value = serde_json::to_value(grid()).unwrap();
    value["vertices"].as_array_mut().unwrap().extend([
        json!({"id":1001,"position":[10.0,0.0,0.0]}),
        json!({"id":1002,"position":[12.0,0.0,0.0]}),
        json!({"id":1003,"position":[12.0,2.0,1.0]}),
        json!({"id":1004,"position":[10.0,2.0,0.0]}),
    ]);
    value["faces"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":1005,"vertices":[1001,1002,1003,1004]}));
    value["next_component_id"] = json!(1006);
    let mut mesh: Mesh = serde_json::from_value(value).unwrap();
    mesh.validate_renderable().unwrap();
    assert!(mesh.validate().is_err());
    let unrelated_face = mesh.face(Id(1005)).unwrap().clone();
    let unrelated_positions = mesh
        .vertices
        .iter()
        .filter(|v| v.id.0 >= 1001)
        .cloned()
        .collect::<Vec<_>>();
    mesh.dissolve_edges(&[edge(2, 5)]).unwrap();
    assert_eq!(mesh.face(Id(1005)).unwrap(), &unrelated_face);
    assert!(unrelated_positions
        .iter()
        .all(|v| mesh.vertex(v.id).unwrap() == v));
    mesh.validate_renderable().unwrap();
    mesh.dissolve_vertices(&[Id(2), Id(5)]).unwrap();
    assert_eq!(mesh.face(Id(1005)).unwrap(), &unrelated_face);
}

#[test]
fn dry_run_history_preview_save_reopen_replay_and_branching_are_atomic() {
    let mut scene = make_scene();
    let before = serde_json::to_value(&scene).unwrap();
    let preview = scene.preview_commands(vec![cmd()]).unwrap();
    assert_eq!(preview.object(ObjectId(1)).unwrap().mesh.faces.len(), 4);
    let dry = scene
        .execute_batch(scene.project_id, scene.revision, vec![cmd()], true)
        .unwrap();
    assert!(dry.dry_run);
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    let execution = scene.execute(cmd()).unwrap();
    let CommandResult::TopologyChanged { change, .. } = &execution.results[0] else {
        panic!()
    };
    assert_eq!(scene.selection().faces, change.created_faces);
    assert!(scene.selection().vertices.is_empty() && scene.selection().edges.is_empty());
    let digest = scene.digest().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("dissolve.ezee");
    scene.save(&path).unwrap();
    assert_eq!(Scene::open(path).unwrap().digest().unwrap(), digest);
    assert_eq!(
        scene
            .command_log_file()
            .unwrap()
            .replay()
            .unwrap()
            .digest()
            .unwrap(),
        digest
    );
    let first = change.created_faces.clone();
    scene.undo().unwrap();
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), digest);
    scene.undo().unwrap();
    scene.execute(cmd()).unwrap();
    assert!(scene
        .object(ObjectId(1))
        .unwrap()
        .mesh
        .faces
        .iter()
        .all(|f| !first.contains(&f.id)));
}

#[test]
fn sparse_shape_targets_preserve_retained_values_and_reject_nonplanar_targets() {
    let mut scene = make_scene();
    scene
        .execute(Command::AddShapeKey {
            object_id: ObjectId(1),
            name: "Shift".into(),
        })
        .unwrap();
    let key = scene.object(ObjectId(1)).unwrap().shape_keys[0].id;
    let vertices = scene
        .object(ObjectId(1))
        .unwrap()
        .mesh
        .vertices
        .iter()
        .map(|v| ShapeKeyVertex {
            vertex_id: v.id,
            position: [v.position[0] + 1.0, v.position[1], v.position[2]],
        })
        .collect();
    scene
        .execute(Command::SetShapeKeyVertices {
            object_id: ObjectId(1),
            shape_key_id: key,
            vertices,
        })
        .unwrap();
    let targets = scene.object(ObjectId(1)).unwrap().shape_keys.clone();
    scene.execute(cmd()).unwrap();
    assert_eq!(scene.object(ObjectId(1)).unwrap().shape_keys, targets);
    scene
        .execute(Command::DissolveVertices {
            object_id: ObjectId(1),
            vertex_ids: vec![Id(2), Id(5)],
        })
        .unwrap();
    let retained: BTreeSet<_> = scene
        .object(ObjectId(1))
        .unwrap()
        .mesh
        .vertices
        .iter()
        .map(|v| v.id)
        .collect();
    assert!(scene.object(ObjectId(1)).unwrap().shape_keys[0]
        .vertices
        .iter()
        .all(|v| retained.contains(&v.vertex_id)));
    let mut scene = make_scene();
    scene
        .execute(Command::AddShapeKey {
            object_id: ObjectId(1),
            name: "Fold".into(),
        })
        .unwrap();
    let key = scene.object(ObjectId(1)).unwrap().shape_keys[0].id;
    scene
        .execute(Command::SetShapeKeyVertices {
            object_id: ObjectId(1),
            shape_key_id: key,
            vertices: vec![ShapeKeyVertex {
                vertex_id: Id(1),
                position: [-2.0, -1.0, 1.0],
            }],
        })
        .unwrap();
    let before = serde_json::to_value(&scene).unwrap();
    assert!(scene
        .execute(cmd())
        .unwrap_err()
        .to_string()
        .contains("shape key"));
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
}
