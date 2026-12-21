use ezee_core::{Command, ComponentId as Id, EdgeRef, Mesh, Modifier, ObjectId, Scene};
use glam::Vec3;

fn edge(a: u64, b: u64) -> EdgeRef {
    EdgeRef::new(Id(a), Id(b)).unwrap()
}

fn closed_outward(mesh: &Mesh) {
    let stats = mesh.validate().unwrap();
    assert_eq!(stats.boundary_edges, 0);
    assert_eq!(stats.vertices + stats.faces, stats.edges + 2);
    for face in &mesh.faces {
        let points = mesh.positions(face).unwrap();
        let center = points.iter().sum::<Vec3>() / points.len() as f32;
        assert!(mesh.normal(face).unwrap().dot(center) > 0.0);
    }
}

#[test]
fn circular_edge_profile_has_exact_radius_endpoints_and_uv_lineage() {
    let mut mesh = Mesh::cube("Circle", 2.0).unwrap();
    mesh.project_uv0_box(1.0).unwrap();
    let source = mesh.clone();
    // Edge 1--2 is on y=-1,z=-1. Circle center y=z=-0.7,
    // radius .3. Its x coordinate is unchanged along the strip.
    let change = mesh.bevel_edges(&[edge(1, 2)], 0.3, 8, 0.5).unwrap();
    closed_outward(&mesh);
    assert_eq!(change.selected_faces.len(), 8);
    assert_eq!(mesh.uv0.len(), mesh.faces.len());
    for id in &change.created_vertices {
        let p = mesh.vertex(*id).unwrap().position;
        let radius = ((p[1] + 0.7).powi(2) + (p[2] + 0.7).powi(2)).sqrt();
        assert!((radius - 0.3).abs() < 1e-5, "{p:?}: radius {radius}");
        assert!((p[0].abs() - 1.0).abs() < 1e-5);
    }
    for (old, children) in &change.face_remap {
        // Original face UV interpolation must survive every successive cut.
        let old_face = source.face(*old).unwrap();
        let normal = source.normal(old_face).unwrap();
        for child in children {
            let face = mesh.face(*child).unwrap();
            for (id, uv) in face.vertices.iter().zip(&mesh.uv0[child]) {
                let p = Vec3::from(mesh.vertex(*id).unwrap().position);
                let expected = if normal.z < -0.5 {
                    [-p.x, p.y]
                } else if normal.z > 0.5 {
                    [p.x, p.y]
                } else if normal.y < -0.5 {
                    [p.x, p.z]
                } else if normal.y > 0.5 {
                    [-p.x, p.z]
                } else {
                    [p.y * normal.x.signum(), p.z]
                };
                assert!((uv[0] - expected[0]).abs() < 1e-5);
                assert!((uv[1] - expected[1]).abs() < 1e-5);
            }
        }
    }
}

#[test]
fn segment_profile_sweep_is_closed_deterministic_and_preserves_face_order() {
    let source = Mesh::cube("Sweep", 2.0).unwrap();
    for segments in [2, 3, 4, 8, 16] {
        for profile in [0.05, 0.2, 0.5, 0.8, 0.95] {
            let result = source.bevel_all_edges(0.2, segments, profile);
            let mesh = result.unwrap_or_else(|error| panic!("{segments}/{profile}: {error}"));
            closed_outward(&mesh);
            assert_eq!(
                mesh,
                source.bevel_all_edges(0.2, segments, profile).unwrap()
            );
            for (face, original) in mesh.faces.iter().zip(&source.faces) {
                assert!(
                    (mesh.normal(face).unwrap() - source.normal(original).unwrap()).length() < 1e-5
                );
            }
        }
    }
    // Lower profile flattens toward the one-segment chamfer. Higher profile
    // retains more of the original edge, with unchanged width endpoints.
    let midpoint = |profile| {
        let mut mesh = source.clone();
        mesh.bevel_edges(&[edge(1, 2)], 0.2, 2, profile).unwrap();
        mesh.vertices
            .iter()
            .map(|v| v.position[1] + v.position[2])
            .fold(f32::INFINITY, f32::min)
    };
    assert!(midpoint(0.2) > midpoint(0.5));
    assert!(midpoint(0.5) > midpoint(0.8));
    assert_eq!(source.vertices.len(), 8);
}

#[test]
fn rounded_connected_runs_corners_and_disjoint_edges_are_order_independent() {
    let source = Mesh::cube("Local", 2.0).unwrap();
    for edges in [
        vec![edge(1, 2)],
        vec![edge(1, 2), edge(2, 3)],
        vec![edge(2, 6), edge(5, 6), edge(6, 7)],
        vec![edge(1, 2), edge(7, 8)],
    ] {
        for segments in [2, 4, 8] {
            let mut mesh = source.clone();
            let change = mesh.bevel_edges(&edges, 0.2, segments, 0.5).unwrap();
            closed_outward(&mesh);
            assert!(change.selected_faces.len() >= segments as usize * edges.len());
            let reversed = edges
                .iter()
                .rev()
                .map(|e| EdgeRef {
                    from: e.to,
                    to: e.from,
                })
                .collect::<Vec<_>>();
            let mut other = source.clone();
            let other_change = other.bevel_edges(&reversed, 0.2, segments, 0.5).unwrap();
            assert_eq!(change.created_vertices, other_change.created_vertices);
            assert_eq!(change.created_faces, other_change.created_faces);
            assert_eq!(change.face_remap, other_change.face_remap);
            assert_eq!(mesh, other);
        }
    }
}

#[test]
fn rounded_modifier_and_destructive_commands_share_geometry_and_persist() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Rounded".into(),
            size: 2.0,
        })
        .unwrap();
    let before = scene.clone();
    scene
        .execute(Command::AddBevel {
            object_id: ObjectId(1),
            name: "Round".into(),
            width: 0.2,
            segments: 4,
            profile: 0.7,
            edge_mask: vec![],
            vertex_mask: vec![],
        })
        .unwrap();
    let object = scene.object(ObjectId(1)).unwrap();
    assert_eq!(object.mesh.vertices.len(), 8);
    let evaluated = object.evaluated_mesh().unwrap();
    closed_outward(&evaluated);
    let Modifier::Bevel(modifier) = &object.modifiers[0] else {
        panic!("expected bevel")
    };
    let id = modifier.id;
    scene
        .execute(Command::ApplyModifier {
            object_id: ObjectId(1),
            modifier_id: id,
            target: ezee_core::EvaluationTarget::Viewport,
        })
        .unwrap();
    assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, evaluated);
    let mut direct = before;
    direct
        .execute(Command::Bevel {
            object_id: ObjectId(1),
            width: 0.2,
            segments: 4,
            profile: 0.7,
        })
        .unwrap();
    assert_eq!(direct.object(ObjectId(1)).unwrap().mesh, evaluated);
    let digest = direct.digest().unwrap();
    direct.undo().unwrap();
    assert_eq!(direct.object(ObjectId(1)).unwrap().mesh.vertices.len(), 8);
    direct.redo().unwrap();
    assert_eq!(direct.digest().unwrap(), digest);
}

#[test]
fn rounded_uv_junctions_and_invalid_parameters_keep_the_strict_kernel_contract() {
    let mut source = Mesh::cube("UV junctions", 2.0).unwrap();
    source.project_uv0_box(1.0).unwrap();
    for (segments, profile) in [(2, 0.05), (4, 0.5), (16, 0.95)] {
        let mesh = source.bevel_all_edges(0.2, segments, profile).unwrap();
        closed_outward(&mesh);
        assert_eq!(mesh.uv0.len(), mesh.faces.len());
        for (old, inset) in source.faces.iter().zip(&mesh.faces) {
            assert_eq!(source.normal(old).unwrap(), mesh.normal(inset).unwrap());
        }
    }
    let mut candidate = source.clone();
    for (segments, profile) in [(0, 0.5), (17, 0.5), (4, 0.0), (4, 1.0), (4, f32::NAN)] {
        assert!(candidate
            .bevel_edges(&[edge(1, 2)], 0.2, segments, profile)
            .is_err());
        assert_eq!(candidate, source);
    }
    assert!(candidate
        .bevel_edges(&[edge(1, 2), edge(2, 3)], 2.0, 8, 0.5)
        .is_err());
    assert_eq!(candidate, source);
    // A rounded all-edge bevel cannot consume coplanar modeling edges yet.
    candidate.loop_cut(edge(1, 2), 0.5).unwrap();
    let before = candidate.clone();
    assert!(candidate.bevel_all_edges(0.1, 4, 0.5).is_err());
    assert_eq!(candidate, before);
}

#[test]
fn circular_profile_is_correct_for_a_non_right_dihedral() {
    let mut mesh = Mesh::cube("Shear", 2.0).unwrap();
    for vertex in &mut mesh.vertices {
        vertex.position[1] += 0.35 * vertex.position[2];
    }
    let half = mesh.half_edges().unwrap();
    let h = half
        .iter()
        .find(|h| h.from == Id(1) && h.to == Id(2))
        .unwrap();
    let other = &half[h.twin.unwrap()];
    let origin = Vec3::from(mesh.vertex(h.from).unwrap().position);
    let direction = (Vec3::from(mesh.vertex(h.to).unwrap().position) - origin).normalize();
    let a = mesh
        .normal(mesh.face(h.face).unwrap())
        .unwrap()
        .cross(direction);
    let b = mesh
        .normal(mesh.face(other.face).unwrap())
        .unwrap()
        .cross(-direction);
    let center = (a + b) * (0.3 / (1.0 + a.dot(b)));
    let radius = (a * 0.3 - center).length();
    let change = mesh.bevel_edges(&[edge(1, 2)], 0.3, 8, 0.5).unwrap();
    for id in change.created_vertices {
        let delta = Vec3::from(mesh.vertex(id).unwrap().position) - origin - center;
        let perpendicular = delta - direction * delta.dot(direction);
        assert!((perpendicular.length() - radius).abs() < 1e-5);
    }
    assert_eq!(mesh.validate().unwrap().boundary_edges, 0);
}

fn inset_prop(recess: bool) -> (Mesh, Vec<EdgeRef>) {
    let mut mesh = Mesh::cube("Recessed beveled prop", 2.0).unwrap();
    let edges = mesh
        .edges()
        .unwrap()
        .into_iter()
        .map(|entry| entry.edge)
        .collect::<Vec<_>>();
    for vertex in &mut mesh.vertices {
        for (coordinate, scale) in vertex.position.iter_mut().zip([1.4, 0.9, 0.35]) {
            *coordinate *= scale;
        }
    }
    mesh.inset_faces(&[Id(10)], 0.16).unwrap();
    if recess {
        mesh.extrude_faces(&[Id(23)], -0.08).unwrap();
    }
    mesh.validate().unwrap();
    (mesh, edges)
}

#[test]
fn rounded_original_outer_edges_after_inset_and_recess() {
    let (mut mesh, edges) = inset_prop(true);
    mesh.bevel_edges(&edges, 0.06, 3, 0.5).unwrap();
    assert_eq!(mesh.validate().unwrap().boundary_edges, 0);
}

fn signed_volume(mesh: &Mesh) -> f64 {
    mesh.faces
        .iter()
        .map(|face| {
            let points = mesh.positions(face).unwrap();
            (1..points.len() - 1)
                .map(|i| {
                    points[0]
                        .as_dvec3()
                        .dot(points[i].as_dvec3().cross(points[i + 1].as_dvec3()))
                        / 6.0
                })
                .sum::<f64>()
        })
        .sum()
}

#[test]
fn inset_recess_bevel_sweep_preserves_cavity_uvs_and_missing_prism_volume() {
    let (mut source, edges) = inset_prop(true);
    source.project_uv0_box(1.0).unwrap();
    let (reference, _) = inset_prop(false);
    let a = Vec3::from(source.vertex(Id(15)).unwrap().position).as_dvec3();
    let b = Vec3::from(source.vertex(Id(17)).unwrap().position).as_dvec3();
    let bottom = Vec3::from(source.vertex(Id(24)).unwrap().position).as_dvec3();
    let cavity_volume = (b.x - a.x) * (b.y - a.y) * (a.z - bottom.z);
    for width in [0.02, 0.04, 0.06, 0.08] {
        for segments in 1..=16 {
            let mut mesh = source.clone();
            let change = mesh
                .bevel_edges(&edges, width, segments, 0.5)
                .unwrap_or_else(|error| panic!("{width}/{segments}: {error}"));
            let stats = mesh.validate().unwrap();
            assert_eq!(stats.boundary_edges, 0);
            assert_eq!(stats.vertices + stats.faces, stats.edges + 2);
            assert_eq!(mesh.uv0.len(), mesh.faces.len());
            for id in [15, 16, 17, 18, 24, 25, 26, 27] {
                assert_eq!(mesh.vertex(Id(id)).unwrap(), source.vertex(Id(id)).unwrap());
            }
            for id in 28..=32 {
                assert_eq!(mesh.face(Id(id)).unwrap(), source.face(Id(id)).unwrap());
                assert_eq!(mesh.uv0[&Id(id)], source.uv0[&Id(id)]);
            }
            for id in change
                .selected_faces
                .iter()
                .chain(change.face_remap.values().flatten())
            {
                mesh.face(*id).unwrap();
            }
            let mut uncut = reference.clone();
            uncut.bevel_edges(&edges, width, segments, 0.5).unwrap();
            let removed_volume = signed_volume(&uncut) - signed_volume(&mesh);
            assert!(
                (removed_volume - cavity_volume).abs() < 5.0e-6,
                "{width}/{segments}: removed {removed_volume}, cavity {cavity_volume}"
            );
        }
    }
}

#[test]
fn recessed_outer_bevel_is_order_independent_and_overlap_remains_atomic() {
    let (source, edges) = inset_prop(true);
    let mut forward = source.clone();
    let change = forward.bevel_edges(&edges, 0.06, 3, 0.5).unwrap();
    let reversed = edges
        .iter()
        .rev()
        .map(|edge| EdgeRef {
            from: edge.to,
            to: edge.from,
        })
        .collect::<Vec<_>>();
    let mut reverse = source.clone();
    let reversed_change = reverse.bevel_edges(&reversed, 0.06, 3, 0.5).unwrap();
    assert_eq!(reverse, forward);
    assert_eq!(
        serde_json::to_value(change).unwrap(),
        serde_json::to_value(reversed_change).unwrap()
    );
    let mut candidate = source.clone();
    assert!(candidate.bevel_edges(&edges, 0.2, 3, 0.5).is_err());
    assert_eq!(candidate, source);
    assert!(candidate.bevel_all_edges(0.06, 3, 0.5).is_err());
    assert_eq!(candidate, source);
}
