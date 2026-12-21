use ezee_core::{
    boolean_general_mesh_result, general_boolean_output_audit, general_boolean_result,
    general_boolean_source_audit, GeneralBooleanMeshCandidateLimits, GeneralBooleanOperand,
    GeneralBooleanOutputLimits, GeneralBooleanResultLimits, GeneralBooleanResultOperation,
    GeneralBooleanSourceAuditLimits, GeneralBooleanSourceAuditPolicy, Mesh,
};
use serde_json::json;

fn rotated_prism() -> Mesh {
    let mut mesh = Mesh::cube("rotated prism", 2.0).unwrap();
    let (sine, cosine) = 0.5_f32.sin_cos();
    for vertex in &mut mesh.vertices {
        let [x, y, z] = vertex.position;
        vertex.position = [
            x * cosine - y * sine + 0.75,
            x * sine + y * cosine + 0.25,
            z + 0.25,
        ];
    }
    mesh.validate().unwrap();
    mesh
}

fn polygon_area(points: &[[f64; 2]]) -> f64 {
    points
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let b = points[(i + 1) % points.len()];
            a[0] * b[1] - a[1] * b[0]
        })
        .sum::<f64>()
        .abs()
        * 0.5
}

fn clipped_square_area(mut polygon: Vec<[f64; 2]>) -> f64 {
    // Independent 2D convex polygon clipping. The production constructor uses
    // 3D triangle events and fragments, not this rectangle half-space oracle.
    for (axis, bound, high) in [
        (0, -1.0, false),
        (0, 1.0, true),
        (1, -1.0, false),
        (1, 1.0, true),
    ] {
        let mut clipped = Vec::new();
        for (i, a) in polygon.iter().enumerate() {
            let b = polygon[(i + 1) % polygon.len()];
            let inside = |p: [f64; 2]| {
                if high {
                    p[axis] <= bound
                } else {
                    p[axis] >= bound
                }
            };
            if inside(*a) {
                clipped.push(*a);
            }
            if inside(*a) != inside(b) {
                let ratio = (bound - a[axis]) / (b[axis] - a[axis]);
                clipped.push(std::array::from_fn(|k| a[k] + ratio * (b[k] - a[k])));
            }
        }
        polygon = clipped;
    }
    polygon_area(&polygon)
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|k| a[k] - b[k])
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|k| a[k] * b[k]).sum()
}
fn winding(mesh: &Mesh, point: [f64; 3]) -> f64 {
    mesh.faces
        .iter()
        .map(|face| {
            let [a, b, c] = [face.vertices[0], face.vertices[1], face.vertices[2]]
                .map(|id| sub(mesh.vertex(id).unwrap().position.map(f64::from), point));
            let [la, lb, lc] = [a, b, c].map(|p| dot(p, p).sqrt());
            2.0 * dot(a, cross(b, c))
                .atan2(la * lb * lc + dot(a, b) * lc + dot(b, c) * la + dot(c, a) * lb)
        })
        .sum::<f64>()
        / (4.0 * std::f64::consts::PI)
}

#[test]
fn represented_rotated_prism_is_not_a_self_intersecting_source() {
    let mesh = rotated_prism();
    let audit = general_boolean_source_audit(
        &mesh,
        GeneralBooleanOperand::Left,
        GeneralBooleanSourceAuditLimits::default(),
        GeneralBooleanSourceAuditPolicy::ReportFindings,
    )
    .unwrap();
    assert!(audit.findings.is_empty(), "{:#?}", audit.findings);
}

#[test]
fn transverse_rotated_prisms_produce_an_editable_runtime_mesh() {
    let left = Mesh::cube("rotated target", 2.0).unwrap();
    let right = rotated_prism();
    let polygon = right.vertices[..4]
        .iter()
        .map(|vertex| [f64::from(vertex.position[0]), f64::from(vertex.position[1])])
        .collect::<Vec<_>>();
    let intersection_volume = clipped_square_area(polygon.clone()) * 1.75;
    let right_volume = polygon_area(&polygon) * 2.0;
    for operation in [
        GeneralBooleanResultOperation::Union,
        GeneralBooleanResultOperation::Intersection,
        GeneralBooleanResultOperation::Difference,
    ] {
        let result = boolean_general_mesh_result(
            &left,
            &right,
            operation,
            GeneralBooleanMeshCandidateLimits::default(),
        )
        .unwrap_or_else(|error| panic!("{operation:?} rotated runtime result: {error}"));
        assert_eq!(result.mesh.validate().unwrap().boundary_edges, 0);
        let expected_volume = match operation {
            GeneralBooleanResultOperation::Union => 8.0 + right_volume - intersection_volume,
            GeneralBooleanResultOperation::Intersection => intersection_volume,
            GeneralBooleanResultOperation::Difference => 8.0 - intersection_volume,
        };
        assert!(
            (result.occupied_volume - expected_volume).abs() < 2.0e-6,
            "{operation:?} volume {} expected {expected_volume}",
            result.occupied_volume
        );
        for point in [
            [0.0, 0.0, 0.0],
            [-0.8, -0.8, 0.0],
            [1.6, 0.2, 0.2],
            [1.8, 1.3, 0.0],
            [0.0, 0.0, 1.1],
            [0.0, 0.0, -0.9],
            [0.9, 0.9, 0.0],
        ] {
            let in_left = point.iter().all(|value| *value > -1.0 && *value < 1.0);
            let in_right = point[2] > -0.75
                && point[2] < 1.25
                && polygon.iter().enumerate().all(|(i, a)| {
                    let b = polygon[(i + 1) % polygon.len()];
                    (b[0] - a[0]) * (point[1] - a[1]) - (b[1] - a[1]) * (point[0] - a[0]) > 0.0
                });
            let expected = match operation {
                GeneralBooleanResultOperation::Union => in_left || in_right,
                GeneralBooleanResultOperation::Intersection => in_left && in_right,
                GeneralBooleanResultOperation::Difference => in_left && !in_right,
            };
            let actual = winding(&result.mesh, point);
            assert!(
                (actual - if expected { 1.0 } else { 0.0 }).abs() < 2.0e-6,
                "{operation:?} membership at {point:?}: {actual}"
            );
        }
    }
}

#[test]
fn rounded_rotated_union_has_only_prescribed_source_contacts() {
    let left = Mesh::cube("rotated target", 2.0).unwrap();
    let right = rotated_prism();
    let result = general_boolean_result(
        &left,
        &right,
        GeneralBooleanResultOperation::Union,
        GeneralBooleanResultLimits::default(),
    )
    .unwrap();
    let output = general_boolean_output_audit(
        &left,
        &right,
        &result,
        GeneralBooleanOutputLimits::default(),
    )
    .unwrap();
    let count = output.positions_f32.len();
    let mesh: Mesh = serde_json::from_value(json!({
        "name":"represented rotated union",
        "vertices": output.positions_f32.iter().enumerate().map(|(i,p)|json!({"id":i+1,"position":p})).collect::<Vec<_>>(),
        "faces": result.triangles.iter().enumerate().map(|(i,t)|json!({"id":count+i+1,"vertices":t.vertices.map(|v|v as usize+1)})).collect::<Vec<_>>(),
        "next_component_id": count+result.triangles.len()+1,
    })).unwrap();
    let audit = general_boolean_source_audit(
        &mesh,
        GeneralBooleanOperand::Left,
        GeneralBooleanSourceAuditLimits::default(),
        GeneralBooleanSourceAuditPolicy::ReportFindings,
    )
    .unwrap();
    for finding in &audit.findings {
        eprintln!(
            "finding {finding:?}: left={:?}; right={:?}",
            mesh.positions(mesh.face(finding.source_face_a).unwrap())
                .unwrap(),
            mesh.positions(mesh.face(finding.source_face_b).unwrap())
                .unwrap()
        );
    }
    assert!(
        audit.findings.is_empty(),
        "{} unsupported rounded pairs",
        audit.findings.len()
    );
}
