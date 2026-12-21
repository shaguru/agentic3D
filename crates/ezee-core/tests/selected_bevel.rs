use ezee_core::{
    Command, CommandResult, ComponentId as Id, EdgeRef, Mesh, Modifier, ObjectId, Scene,
    TopologyChange,
};
use glam::{Vec2, Vec3};

fn check_closed_outward(mesh: &Mesh) {
    let stats = mesh.validate().unwrap();
    assert_eq!(stats.boundary_edges, 0);
    assert_eq!(
        stats.vertices as isize - stats.edges as isize + stats.faces as isize,
        2
    );
    for face in &mesh.faces {
        let center =
            mesh.positions(face).unwrap().iter().sum::<Vec3>() / face.vertices.len() as f32;
        assert!(mesh.normal(face).unwrap().dot(center) > 0.0);
    }
}

fn cube_with_uv_seams() -> Mesh {
    let mut mesh = Mesh::cube("UV seams", 2.0).unwrap();
    mesh.project_uv0_box(1.0).unwrap();
    for (id, corners) in &mut mesh.uv0 {
        for uv in corners {
            uv[0] = uv[0] * 2.0 + id.0 as f32;
            uv[1] = uv[1] * 3.0 - id.0 as f32;
        }
    }
    mesh
}

// Each original cube face has an independent affine UV island. Verify the
// final descendants against that original map, even after multiple cuts.
fn check_cube_uv_lineage(source: &Mesh, mesh: &Mesh, change: &TopologyChange) {
    for face in &source.faces {
        let descendants = change
            .face_remap
            .get(&face.id)
            .cloned()
            .unwrap_or_else(|| vec![face.id]);
        let positions = source.positions(face).unwrap();
        let a = positions[1] - positions[0];
        let b = positions[3] - positions[0];
        let uv = &source.uv0[&face.id];
        let uv0 = Vec2::from(uv[0]);
        let du = Vec2::from(uv[1]) - uv0;
        let dv = Vec2::from(uv[3]) - uv0;
        for id in descendants {
            let child = mesh.face(id).unwrap();
            for (point, uv) in mesh.positions(child).unwrap().iter().zip(&mesh.uv0[&id]) {
                let d = *point - positions[0];
                let expected = uv0
                    + du * (d.dot(a) / a.length_squared())
                    + dv * (d.dot(b) / b.length_squared());
                assert!(
                    expected.distance(Vec2::from(*uv)) < 1e-4,
                    "source face {} descendant {}",
                    face.id.0,
                    id.0
                );
            }
        }
    }
}

#[test]
fn connected_edge_pairs_loops_and_complete_corner_miters_are_closed_and_order_independent() {
    let source = Mesh::cube("Connected", 2.0).unwrap();
    let inventory: Vec<_> = source
        .edges()
        .unwrap()
        .into_iter()
        .map(|edge| edge.edge)
        .collect();
    let mut fixtures: Vec<Vec<_>> = Vec::new();
    for (index, edge) in inventory.iter().enumerate() {
        for next in &inventory[index + 1..] {
            fixtures.push(vec![*edge, *next]);
        }
    }
    fixtures.push(vec![
        EdgeRef::new(Id(1), Id(2)).unwrap(),
        EdgeRef::new(Id(2), Id(3)).unwrap(),
        EdgeRef::new(Id(3), Id(4)).unwrap(),
        EdgeRef::new(Id(4), Id(1)).unwrap(),
    ]);
    for vertex in 1..=8 {
        fixtures.push(
            inventory
                .iter()
                .filter(|edge| edge.from == Id(vertex) || edge.to == Id(vertex))
                .copied()
                .collect(),
        );
    }
    fixtures.push(inventory);
    for edges in fixtures {
        let mut first = source.clone();
        first.project_uv0_box(1.0).unwrap();
        let mut second = first.clone();
        let change = first
            .bevel_edges(&edges, 0.2, 1, 0.5)
            .unwrap_or_else(|error| panic!("{edges:?}: {error}"));
        let reversed: Vec<_> = edges
            .iter()
            .rev()
            .map(|edge| EdgeRef {
                from: edge.to,
                to: edge.from,
            })
            .collect();
        let reversed_change = second.bevel_edges(&reversed, 0.2, 1, 0.5).unwrap();
        assert_eq!(first, second);
        assert_eq!(
            serde_json::to_value(&change).unwrap(),
            serde_json::to_value(&reversed_change).unwrap()
        );
        check_closed_outward(&first);
        assert_eq!(first.uv0.len(), first.faces.len());
        for id in &change.selected_faces {
            first.face(*id).unwrap();
        }
        for descendants in change.face_remap.values() {
            for id in descendants {
                first.face(*id).unwrap();
            }
        }
    }
}

#[test]
fn selecting_every_cube_edge_matches_the_all_edge_chamfer_geometry() {
    let mut mesh = Mesh::cube("All edges", 2.0).unwrap();
    let evaluated = mesh.bevel_all_edges(0.2, 1, 0.5).unwrap();
    let edges: Vec<_> = mesh
        .edges()
        .unwrap()
        .into_iter()
        .map(|entry| entry.edge)
        .collect();
    mesh.bevel_edges(&edges, 0.2, 1, 0.5).unwrap();
    let stats = mesh.validate().unwrap();
    assert_eq!((stats.vertices, stats.edges, stats.faces), (24, 48, 26));
    for vertex in &mesh.vertices {
        assert!(evaluated
            .vertices
            .iter()
            .any(|other| Vec3::from(vertex.position).distance(Vec3::from(other.position)) < 1e-5));
    }
    check_closed_outward(&mesh);
}

#[test]
fn all_cube_vertex_selection_combinations_preserve_closed_geometry_and_distance_width() {
    for mask in 1..256_u16 {
        let mut mesh = cube_with_uv_seams();
        let source = mesh.clone();
        let targets: Vec<_> = (1..=8)
            .filter(|id| mask & (1 << (id - 1)) != 0)
            .map(Id)
            .collect();
        let change = mesh
            .bevel_vertices(&targets, 0.2, 1, 0.5)
            .unwrap_or_else(|error| panic!("mask {mask}: {error}"));
        check_closed_outward(&mesh);
        assert_eq!(mesh.vertices.len(), 8 + 2 * targets.len());
        assert_eq!(mesh.faces.len(), 6 + targets.len());
        assert_eq!(change.removed_vertices, targets);
        assert_eq!(change.created_vertices.len(), 3 * targets.len());
        assert_eq!(change.selected_faces.len(), targets.len());
        assert_eq!(mesh.uv0.len(), mesh.faces.len());
        check_cube_uv_lineage(&source, &mesh, &change);
        for cap in &change.selected_faces {
            let points = mesh.positions(mesh.face(*cap).unwrap()).unwrap();
            assert!(targets.iter().any(|id| {
                let origin = Vec3::from(source.vertex(*id).unwrap().position);
                points
                    .iter()
                    .all(|point| (point.distance(origin) - 0.2).abs() < 1e-5)
            }));
        }
    }
}

#[test]
fn every_cube_edge_selection_preserves_topology_and_original_uv_seams() {
    let source = cube_with_uv_seams();
    let inventory: Vec<_> = source
        .edges()
        .unwrap()
        .into_iter()
        .map(|entry| entry.edge)
        .collect();
    for mask in 1..(1_u16 << inventory.len()) {
        let edges: Vec<_> = inventory
            .iter()
            .enumerate()
            .filter(|(index, _)| mask & (1 << index) != 0)
            .map(|(_, edge)| *edge)
            .collect();
        let mut mesh = source.clone();
        let change = mesh
            .bevel_edges(&edges, 0.2, 1, 0.5)
            .unwrap_or_else(|error| panic!("edge mask {mask}: {error}"));
        check_closed_outward(&mesh);
        assert_eq!(mesh.uv0.len(), mesh.faces.len());
        check_cube_uv_lineage(&source, &mesh, &change);
        assert_eq!(
            change.removed_vertices.len(),
            source
                .vertices
                .iter()
                .filter(|vertex| edges
                    .iter()
                    .any(|edge| edge.from == vertex.id || edge.to == vertex.id))
                .count()
        );
        assert!(change
            .selected_faces
            .iter()
            .all(|id| mesh.face(*id).is_ok()));
    }
}

#[test]
fn selected_bevel_does_not_clip_or_reject_disconnected_distant_geometry() {
    let mut fixture = serde_json::to_value(cube_with_uv_seams()).unwrap();
    let mut distant = fixture.clone();
    for vertex in distant["vertices"].as_array_mut().unwrap() {
        vertex["id"] = (vertex["id"].as_u64().unwrap() + 100).into();
        vertex["position"][1] = (vertex["position"][1].as_f64().unwrap() - 4.0).into();
    }
    for face in distant["faces"].as_array_mut().unwrap() {
        face["id"] = (face["id"].as_u64().unwrap() + 100).into();
        for id in face["vertices"].as_array_mut().unwrap() {
            *id = (id.as_u64().unwrap() + 100).into();
        }
    }
    fixture["vertices"]
        .as_array_mut()
        .unwrap()
        .extend(distant["vertices"].as_array().unwrap().iter().cloned());
    fixture["faces"]
        .as_array_mut()
        .unwrap()
        .extend(distant["faces"].as_array().unwrap().iter().cloned());
    fixture["next_component_id"] = 115.into();
    let source: Mesh = serde_json::from_value(fixture).unwrap();
    for vertex_mode in [false, true] {
        let mut mesh = source.clone();
        if vertex_mode {
            mesh.bevel_vertices(&[Id(1), Id(2)], 0.2, 1, 0.5).unwrap();
        } else {
            mesh.bevel_edges(
                &[
                    EdgeRef::new(Id(1), Id(2)).unwrap(),
                    EdgeRef::new(Id(2), Id(6)).unwrap(),
                ],
                0.2,
                1,
                0.5,
            )
            .unwrap();
        }
        assert_eq!(mesh.validate().unwrap().boundary_edges, 0);
        for vertex in source.vertices.iter().filter(|vertex| vertex.id.0 > 100) {
            assert_eq!(mesh.vertex(vertex.id).unwrap(), vertex);
        }
        for face in source.faces.iter().filter(|face| face.id.0 > 100) {
            assert_eq!(mesh.face(face.id).unwrap(), face);
        }
    }
}

#[test]
fn concave_corners_coplanar_edges_and_allocator_exhaustion_reject_atomically() {
    let mut mesh = Mesh::cube("Concave", 2.0).unwrap();
    let inset = mesh.inset_faces(&[Id(10)], 0.2).unwrap();
    let root = mesh.face(inset.selected_faces[0]).unwrap().vertices[0];
    mesh.extrude_faces(&inset.selected_faces, 0.6).unwrap();
    let source = mesh.clone();
    assert!(mesh.bevel_vertices(&[root], 0.05, 1, 0.5).is_err());
    assert_eq!(mesh, source);
    let mut mesh = Mesh::cube("Coplanar", 2.0).unwrap();
    let cut = mesh
        .loop_cut(EdgeRef::new(Id(1), Id(2)).unwrap(), 0.5)
        .unwrap();
    let source = mesh.clone();
    assert!(mesh
        .bevel_edges(&[cut.selected_edges[0]], 0.05, 1, 0.5)
        .is_err());
    assert_eq!(mesh, source);
    let mut exhausted = serde_json::to_value(Mesh::cube("Exhausted", 2.0).unwrap()).unwrap();
    exhausted["next_component_id"] = u64::MAX.into();
    for vertex_mode in [false, true] {
        let mut mesh: Mesh = serde_json::from_value(exhausted.clone()).unwrap();
        let source = mesh.clone();
        let result = if vertex_mode {
            mesh.bevel_vertices(&[Id(1)], 0.2, 1, 0.5)
        } else {
            mesh.bevel_edges(&[EdgeRef::new(Id(1), Id(2)).unwrap()], 0.2, 1, 0.5)
        };
        assert!(result.is_err());
        assert_eq!(mesh, source);
    }
}

#[test]
fn vertex_bevel_handles_higher_valence_nonplanar_caps_with_explicit_triangles() {
    let mut mesh: Mesh = serde_json::from_value(serde_json::json!({
        "name":"Skew pyramid","next_component_id":11,
        "vertices":[{"id":1,"position":[0.2,0.4,1.5]},
            {"id":2,"position":[-1,-1,0]},{"id":3,"position":[1,-1,0]},
            {"id":4,"position":[1,1,0]},{"id":5,"position":[-1,1,0]}],
        "faces":[{"id":6,"vertices":[2,5,4,3]}, {"id":7,"vertices":[2,3,1]},
            {"id":8,"vertices":[3,4,1]},{"id":9,"vertices":[4,5,1]},{"id":10,"vertices":[5,2,1]}]
    }))
    .unwrap();
    mesh.project_uv0_box(1.0).unwrap();
    let change = mesh.bevel_vertices(&[Id(1)], 0.2, 1, 0.5).unwrap();
    assert_eq!(mesh.validate().unwrap().boundary_edges, 0);
    assert_eq!(change.selected_faces.len(), 4);
    assert!(change
        .selected_faces
        .iter()
        .all(|id| mesh.face(*id).unwrap().vertices.len() == 3));
    assert_eq!(mesh.uv0.len(), mesh.faces.len());
}

#[test]
fn invalid_vertex_selections_widths_and_overlaps_leave_geometry_and_ids_unchanged() {
    let mut mesh = Mesh::cube("Invalid", 2.0).unwrap();
    let source = mesh.clone();
    for (ids, width, segments, profile) in [
        (vec![], 0.2, 1, 0.5),
        (vec![Id(1), Id(1)], 0.2, 1, 0.5),
        (vec![Id(999)], 0.2, 1, 0.5),
        (vec![Id(1)], f32::NAN, 1, 0.5),
        (vec![Id(1)], 0.0, 1, 0.5),
        (vec![Id(1)], 2.0, 1, 0.5),
        (vec![Id(1), Id(2)], 1.0, 1, 0.5),
        (vec![Id(1)], 0.2, 2, 0.5),
        (vec![Id(1)], 0.2, 1, 0.3),
        (vec![Id(1)], 0.2, 1, f32::INFINITY),
    ] {
        assert!(mesh.bevel_vertices(&ids, width, segments, profile).is_err());
        assert_eq!(mesh, source);
    }
    mesh.delete_faces(&[Id(10)]).unwrap();
    let source = mesh.clone();
    assert!(mesh.bevel_vertices(&[Id(1)], 0.2, 1, 0.5).is_err());
    assert_eq!(mesh, source);
}

#[test]
fn vertex_bevel_commands_preserve_dry_run_undo_save_and_shape_key_guards() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Corners".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::SelectVertices {
            object_id: ObjectId(1),
            vertex_ids: vec![Id(1), Id(2)],
        })
        .unwrap();
    let command = Command::BevelVertices {
        object_id: ObjectId(1),
        vertex_ids: vec![Id(1), Id(2)],
        width: 0.2,
        segments: 1,
        profile: 0.5,
    };
    let before = serde_json::to_value(&scene).unwrap();
    let original_digest = scene.digest().unwrap();
    let preview = scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![command.clone()],
            true,
        )
        .unwrap();
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    let result = scene.execute(command.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(&preview.results).unwrap(),
        serde_json::to_value(&result.results).unwrap()
    );
    let CommandResult::TopologyChanged { change, .. } = &result.results[0] else {
        panic!()
    };
    assert_eq!(scene.selection().faces, change.selected_faces);
    assert!(scene.selection().vertices.is_empty());
    let edited_digest = scene.digest().unwrap();
    let before = serde_json::to_value(&scene).unwrap();
    assert!(scene.execute(command.clone()).is_err());
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), original_digest);
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), edited_digest);
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("corners.ezee");
    scene.save(&path).unwrap();
    assert_eq!(Scene::open(&path).unwrap().digest().unwrap(), edited_digest);
    scene.undo().unwrap();
    scene
        .execute(Command::AddShapeKey {
            object_id: ObjectId(1),
            name: "Shape".into(),
        })
        .unwrap();
    let before = serde_json::to_value(&scene).unwrap();
    assert!(scene.execute(command.clone()).is_err());
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    scene.undo().unwrap();
    scene
        .execute(Command::AddBevel {
            object_id: ObjectId(1),
            name: "Render only".into(),
            width: 0.4,
            segments: 1,
            profile: 0.5,
            edge_mask: vec![],
            vertex_mask: vec![],
        })
        .unwrap();
    let mut modifier = scene.object(ObjectId(1)).unwrap().modifiers[0].clone();
    let Modifier::Bevel(settings) = &mut modifier else {
        panic!("expected bevel")
    };
    settings.show_viewport = false;
    scene
        .execute(Command::SetModifier {
            object_id: ObjectId(1),
            modifier,
        })
        .unwrap();
    let before = serde_json::to_value(&scene).unwrap();
    let error = scene.execute(command).unwrap_err();
    assert_eq!(error.info().code, "modifier_evaluation_failed");
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
}
