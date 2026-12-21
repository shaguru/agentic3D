use ezee_core::{
    Command, ComponentId as Id, EdgeRef, KnifeCut, KnifePoint, Mesh, ObjectId, Scene,
    TopologyChange,
};
use glam::{DVec3, Vec3};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

fn vertex(id: u64) -> KnifePoint {
    KnifePoint::Vertex { vertex_id: Id(id) }
}
fn edge(a: u64, b: u64) -> EdgeRef {
    EdgeRef::new(Id(a), Id(b)).unwrap()
}
fn point(a: u64, b: u64, t: f32) -> KnifePoint {
    KnifePoint::Edge {
        edge: edge(a, b),
        position: t,
    }
}
fn cut(face: u64, a: KnifePoint, b: KnifePoint) -> KnifeCut {
    KnifeCut {
        face_id: Id(face),
        start: a,
        end: b,
    }
}
fn diagonals(face: u64) -> Vec<KnifeCut> {
    vec![
        cut(face, vertex(1), vertex(4)),
        cut(face, vertex(2), vertex(3)),
    ]
}
fn rectangle() -> Mesh {
    Mesh::plane("Crossing Knife", 2., 2., 1, 1).unwrap()
}
fn area(mesh: &Mesh) -> f64 {
    mesh.triangles()
        .unwrap()
        .iter()
        .map(|t| {
            let [a, b, c] = t.positions.map(|p| DVec3::from_array(p.map(f64::from)));
            (b - a).cross(c - a).length() * 0.5
        })
        .sum()
}
fn signed_volume(mesh: &Mesh) -> f64 {
    mesh.triangles()
        .unwrap()
        .iter()
        .map(|t| {
            let [a, b, c] = t.positions.map(|p| DVec3::from_array(p.map(f64::from)));
            a.dot(b.cross(c)) / 6.0
        })
        .sum()
}

fn check_graph(source: &Mesh, result: &Mesh, change: &TopologyChange, area_expected: f64) {
    let stats = result.validate().unwrap();
    assert_eq!(&result.vertices[..source.vertices.len()], &source.vertices);
    assert!((area(result) - area_expected).abs() < area_expected * 2e-6);
    assert!(change.removed_vertices.is_empty());
    assert_eq!(
        change
            .created_faces
            .iter()
            .copied()
            .collect::<BTreeSet<_>>(),
        change.face_remap.values().flatten().copied().collect()
    );
    let all = result.edges().unwrap();
    for e in &change.selected_edges {
        let entry = all
            .iter()
            .find(|v| v.edge == *e)
            .expect("every selected subsegment must be a real topology edge");
        assert_eq!(
            entry.faces.len(),
            2,
            "cut subsegments must have two opposite face incidences"
        );
    }
    assert_eq!(
        result.vertices.len() as isize - all.len() as isize + result.faces.len() as isize,
        if stats.boundary_edges > 0 { 1 } else { 2 }
    );
    let mut adjacency = BTreeMap::<Id, Vec<Id>>::new();
    for e in all {
        adjacency.entry(e.edge.from).or_default().push(e.edge.to);
        adjacency.entry(e.edge.to).or_default().push(e.edge.from);
    }
    let mut reached = BTreeSet::new();
    let mut pending = vec![result.vertices[0].id];
    while let Some(id) = pending.pop() {
        if reached.insert(id) {
            pending.extend(&adjacency[&id]);
        }
    }
    assert_eq!(
        reached.len(),
        result.vertices.len(),
        "one connected mesh, including every intersection vertex"
    );
}

#[test]
fn two_crossing_diagonals_share_one_center_and_four_real_selected_edges() {
    for reverse in [false, true] {
        let mut source = rectangle();
        if reverse {
            source.flip_normals(&[Id(5)]).unwrap();
        }
        let mut mesh = source.clone();
        let change = mesh.knife(&diagonals(5)).unwrap();
        assert_eq!(change.created_vertices, vec![Id(6)]);
        assert_eq!(mesh.vertex(Id(6)).unwrap().position, [0.; 3]);
        assert_eq!(mesh.faces.len(), 4);
        assert!(mesh.faces.iter().all(|f| f.vertices.len() == 3));
        assert_eq!(
            change.selected_edges,
            vec![edge(1, 6), edge(2, 6), edge(3, 6), edge(4, 6)]
        );
        assert_eq!(change.face_remap[&Id(5)], change.created_faces);
        for f in &mesh.faces {
            assert!(mesh.normal(f).unwrap().z * if reverse { -1. } else { 1. } > 0.99);
        }
        check_graph(&source, &mesh, &change, 4.);
    }
}

#[test]
fn fractional_crossing_forms_four_quads_and_all_boundary_lineages() {
    let source = rectangle();
    let mut mesh = source.clone();
    let cuts = vec![
        cut(5, point(1, 3, 0.5), point(2, 4, 0.5)),
        cut(5, point(1, 2, 0.5), point(3, 4, 0.5)),
    ];
    let change = mesh.knife(&cuts).unwrap();
    assert_eq!(change.created_vertices.len(), 5);
    assert_eq!(mesh.faces.len(), 4);
    assert!(mesh.faces.iter().all(|f| f.vertices.len() == 4));
    assert_eq!(change.selected_edges.len(), 4);
    assert_eq!(change.split_edges.len(), 4);
    assert_eq!(change.removed_edges.len(), 4);
    let center = change
        .created_vertices
        .iter()
        .filter(|id| mesh.vertex(**id).unwrap().position == [0.; 3])
        .count();
    assert_eq!(center, 1);
    check_graph(&source, &mesh, &change, 4.);
}

#[test]
fn multiway_rational_concurrence_is_certified_and_shared_under_cut_order_and_direction() {
    let mut source = rectangle();
    for v in &mut source.vertices {
        v.position[0] = (v.position[0] + 1.) * 0.5;
        v.position[1] = (v.position[1] + 1.) * 0.5;
    }
    let cuts = vec![
        cut(5, vertex(1), vertex(4)),
        cut(5, vertex(2), point(1, 3, 0.5)),
        cut(5, vertex(3), point(1, 2, 0.5)),
    ];
    let mut mesh = source.clone();
    let expected_change = mesh.knife(&cuts).unwrap();
    assert_eq!(
        expected_change.created_vertices.len(),
        3,
        "two boundary points and one shared three-way intersection"
    );
    let center = *expected_change.created_vertices.last().unwrap();
    assert_eq!(
        mesh.vertex(center).unwrap().position,
        [1. / 3., 1. / 3., 0.]
    );
    assert_eq!(expected_change.selected_edges.len(), 6);
    assert_eq!(mesh.faces.len(), 6);
    assert_eq!(
        expected_change
            .selected_edges
            .iter()
            .filter(|e| e.from == center || e.to == center)
            .count(),
        6
    );
    check_graph(&source, &mesh, &expected_change, 1.);
    for order in [[0, 1, 2], [2, 1, 0], [1, 2, 0], [2, 0, 1]] {
        let input: Vec<_> = order
            .iter()
            .map(|i| {
                let mut c = cuts[*i].clone();
                std::mem::swap(&mut c.start, &mut c.end);
                for p in [&mut c.start, &mut c.end] {
                    if let KnifePoint::Edge { edge, .. } = p {
                        std::mem::swap(&mut edge.from, &mut edge.to);
                    }
                }
                c
            })
            .collect();
        let mut candidate = source.clone();
        let change = candidate.knife(&input).unwrap();
        assert_eq!(candidate, mesh);
        assert_eq!(
            serde_json::to_value(change).unwrap(),
            serde_json::to_value(&expected_change).unwrap()
        );
    }
}

#[test]
fn independent_grid_arrangement_has_expected_regions_intersections_and_incidence() {
    for count in 1..=5 {
        let source = rectangle();
        let mut mesh = source.clone();
        let mut cuts = Vec::new();
        for i in 1..=count {
            let t = i as f32 / (count + 1) as f32;
            cuts.push(cut(5, point(1, 3, t), point(2, 4, t)));
            cuts.push(cut(5, point(1, 2, t), point(3, 4, t)));
        }
        let change = mesh.knife(&cuts).unwrap();
        assert_eq!(change.created_vertices.len(), count * 4 + count * count);
        assert_eq!(mesh.faces.len(), (count + 1) * (count + 1));
        assert_eq!(change.selected_edges.len(), 2 * count * (count + 1));
        assert!(mesh.faces.iter().all(|f| f.vertices.len() == 4));
        check_graph(&source, &mesh, &change, 4.);
        let mut reordered = source.clone();
        cuts.reverse();
        assert_eq!(
            serde_json::to_value(reordered.knife(&cuts).unwrap()).unwrap(),
            serde_json::to_value(&change).unwrap()
        );
        assert_eq!(reordered, mesh);
    }
}

#[test]
fn interior_corner_attributes_sample_original_render_fan_and_preserve_material_and_seams() {
    let mut source = rectangle();
    source.faces[0].material_slot = Some(3);
    source
        .uv0
        .insert(Id(5), vec![[0., 0.], [2., 0.], [8., 6.], [0., 1.]]);
    let normals = [[0., 0., 1.], [1., 0., 0.], [0., 1., 0.], [0., 0., -1.]];
    source.corner_normals.insert(Id(5), normals.to_vec());
    let mut mesh = source.clone();
    let change = mesh.knife(&diagonals(5)).unwrap();
    let expected = (Vec3::from(normals[0]) + Vec3::from(normals[2])).normalize();
    for f in &mesh.faces {
        assert_eq!(f.material_slot, Some(3));
        for (i, id) in f.vertices.iter().enumerate() {
            if *id == Id(6) {
                assert_eq!(mesh.uv0[&f.id][i], [4., 3.]);
                assert!(Vec3::from(mesh.corner_normals[&f.id][i]).distance(expected) < 1e-6);
            } else {
                let old = source.faces[0]
                    .vertices
                    .iter()
                    .position(|v| v == id)
                    .unwrap();
                assert_eq!(mesh.uv0[&f.id][i], source.uv0[&Id(5)][old]);
                assert_eq!(mesh.corner_normals[&f.id][i], normals[old]);
            }
        }
    }
    check_graph(&source, &mesh, &change, 4.);
    // This point lies strictly inside the second original render triangle.
    // Its barycentrics at source corners (0,2,3) are (0.25,0.25,0.5).
    // Interpolating either requested chord's UV endpoints gives a different
    // answer, so this checks the original piecewise triangle field directly.
    let mut off_diagonal = source.clone();
    let off_change = off_diagonal
        .knife(&[
            cut(5, point(1, 3, 0.75), point(2, 4, 0.75)),
            cut(5, point(1, 2, 0.25), point(3, 4, 0.25)),
        ])
        .unwrap();
    let intersection = *off_change.created_vertices.last().unwrap();
    assert_eq!(
        off_diagonal.vertex(intersection).unwrap().position,
        [-0.5, 0.5, 0.0]
    );
    let expected_normal = (Vec3::from(normals[0]) * 0.25
        + Vec3::from(normals[2]) * 0.25
        + Vec3::from(normals[3]) * 0.5)
        .normalize();
    for face in &off_diagonal.faces {
        for (i, id) in face.vertices.iter().enumerate() {
            if *id == intersection {
                assert_eq!(off_diagonal.uv0[&face.id][i], [2.0, 2.0]);
                assert!(
                    Vec3::from(off_diagonal.corner_normals[&face.id][i]).distance(expected_normal)
                        < 1e-6
                );
            }
        }
    }
    check_graph(&source, &off_diagonal, &off_change, 4.0);
    let mut unmapped = source;
    unmapped.uv0.clear();
    unmapped.corner_normals.clear();
    unmapped.knife(&diagonals(5)).unwrap();
    assert!(unmapped.uv0.is_empty() && unmapped.corner_normals.is_empty());
}

#[test]
fn closed_cube_neighbors_share_boundary_repairs_and_preserve_signed_volume() {
    let mut source = Mesh::cube("Crossing closed surface", 2.).unwrap();
    source.project_uv0_box(1.).unwrap();
    source.weighted_normals().unwrap();
    let mut mesh = source.clone();
    let cuts = vec![
        cut(9, point(1, 4, 0.5), point(2, 3, 0.5)),
        cut(9, point(1, 2, 0.5), point(3, 4, 0.5)),
    ];
    let change = mesh.knife(&cuts).unwrap();
    assert_eq!(mesh.validate().unwrap().boundary_edges, 0);
    assert!((signed_volume(&mesh) - signed_volume(&source)).abs() < 1e-6);
    assert_eq!(change.face_remap[&Id(9)].len(), 4);
    assert_eq!(change.selected_edges.len(), 4);
    check_graph(&source, &mesh, &change, area(&source));
    assert_eq!(mesh.face(Id(10)).unwrap(), source.face(Id(10)).unwrap());
    for split in &change.split_edges {
        for e in split.replacements {
            assert_eq!(
                mesh.edges()
                    .unwrap()
                    .iter()
                    .find(|entry| entry.edge == e)
                    .unwrap()
                    .faces
                    .len(),
                2
            );
        }
    }
}

#[test]
fn near_distinct_crossings_normal_cancellation_and_allocator_failure_reject_atomically() {
    let source = rectangle();
    let mut near = diagonals(5);
    near.push(cut(
        5,
        point(1, 3, 0.5),
        point(2, 4, f32::from_bits(0.5_f32.to_bits() + 1)),
    ));
    let mut mesh = source.clone();
    assert!(mesh.knife(&near).is_err());
    assert_eq!(mesh, source);
    let mut normal = source.clone();
    normal.corner_normals.insert(
        Id(5),
        vec![[1., 0., 0.], [0., 0., 1.], [-1., 0., 0.], [0., 0., 1.]],
    );
    let before = normal.clone();
    assert!(normal
        .knife(&diagonals(5))
        .unwrap_err()
        .to_string()
        .contains("normal cancels"));
    assert_eq!(normal, before);
    for remaining in 0..=4 {
        let mut value = serde_json::to_value(&source).unwrap();
        value["next_component_id"] = json!(u64::MAX - remaining);
        let mut exhausted: Mesh = serde_json::from_value(value).unwrap();
        let before = exhausted.clone();
        assert!(exhausted.knife(&diagonals(5)).is_err());
        assert_eq!(exhausted, before);
    }
    let mut duplicate = diagonals(5);
    duplicate.push(duplicate[0].clone());
    let mut mesh = source.clone();
    assert!(mesh.knife(&duplicate).is_err());
    assert_eq!(mesh, source);
}

#[test]
fn f32_crossing_collapse_and_face_intersection_budget_fail_without_publishing_vertices() {
    let mut source = Mesh::plane("Large position", 4., 4., 1, 1).unwrap();
    for v in &mut source.vertices {
        v.position[0] += 1_000_000.;
    }
    let cuts = vec![
        cut(5, point(1, 3, 0.5), point(2, 4, 0.5)),
        cut(5, point(1, 2, 0.5), point(3, 4, 0.5)),
        cut(
            5,
            point(1, 3, 0.25),
            point(2, 4, f32::from_bits(0.75_f32.to_bits() + 1)),
        ),
    ];
    let mut mesh = source.clone();
    assert!(mesh.knife(&cuts).is_err());
    assert_eq!(mesh, source);
    let source = rectangle();
    let mut cuts = Vec::new();
    for i in 1..=23 {
        let t = i as f32 / 24.;
        cuts.push(cut(5, point(1, 3, t), point(2, 4, t)));
        cuts.push(cut(5, point(1, 2, t), point(3, 4, t)));
    }
    let mut mesh = source.clone();
    let error = mesh.knife(&cuts).unwrap_err().to_string();
    assert!(error.contains("512"), "{error}");
    assert_eq!(mesh, source);
}

#[test]
fn legacy_single_diagonal_keeps_exact_order_corner_data_and_ids() {
    let mut mesh = rectangle();
    let change = mesh.knife(&[cut(5, vertex(1), vertex(4))]).unwrap();
    assert!(change.created_vertices.is_empty());
    assert_eq!(change.created_faces, vec![Id(6), Id(7)]);
    assert_eq!(mesh.faces[0].vertices, vec![Id(1), Id(2), Id(4)]);
    assert_eq!(mesh.faces[1].vertices, vec![Id(4), Id(3), Id(1)]);
    assert_eq!(change.selected_edges, vec![edge(1, 4)]);
    assert_eq!(mesh.uv0[&Id(6)], vec![[0., 0.], [1., 0.], [1., 1.]]);
    assert_eq!(mesh.uv0[&Id(7)], vec![[1., 1.], [0., 1.], [0., 0.]]);
}

#[test]
fn crossing_command_dry_run_history_save_reopen_replay_and_failed_batch_are_atomic() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreatePlane {
            name: "Crossing history".into(),
            width: 2.,
            length: 2.,
            segments_x: 1,
            segments_y: 1,
        })
        .unwrap();
    let command = Command::Knife {
        object_id: ObjectId(1),
        cuts: diagonals(5),
    };
    let before = scene.summary().unwrap();
    let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    let expected = scene
        .preview_commands(vec![command.clone()])
        .unwrap()
        .digest()
        .unwrap();
    assert_eq!(scene.summary().unwrap(), before);
    assert!(scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![
                command.clone(),
                Command::Rename {
                    object_id: ObjectId(999),
                    name: "Fail".into()
                }
            ],
            false
        )
        .is_err());
    assert_eq!(scene.summary().unwrap(), before);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        journal
    );
    scene.execute(command).unwrap();
    assert_eq!(scene.digest().unwrap(), expected);
    assert_eq!(scene.selection().edges.len(), 4);
    scene.undo().unwrap();
    assert_eq!(scene.summary().unwrap()["digest"], before["digest"]);
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), expected);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("crossings.ezee");
    scene.save(&path).unwrap();
    assert_eq!(Scene::open(path).unwrap().digest().unwrap(), expected);
    assert_eq!(
        scene
            .command_log_file()
            .unwrap()
            .replay()
            .unwrap()
            .digest()
            .unwrap(),
        expected
    );
}
