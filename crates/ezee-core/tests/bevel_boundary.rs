use ezee_core::{
    BevelBoundaryMode, Command, ComponentId as Id, EdgeRef, EvaluationTarget, Mesh, MiterMode,
    Modifier, ObjectId, Scene,
};
use glam::Vec3;

fn edge(a: u64, b: u64) -> EdgeRef {
    EdgeRef::new(Id(a), Id(b)).unwrap()
}

fn book() -> Mesh {
    let mut mesh = Mesh::cube("Book", 2.0).unwrap();
    mesh.delete_faces(&[Id(10), Id(12), Id(13), Id(14)])
        .unwrap();
    mesh.project_uv0_box(1.0).unwrap();
    mesh
}

fn curve() -> Vec<[f32; 2]> {
    vec![
        [1.0, 0.0],
        [0.65, 0.05],
        [0.3, 0.25],
        [0.08, 0.6],
        [0.0, 1.0],
    ]
}

#[test]
fn planar_boundary_corners_use_ray_setbacks_and_a_circular_scalar_profile() {
    let source = Mesh::plane("Panel", 2.0, 2.0, 1, 1).unwrap();
    let mut mesh = source.clone();
    let (change, actual) = mesh
        .bevel_boundary_vertices(&[Id(1)], 0.4, 8, 0.5, false, None)
        .unwrap();
    assert_eq!(actual, 0.4);
    assert_eq!(change.removed_vertices, [Id(1)]);
    assert_eq!(mesh.faces.len(), 1);
    assert_eq!(mesh.validate().unwrap().boundary_edges, 12);
    let center = Vec3::new(-0.6, -0.6, 0.0);
    for id in &change.created_vertices {
        let p = Vec3::from(mesh.vertex(*id).unwrap().position);
        assert!(p.z.abs() < 1e-6);
        assert!((p.distance(center) - 0.4).abs() < 2e-5, "{p:?}");
    }
    let mut flat = source.clone();
    flat.bevel_boundary_vertices(&[Id(1)], 0.4, 8, 0.1, false, None)
        .unwrap();
    assert_ne!(flat.vertices, mesh.vertices);
    assert_eq!(
        mesh.vertices.iter().find(|v| v.id == Id(4)),
        source.vertices.iter().find(|v| v.id == Id(4))
    );
    assert_eq!(
        mesh.uv0[&mesh.faces[0].id].len(),
        mesh.faces[0].vertices.len()
    );
}

#[test]
fn boundary_fan_clipping_shares_intersections_and_preserves_uv_material_lineage() {
    let mut mesh = Mesh::plane("Triangulated fan", 2.0, 2.0, 1, 1).unwrap();
    mesh.faces[0].material_slot = Some(3);
    let initial = mesh.faces[0].id;
    mesh.triangulate_faces(&[initial]).unwrap();
    assert_eq!(mesh.faces.len(), 2);
    let source = mesh.clone();
    let (change, _) = mesh
        .bevel_boundary_vertices(&[Id(1)], 0.2, 4, 0.5, false, None)
        .unwrap();
    mesh.validate().unwrap();
    assert_eq!(mesh.faces.len(), 2);
    assert!(mesh.faces.iter().all(|face| face.material_slot == Some(3)));
    assert_eq!(change.face_remap.len(), 2);
    for face in &mesh.faces {
        assert_eq!(mesh.uv0[&face.id].len(), face.vertices.len());
        for (id, uv) in face.vertices.iter().zip(&mesh.uv0[&face.id]) {
            let p = mesh.vertex(*id).unwrap().position;
            assert!((uv[0] - (p[0] + 1.0) * 0.5).abs() < 1e-5);
            assert!((uv[1] - (p[1] + 1.0) * 0.5).abs() < 1e-5);
        }
    }
    let old_interior: Vec<_> = source
        .edges()
        .unwrap()
        .into_iter()
        .filter(|e| e.faces.len() == 2)
        .collect();
    assert_eq!(old_interior.len(), 1);
    let interior: Vec<_> = mesh
        .edges()
        .unwrap()
        .into_iter()
        .filter(|e| e.faces.len() == 2)
        .collect();
    assert_eq!(interior.len(), 1);
    assert!(![interior[0].edge.from, interior[0].edge.to].contains(&Id(1)));
}

#[test]
fn adjacent_boundary_custom_profiles_are_canonical_and_overlap_clamps_atomically() {
    let source = Mesh::plane("Panel", 2.0, 2.0, 1, 1).unwrap();
    let mut forward = source.clone();
    let mut reverse = source.clone();
    let custom = curve();
    let a = forward
        .bevel_boundary_vertices(
            &[Id(1), Id(2), Id(3), Id(4)],
            0.25,
            4,
            0.5,
            false,
            Some(&custom),
        )
        .unwrap();
    let b = reverse
        .bevel_boundary_vertices(
            &[Id(4), Id(3), Id(2), Id(1)],
            0.25,
            4,
            0.9,
            false,
            Some(&custom),
        )
        .unwrap();
    assert_eq!(forward, reverse);
    assert_eq!(
        serde_json::to_value(a).unwrap(),
        serde_json::to_value(b).unwrap()
    );
    let mut strict = source.clone();
    assert!(strict
        .bevel_boundary_vertices(&[Id(1), Id(2)], 2.0, 4, 0.5, false, None)
        .is_err());
    assert_eq!(strict, source);
    let (_, width) = strict
        .bevel_boundary_vertices(&[Id(1), Id(2)], 2.0, 4, 0.5, true, None)
        .unwrap();
    assert!(width > 0.0 && width < 1.0);
    strict.validate().unwrap();
}

#[test]
fn folded_open_edge_rounds_with_new_cut_contours_and_keeps_end_borders_open() {
    let source = book();
    for segments in [1, 2, 4, 8, 16] {
        for miter in [MiterMode::Auto, MiterMode::Sharp, MiterMode::Patch] {
            let mut mesh = source.clone();
            let (change, width) = mesh
                .bevel_edges_open(&[edge(1, 2)], 0.2, segments, 0.5, miter, false, None)
                .unwrap();
            assert_eq!(width, 0.2);
            let stats = mesh.validate().unwrap();
            assert!(stats.boundary_edges > 0);
            assert_eq!(stats.faces, segments as usize + 2);
            assert_eq!(change.selected_faces.len(), segments as usize);
            for id in [Id(3), Id(4), Id(5), Id(6)] {
                assert_eq!(mesh.vertex(id).unwrap(), source.vertex(id).unwrap());
            }
            let boundary: Vec<_> = mesh
                .half_edges()
                .unwrap()
                .into_iter()
                .filter(|h| h.twin.is_none())
                .collect();
            assert!(boundary.iter().all(|h| {
                let a = mesh.vertex(h.from).unwrap().position;
                let b = mesh.vertex(h.to).unwrap().position;
                (a[0] - b[0]).abs() < 1e-5
                    || (a[1] - b[1]).abs() < 1e-5
                    || (a[2] - b[2]).abs() < 1e-5
            }));
            assert_eq!(mesh.uv0.len(), mesh.faces.len());
        }
    }
}

#[test]
fn open_custom_curve_is_order_independent_and_preserves_unrelated_boundary_normals() {
    let source = book();
    let mut forward = source.clone();
    let mut reverse = source.clone();
    let custom = curve();
    forward
        .bevel_edges_open(
            &[edge(1, 2)],
            0.2,
            4,
            0.5,
            MiterMode::Auto,
            false,
            Some(&custom),
        )
        .unwrap();
    reverse
        .bevel_edges_open(
            &[EdgeRef {
                from: Id(2),
                to: Id(1),
            }],
            0.2,
            4,
            0.5,
            MiterMode::Auto,
            false,
            Some(&custom),
        )
        .unwrap();
    assert_eq!(forward, reverse);

    let mut open = Mesh::cube("Open box", 2.0).unwrap();
    open.delete_faces(&[Id(10)]).unwrap();
    open.weighted_normals().unwrap();
    let untouched = open.face(Id(12)).unwrap().clone();
    let normals = open.corner_normals[&Id(12)].clone();
    open.bevel_edges_open(&[edge(1, 2)], 0.1, 4, 0.5, MiterMode::Auto, false, None)
        .unwrap();
    assert_eq!(*open.face(Id(12)).unwrap(), untouched);
    assert_eq!(open.corner_normals[&Id(12)], normals);
    assert!(open.validate().unwrap().boundary_edges > 0);
}

#[test]
fn open_edge_width_clamp_retries_candidates_but_invalid_targets_never_commit() {
    let source = book();
    let mut mesh = source.clone();
    let (_, width) = mesh
        .bevel_edges_open(&[edge(1, 2)], 4.0, 4, 0.5, MiterMode::Auto, true, None)
        .unwrap();
    assert!(width > 0.0 && width < 2.0);
    mesh.validate().unwrap();
    for edges in [vec![], vec![edge(1, 2), edge(2, 1)], vec![edge(1, 4)]] {
        let mut mesh = source.clone();
        assert!(mesh
            .bevel_edges_open(&edges, 4.0, 4, 0.5, MiterMode::Auto, true, None)
            .is_err());
        assert_eq!(mesh, source);
    }
    let closed = Mesh::cube("Closed", 2.0).unwrap();
    let mut legacy = closed.clone();
    let mut explicit = closed;
    legacy
        .bevel_edges_with_profile_curve(&[edge(1, 2)], 0.2, 4, 0.5, MiterMode::Auto, false, None)
        .unwrap();
    explicit
        .bevel_edges_open(&[edge(1, 2)], 0.2, 4, 0.5, MiterMode::Auto, false, None)
        .unwrap();
    assert_eq!(legacy, explicit);
}

#[test]
fn boundary_modifier_matches_direct_geometry_and_history_roundtrips() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreatePlane {
            name: "Panel".into(),
            width: 2.0,
            length: 2.0,
            segments_x: 1,
            segments_y: 1,
        })
        .unwrap();
    let source = scene.object(ObjectId(1)).unwrap().mesh.clone();
    scene
        .execute(Command::AddBevelOptions {
            object_id: ObjectId(1),
            name: "Boundary".into(),
            width: 0.2,
            segments: 4,
            profile: 0.5,
            miter: MiterMode::Auto,
            clamp_overlap: false,
            profile_curve: Some(curve()),
            edge_mask: vec![],
            vertex_mask: vec![Id(2), Id(1)],
            boundary_mode: BevelBoundaryMode::BoundaryVertices,
        })
        .unwrap();
    let mut direct = source.clone();
    direct
        .bevel_boundary_vertices(&[Id(1), Id(2)], 0.2, 4, 0.5, false, Some(&curve()))
        .unwrap();
    assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, source);
    assert_eq!(
        scene
            .object(ObjectId(1))
            .unwrap()
            .evaluate(EvaluationTarget::Render)
            .unwrap(),
        direct
    );
    let digest = scene.digest().unwrap();
    scene.undo().unwrap();
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), digest);
    let Modifier::Bevel(modifier) = &scene.object(ObjectId(1)).unwrap().modifiers[0] else {
        panic!()
    };
    assert_eq!(modifier.boundary_mode, BevelBoundaryMode::BoundaryVertices);
}

#[test]
fn oblique_boundary_corner_remains_an_exact_sampled_tangent_circle() {
    let mut mesh = Mesh::plane("Oblique", 2.0, 2.0, 1, 1).unwrap();
    for vertex in &mut mesh.vertices {
        vertex.position[0] += vertex.position[1] * 0.35;
    }
    let origin = Vec3::from(mesh.vertex(Id(1)).unwrap().position);
    let a = (Vec3::from(mesh.vertex(Id(2)).unwrap().position) - origin).normalize();
    let b = (Vec3::from(mesh.vertex(Id(3)).unwrap().position) - origin).normalize();
    let angle = a.dot(b).acos();
    let width = 0.2;
    let radius = width * (angle * 0.5).tan();
    let center = origin + (a + b).normalize() * (width / (angle * 0.5).cos());
    let (change, _) = mesh
        .bevel_boundary_vertices(&[Id(1)], width, 16, 0.5, false, None)
        .unwrap();
    for id in change.created_vertices {
        let point = Vec3::from(mesh.vertex(id).unwrap().position);
        assert!((point.distance(center) - radius).abs() < 2e-5);
    }
    mesh.validate().unwrap();
}

#[test]
fn unsupported_boundary_targets_and_curves_reject_atomically_with_clamping() {
    let mut concave = Mesh::plane("Concave fan", 2.0, 2.0, 2, 2).unwrap();
    concave.delete_faces(&[Id(13)]).unwrap();
    let straight = Mesh::plane("Straight border", 2.0, 2.0, 2, 1).unwrap();
    for (source, target) in [
        (concave, Id(5)),
        (straight, Id(2)),
        (book(), Id(1)),
        (Mesh::cube("Closed", 2.0).unwrap(), Id(1)),
    ] {
        let mut mesh = source.clone();
        assert!(mesh
            .bevel_boundary_vertices(&[target], 2.0, 4, 0.5, true, None)
            .is_err());
        assert_eq!(mesh, source);
    }
    let source = Mesh::plane("Panel", 2.0, 2.0, 1, 1).unwrap();
    let invalid = vec![[1.0, 0.0], [0.7, 0.7], [0.0, 1.0]];
    let mut mesh = source.clone();
    assert!(mesh
        .bevel_boundary_vertices(&[Id(1)], 2.0, 2, 0.5, true, Some(&invalid))
        .is_err());
    assert_eq!(mesh, source);
}

#[test]
fn connected_open_edge_cuts_preserve_the_remaining_top_boundary() {
    let mut source = Mesh::cube("Open box", 2.0).unwrap();
    source.delete_faces(&[Id(10)]).unwrap();
    for edges in [
        vec![edge(1, 2), edge(2, 3)],
        vec![edge(1, 2), edge(2, 3), edge(1, 4)],
    ] {
        for segments in [1, 4] {
            let mut mesh = source.clone();
            mesh.bevel_edges_open(&edges, 0.15, segments, 0.5, MiterMode::Auto, false, None)
                .unwrap();
            assert_eq!(mesh.validate().unwrap().boundary_edges, 4);
            for id in [Id(5), Id(6), Id(7), Id(8)] {
                assert_eq!(mesh.vertex(id).unwrap(), source.vertex(id).unwrap());
            }
        }
    }
}

#[test]
fn boundary_modes_do_not_clamp_allocator_exhaustion_or_commit_partial_ids() {
    for source in [book(), Mesh::plane("Panel", 2.0, 2.0, 1, 1).unwrap()] {
        let mut value = serde_json::to_value(&source).unwrap();
        value["next_component_id"] = serde_json::json!(u64::MAX);
        let exhausted: Mesh = serde_json::from_value(value).unwrap();
        let mut mesh = exhausted.clone();
        let error = if source.name == "Book" {
            mesh.bevel_edges_open(&[edge(1, 2)], 0.2, 4, 0.5, MiterMode::Auto, true, None)
                .unwrap_err()
        } else {
            mesh.bevel_boundary_vertices(&[Id(1)], 0.2, 4, 0.5, true, None)
                .unwrap_err()
        };
        assert!(
            matches!(error, ezee_core::EzeeError::InvalidMesh(ref message)
            if message.contains("component ID space exhausted"))
        );
        assert_eq!(mesh, exhausted);
    }
}

#[test]
fn destructive_boundary_commands_reject_shape_keys_and_rollback_render_modifier_failures() {
    for mode in [
        BevelBoundaryMode::BoundaryVertices,
        BevelBoundaryMode::OpenInteriorEdges,
    ] {
        let mut scene = Scene::default();
        let command = if mode == BevelBoundaryMode::BoundaryVertices {
            scene
                .execute(Command::CreatePlane {
                    name: "Panel".into(),
                    width: 2.0,
                    length: 2.0,
                    segments_x: 1,
                    segments_y: 1,
                })
                .unwrap();
            Command::BevelBoundaryVertices {
                object_id: ObjectId(1),
                vertex_ids: vec![Id(1)],
                width: 0.2,
                segments: 4,
                profile: 0.5,
                clamp_overlap: false,
                profile_curve: None,
            }
        } else {
            scene
                .execute(Command::CreateCube {
                    name: "Book".into(),
                    size: 2.0,
                })
                .unwrap();
            scene
                .execute(Command::DeleteFaces {
                    object_id: ObjectId(1),
                    face_ids: vec![Id(10), Id(12), Id(13), Id(14)],
                })
                .unwrap();
            Command::BevelEdgesOpen {
                object_id: ObjectId(1),
                edges: vec![edge(1, 2)],
                width: 0.2,
                segments: 4,
                profile: 0.5,
                miter: MiterMode::Auto,
                clamp_overlap: false,
                profile_curve: None,
            }
        };
        scene
            .execute(Command::AddShapeKey {
                object_id: ObjectId(1),
                name: "Shape".into(),
            })
            .unwrap();
        let before = serde_json::to_value(&scene).unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        assert!(scene.execute(command.clone()).is_err());
        assert_eq!(serde_json::to_value(&scene).unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        scene.undo().unwrap();
        scene
            .execute(Command::AddBevelOptions {
                object_id: ObjectId(1),
                name: "Render boundary".into(),
                width: 0.1,
                segments: 4,
                profile: 0.5,
                miter: MiterMode::Auto,
                clamp_overlap: false,
                profile_curve: None,
                boundary_mode: mode,
                edge_mask: if mode == BevelBoundaryMode::OpenInteriorEdges {
                    vec![edge(1, 2)]
                } else {
                    vec![]
                },
                vertex_mask: if mode == BevelBoundaryMode::BoundaryVertices {
                    vec![Id(1)]
                } else {
                    vec![]
                },
            })
            .unwrap();
        let mut modifier = scene.object(ObjectId(1)).unwrap().modifiers[0].clone();
        let Modifier::Bevel(settings) = &mut modifier else {
            panic!()
        };
        settings.show_viewport = false;
        scene
            .execute(Command::SetModifier {
                object_id: ObjectId(1),
                modifier,
            })
            .unwrap();
        let before = serde_json::to_value(&scene).unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        assert_eq!(
            scene.execute(command).unwrap_err().info().code,
            "modifier_evaluation_failed"
        );
        assert_eq!(serde_json::to_value(&scene).unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
    }
}

#[test]
fn schema_seventeen_migration_keeps_exact_closed_bevel_and_original_file_bytes() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Legacy".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::AddBevel {
            object_id: ObjectId(1),
            name: "Closed".into(),
            width: 0.2,
            segments: 4,
            profile: 0.5,
            edge_mask: vec![],
            vertex_mask: vec![],
        })
        .unwrap();
    let expected = scene.object(ObjectId(1)).unwrap().evaluated_mesh().unwrap();
    let mut old = serde_json::to_value(&scene).unwrap();
    old["schema_version"] = 17.into();
    old.pointer_mut("/contents/objects/1/modifiers/0/data")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("boundary_mode");
    let bytes = serde_json::to_vec(&old).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("schema17.ezee");
    std::fs::write(&path, &bytes).unwrap();
    let migrated = Scene::open(&path).unwrap();
    assert_eq!(migrated.schema_version, ezee_core::CURRENT_SCHEMA_VERSION);
    assert_eq!(
        migrated
            .object(ObjectId(1))
            .unwrap()
            .evaluated_mesh()
            .unwrap(),
        expected
    );
    let Modifier::Bevel(settings) = &migrated.object(ObjectId(1)).unwrap().modifiers[0] else {
        panic!()
    };
    assert_eq!(settings.boundary_mode, BevelBoundaryMode::ClosedOnly);
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}
