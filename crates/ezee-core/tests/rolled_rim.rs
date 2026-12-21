use ezee_core::{ComponentId as Id, EdgeRef, Mesh, NamedUvSet, RolledRimSide};
use glam::Vec3;

fn panel() -> Mesh {
    Mesh::plane("Rim", 4., 2., 1, 1).unwrap()
}
fn bottom() -> EdgeRef {
    EdgeRef::new(Id(1), Id(2)).unwrap()
}
fn pt(mesh: &Mesh, id: Id) -> Vec3 {
    Vec3::from(mesh.vertex(id).unwrap().position)
}
fn close(a: f32, b: f32) {
    assert!((a - b).abs() < 2e-5, "{a} != {b}");
}

#[test]
fn exact_cross_section_both_sides_and_contiguous_open_winding() {
    for segments in [1, 2, 4, 8, 16] {
        for (side, sign) in [
            (RolledRimSide::AlongNormal, 1.),
            (RolledRimSide::AgainstNormal, -1.),
        ] {
            let mut mesh = panel();
            let source = mesh.clone();
            let radius = 0.375;
            let change = mesh
                .roll_boundary_edge(bottom(), radius, segments, side)
                .unwrap();
            assert_eq!(mesh.faces[0], source.faces[0]);
            assert_eq!(&mesh.vertices[..4], &source.vertices);
            let stats = mesh.validate().unwrap();
            assert_eq!(stats.vertices, 4 + 2 * segments as usize);
            assert_eq!(stats.faces, 1 + segments as usize);
            assert_eq!(stats.boundary_edges, 4 + 2 * segments as usize);
            let mut prev = [Id(1), Id(2)];
            for (k, ids) in change.created_vertices.chunks_exact(2).enumerate() {
                let angle = (k + 1) as f32 / segments as f32 * std::f32::consts::FRAC_PI_2;
                for (end, id) in ids.iter().enumerate() {
                    let p = pt(&mesh, *id);
                    close(p.x, if end == 0 { -2. } else { 2. });
                    close((-1. - p.y).atan2(radius - sign * p.z), angle);
                    close(
                        ((-1. - p.y).powi(2) + (radius - sign * p.z).powi(2)).sqrt(),
                        radius,
                    );
                }
                let f = mesh.face(change.created_faces[k]).unwrap();
                assert_eq!(f.vertices, [prev[1], prev[0], ids[0], ids[1]]);
                let normal = mesh.normal(f).unwrap();
                assert!(normal.z > 0. && sign * normal.y > 0.);
                prev = [ids[0], ids[1]];
            }
            close(pt(&mesh, prev[0]).y, -1. - radius);
            close(pt(&mesh, prev[0]).z, sign * radius);
            assert_eq!(
                change.selected_edges,
                [EdgeRef::new(prev[0], prev[1]).unwrap()]
            );
            assert!(
                change.removed_vertices.is_empty()
                    && change.removed_faces.is_empty()
                    && change.removed_edges.is_empty()
            );
            let inventory = mesh.edges().unwrap();
            assert_eq!(
                inventory
                    .iter()
                    .find(|e| e.edge == bottom())
                    .unwrap()
                    .faces
                    .len(),
                2
            );
            assert_eq!(
                inventory
                    .iter()
                    .find(|e| e.edge == change.selected_edges[0])
                    .unwrap()
                    .faces
                    .len(),
                1
            );
        }
    }
}

#[test]
fn source_uv_and_mirrored_named_set_follow_unfolded_arc_and_keep_material() {
    let mut mesh = panel();
    let fid = mesh.faces[0].id;
    mesh.faces[0].material_slot = Some(7);
    let mirrored = vec![[5., 4.], [3., 4.], [3., 5.], [5., 5.]];
    mesh.uv_sets.insert(
        "mirror".into(),
        NamedUvSet {
            faces: [(fid, mirrored.clone())].into(),
            seams: Default::default(),
        },
    );
    mesh.weighted_normals().unwrap();
    let source = mesh.clone();
    let change = mesh
        .roll_boundary_edge(bottom(), 0.5, 4, RolledRimSide::AlongNormal)
        .unwrap();
    assert_eq!(mesh.corner_normals, source.corner_normals);
    assert_eq!(mesh.uv0[&fid], source.uv0[&fid]);
    assert_eq!(mesh.uv_sets["mirror"].faces[&fid], mirrored);
    for (i, id) in change.created_faces.iter().enumerate() {
        let chart = &mesh.uv0[id];
        let named = &mesh.uv_sets["mirror"].faces[id];
        assert_eq!(mesh.face(*id).unwrap().material_slot, Some(7));
        for (j, s) in [i, i, i + 1, i + 1].into_iter().enumerate() {
            let arc = std::f32::consts::FRAC_PI_2 * 0.5 * s as f32 / 4.;
            close(chart[j][1], -arc / 4.);
            close(named[j][1], 4. - arc / 2.);
            close(chart[j][0], [1., 0., 0., 1.][j]);
            close(named[j][0], [3., 5., 5., 3.][j]);
        }
    }
    assert!(mesh.uv0_seams.is_empty() && mesh.uv_sets["mirror"].seams.is_empty());
    let mut unmapped = panel();
    unmapped.uv0.clear();
    unmapped
        .roll_boundary_edge(bottom(), 0.5, 1, RolledRimSide::AgainstNormal)
        .unwrap();
    assert!(unmapped.uv0.is_empty());
}

#[test]
fn independent_of_endpoint_order_and_covariant_under_rigid_rotation() {
    let edge = bottom();
    let reverse = EdgeRef {
        from: edge.to,
        to: edge.from,
    };
    let mut a = panel();
    let mut b = a.clone();
    let mut rotated = a.clone();
    let rotation = glam::Quat::from_euler(glam::EulerRot::XYZ, 0.3, 0.7, -0.4);
    let translate = Vec3::new(7., -2., 11.);
    for v in &mut rotated.vertices {
        v.position = (rotation * Vec3::from(v.position) + translate).to_array();
    }
    a.roll_boundary_edge(edge, 0.3, 5, RolledRimSide::AgainstNormal)
        .unwrap();
    b.roll_boundary_edge(reverse, 0.3, 5, RolledRimSide::AgainstNormal)
        .unwrap();
    assert_eq!(a, b);
    rotated
        .roll_boundary_edge(edge, 0.3, 5, RolledRimSide::AgainstNormal)
        .unwrap();
    assert_eq!(rotated.faces, a.faces);
    for v in &a.vertices {
        assert!(
            (pt(&rotated, v.id) - (rotation * Vec3::from(v.position) + translate)).length() < 4e-6
        );
    }
}

#[test]
fn bad_input_or_late_failure_never_changes_attributes_or_id_watermark() {
    let check = |mut mesh: Mesh, edge, radius, segments| {
        let before = mesh.clone();
        assert!(mesh
            .roll_boundary_edge(edge, radius, segments, RolledRimSide::AlongNormal)
            .is_err());
        assert_eq!(mesh, before);
    };
    for r in [f32::NAN, 0., -1., f32::INFINITY] {
        check(panel(), bottom(), r, 2);
    }
    for n in [0, 17] {
        check(panel(), bottom(), 0.2, n);
    }
    check(panel(), EdgeRef::new(Id(1), Id(4)).unwrap(), 0.2, 2);
    check(Mesh::plane("grid", 2., 2., 2, 1).unwrap(), bottom(), 0.2, 2);
    check(Mesh::cube("closed", 2.).unwrap(), bottom(), 0.2, 2);
    let mut corrupt = serde_json::to_value(panel()).unwrap();
    corrupt["next_component_id"] = serde_json::json!(u64::MAX - 4);
    check(serde_json::from_value(corrupt).unwrap(), bottom(), 0.2, 4);
    let mut bad_chart = panel();
    let fid = bad_chart.faces[0].id;
    bad_chart.uv_sets.insert(
        "collapsed".into(),
        NamedUvSet {
            faces: [(fid, vec![[0., 0.]; 4])].into(),
            seams: Default::default(),
        },
    );
    check(bad_chart, bottom(), 0.2, 3);
}

#[test]
fn reversing_face_winding_changes_normal_side_without_changing_outward_direction() {
    let mut front = panel();
    let mut back = front.clone();
    let id = back.faces[0].id;
    back.faces[0].vertices.reverse();
    back.uv0.get_mut(&id).unwrap().reverse();
    let f = front
        .roll_boundary_edge(bottom(), 0.25, 4, RolledRimSide::AgainstNormal)
        .unwrap();
    let b = back
        .roll_boundary_edge(bottom(), 0.25, 4, RolledRimSide::AlongNormal)
        .unwrap();
    for (a, b) in f
        .created_vertices
        .chunks_exact(2)
        .zip(b.created_vertices.chunks_exact(2))
    {
        assert_eq!(pt(&front, a[0]), pt(&back, b[1]));
        assert_eq!(pt(&front, a[1]), pt(&back, b[0]));
    }
}

#[test]
fn collapsed_or_folded_uv_and_collapsed_3d_stations_fail_before_publication() {
    for data in [
        vec![[1., 999990.], [2., 999990.], [2., 999991.], [1., 999991.]],
        vec![[0., 0.], [1., 0.], [0.8, -0.1], [0., 1.]],
    ] {
        let mut source = panel();
        source.uv0.insert(source.faces[0].id, data);
        source.validate().unwrap();
        let mut actual = source.clone();
        let e = actual
            .roll_boundary_edge(bottom(), 0.001, 4, RolledRimSide::AlongNormal)
            .unwrap_err();
        assert!(e.to_string().contains("UV"), "{e}");
        assert_eq!(source, actual);
    }
    let mut source = panel();
    for v in &mut source.vertices {
        v.position[2] += 100000.;
    }
    source.validate().unwrap();
    let mut actual = source.clone();
    let e = actual
        .roll_boundary_edge(bottom(), 0.001, 4, RolledRimSide::AlongNormal)
        .unwrap_err();
    assert!(e.to_string().contains("profile collapses"), "{e}");
    assert_eq!(source, actual);
}
