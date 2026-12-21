//! Independent exact-coordinate checks for the bounded Boolean fixture.
//!
//! Coordinates are promoted to integer numerators at a fixed denominator, so
//! source volumes and operation identities do not depend on the evaluator's
//! f64 arithmetic.  These checks are deliberately fixture-scoped evidence;
//! they do not certify arbitrary CSG inputs or enable publication/mutation.

use ezee_core::{
    general_boolean_mesh_candidate, ComponentId, GeneralBooleanMeshCandidateLimits,
    GeneralBooleanResultOperation, Mesh,
};
use serde::Serialize;
use std::collections::BTreeMap;

const SCALE: i128 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ExactPoint {
    x: i128,
    y: i128,
    z: i128,
}

fn point(mesh: &Mesh, id: ComponentId) -> ExactPoint {
    let position = mesh.vertex(id).expect("fixture vertex").position;
    let scaled = position.map(|value| (f64::from(value) * 2.0).round());
    assert!(scaled.iter().all(|value| value.is_finite()));
    ExactPoint {
        x: scaled[0] as i128,
        y: scaled[1] as i128,
        z: scaled[2] as i128,
    }
}

fn cross(a: ExactPoint, b: ExactPoint) -> ExactPoint {
    ExactPoint {
        x: a.y * b.z - a.z * b.y,
        y: a.z * b.x - a.x * b.z,
        z: a.x * b.y - a.y * b.x,
    }
}

fn dot(a: ExactPoint, b: ExactPoint) -> i128 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

/// Return six times the volume in the scaled-coordinate domain.
fn exact_volume6(mesh: &Mesh) -> i128 {
    mesh.faces
        .iter()
        .map(|face| {
            let origin = point(mesh, face.vertices[0]);
            (1..face.vertices.len() - 1)
                .map(|index| {
                    let b = point(mesh, face.vertices[index]);
                    let c = point(mesh, face.vertices[index + 1]);
                    dot(origin, cross(b, c))
                })
                .sum::<i128>()
        })
        .sum()
}

fn exact_volume(mesh: &Mesh) -> f64 {
    // Coordinates are stored as numerator / SCALE, so volume has SCALE^3 in
    // its denominator.  The determinant sum is six times the scaled volume.
    exact_volume6(mesh) as f64 / (6.0 * (SCALE as f64).powi(3))
}

fn independent_closed_incidence(mesh: &Mesh) {
    let mut edges = BTreeMap::<(ComponentId, ComponentId), Vec<(ComponentId, ComponentId)>>::new();
    for face in &mesh.faces {
        assert_eq!(
            face.vertices.len(),
            3,
            "candidate output must be triangulated"
        );
        for index in 0..3 {
            let from = face.vertices[index];
            let to = face.vertices[(index + 1) % 3];
            edges
                .entry((from.min(to), from.max(to)))
                .or_default()
                .push((from, to));
        }
    }
    for uses in edges.values() {
        assert_eq!(
            uses.len(),
            2,
            "candidate output edge is open or non-manifold"
        );
        assert_eq!(uses[0], (uses[1].1, uses[1].0));
    }
}

fn digest<T: Serialize>(value: &T) -> String {
    blake3::hash(&serde_json::to_vec(value).expect("fixture serialization"))
        .to_hex()
        .to_string()
}

#[test]
fn exact_source_volumes_and_operation_identities_are_independent() {
    let outer = Mesh::cube("exact outer", 4.0).unwrap();
    let inner = Mesh::cube("exact inner", 1.0).unwrap();
    assert_eq!(exact_volume(&outer), 64.0);
    assert_eq!(exact_volume(&inner), 1.0);

    for (operation, expected) in [
        (GeneralBooleanResultOperation::Union, 64.0),
        (GeneralBooleanResultOperation::Intersection, 1.0),
        (GeneralBooleanResultOperation::Difference, 63.0),
    ] {
        let candidate = general_boolean_mesh_candidate(
            &outer,
            &inner,
            operation,
            GeneralBooleanMeshCandidateLimits::default(),
        )
        .unwrap_or_else(|error| panic!("{operation:?} fixture rejected: {error}"));
        assert!((candidate.result.signed_volume - expected).abs() < 1.0e-10);
        assert!(candidate.complete);
        assert!(!candidate.output_geometry_qualified);
        assert!(!candidate.output_audit.propagated_error_certified);
        assert!(!candidate.output_audit.output_geometry_qualified);
        independent_closed_incidence(&candidate.mesh);
    }
}

#[test]
fn exact_fixture_output_identity_and_feature_witnesses_replay() {
    let outer = Mesh::cube("exact replay outer", 4.0).unwrap();
    let inner = Mesh::cube("exact replay inner", 1.0).unwrap();
    let first = general_boolean_mesh_candidate(
        &outer,
        &inner,
        GeneralBooleanResultOperation::Difference,
        GeneralBooleanMeshCandidateLimits::default(),
    )
    .unwrap();
    let second = general_boolean_mesh_candidate(
        &outer,
        &inner,
        GeneralBooleanResultOperation::Difference,
        GeneralBooleanMeshCandidateLimits::default(),
    )
    .unwrap();
    assert_eq!(digest(&first.mesh), digest(&second.mesh));
    assert_eq!(digest(&first.result), digest(&second.result));
    assert_eq!(digest(&first.output_audit), digest(&second.output_audit));
    assert!(first.output_audit.f64_finite_checked);
    assert!(first.output_audit.f32_finite_checked);
    assert!(first.output_audit.roundtrip_interval_checked);
    assert!(first.output_audit.vertex_separation_interval_checked);
    assert!(first.output_audit.triangle_altitude_interval_checked);
    assert!(first.output_audit.triangle_orientation_interval_checked);
    assert!(first.output_audit.provenance_checked);
    assert!(!first.output_audit.propagated_error_certified);
    assert!(!first.output_audit.output_geometry_qualified);
}
