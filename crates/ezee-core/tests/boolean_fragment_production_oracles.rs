//! Independent math checks over the public G2 fragment ledger.
//!
//! The hand-built integer controls live in `boolean_fragment_oracles.rs` and
//! do not call production code. These tests call the public constructor, then
//! independently recompute area, overlap, constraint coverage, provenance,
//! and closed-loop incidence from its returned records.

use ezee_core::{
    general_boolean_fragment_ledger, GeneralBooleanEventLimits,
    GeneralBooleanFragmentConstraintKind, GeneralBooleanFragmentLedger,
    GeneralBooleanFragmentLimits, GeneralBooleanFragmentVertexKind, GeneralBooleanLimits,
    GeneralBooleanOperand, Mesh,
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

fn construct(left: &Mesh, right: &Mesh) -> GeneralBooleanFragmentLedger {
    general_boolean_fragment_ledger(
        left,
        right,
        GeneralBooleanLimits::default(),
        GeneralBooleanEventLimits::default(),
        GeneralBooleanFragmentLimits::default(),
    )
    .expect("public G2 constructor should accept analytic fixture")
}

fn p2(vertex: &ezee_core::GeneralBooleanFragmentVertex) -> [f64; 2] {
    [vertex.barycentric[1], vertex.barycentric[2]]
}

fn orient(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn edge_key(a: u32, b: u32) -> (u32, u32) {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

fn segment_chain_covers(
    required: ([f64; 2], [f64; 2]),
    edges: &[(u32, [f64; 2], [f64; 2])],
) -> bool {
    let (a, b) = required;
    let scale = (b[0] - a[0]).hypot(b[1] - a[1]).max(1.0);
    let epsilon = 1.0e-12 * scale;
    let use_x = (b[0] - a[0]).abs() >= (b[1] - a[1]).abs();
    let target = if use_x {
        (a[0].min(b[0]), a[0].max(b[0]))
    } else {
        (a[1].min(b[1]), a[1].max(b[1]))
    };
    let mut intervals = edges
        .iter()
        .filter_map(|(_, u, v)| {
            if orient(a, b, *u).abs() > epsilon || orient(a, b, *v).abs() > epsilon {
                return None;
            }
            let interval = if use_x {
                (u[0].min(v[0]), u[0].max(v[0]))
            } else {
                (u[1].min(v[1]), u[1].max(v[1]))
            };
            (interval.1 + epsilon >= target.0 && interval.0 - epsilon <= target.1)
                .then_some(interval)
        })
        .collect::<Vec<_>>();
    intervals.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut covered = target.0;
    for (lo, hi) in intervals {
        if hi + epsilon < covered {
            continue;
        }
        if lo > covered + epsilon {
            return false;
        }
        covered = covered.max(hi);
        if covered + epsilon >= target.1 {
            return true;
        }
    }
    false
}

fn positive_area_overlap(a: [[f64; 2]; 3], b: [[f64; 2]; 3]) -> bool {
    // Exact topology is in the returned PSLG; this f64 SAT is only an
    // independent positive-area overlap guard with a conservative epsilon.
    for triangle in [a, b] {
        for index in 0..3 {
            let p = triangle[index];
            let q = triangle[(index + 1) % 3];
            let nx = -(q[1] - p[1]);
            let ny = q[0] - p[0];
            let project = |r: [f64; 2]| nx * r[0] + ny * r[1];
            let pa = a.map(project);
            let pb = b.map(project);
            let amin = pa.into_iter().fold(f64::INFINITY, f64::min);
            let amax = pa.into_iter().fold(f64::NEG_INFINITY, f64::max);
            let bmin = pb.into_iter().fold(f64::INFINITY, f64::min);
            let bmax = pb.into_iter().fold(f64::NEG_INFINITY, f64::max);
            let epsilon = 1.0e-12 * (amax - amin).max(bmax - bmin).max(1.0);
            if amax <= bmin + epsilon || bmax <= amin + epsilon {
                return false;
            }
        }
    }
    true
}

fn check_triangle_record(record: &ezee_core::GeneralBooleanTriangleFragments, source: &Mesh) {
    assert!(record.frame.max_roundtrip_error.is_finite());
    assert!(record.frame.max_roundtrip_error < 1.0e-10);
    let face = source
        .face(record.source_face_id)
        .expect("record face must retain source provenance");
    assert!((record.triangle_index as usize) + 2 < face.vertices.len());
    let source_corners = [
        face.vertices[0],
        face.vertices[record.triangle_index as usize + 1],
        face.vertices[record.triangle_index as usize + 2],
    ];
    let source_positions = source_corners.map(|id| {
        source
            .vertex(id)
            .expect("source corner must exist")
            .position
            .map(f64::from)
    });
    assert_eq!(record.material_slot, face.material_slot);
    for vertex in &record.vertices {
        assert!(vertex.point.iter().all(|value| value.is_finite()));
        assert!(vertex.barycentric.iter().all(|value| value.is_finite()));
        let barycentric_sum = vertex.barycentric.iter().sum::<f64>();
        assert!((barycentric_sum - 1.0).abs() < 1.0e-10);
        assert!(vertex
            .barycentric
            .iter()
            .all(|weight| *weight >= -1.0e-10 && *weight <= 1.0 + 1.0e-10));
        for axis in 0..3 {
            let expected = source_positions
                .iter()
                .zip(vertex.barycentric)
                .map(|(position, weight)| position[axis] * weight)
                .sum::<f64>();
            assert!((expected - vertex.point[axis]).abs() < 1.0e-9);
        }
        match vertex.kind {
            GeneralBooleanFragmentVertexKind::SourceCorner(id) => {
                assert!(source_corners.contains(&id));
                assert_eq!(
                    vertex.point,
                    source.vertex(id).unwrap().position.map(f64::from)
                );
            }
            GeneralBooleanFragmentVertexKind::Event(_) => {}
        }
    }
    let edges = record
        .fragments
        .iter()
        .flat_map(|fragment| {
            assert!(fragment
                .vertices
                .iter()
                .all(|index| (*index as usize) < record.vertices.len()));
            assert!(fragment.vertices[0] != fragment.vertices[1]);
            assert!(fragment.vertices[1] != fragment.vertices[2]);
            assert!(fragment.vertices[2] != fragment.vertices[0]);
            let points = fragment
                .vertices
                .map(|index| p2(&record.vertices[index as usize]));
            let area = orient(points[0], points[1], points[2]);
            assert!(area > 0.0, "fragment winding/area is invalid: {area}");
            assert!((fragment.normalized_area - 0.5 * area).abs() < 1.0e-10);
            [
                (fragment.vertices[0], points[0], points[1]),
                (fragment.vertices[1], points[1], points[2]),
                (fragment.vertices[2], points[2], points[0]),
            ]
        })
        .collect::<Vec<_>>();
    let area_sum = record
        .fragments
        .iter()
        .map(|fragment| fragment.normalized_area)
        .sum::<f64>();
    assert!((area_sum - 0.5).abs() < 1.0e-10);
    assert!((record.normalized_area_sum - area_sum).abs() < 1.0e-12);
    for (index, first) in record.fragments.iter().enumerate() {
        let a = first
            .vertices
            .map(|vertex| p2(&record.vertices[vertex as usize]));
        for second in &record.fragments[index + 1..] {
            let b = second
                .vertices
                .map(|vertex| p2(&record.vertices[vertex as usize]));
            assert!(
                !positive_area_overlap(a, b),
                "fragments overlap in source triangle"
            );
        }
    }
    for constraint in &record.constraints {
        assert!(constraint
            .vertices
            .iter()
            .all(|index| (*index as usize) < record.vertices.len()));
        let [from, to] = constraint.vertices;
        let required = (
            p2(&record.vertices[from as usize]),
            p2(&record.vertices[to as usize]),
        );
        assert!(
            segment_chain_covers(required, &edges),
            "constraint is not represented by fragment edge chain: {constraint:?}"
        );
    }
    let mut edge_counts = BTreeMap::<(u32, u32), usize>::new();
    for fragment in &record.fragments {
        for edge in [
            edge_key(fragment.vertices[0], fragment.vertices[1]),
            edge_key(fragment.vertices[1], fragment.vertices[2]),
            edge_key(fragment.vertices[2], fragment.vertices[0]),
        ] {
            *edge_counts.entry(edge).or_default() += 1;
        }
    }
    let boundary = record
        .constraints
        .iter()
        .filter_map(|constraint| {
            matches!(
                constraint.kind,
                GeneralBooleanFragmentConstraintKind::SourceBoundary { .. }
            )
            .then_some(edge_key(constraint.vertices[0], constraint.vertices[1]))
        })
        .collect::<BTreeSet<_>>();
    for edge in &boundary {
        assert_eq!(edge_counts.get(edge), Some(&1));
    }
    for (&edge, &count) in &edge_counts {
        assert_eq!(count, if boundary.contains(&edge) { 1 } else { 2 });
    }
    for vertex in &record.vertices {
        let point = p2(vertex);
        for (_, a, b) in &edges {
            if point == *a || point == *b {
                continue;
            }
            let delta = [b[0] - a[0], b[1] - a[1]];
            let length2 = delta[0] * delta[0] + delta[1] * delta[1];
            let parameter = ((point[0] - a[0]) * delta[0] + (point[1] - a[1]) * delta[1]) / length2;
            assert!(
                !(orient(*a, *b, point).abs() < 1.0e-12
                    && parameter > 1.0e-10
                    && parameter < 1.0 - 1.0e-10),
                "unsplit fragment T-junction"
            );
        }
    }
}

fn shifted_cube(name: &str, shift: [f32; 3]) -> Mesh {
    let mut mesh = Mesh::cube(name, 2.0).unwrap();
    for vertex in &mut mesh.vertices {
        vertex.position[0] += shift[0];
        vertex.position[1] += shift[1];
        vertex.position[2] += shift[2];
    }
    mesh
}

#[test]
fn production_persisted_quad_fans_cover_each_source_triangle_with_provenance() {
    let left = shifted_cube("left", [0.0, 0.0, 0.0]);
    let right = shifted_cube("right", [5.0, 0.0, 0.0]);
    let ledger = construct(&left, &right);
    assert!(ledger.complete);
    assert_eq!(ledger.triangles.len(), 24);
    assert_eq!(ledger.fragment_count, 24);
    for record in &ledger.triangles {
        let source = match record.operand {
            GeneralBooleanOperand::Left => &left,
            GeneralBooleanOperand::Right => &right,
        };
        check_triangle_record(record, source);
        assert_eq!(record.vertices.len(), 3);
        assert_eq!(record.fragments.len(), 1);
        assert_eq!(record.constraints.len(), 3);
        assert!(record.constraints.iter().all(|constraint| matches!(
            constraint.kind,
            GeneralBooleanFragmentConstraintKind::SourceBoundary { .. }
        )));
    }
}

#[test]
fn production_interior_intersection_segments_form_a_closed_loop() {
    let left = shifted_cube("left", [0.0, 0.0, 0.0]);
    let right = shifted_cube("right", [0.8, 0.4, 0.2]);
    let ledger = construct(&left, &right);
    assert!(ledger.complete);
    assert_eq!(ledger.triangles.len(), 24);
    assert!(ledger.fragment_count > ledger.triangles.len());
    for record in &ledger.triangles {
        let source = match record.operand {
            GeneralBooleanOperand::Left => &left,
            GeneralBooleanOperand::Right => &right,
        };
        check_triangle_record(record, source);
    }
    assert!(ledger
        .triangles
        .iter()
        .any(
            |record| record.constraints.iter().any(|constraint| matches!(
                constraint.kind,
                GeneralBooleanFragmentConstraintKind::Intersection { .. }
            ))
        ));
    let mut edge_occurrences = BTreeMap::<(u32, u32), usize>::new();
    for record in &ledger.triangles {
        for constraint in &record.constraints {
            if let GeneralBooleanFragmentConstraintKind::Intersection { event_ids, .. } =
                constraint.kind
            {
                *edge_occurrences
                    .entry(edge_key(event_ids[0], event_ids[1]))
                    .or_default() += 1;
            }
        }
    }
    assert!(edge_occurrences.len() >= 3);
    assert!(edge_occurrences.values().all(|count| *count == 2));
    let mut adjacency = BTreeMap::<u32, BTreeSet<u32>>::new();
    for &(a, b) in edge_occurrences.keys() {
        adjacency.entry(a).or_default().insert(b);
        adjacency.entry(b).or_default().insert(a);
    }
    assert!(adjacency.values().all(|neighbors| neighbors.len() == 2));
    let start = *adjacency.keys().next().unwrap();
    let mut seen = BTreeSet::new();
    let mut queue = VecDeque::from([start]);
    while let Some(event) = queue.pop_front() {
        if seen.insert(event) {
            queue.extend(adjacency[&event].iter().copied());
        }
    }
    assert_eq!(
        seen.len(),
        adjacency.len(),
        "intersection segments must be one closed loop"
    );
}

#[test]
fn production_replay_is_byte_stable_for_the_closed_loop_fixture() {
    let left = shifted_cube("left", [0.0, 0.0, 0.0]);
    let right = shifted_cube("right", [0.8, 0.4, 0.2]);
    let first = construct(&left, &right);
    let second = construct(&left, &right);
    assert_eq!(first, second);
    assert_eq!(
        serde_json::to_vec(&first).unwrap(),
        serde_json::to_vec(&second).unwrap()
    );
}

#[test]
fn production_closed_loop_strictly_inside_one_source_triangle_preserves_both_regions() {
    let positions = [[0, 0, 0], [16, 0, 0], [0, 16, 0], [0, 0, -16]];
    let faces = [[1, 2, 3], [1, 4, 2], [1, 3, 4], [2, 4, 3]];
    let left: Mesh = serde_json::from_value(json!({
        "name": "large-tetra",
        "vertices": positions.iter().enumerate().map(|(index, position)| json!({
            "id":index+1,"position":position
        })).collect::<Vec<_>>(),
        "faces": faces.iter().enumerate().map(|(index,corners)|json!({
            "id":index+5,"vertices":corners
        })).collect::<Vec<_>>(),
        "uv0":{},"corner_normals":{},"next_component_id":9
    }))
    .unwrap();
    left.validate().unwrap();
    let right = shifted_cube("small-straddling-cube", [4.0, 4.0, 0.0]);
    let ledger = construct(&left, &right);
    let record = ledger
        .triangles
        .iter()
        .find(|record| {
            record.operand == GeneralBooleanOperand::Left && record.source_face_id.0 == 5
        })
        .expect("large horizontal triangle");
    check_triangle_record(record, &left);
    let mut event_degree = BTreeMap::<u32, usize>::new();
    for constraint in &record.constraints {
        if let GeneralBooleanFragmentConstraintKind::Intersection { event_ids, .. } =
            constraint.kind
        {
            for event in event_ids {
                *event_degree.entry(event).or_default() += 1;
            }
            for index in constraint.vertices {
                let vertex = &record.vertices[index as usize];
                assert!(vertex.barycentric.iter().all(|weight| *weight > 0.0));
                assert_eq!(vertex.point[2], 0.0);
            }
        }
    }
    assert_eq!(event_degree.len(), 8);
    assert!(event_degree.values().all(|degree| *degree == 2));
    let mut inner_area = 0.0;
    let mut outer_area = 0.0;
    for fragment in &record.fragments {
        let points = fragment
            .vertices
            .map(|index| record.vertices[index as usize].point);
        let centroid = [
            points.iter().map(|p| p[0]).sum::<f64>() / 3.0,
            points.iter().map(|p| p[1]).sum::<f64>() / 3.0,
        ];
        if (3.0..5.0).contains(&centroid[0]) && (3.0..5.0).contains(&centroid[1]) {
            assert!(points
                .iter()
                .all(|p| (3.0..=5.0).contains(&p[0]) && (3.0..=5.0).contains(&p[1])));
            inner_area += fragment.normalized_area;
        } else {
            outer_area += fragment.normalized_area;
        }
    }
    // The 16x16 right source triangle has area 128. The complete source
    // triangulation retains the 2x2 loop interior and the area-124 exterior.
    assert!((inner_area - 4.0 / 256.0).abs() < 1.0e-12);
    assert!((outer_area - 124.0 / 256.0).abs() < 1.0e-12);
}
