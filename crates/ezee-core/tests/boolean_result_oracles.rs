//! Independent analytic controls and public f64 G3 result oracles.
//!
//! The controls do not call a result constructor. They encode set membership,
//! volume identities, and oriented edge incidence from integer/dyadic fixtures.
//! A passing control therefore remains useful when the production result API or
//! triangulation implementation changes.

use ezee_core::{
    general_boolean_result, GeneralBooleanOperand, GeneralBooleanResult,
    GeneralBooleanResultLimits, GeneralBooleanResultOperation, Mesh,
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

fn mesh_box(bounds: Box3) -> Mesh {
    let mut mesh = Mesh::cube("analytic box", 1.0).unwrap();
    for vertex in &mut mesh.vertices {
        vertex.position = std::array::from_fn(|axis| {
            (bounds.min[axis]
                + (f64::from(vertex.position[axis]) + 0.5) * (bounds.max[axis] - bounds.min[axis]))
                as f32
        });
    }
    mesh
}

fn mesh_tetra(side: f32, offset: [f32; 3]) -> Mesh {
    let positions = [
        offset,
        [offset[0] + side, offset[1], offset[2]],
        [offset[0], offset[1] + side, offset[2]],
        [offset[0], offset[1], offset[2] + side],
    ];
    let faces = [[1, 3, 2], [1, 2, 4], [1, 4, 3], [2, 3, 4]];
    serde_json::from_value(json!({
        "name":"analytic tetra",
        "vertices":positions.iter().enumerate().map(|(index,position)|json!({"id":index+1,"position":position})).collect::<Vec<_>>(),
        "faces":faces.iter().enumerate().map(|(index,corners)|json!({"id":index+5,"vertices":corners})).collect::<Vec<_>>(),
        "next_component_id":9
    })).unwrap()
}

fn merge_meshes(left: &Mesh, right: &Mesh, reverse_right: bool) -> Mesh {
    let mut document = serde_json::to_value(left).unwrap();
    let right_document = serde_json::to_value(right).unwrap();
    let offset = document["next_component_id"].as_u64().unwrap();
    for vertex in &right.vertices {
        document["vertices"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":vertex.id.0+offset,"position":vertex.position}));
    }
    for face in &right.faces {
        let mut corners = face
            .vertices
            .iter()
            .map(|id| id.0 + offset)
            .collect::<Vec<_>>();
        if reverse_right {
            corners.reverse();
        }
        document["faces"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":face.id.0+offset,"vertices":corners}));
    }
    document["next_component_id"] =
        (offset + right_document["next_component_id"].as_u64().unwrap()).into();
    serde_json::from_value(document).unwrap()
}

fn construct_result(
    left: &Mesh,
    right: &Mesh,
    operation: GeneralBooleanResultOperation,
) -> GeneralBooleanResult {
    let before = (
        serde_json::to_vec(left).unwrap(),
        serde_json::to_vec(right).unwrap(),
    );
    let result = general_boolean_result(
        left,
        right,
        operation,
        GeneralBooleanResultLimits::default(),
    );
    assert_eq!(serde_json::to_vec(left).unwrap(), before.0);
    assert_eq!(serde_json::to_vec(right).unwrap(), before.1);
    result.unwrap_or_else(|error| panic!("{operation:?} rejected analytic fixture: {error}"))
}

fn assert_empty_result(left: &Mesh, right: &Mesh, operation: GeneralBooleanResultOperation) {
    let before = (
        serde_json::to_vec(left).unwrap(),
        serde_json::to_vec(right).unwrap(),
    );
    let error = general_boolean_result(
        left,
        right,
        operation,
        GeneralBooleanResultLimits::default(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("empty result"), "{error}");
    assert_eq!(serde_json::to_vec(left).unwrap(), before.0);
    assert_eq!(serde_json::to_vec(right).unwrap(), before.1);
}

fn result_surface(result: &GeneralBooleanResult) -> Surface {
    Surface {
        points: result.vertices.iter().map(|vertex| vertex.point).collect(),
        triangles: result
            .triangles
            .iter()
            .map(|triangle| triangle.vertices.map(|index| index as usize))
            .collect(),
    }
}

fn check_result(
    result: &GeneralBooleanResult,
    expected_volume: f64,
    expected_components: usize,
    left_contains: impl Fn([f64; 3]) -> bool,
    right_contains: impl Fn([f64; 3]) -> bool,
    samples: &[[f64; 3]],
) {
    let surface = result_surface(result);
    check_surface(&surface, expected_volume, expected_components);
    assert!(result.complete);
    assert!(!result.output_geometry_qualified);
    assert!((result.signed_volume - surface_volume(&surface)).abs() < 1.0e-10);
    for &point in samples {
        let left = left_contains(point);
        let right = right_contains(point);
        let expected = match result.operation {
            GeneralBooleanResultOperation::Union => left || right,
            GeneralBooleanResultOperation::Intersection => left && right,
            GeneralBooleanResultOperation::Difference => left && !right,
        };
        let winding = surface_winding(&surface, point);
        let expected_winding = if expected { 1.0 } else { 0.0 };
        assert!(
            (winding - expected_winding).abs() < 1.0e-9,
            "membership at {point:?}: winding {winding}, expected {expected}"
        );
    }
    for decision in &result.decisions {
        let other_inside = match decision.operand {
            GeneralBooleanOperand::Left => right_contains(decision.sample),
            GeneralBooleanOperand::Right => left_contains(decision.sample),
        };
        assert_eq!(
            decision.other_inside, other_inside,
            "decision {:?} at {:?}",
            decision.operand, decision.sample
        );
        let retained = match result.operation {
            GeneralBooleanResultOperation::Union => !other_inside,
            GeneralBooleanResultOperation::Intersection => other_inside,
            GeneralBooleanResultOperation::Difference => match decision.operand {
                GeneralBooleanOperand::Left => !other_inside,
                GeneralBooleanOperand::Right => other_inside,
            },
        };
        assert_eq!(decision.retained, retained);
        assert_eq!(
            decision.reversed,
            retained
                && result.operation == GeneralBooleanResultOperation::Difference
                && decision.operand == GeneralBooleanOperand::Right
        );
    }
    assert_eq!(
        result.triangles.len(),
        result
            .decisions
            .iter()
            .filter(|decision| decision.retained)
            .count()
    );
}

fn sample_grid() -> Vec<[f64; 3]> {
    let coordinates = [
        -3.875, -1.375, -0.875, -0.375, 0.125, 0.625, 1.125, 1.625, 2.125, 4.375, 5.125, 6.125,
    ];
    let mut points = Vec::new();
    for &x in &coordinates {
        for &y in &coordinates {
            for &z in &coordinates {
                points.push([x, y, z]);
            }
        }
    }
    points
}

#[derive(Clone, Debug)]
struct Surface {
    points: Vec<[f64; 3]>,
    triangles: Vec<[usize; 3]>,
}

fn fsub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|axis| a[axis] - b[axis])
}

fn fdot(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|axis| a[axis] * b[axis]).sum()
}

fn fcross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn surface_volume(surface: &Surface) -> f64 {
    surface
        .triangles
        .iter()
        .map(|triangle| {
            let [a, b, c] = triangle.map(|index| surface.points[index]);
            fdot(a, fcross(b, c)) / 6.0
        })
        .sum()
}

fn surface_winding(surface: &Surface, point: [f64; 3]) -> f64 {
    // Signed solid angle (atan2 form), independent of production's finite-ray
    // parity classifier. Callers keep samples well away from all boundaries.
    let solid_angle = surface
        .triangles
        .iter()
        .map(|triangle| {
            let [a, b, c] = triangle.map(|index| fsub(surface.points[index], point));
            let la = fdot(a, a).sqrt();
            let lb = fdot(b, b).sqrt();
            let lc = fdot(c, c).sqrt();
            let numerator = fdot(a, fcross(b, c));
            let denominator = la * lb * lc + fdot(a, b) * lc + fdot(b, c) * la + fdot(c, a) * lb;
            2.0 * numerator.atan2(denominator)
        })
        .sum::<f64>();
    solid_angle / (4.0 * std::f64::consts::PI)
}

fn check_surface(surface: &Surface, expected_volume: f64, expected_components: usize) {
    assert!(surface
        .points
        .iter()
        .flatten()
        .all(|coordinate| coordinate.is_finite()));
    assert!(!surface.triangles.is_empty());
    let mut incidence = BTreeMap::<(usize, usize), Vec<(usize, usize)>>::new();
    let mut duplicate = BTreeSet::new();
    for triangle in &surface.triangles {
        assert!(triangle.iter().all(|index| *index < surface.points.len()));
        let [a, b, c] = triangle.map(|index| surface.points[index]);
        assert!(
            fdot(
                fcross(fsub(b, a), fsub(c, a)),
                fcross(fsub(b, a), fsub(c, a))
            ) > 1.0e-20
        );
        let mut canonical = *triangle;
        canonical.sort_unstable();
        assert!(
            duplicate.insert(canonical),
            "duplicate triangle regardless of winding"
        );
        for edge in 0..3 {
            let from = triangle[edge];
            let to = triangle[(edge + 1) % 3];
            incidence
                .entry(edge_key(from, to))
                .or_default()
                .push((from, to));
        }
    }
    assert!(
        incidence
            .values()
            .all(|uses| uses.len() == 2 && uses[0].0 == uses[1].1 && uses[0].1 == uses[1].0),
        "surface must have exactly two opposite uses of every edge"
    );
    let measured = surface_volume(surface);
    let tolerance = 1.0e-9 * expected_volume.abs().max(1.0);
    assert!(
        (measured - expected_volume).abs() < tolerance,
        "volume {measured}, expected {expected_volume}"
    );
    assert_eq!(
        connected_components(
            &surface
                .triangles
                .iter()
                .copied()
                .map(Tri)
                .collect::<Vec<_>>()
        ),
        expected_components
    );
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
struct P3 {
    x: i64,
    y: i64,
    z: i64,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
struct Tri([usize; 3]);

fn sub(a: P3, b: P3) -> P3 {
    P3 {
        x: a.x - b.x,
        y: a.y - b.y,
        z: a.z - b.z,
    }
}

fn cross(a: P3, b: P3) -> P3 {
    P3 {
        x: a.y * b.z - a.z * b.y,
        y: a.z * b.x - a.x * b.z,
        z: a.x * b.y - a.y * b.x,
    }
}

fn dot(a: P3, b: P3) -> i128 {
    i128::from(a.x) * i128::from(b.x)
        + i128::from(a.y) * i128::from(b.y)
        + i128::from(a.z) * i128::from(b.z)
}

fn orient6(a: P3, b: P3, c: P3, d: P3) -> i128 {
    dot(sub(b, a), cross(sub(c, a), sub(d, a)))
}

fn signed_tetra_volume6(vertices: [P3; 4]) -> i128 {
    orient6(vertices[0], vertices[1], vertices[2], vertices[3])
}

fn tetra_contains(point: P3, tetra: [P3; 4]) -> bool {
    let whole = signed_tetra_volume6(tetra);
    if whole == 0 {
        return false;
    }
    let signs = [
        orient6(point, tetra[1], tetra[2], tetra[3]),
        orient6(tetra[0], point, tetra[2], tetra[3]),
        orient6(tetra[0], tetra[1], point, tetra[3]),
        orient6(tetra[0], tetra[1], tetra[2], point),
    ];
    signs
        .iter()
        .all(|sign| *sign == 0 || sign.signum() == whole.signum())
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Box3 {
    min: [f64; 3],
    max: [f64; 3],
}

impl Box3 {
    fn volume(self) -> f64 {
        (0..3).map(|axis| self.max[axis] - self.min[axis]).product()
    }

    fn contains(self, point: [f64; 3]) -> bool {
        (0..3).all(|axis| point[axis] >= self.min[axis] && point[axis] <= self.max[axis])
    }

    fn strict_contains(self, point: [f64; 3]) -> bool {
        (0..3).all(|axis| point[axis] > self.min[axis] && point[axis] < self.max[axis])
    }

    fn intersection(self, other: Self) -> Option<Self> {
        let min = std::array::from_fn(|axis| self.min[axis].max(other.min[axis]));
        let max = std::array::from_fn(|axis| self.max[axis].min(other.max[axis]));
        (0..3)
            .all(|axis| max[axis] > min[axis])
            .then_some(Self { min, max })
    }
}

fn edge_key(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

fn cube_shell(offset: usize, reverse: bool) -> (Vec<P3>, Vec<Tri>) {
    let mut vertices = vec![
        P3 {
            x: -1,
            y: -1,
            z: -1,
        },
        P3 { x: 1, y: -1, z: -1 },
        P3 { x: 1, y: 1, z: -1 },
        P3 { x: -1, y: 1, z: -1 },
        P3 { x: -1, y: -1, z: 1 },
        P3 { x: 1, y: -1, z: 1 },
        P3 { x: 1, y: 1, z: 1 },
        P3 { x: -1, y: 1, z: 1 },
    ];
    let mut triangles = vec![
        [0, 2, 1],
        [0, 3, 2], // z = -1
        [4, 5, 6],
        [4, 6, 7], // z = +1
        [0, 7, 3],
        [0, 4, 7], // x = -1
        [1, 2, 6],
        [1, 6, 5], // x = +1
        [0, 1, 5],
        [0, 5, 4], // y = -1
        [3, 7, 6],
        [3, 6, 2], // y = +1
    ]
    .into_iter()
    .map(Tri)
    .collect::<Vec<_>>();
    if reverse {
        for triangle in &mut triangles {
            triangle.0.swap(1, 2);
        }
    }
    for vertex in &mut vertices {
        vertex.x += (offset * 4) as i64;
    }
    (vertices, triangles)
}

fn incidence(vertices: &[P3], triangles: &[Tri]) -> BTreeMap<(usize, usize), Vec<(usize, usize)>> {
    let mut edges = BTreeMap::new();
    for triangle in triangles {
        for index in 0..3 {
            let from = triangle.0[index];
            let to = triangle.0[(index + 1) % 3];
            assert_ne!(vertices[from], vertices[to]);
            edges
                .entry(edge_key(from, to))
                .or_insert_with(Vec::new)
                .push((from, to));
        }
    }
    edges
}

fn connected_components(triangles: &[Tri]) -> usize {
    let mut adjacency = BTreeMap::<usize, BTreeSet<usize>>::new();
    for triangle in triangles {
        for index in 0..3 {
            let a = triangle.0[index];
            let b = triangle.0[(index + 1) % 3];
            adjacency.entry(a).or_default().insert(b);
            adjacency.entry(b).or_default().insert(a);
        }
    }
    let mut remaining = adjacency.keys().copied().collect::<BTreeSet<_>>();
    let mut components = 0;
    while let Some(start) = remaining.pop_first() {
        components += 1;
        let mut queue = VecDeque::from([start]);
        while let Some(vertex) = queue.pop_front() {
            for neighbor in &adjacency[&vertex] {
                if remaining.remove(neighbor) {
                    queue.push_back(*neighbor);
                }
            }
        }
    }
    components
}

fn operation_volumes(left: Box3, right: Box3) -> (f64, f64, f64, f64) {
    let left_volume = left.volume();
    let right_volume = right.volume();
    let intersection = left.intersection(right).map_or(0.0, Box3::volume);
    (
        left_volume + right_volume - intersection,
        intersection,
        left_volume - intersection,
        right_volume - intersection,
    )
}

/// Compare an algebraic volume identity against the result's diagnostic
/// witnesses. The propagated witness is intentionally treated as a tolerance
/// here, rather than as a publication certificate (that gate remains false).
fn assert_volume_identity(
    label: &str,
    lhs: f64,
    rhs: f64,
    expected: f64,
    witnesses: &[&GeneralBooleanResult],
) {
    let scale = lhs.abs().max(rhs.abs()).max(expected.abs()).max(1.0);
    let witness_radius = witnesses
        .iter()
        .map(|result| {
            result
                .propagated_error_bound
                .max(result.volume_error_bound)
                .max(result.classification_error_bound + result.stitching_error_bound)
        })
        .sum::<f64>();
    let roundoff_radius = 128.0 * f64::EPSILON * scale;
    let tolerance = (2.0 * witness_radius + roundoff_radius).max(1.0e-10 * scale);
    let residual = lhs + rhs - expected;
    assert!(
        residual.abs() <= tolerance,
        "{label}: residual {residual} exceeds interval radius {tolerance} (lhs {lhs}, rhs {rhs}, expected {expected})"
    );
}

fn assert_membership_identity(
    label: &str,
    result: &GeneralBooleanResult,
    left_contains: impl Fn([f64; 3]) -> bool,
    right_contains: impl Fn([f64; 3]) -> bool,
    samples: &[[f64; 3]],
) {
    let surface = result_surface(result);
    for &point in samples {
        let left = left_contains(point);
        let right = right_contains(point);
        let expected = match result.operation {
            GeneralBooleanResultOperation::Union => left || right,
            GeneralBooleanResultOperation::Intersection => left && right,
            GeneralBooleanResultOperation::Difference => left && !right,
        };
        let winding = surface_winding(&surface, point);
        let expected_winding = if expected { 1.0 } else { 0.0 };
        assert!(
            (winding - expected_winding).abs() < 1.0e-9,
            "{label} membership at {point:?}: winding {winding}, expected {expected}"
        );
    }
}

#[test]
fn transverse_tetra_cube_reference_has_exact_membership_and_volume() {
    // Coordinates are doubled integers: the tetra is physical side length 8,
    // while the cube spans [0.5,1.5]x[0.5,1.5]x[-1,1]. Its base plane z=0
    // cuts the cube sides, but its sloping face is outside the cube. Thus the
    // intersection volume is the unit prism [0.5,1.5]^2 x [0,1].
    let tetra = [
        P3 { x: 0, y: 0, z: 0 },
        P3 { x: 16, y: 0, z: 0 },
        P3 { x: 0, y: 16, z: 0 },
        P3 { x: 0, y: 0, z: 16 },
    ];
    assert_eq!(signed_tetra_volume6(tetra), 4096);
    let cube = Box3 {
        min: [0.5, 0.5, -1.0],
        max: [1.5, 1.5, 1.0],
    };
    assert!((cube.volume() - 2.0).abs() < 1.0e-12);
    let samples = [
        ([1.0, 1.0, 0.0], true, true),
        ([1.0, 1.0, -0.5], true, false),
        ([1.0, 1.0, 0.5], true, true),
        ([2.0, 2.0, 0.0], false, true),
    ];
    for (point, in_cube, in_tetra) in samples {
        let doubled = P3 {
            x: (point[0] * 2.0) as i64,
            y: (point[1] * 2.0) as i64,
            z: (point[2] * 2.0) as i64,
        };
        assert_eq!(cube.contains(point), in_cube);
        assert_eq!(tetra_contains(doubled, tetra), in_tetra);
    }
    // The overlap is exactly one physical unit of volume.
    let overlap = Box3 {
        min: [0.5, 0.5, 0.0],
        max: [1.5, 1.5, 1.0],
    };
    assert_eq!(overlap.volume(), 1.0);
}

#[test]
fn box_operation_truth_tables_cover_disjoint_overlap_nested_and_touching() {
    let cases = [
        (
            "disjoint",
            Box3 {
                min: [0.0; 3],
                max: [2.0; 3],
            },
            Box3 {
                min: [3.0; 3],
                max: [5.0; 3],
            },
            [16.0, 0.0, 8.0, 8.0],
        ),
        (
            "overlap",
            Box3 {
                min: [0.0; 3],
                max: [2.0; 3],
            },
            Box3 {
                min: [1.0; 3],
                max: [3.0; 3],
            },
            [15.0, 1.0, 7.0, 7.0],
        ),
        (
            "nested",
            Box3 {
                min: [0.0; 3],
                max: [4.0; 3],
            },
            Box3 {
                min: [1.0; 3],
                max: [3.0; 3],
            },
            [64.0, 8.0, 56.0, 0.0],
        ),
        (
            "touching",
            Box3 {
                min: [0.0; 3],
                max: [2.0; 3],
            },
            Box3 {
                min: [2.0; 3],
                max: [4.0; 3],
            },
            [16.0, 0.0, 8.0, 8.0],
        ),
    ];
    for (name, left, right, expected) in cases {
        let actual = operation_volumes(left, right);
        let actual = [actual.0, actual.1, actual.2, actual.3];
        for (measured, expected) in actual.into_iter().zip(expected) {
            assert!(
                (measured - expected).abs() < 1.0e-12,
                "{name}: {measured} != {expected}"
            );
        }
        assert!(!left.strict_contains(left.min));
        assert!(left.contains(left.min));
    }
}

#[test]
fn oriented_cube_shells_have_closed_opposite_incidence_and_expected_components() {
    let (left_vertices, left_triangles) = cube_shell(0, false);
    let (right_vertices, right_triangles) = cube_shell(1, false);
    let mut vertices = left_vertices;
    vertices.extend(right_vertices);
    let mut triangles = left_triangles;
    triangles.extend(
        right_triangles
            .into_iter()
            .map(|triangle| Tri(triangle.0.map(|index| index + 8))),
    );
    let edges = incidence(&vertices, &triangles);
    assert_eq!(edges.len(), 36);
    assert!(edges
        .values()
        .all(|uses| { uses.len() == 2 && uses[0].0 == uses[1].1 && uses[0].1 == uses[1].0 }));
    assert_eq!(connected_components(&triangles), 2);
}

#[test]
fn nested_shell_reference_subtracts_inner_volume_and_reverses_cavity_winding() {
    let (outer_vertices, outer_triangles) = cube_shell(0, false);
    let (inner_vertices, inner_triangles) = cube_shell(0, true);
    let outer = Box3 {
        min: [-1.0; 3],
        max: [1.0; 3],
    };
    let inner = Box3 {
        min: [-0.5; 3],
        max: [0.5; 3],
    };
    assert_eq!(outer.volume(), 8.0);
    assert_eq!(inner.volume(), 1.0);
    assert_eq!(operation_volumes(outer, inner), (8.0, 1.0, 7.0, 0.0));
    let outer_edges = incidence(&outer_vertices, &outer_triangles);
    let inner_edges = incidence(&inner_vertices, &inner_triangles);
    assert!(outer_edges.values().all(|uses| uses.len() == 2));
    assert!(inner_edges
        .values()
        .all(|uses| { uses.len() == 2 && uses[0].0 == uses[1].1 && uses[0].1 == uses[1].0 }));
}

#[test]
fn solid_angle_control_recognizes_cavity_disconnected_shells_and_open_edges() {
    let (points, triangles) = cube_shell(0, false);
    let mut surface = Surface {
        points: points
            .iter()
            .map(|p| [p.x as f64 * 2.0, p.y as f64 * 2.0, p.z as f64 * 2.0])
            .collect(),
        triangles: triangles.into_iter().map(|triangle| triangle.0).collect(),
    };
    let (inner_points, inner_triangles) = cube_shell(0, true);
    surface.points.extend(
        inner_points
            .iter()
            .map(|p| [p.x as f64 * 0.5, p.y as f64 * 0.5, p.z as f64 * 0.5]),
    );
    surface.triangles.extend(
        inner_triangles
            .into_iter()
            .map(|triangle| triangle.0.map(|index| index + 8)),
    );
    check_surface(&surface, 63.0, 2);
    for (point, expected) in [
        ([0.0; 3], 0.0),
        ([1.5, 0.0, 0.0], 1.0),
        ([3.0, 0.0, 0.0], 0.0),
    ] {
        assert!((surface_winding(&surface, point) - expected).abs() < 1.0e-12);
    }
    let mut open = surface.clone();
    open.triangles.pop();
    assert!(std::panic::catch_unwind(|| check_surface(&open, 63.0, 2)).is_err());
}

#[test]
fn public_transverse_cube_results_match_volume_membership_and_truth_tables() {
    let left = Box3 {
        min: [-1.0; 3],
        max: [1.0; 3],
    };
    let right = Box3 {
        min: [-0.25, -0.5, -0.75],
        max: [1.75, 1.5, 1.25],
    };
    let left_mesh = mesh_box(left);
    let right_mesh = mesh_box(right);
    let overlap = left.intersection(right).unwrap().volume();
    assert_eq!(overlap, 3.28125);
    for (operation, volume) in [
        (GeneralBooleanResultOperation::Union, 16.0 - overlap),
        (GeneralBooleanResultOperation::Intersection, overlap),
        (GeneralBooleanResultOperation::Difference, 8.0 - overlap),
    ] {
        let result = construct_result(&left_mesh, &right_mesh, operation);
        check_result(
            &result,
            volume,
            1,
            |point| left.strict_contains(point),
            |point| right.strict_contains(point),
            &sample_grid(),
        );
    }
}

#[test]
fn public_transverse_simplex_results_match_closed_form_simplex_overlap() {
    let left = mesh_tetra(2.0, [0.0; 3]);
    let right = mesh_tetra(2.0, [0.25; 3]);
    let left_contains =
        |point: [f64; 3]| point.iter().all(|value| *value > 0.0) && point.iter().sum::<f64>() < 2.0;
    let right_contains = |point: [f64; 3]| {
        point.iter().all(|value| *value > 0.25) && point.iter().sum::<f64>() < 2.75
    };
    let source_volume = 8.0 / 6.0;
    let overlap = 1.25_f64.powi(3) / 6.0;
    let samples = sample_grid()
        .into_iter()
        .filter(|point| {
            (point.iter().sum::<f64>() - 2.0).abs() > 1.0e-10
                && (point.iter().sum::<f64>() - 2.75).abs() > 1.0e-10
        })
        .collect::<Vec<_>>();
    for (operation, volume) in [
        (
            GeneralBooleanResultOperation::Union,
            2.0 * source_volume - overlap,
        ),
        (GeneralBooleanResultOperation::Intersection, overlap),
        (
            GeneralBooleanResultOperation::Difference,
            source_volume - overlap,
        ),
    ] {
        let result = construct_result(&left, &right, operation);
        check_result(&result, volume, 1, left_contains, right_contains, &samples);
    }
}

#[test]
fn public_detached_tetra_cube_loop_keeps_correct_boolean_regions() {
    let left = mesh_tetra(8.0, [0.0; 3]);
    let right = Box3 {
        min: [0.5, 0.5, -1.0],
        max: [1.5, 1.5, 1.0],
    };
    let right_mesh = mesh_box(right);
    let tetra_contains =
        |point: [f64; 3]| point.iter().all(|value| *value > 0.0) && point.iter().sum::<f64>() < 8.0;
    let samples = sample_grid()
        .into_iter()
        .filter(|point| (point.iter().sum::<f64>() - 8.0).abs() > 1.0e-10)
        .collect::<Vec<_>>();
    let source_volume = 512.0 / 6.0;
    for (operation, volume) in [
        (GeneralBooleanResultOperation::Union, source_volume + 1.0),
        (GeneralBooleanResultOperation::Intersection, 1.0),
        (
            GeneralBooleanResultOperation::Difference,
            source_volume - 1.0,
        ),
    ] {
        let result = construct_result(&left, &right_mesh, operation);
        check_result(
            &result,
            volume,
            1,
            tetra_contains,
            |point| right.strict_contains(point),
            &samples,
        );
    }
}

#[test]
fn public_no_crossing_nested_results_preserve_target_and_cavity_volume() {
    let outer = Box3 {
        min: [-2.0; 3],
        max: [2.0; 3],
    };
    let inner = Box3 {
        min: [-0.5; 3],
        max: [0.5; 3],
    };
    let left = mesh_box(outer);
    let right = mesh_box(inner);
    for (operation, volume, shells) in [
        (GeneralBooleanResultOperation::Union, 64.0, 1),
        (GeneralBooleanResultOperation::Intersection, 1.0, 1),
        (GeneralBooleanResultOperation::Difference, 63.0, 2),
    ] {
        let result = construct_result(&left, &right, operation);
        check_result(
            &result,
            volume,
            shells,
            |point| outer.strict_contains(point),
            |point| inner.strict_contains(point),
            &sample_grid(),
        );
        if operation == GeneralBooleanResultOperation::Difference {
            let mut shell_volumes = result
                .shells
                .iter()
                .map(|shell| shell.signed_volume)
                .collect::<Vec<_>>();
            shell_volumes.sort_by(f64::total_cmp);
            assert_eq!(shell_volumes, [-1.0, 64.0]);
            assert!(result
                .triangles
                .iter()
                .filter(|triangle| triangle.operand == GeneralBooleanOperand::Right)
                .all(|triangle| triangle.reversed));
        }
    }
    // A nonempty intersection equal to the smaller target remains valid.
    let equal_target = construct_result(&right, &left, GeneralBooleanResultOperation::Intersection);
    check_result(
        &equal_target,
        1.0,
        1,
        |point| inner.strict_contains(point),
        |point| outer.strict_contains(point),
        &sample_grid(),
    );
    assert_empty_result(&right, &left, GeneralBooleanResultOperation::Difference);
}

#[test]
fn public_disjoint_and_disconnected_solids_follow_empty_result_policy() {
    let left_box = Box3 {
        min: [-1.0; 3],
        max: [1.0; 3],
    };
    let right_box = Box3 {
        min: [4.0, -1.0, -1.0],
        max: [6.0, 1.0, 1.0],
    };
    let left = mesh_box(left_box);
    let right = mesh_box(right_box);
    let union = construct_result(&left, &right, GeneralBooleanResultOperation::Union);
    check_result(
        &union,
        16.0,
        2,
        |point| left_box.strict_contains(point),
        |point| right_box.strict_contains(point),
        &sample_grid(),
    );
    let difference = construct_result(&left, &right, GeneralBooleanResultOperation::Difference);
    check_result(
        &difference,
        8.0,
        1,
        |point| left_box.strict_contains(point),
        |point| right_box.strict_contains(point),
        &sample_grid(),
    );
    assert_empty_result(&left, &right, GeneralBooleanResultOperation::Intersection);
    let disconnected = merge_meshes(&left, &right, false);
    let inner = Box3 {
        min: [-0.5; 3],
        max: [0.5; 3],
    };
    let inner_mesh = mesh_box(inner);
    for (operation, volume, shells) in [
        (GeneralBooleanResultOperation::Union, 16.0, 2),
        (GeneralBooleanResultOperation::Intersection, 1.0, 1),
        (GeneralBooleanResultOperation::Difference, 15.0, 3),
    ] {
        let result = construct_result(&disconnected, &inner_mesh, operation);
        check_result(
            &result,
            volume,
            shells,
            |point| left_box.strict_contains(point) || right_box.strict_contains(point),
            |point| inner.strict_contains(point),
            &sample_grid(),
        );
    }
}

#[test]
fn public_nested_cavity_source_distinguishes_empty_space_from_its_aabb() {
    let outer = Box3 {
        min: [-2.0; 3],
        max: [2.0; 3],
    };
    let cavity = Box3 {
        min: [-0.5; 3],
        max: [0.5; 3],
    };
    let island = Box3 {
        min: [-0.125; 3],
        max: [0.125; 3],
    };
    let left = merge_meshes(&mesh_box(outer), &mesh_box(cavity), true);
    let right = mesh_box(island);
    let contains_left = |point: [f64; 3]| outer.strict_contains(point) && !cavity.contains(point);
    let mut samples = sample_grid();
    samples.extend([[0.0; 3], [0.25, 0.0, 0.0], [1.0, 0.0, 0.0], [3.0, 0.0, 0.0]]);
    // Grid samples at +/-0.125 would lie on the island boundary.
    samples.retain(|point| point.iter().all(|coordinate| coordinate.abs() != 0.125));
    let union = construct_result(&left, &right, GeneralBooleanResultOperation::Union);
    check_result(
        &union,
        63.0 + 1.0 / 64.0,
        3,
        contains_left,
        |point| island.strict_contains(point),
        &samples,
    );
    let difference = construct_result(&left, &right, GeneralBooleanResultOperation::Difference);
    check_result(
        &difference,
        63.0,
        2,
        contains_left,
        |point| island.strict_contains(point),
        &samples,
    );
    assert_empty_result(&left, &right, GeneralBooleanResultOperation::Intersection);
}

#[test]
fn public_disconnected_results_satisfy_interval_volume_and_membership_identities() {
    let left_box = Box3 {
        min: [-1.0; 3],
        max: [1.0; 3],
    };
    let right_box = Box3 {
        min: [4.0, -1.0, -1.0],
        max: [6.0, 1.0, 1.0],
    };
    let inner = Box3 {
        min: [-0.5; 3],
        max: [0.5; 3],
    };
    let left = merge_meshes(&mesh_box(left_box), &mesh_box(right_box), false);
    let right = mesh_box(inner);
    let union = construct_result(&left, &right, GeneralBooleanResultOperation::Union);
    let intersection = construct_result(&left, &right, GeneralBooleanResultOperation::Intersection);
    let difference = construct_result(&left, &right, GeneralBooleanResultOperation::Difference);
    let samples = [
        [0.0, 0.0, 0.0],
        [0.75, 0.0, 0.0],
        [4.5, 0.0, 0.0],
        [3.0, 0.0, 0.0],
    ];
    let left_contains =
        |point: [f64; 3]| left_box.strict_contains(point) || right_box.strict_contains(point);
    let right_contains = |point: [f64; 3]| inner.strict_contains(point);
    assert_membership_identity(
        "disconnected union",
        &union,
        left_contains,
        right_contains,
        &samples,
    );
    assert_membership_identity(
        "disconnected intersection",
        &intersection,
        left_contains,
        right_contains,
        &samples,
    );
    assert_membership_identity(
        "disconnected difference",
        &difference,
        left_contains,
        right_contains,
        &samples,
    );
    // The disconnected left solid has volume 16 and the nested right solid
    // has volume 1. These identities exercise both disconnected topology and
    // the nonempty intersection/difference paths.
    assert_volume_identity(
        "disconnected union plus intersection",
        union.signed_volume,
        intersection.signed_volume,
        17.0,
        &[&union, &intersection],
    );
    assert_volume_identity(
        "disconnected difference plus intersection",
        difference.signed_volume,
        intersection.signed_volume,
        16.0,
        &[&difference, &intersection],
    );
    assert!(!union.output_geometry_qualified);
    assert!(!intersection.output_geometry_qualified);
    assert!(!difference.output_geometry_qualified);
}

#[test]
fn public_nested_cavity_results_satisfy_interval_volume_and_membership_identities() {
    let outer = Box3 {
        min: [-2.0; 3],
        max: [2.0; 3],
    };
    let inner = Box3 {
        min: [-0.5; 3],
        max: [0.5; 3],
    };
    let left = mesh_box(outer);
    let right = mesh_box(inner);
    let union = construct_result(&left, &right, GeneralBooleanResultOperation::Union);
    let intersection = construct_result(&left, &right, GeneralBooleanResultOperation::Intersection);
    let difference = construct_result(&left, &right, GeneralBooleanResultOperation::Difference);
    let samples = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [3.0, 0.0, 0.0]];
    let left_contains = |point: [f64; 3]| outer.strict_contains(point);
    let right_contains = |point: [f64; 3]| inner.strict_contains(point);
    assert_membership_identity(
        "cavity union",
        &union,
        left_contains,
        right_contains,
        &samples,
    );
    assert_membership_identity(
        "cavity intersection",
        &intersection,
        left_contains,
        right_contains,
        &samples,
    );
    assert_membership_identity(
        "cavity difference",
        &difference,
        left_contains,
        right_contains,
        &samples,
    );
    // The outer shell is 64 units and the inner shell is 1 unit. Difference
    // must retain the cavity while the three operation surfaces obey the
    // inclusion-exclusion identity.
    assert_volume_identity(
        "cavity union plus intersection",
        union.signed_volume,
        intersection.signed_volume,
        65.0,
        &[&union, &intersection],
    );
    assert_volume_identity(
        "cavity difference plus intersection",
        difference.signed_volume,
        intersection.signed_volume,
        64.0,
        &[&difference, &intersection],
    );
    assert_eq!(difference.shells.len(), 2);
    assert!(!union.output_geometry_qualified);
    assert!(!intersection.output_geometry_qualified);
    assert!(!difference.output_geometry_qualified);
}
