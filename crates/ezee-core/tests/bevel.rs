use ezee_core::{ComponentId, EdgeRef, Mesh};
use glam::Vec3;

#[test]
fn chamfered_cube_is_closed_outward_and_has_distance_width() {
    let source = Mesh::cube("cube", 2.).unwrap();
    let mesh = source.bevel_all_edges(0.2, 1, 0.5).unwrap();
    let stats = mesh.validate().unwrap();
    assert_eq!(
        (
            stats.vertices,
            stats.edges,
            stats.faces,
            stats.boundary_edges
        ),
        (24, 48, 26, 0)
    );
    for face in &mesh.faces {
        let points = mesh.positions(face).unwrap();
        let center = points.iter().copied().sum::<Vec3>() / points.len() as f32;
        assert!(mesh.normal(face).unwrap().dot(center) > 0.);
    }
    assert!(mesh
        .vertices
        .iter()
        .any(|v| v.position == [-0.8, -0.8, -1.]));
    assert_eq!(source.vertices.len(), 8);
}

#[test]
fn bevel_handles_an_extruded_inset_and_loop_cut_fixture() {
    let mut source = Mesh::cube("prop", 2.).unwrap();
    let inset = source.inset_faces(&[ComponentId(10)], 0.2).unwrap();
    source.extrude_faces(&inset.selected_faces, 0.65).unwrap();
    source
        .loop_cut(EdgeRef::new(ComponentId(1), ComponentId(5)).unwrap(), 0.6)
        .unwrap();
    let evaluated = source.bevel_all_edges(0.04, 1, 0.5).unwrap();
    let stats = evaluated.validate().unwrap();
    assert_eq!(stats.boundary_edges, 0);
    assert_eq!(
        stats.vertices as isize - stats.edges as isize + stats.faces as isize,
        2
    );
    assert!(stats.vertices > source.vertices.len());
}

#[test]
fn invalid_and_collapsed_settings_reject_without_changing_the_source() {
    let source = Mesh::cube("cube", 2.).unwrap();
    let before = source.clone();
    for width in [f32::NAN, f32::INFINITY, -0.1, 0., 1., 1.1, 2.] {
        assert!(source.bevel_all_edges(width, 1, 0.5).is_err());
        assert_eq!(source, before);
    }
    assert!(source.bevel_all_edges(0.1, 0, 0.5).is_err());
    assert!(source.bevel_all_edges(0.1, 17, 0.5).is_err());
    assert!(source.bevel_all_edges(0.1, 1, f32::NAN).is_err());
    assert!(source.bevel_all_edges(0.1, 1, 0.0).is_err());
    let mut open = source.clone();
    open.faces.remove(0);
    assert!(open.bevel_all_edges(0.1, 1, 0.5).is_err());
}

#[test]
fn distances_and_topology_hold_across_mesh_sizes() {
    for size in [0.05, 0.5, 2., 10., 100.] {
        for fraction in [0.01, 0.1, 0.25, 0.4] {
            let source = Mesh::cube("sweep", size).unwrap();
            let mesh = source.bevel_all_edges(size * fraction, 1, 0.5).unwrap();
            let stats = mesh.validate().unwrap();
            assert_eq!(
                (
                    stats.vertices,
                    stats.edges,
                    stats.faces,
                    stats.boundary_edges
                ),
                (24, 48, 26, 0)
            );
            assert!(mesh
                .vertices
                .iter()
                .any(|v| (v.position[0] - (-size / 2. + size * fraction)).abs()
                    < 1e-5 * size.max(1.)));
        }
    }
}
#[test]
fn one_selected_edge_produces_a_closed_local_chamfer_with_uv_lineage() {
    use ezee_core::{ComponentId as Id, EdgeRef};
    let mut mesh = ezee_core::Mesh::cube("Cube", 2.0).unwrap();
    mesh.project_uv0_box(1.0).unwrap();
    let source = mesh.clone();
    let change = mesh
        .bevel_edges(&[EdgeRef::new(Id(1), Id(2)).unwrap()], 0.2, 1, 0.5)
        .unwrap();
    let stats = mesh.validate().unwrap();
    assert_eq!(
        (
            stats.vertices,
            stats.edges,
            stats.faces,
            stats.boundary_edges
        ),
        (10, 15, 7, 0)
    );
    assert_eq!(change.removed_vertices, vec![Id(1), Id(2)]);
    assert_eq!(change.created_vertices.len(), 4);
    assert_eq!(change.selected_faces.len(), 1);
    assert_eq!(change.face_remap.len(), 4);
    for face in &mesh.faces {
        let center =
            mesh.positions(face).unwrap().iter().sum::<glam::Vec3>() / face.vertices.len() as f32;
        assert!(mesh.normal(face).unwrap().dot(center) > 0.0);
        assert!(mesh.uv0.contains_key(&face.id));
    }
    for id in [Id(10), Id(12)] {
        assert_eq!(mesh.face(id).unwrap(), source.face(id).unwrap());
        assert_eq!(mesh.uv0[&id], source.uv0[&id]);
    }
    for id in &change.created_vertices {
        let p = mesh.vertex(*id).unwrap().position;
        assert!((p[1] + p[2] + 1.8).abs() < 1e-5);
    }
}

#[test]
fn disjoint_edge_bevel_is_order_independent_and_atomic_on_overlapping_widths() {
    use ezee_core::{ComponentId as Id, EdgeRef, Mesh};
    let edges = [
        EdgeRef::new(Id(1), Id(2)).unwrap(),
        EdgeRef::new(Id(3), Id(4)).unwrap(),
    ];
    let mut first = Mesh::cube("Cube", 2.0).unwrap();
    first.project_uv0_box(1.0).unwrap();
    let source = first.clone();
    let mut second = first.clone();
    let change = first.bevel_edges(&edges, 0.2, 1, 0.5).unwrap();
    let reversed_change = second
        .bevel_edges(
            &[
                edges[1],
                EdgeRef {
                    from: Id(2),
                    to: Id(1),
                },
            ],
            0.2,
            1,
            0.5,
        )
        .unwrap();
    assert_eq!(first, second);
    assert_eq!(
        serde_json::to_value(&change).unwrap(),
        serde_json::to_value(&reversed_change).unwrap()
    );
    assert_eq!(first.validate().unwrap().boundary_edges, 0);
    assert_eq!(first.uv0.len(), first.faces.len());
    assert_eq!(change.selected_faces.len(), 2);
    for id in &change.selected_faces {
        first.face(*id).unwrap();
    }
    for (old, descendants) in &change.face_remap {
        source.face(*old).unwrap();
        assert_eq!(descendants.len(), 1);
        first.face(descendants[0]).unwrap();
        assert!(change.removed_faces.contains(old));
    }
    // Both cuts replace the bottom face. Its final survivor must retain the
    // original negative-Z projection [-x, y] through both interpolation steps.
    let bottom = first.face(change.face_remap[&Id(9)][0]).unwrap();
    for (vertex, uv) in bottom.vertices.iter().zip(&first.uv0[&bottom.id]) {
        let p = first.vertex(*vertex).unwrap().position;
        assert!((uv[0] + p[0]).abs() < 1e-5);
        assert!((uv[1] - p[1]).abs() < 1e-5);
    }
    let mut mesh = Mesh::cube("Cube", 2.0).unwrap();
    let original = mesh.clone();
    // The first cut succeeds; the second overlaps it and must roll both back.
    assert!(mesh.bevel_edges(&edges, 1.5, 1, 0.5).is_err());
    assert_eq!(mesh, original);
    for (case, (edges, width, segments, profile)) in [
        (vec![], 0.2, 1, 0.5),
        (vec![edges[0], edges[0]], 0.2, 1, 0.5),
        (vec![EdgeRef::new(Id(1), Id(7)).unwrap()], 0.2, 1, 0.5),
        (vec![edges[0]], 0.0, 1, 0.5),
        (vec![edges[0]], f32::NAN, 1, 0.5),
        (vec![edges[0]], 0.2, 17, 0.5),
        (vec![edges[0]], 0.2, 1, 1.0),
    ]
    .into_iter()
    .enumerate()
    {
        assert!(
            mesh.bevel_edges(&edges, width, segments, profile).is_err(),
            "case {case}"
        );
        assert_eq!(mesh, original);
    }
    mesh.delete_faces(&[Id(10)]).unwrap();
    let opened = mesh.clone();
    assert!(mesh.bevel_edges(&[edges[0]], 0.2, 1, 0.5).is_err());
    assert_eq!(mesh, opened);
}

#[test]
fn selected_edge_bevel_handles_triangles_and_a_four_face_corner() {
    use ezee_core::{ComponentId as Id, EdgeRef, Mesh};
    let mut mesh: Mesh = serde_json::from_value(serde_json::json!({
        "name":"Pyramid","next_component_id":11,
        "vertices":[
            {"id":1,"position":[0,0,1]},
            {"id":2,"position":[-1,-1,0]},{"id":3,"position":[1,-1,0]},
            {"id":4,"position":[1,1,0]},{"id":5,"position":[-1,1,0]}],
        "faces":[{"id":6,"vertices":[2,5,4,3]},
            {"id":7,"vertices":[2,3,1]},{"id":8,"vertices":[3,4,1]},
            {"id":9,"vertices":[4,5,1]},{"id":10,"vertices":[5,2,1]}]
    }))
    .unwrap();
    mesh.project_uv0_box(1.0).unwrap();
    let result = mesh
        .bevel_edges(&[EdgeRef::new(Id(1), Id(2)).unwrap()], 0.1, 1, 0.5)
        .unwrap();
    assert_eq!(
        mesh.face(result.selected_faces[0]).unwrap().vertices.len(),
        5
    );
    assert_eq!(mesh.validate().unwrap().boundary_edges, 0);
    assert_eq!(mesh.vertices.len(), 8);
    assert_eq!(mesh.uv0.len(), mesh.faces.len());
}

#[test]
fn selected_bevel_command_preserves_dry_run_history_and_saved_project() {
    use ezee_core::{Command, CommandResult, ComponentId as Id, ObjectId, Scene};
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Cube".into(),
            size: 2.0,
        })
        .unwrap();
    let edge = EdgeRef::new(Id(1), Id(2)).unwrap();
    scene
        .execute(Command::SelectEdges {
            object_id: ObjectId(1),
            edges: vec![edge],
        })
        .unwrap();
    let command = Command::BevelEdges {
        object_id: ObjectId(1),
        edges: vec![edge],
        width: 0.2,
        segments: 1,
        profile: 0.5,
    };
    let before = serde_json::to_value(&scene).unwrap();
    let digest = scene.digest().unwrap();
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
        serde_json::to_value(&result.results).unwrap(),
        serde_json::to_value(&preview.results).unwrap()
    );
    let CommandResult::TopologyChanged { change, .. } = &result.results[0] else {
        panic!()
    };
    assert_eq!(scene.selection().faces, change.selected_faces);
    assert!(scene.selection().edges.is_empty());
    let edited = serde_json::to_value(&scene).unwrap();
    // The original endpoints were retired. A stale edge cannot target its replacement.
    assert!(scene.execute(command.clone()).is_err());
    assert_eq!(serde_json::to_value(&scene).unwrap(), edited);
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("selected-bevel.ezee");
    scene.save(&path).unwrap();
    let edited_digest = scene.digest().unwrap();
    assert_eq!(Scene::open(&path).unwrap().digest().unwrap(), edited_digest);
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), digest);
    assert_eq!(scene.selection().edges, vec![edge]);
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), edited_digest);
    let before = serde_json::to_value(&scene).unwrap();
    assert!(scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![
                Command::CreateCube {
                    name: "Must roll back".into(),
                    size: 2.0
                },
                command
            ],
            false
        )
        .is_err());
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
}

#[test]
fn selected_bevel_rejects_shape_keys_and_render_only_modifier_failure_atomically() {
    use ezee_core::{Command, ComponentId as Id, Modifier, ObjectId, Scene};
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Cube".into(),
            size: 2.0,
        })
        .unwrap();
    let command = Command::BevelEdges {
        object_id: ObjectId(1),
        edges: vec![EdgeRef::new(Id(1), Id(2)).unwrap()],
        width: 0.2,
        segments: 1,
        profile: 0.5,
    };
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
