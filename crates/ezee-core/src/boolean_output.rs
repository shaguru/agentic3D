//! Bounded represented-f64/f32 output qualification for the disposable
//! generalized Boolean graph.
//!
//! This module deliberately audits a candidate; it does not allocate Mesh IDs,
//! mutate a scene, or claim that represented geometry is an ideal CSG result.
//! The source-bound entry point rebuilds the source and fragment identities so
//! a deserialized or caller-mutated `GeneralBooleanResult` cannot authorize
//! publication merely by setting its diagnostic flags.

use crate::{
    boolean_cancellation::{checkpoint, slice_eq},
    general_boolean_result, general_boolean_result_with_cancellation, ComponentId, EzeeError,
    GeneralBooleanOperand, GeneralBooleanResult, GeneralBooleanResultTriangle,
    GeneralBooleanResultVertex, Mesh, Result,
};
use glam::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicBool;

const SUBNORMAL_MIN: f64 = 1.401_298_464_324_817e-45;
const F64_ULP_SCALE: f64 = 2.220_446_049_250_313e-16;

/// Independent work limits for represented output qualification.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanOutputLimits {
    pub result: crate::GeneralBooleanResultLimits,
    pub max_vertices: usize,
    pub max_triangles: usize,
    pub max_triangle_pair_tests: usize,
    pub max_vertex_pair_tests: usize,
    pub max_feature_tests: usize,
    pub max_geometry_bytes: usize,
}

impl Default for GeneralBooleanOutputLimits {
    fn default() -> Self {
        Self {
            result: crate::GeneralBooleanResultLimits::default(),
            max_vertices: 524_288,
            max_triangles: 524_288,
            max_triangle_pair_tests: 4_194_304,
            max_vertex_pair_tests: 4_194_304,
            max_feature_tests: 4_194_304,
            max_geometry_bytes: 512 * 1024 * 1024,
        }
    }
}

/// Proposed binary32 representability budget from the numerical contract.
/// These values are diagnostic thresholds, not a proof of arbitrary CSG
/// correctness or a replacement for propagated interval arithmetic.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanOutputBudget {
    pub source_scale: f64,
    pub coordinate_magnitude: f64,
    pub max_f32_spacing: f64,
    pub error_budget: f64,
    pub min_feature_gap: f64,
    pub merge_guard: f64,
    pub construction_allowance: f64,
}

/// A qualified represented-output audit. `positions_f32` is disposable and is
/// never published as an editable mesh by this module.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanOutputAudit {
    pub budget: GeneralBooleanOutputBudget,
    pub positions_f32: Vec<[f32; 3]>,
    pub max_roundtrip_error: f64,
    /// Maximum Euclidean radius of the per-coordinate binary32 rounding
    /// intervals used by this audit. This is an engineering witness, not a
    /// propagated construction/error certificate for the Boolean predicates.
    pub max_roundtrip_interval_bound: f64,
    /// Smallest outward-rounded lower bound observed for distinct vertex
    /// separation. This is an engineering interval witness for the output
    /// feature scan, not a proof of ideal geometric separation.
    pub min_vertex_separation_lower_bound: f64,
    /// Largest width of the outward-rounded vertex-separation intervals.
    pub max_vertex_separation_interval_width: f64,
    /// Smallest outward-rounded lower bound observed for triangle altitude
    /// across represented f64/f32 topology scans.
    pub min_triangle_altitude_lower_bound: f64,
    /// Largest width of the outward-rounded triangle-altitude intervals.
    pub max_triangle_altitude_interval_width: f64,
    /// Smallest conservative lower bound observed for nonincident
    /// vertex-to-face separation across represented f64 and rounded f32
    /// surfaces. This is a feature witness, not a proof of upstream CSG
    /// predicate or construction correctness.
    pub min_vertex_face_separation_lower_bound: f64,
    /// Smallest conservative lower bound observed for nonincident edge-to-edge
    /// separation across represented f64 and rounded f32 surfaces. A missing
    /// feature family is recorded as zero rather than being treated as an
    /// unearned positive certificate.
    pub min_edge_edge_separation_lower_bound: f64,
    /// Pairwise represented-surface scans completed for f64 and rejected any
    /// non-prescribed triangle intersections. These are output-embedding
    /// controls, not an ideal-CSG self-intersection proof.
    pub f64_self_intersection_checked: bool,
    pub f32_self_intersection_checked: bool,
    /// Outward-rounded lower bound for the agreement between each f64
    /// triangle normal and its binary32-restored normal. This is a conversion
    /// witness; propagated predicate/construction error remains open.
    pub min_triangle_orientation_lower_bound: f64,
    pub triangle_orientation_interval_checked: bool,
    pub triangle_pair_tests: usize,
    pub vertex_pair_tests: usize,
    pub feature_tests: usize,
    pub geometry_bytes: usize,
    pub f64_finite_checked: bool,
    pub f64_topology_checked: bool,
    pub f64_embedding_checked: bool,
    pub f32_finite_checked: bool,
    pub f32_roundtrip_checked: bool,
    pub roundtrip_interval_checked: bool,
    pub vertex_separation_interval_checked: bool,
    pub triangle_altitude_interval_checked: bool,
    pub f32_topology_checked: bool,
    pub feature_separation_checked: bool,
    pub provenance_checked: bool,
    /// Exact construction/classification error intervals are not serialized by
    /// the current result prototype, so this must remain false.
    pub propagated_error_certified: bool,
    /// This module is a gate and evidence record; publication remains a later
    /// Mesh/scene lifecycle operation.
    pub output_geometry_qualified: bool,
    pub complete: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum VertexKey {
    SourceCorner {
        operand: GeneralBooleanOperand,
        id: ComponentId,
    },
    Event(u32),
}

#[derive(Clone, Copy, Debug)]
struct Work {
    limits: GeneralBooleanOutputLimits,
    triangle_pairs: usize,
    vertex_pairs: usize,
    features: usize,
    bytes: usize,
    min_triangle_altitude_lower_bound: f64,
    max_triangle_altitude_interval_width: f64,
    min_triangle_orientation_lower_bound: f64,
}

fn invalid(message: impl Into<String>) -> EzeeError {
    EzeeError::InvalidArgument(format!("general Boolean output: {}", message.into()))
}

fn charge(value: &mut usize, amount: usize, cap: usize, label: &str) -> Result<()> {
    *value = value
        .checked_add(amount)
        .ok_or_else(|| invalid(format!("{label} counter overflow")))?;
    if *value > cap {
        return Err(invalid(format!("{label} limit exceeded: {cap}")));
    }
    Ok(())
}

impl Work {
    fn new(limits: GeneralBooleanOutputLimits) -> Result<Self> {
        if [
            limits.max_vertices,
            limits.max_triangles,
            limits.max_triangle_pair_tests,
            limits.max_vertex_pair_tests,
            limits.max_feature_tests,
            limits.max_geometry_bytes,
        ]
        .contains(&0)
        {
            return Err(invalid("output limits must be positive"));
        }
        if limits.max_vertices > u32::MAX as usize || limits.max_triangles > u32::MAX as usize {
            return Err(invalid("output indexes must fit u32"));
        }
        Ok(Self {
            limits,
            triangle_pairs: 0,
            vertex_pairs: 0,
            features: 0,
            bytes: 0,
            min_triangle_altitude_lower_bound: f64::INFINITY,
            max_triangle_altitude_interval_width: 0.0,
            min_triangle_orientation_lower_bound: f64::INFINITY,
        })
    }

    fn bytes(&mut self, count: usize, size: usize) -> Result<()> {
        let amount = count
            .checked_mul(size)
            .ok_or_else(|| invalid("geometry-byte counter overflow"))?;
        charge(
            &mut self.bytes,
            amount,
            self.limits.max_geometry_bytes,
            "geometry-byte",
        )
    }
}

fn vec3(value: [f64; 3]) -> DVec3 {
    DVec3::from_array(value)
}

fn finite_point(value: [f64; 3]) -> bool {
    value.iter().all(|component| component.is_finite())
}

fn bounds(points: &[[f64; 3]]) -> ([f64; 3], [f64; 3]) {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for value in points {
        for axis in 0..3 {
            min[axis] = min[axis].min(value[axis]);
            max[axis] = max[axis].max(value[axis]);
        }
    }
    (min, max)
}

fn next_up(value: f32) -> f32 {
    if value.is_nan() || value == f32::INFINITY {
        return value;
    }
    if value == 0.0 {
        return f32::from_bits(1);
    }
    let bits = value.to_bits();
    if value.is_sign_positive() {
        f32::from_bits(bits + 1)
    } else {
        f32::from_bits(bits - 1)
    }
}

fn next_down(value: f32) -> f32 {
    if value.is_nan() || value == f32::NEG_INFINITY {
        return value;
    }
    if value == 0.0 {
        return -f32::from_bits(1);
    }
    let bits = value.to_bits();
    if value.is_sign_positive() {
        f32::from_bits(bits - 1)
    } else {
        f32::from_bits(bits + 1)
    }
}

fn next_up_f64(value: f64) -> f64 {
    if value.is_nan() || value == f64::INFINITY {
        return value;
    }
    if value == 0.0 {
        return f64::from_bits(1);
    }
    let bits = value.to_bits();
    if value.is_sign_positive() {
        f64::from_bits(bits + 1)
    } else {
        f64::from_bits(bits - 1)
    }
}

fn next_down_f64(value: f64) -> f64 {
    if value.is_nan() || value == f64::NEG_INFINITY {
        return value;
    }
    if value == 0.0 {
        return -f64::from_bits(1);
    }
    let bits = value.to_bits();
    if value.is_sign_positive() {
        f64::from_bits(bits - 1)
    } else {
        f64::from_bits(bits + 1)
    }
}

fn spacing(value: f64) -> Result<f64> {
    if !value.is_finite() {
        return Err(invalid("source coordinate is not finite"));
    }
    let rounded = value as f32;
    if !rounded.is_finite() {
        return Err(invalid("source coordinate cannot be represented by f32"));
    }
    let up = next_up(rounded);
    let down = next_down(rounded);
    let mut result = (f64::from(up) - f64::from(rounded)).abs();
    result = result.max((f64::from(rounded) - f64::from(down)).abs());
    if rounded == f32::MAX {
        result = (f64::from(rounded) - f64::from(next_down(rounded))).abs();
    } else if rounded == f32::MIN {
        result = (f64::from(next_up(rounded)) - f64::from(rounded)).abs();
    }
    if !result.is_finite() || result <= 0.0 {
        return Err(invalid("f32 spacing is not finite"));
    }
    Ok(result)
}

/// Conservative radius for the binary32 round-to-nearest interval containing
/// `value`. The cast itself is still performed by Rust; this helper records the
/// finite-neighbor interval around the stored f32 value and rejects infinities.
fn roundtrip_component_bound(value: f64) -> Result<f64> {
    if !value.is_finite() {
        return Err(invalid("output coordinate is not finite"));
    }
    let rounded = value as f32;
    if !rounded.is_finite() {
        return Err(invalid("output coordinate cannot be represented by f32"));
    }
    let up = next_up(rounded);
    let down = next_down(rounded);
    let up_gap = if up.is_finite() {
        (f64::from(up) - f64::from(rounded)).abs()
    } else {
        0.0
    };
    let down_gap = if down.is_finite() {
        (f64::from(rounded) - f64::from(down)).abs()
    } else {
        0.0
    };
    let neighbor_gap = up_gap.max(down_gap);
    if !neighbor_gap.is_finite() || neighbor_gap <= 0.0 {
        return Err(invalid("output coordinate interval is not finite"));
    }
    // The f64 cast of an f32 is exact. The small term covers the subsequent
    // f64 subtraction/length arithmetic without pretending to be an exact
    // proof of the upstream construction error.
    Ok(0.5 * neighbor_gap + 32.0 * f64::EPSILON * (1.0 + value.abs()))
}

/// Compute the represented-input budget from the persisted f32 source meshes.
pub fn general_boolean_output_budget(
    left: &Mesh,
    right: &Mesh,
) -> Result<GeneralBooleanOutputBudget> {
    output_budget(left, right, None)
}

/// Compute the same represented-input budget with cooperative source scans.
pub fn general_boolean_output_budget_with_cancellation(
    left: &Mesh,
    right: &Mesh,
    token: &AtomicBool,
) -> Result<GeneralBooleanOutputBudget> {
    output_budget(left, right, Some(token))
}

fn output_budget(
    left: &Mesh,
    right: &Mesh,
    token: Option<&AtomicBool>,
) -> Result<GeneralBooleanOutputBudget> {
    checkpoint(token, "output.budget")?;
    if left.vertices.is_empty() || right.vertices.is_empty() {
        return Err(invalid("source meshes have no vertices"));
    }
    let scan = |mesh: &Mesh| -> Result<([f64; 3], [f64; 3], f64, f64)> {
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        let mut magnitude = 0.0_f64;
        let mut max_spacing = 0.0_f64;
        for (index, vertex) in mesh.vertices.iter().enumerate() {
            if index % 64 == 0 {
                checkpoint(token, "output.budget.vertices")?;
            }
            for axis in 0..3 {
                let value = f64::from(vertex.position[axis]);
                min[axis] = min[axis].min(value);
                max[axis] = max[axis].max(value);
                magnitude = magnitude.max(value.abs());
                max_spacing = max_spacing.max(spacing(value)?);
            }
        }
        Ok((min, max, magnitude, max_spacing))
    };
    let (left_min, left_max, left_magnitude, left_spacing) = scan(left)?;
    let (right_min, right_max, right_magnitude, right_spacing) = scan(right)?;
    let left_diagonal = vec3(left_max).distance(vec3(left_min));
    let right_diagonal = vec3(right_max).distance(vec3(right_min));
    let source_scale = left_diagonal.max(right_diagonal).max(SUBNORMAL_MIN);
    let coordinate_magnitude = source_scale.max(left_magnitude.max(right_magnitude));
    let max_f32_spacing = left_spacing.max(right_spacing);
    let roundtrip_budget = (2.0 * max_f32_spacing)
        .max(128.0 * F64_ULP_SCALE * (coordinate_magnitude + source_scale))
        .max(1.0e-12 * source_scale);
    checkpoint(token, "output.budget.publish")?;
    Ok(GeneralBooleanOutputBudget {
        source_scale,
        coordinate_magnitude,
        max_f32_spacing,
        error_budget: roundtrip_budget,
        min_feature_gap: 8.0 * roundtrip_budget,
        merge_guard: 2.0 * roundtrip_budget,
        construction_allowance: source_scale.max(1.0) * 1.0e-9 * 0.125,
    })
}

fn key(vertex: &GeneralBooleanResultVertex) -> VertexKey {
    match vertex.kind {
        crate::GeneralBooleanResultVertexKind::SourceCorner { operand, id } => {
            VertexKey::SourceCorner { operand, id }
        }
        crate::GeneralBooleanResultVertexKind::Event(id) => VertexKey::Event(id),
    }
}

fn cancelled(token: Option<&AtomicBool>) -> Result<()> {
    checkpoint(token, "output.audit")
}

fn pair_count(count: usize) -> Result<usize> {
    count
        .checked_mul(count.saturating_sub(1))
        .and_then(|value| value.checked_div(2))
        .ok_or_else(|| invalid("pair-test count overflow"))
}

fn distance_error(points: &[DVec3]) -> f64 {
    1024.0
        * f64::EPSILON
        * points
            .iter()
            .map(|value| value.abs().max_element())
            .fold(0.0, f64::max)
}

/// Outward-rounded interval for the represented distance between two output
/// vertices. The lower endpoint is the conservative distance used by the
/// feature gate; the upper endpoint records the corresponding roundoff
/// envelope for diagnostics. This does not certify upstream CSG predicates.
fn vertex_separation_interval(a: DVec3, b: DVec3) -> Result<[f64; 2]> {
    let distance = a.distance(b);
    let error = distance_error(&[a, b]);
    if !distance.is_finite() || !error.is_finite() || error < 0.0 {
        return Err(invalid("vertex separation interval is not finite"));
    }
    let lower = (distance - error).max(0.0);
    let upper = distance + error;
    if !lower.is_finite() || !upper.is_finite() || lower > upper {
        return Err(invalid("vertex separation interval overflow"));
    }
    let interval = [next_down_f64(lower).max(0.0), next_up_f64(upper)];
    if !interval[0].is_finite()
        || !interval[1].is_finite()
        || interval[0] < 0.0
        || interval[0] > interval[1]
    {
        return Err(invalid("vertex separation interval is not ordered"));
    }
    Ok(interval)
}

/// Outward-rounded interval for a represented triangle's minimum altitude.
/// The interval encloses the computed cross-product/max-edge quotient plus a
/// finite arithmetic allowance; it is an engineering feature witness, not a
/// proof of upstream predicate or construction error.
fn triangle_altitude_interval(points: [DVec3; 3]) -> Result<[f64; 2]> {
    if points.iter().any(|point| !point.is_finite()) {
        return Err(invalid("triangle altitude interval is not finite"));
    }
    let [a, b, c] = points;
    let edge_ab = b - a;
    let edge_bc = c - b;
    let edge_ca = a - c;
    let max_edge = edge_ab.length().max(edge_bc.length()).max(edge_ca.length());
    let area = edge_ab.cross(c - a).length();
    if !max_edge.is_finite() || !area.is_finite() || max_edge <= 0.0 || area <= 0.0 {
        return Err(invalid("triangle altitude interval is degenerate"));
    }
    let magnitude = points
        .iter()
        .map(|point| point.abs().max_element())
        .fold(0.0, f64::max);
    let arithmetic = 4096.0 * f64::EPSILON * (1.0 + magnitude + max_edge + area);
    if !arithmetic.is_finite() || arithmetic < 0.0 {
        return Err(invalid("triangle altitude interval overflow"));
    }
    let area_error = arithmetic * max_edge.max(1.0);
    let lower_numerator = (area - area_error).max(0.0);
    let upper_numerator = area + area_error;
    let lower_denominator = (max_edge - arithmetic).max(f64::MIN_POSITIVE);
    let upper_denominator = max_edge + arithmetic;
    let lower = lower_numerator / upper_denominator;
    let upper = upper_numerator / lower_denominator;
    if !lower.is_finite() || !upper.is_finite() || lower < 0.0 || lower > upper {
        return Err(invalid("triangle altitude interval is not ordered"));
    }
    let interval = [next_down_f64(lower).max(0.0), next_up_f64(upper)];
    if !interval[0].is_finite()
        || !interval[1].is_finite()
        || interval[0] < 0.0
        || interval[0] > interval[1]
    {
        return Err(invalid(
            "triangle altitude interval is not finite or ordered",
        ));
    }
    Ok(interval)
}

/// Outward-rounded interval for the dot product between an f64 triangle
/// normal and its binary32-restored normal. The lower endpoint is derived
/// from the f64 normal length and the perturbation introduced by the restored
/// coordinates, so a non-positive lower endpoint rejects unresolved winding
/// rather than trusting a single rounded dot product.
fn triangle_orientation_interval(original: [DVec3; 3], restored: [DVec3; 3]) -> Result<[f64; 2]> {
    if original
        .iter()
        .chain(restored.iter())
        .any(|point| !point.is_finite())
    {
        return Err(invalid("triangle orientation interval is not finite"));
    }
    let [a, b, c] = original;
    let [ar, br, cr] = restored;
    let normal = (b - a).cross(c - a);
    let restored_normal = (br - ar).cross(cr - ar);
    let normal_length = normal.length();
    let perturbation = (restored_normal - normal).length();
    if !normal_length.is_finite() || !perturbation.is_finite() || normal_length <= 0.0 {
        return Err(invalid("triangle orientation interval is degenerate"));
    }
    let magnitude = original
        .iter()
        .chain(restored.iter())
        .map(|point| point.abs().max_element())
        .fold(0.0, f64::max);
    // Keep the arithmetic allowance relative to the normal scale. An
    // absolute `1.0` term would swamp the squared normal of exact, tiny
    // triangles and reject otherwise resolvable binary32 roundtrips.
    let relative_roundoff =
        4096.0 * f64::EPSILON * (1.0 + magnitude + normal_length + restored_normal.length());
    let arithmetic = relative_roundoff * normal_length;
    let envelope = normal_length * perturbation + arithmetic;
    let reference = normal.length_squared();
    if !arithmetic.is_finite()
        || arithmetic < 0.0
        || !envelope.is_finite()
        || !reference.is_finite()
    {
        return Err(invalid("triangle orientation interval overflow"));
    }
    let lower = reference - envelope;
    let upper = reference + envelope;
    if !lower.is_finite() || !upper.is_finite() || lower > upper {
        return Err(invalid("triangle orientation interval is not ordered"));
    }
    let interval = [next_down_f64(lower), next_up_f64(upper)];
    if !interval[0].is_finite() || !interval[1].is_finite() || interval[0] > interval[1] {
        return Err(invalid(
            "triangle orientation interval is not finite or ordered",
        ));
    }
    Ok(interval)
}

fn triangle_points(record: &crate::GeneralBooleanTriangle) -> [DVec3; 3] {
    record.positions.map(vec3)
}

fn sat_disjoint(left: [DVec3; 3], right: [DVec3; 3], tolerance: f64) -> bool {
    crate::boolean_general::represented_triangles_disjoint(left, right, tolerance)
}

// An exact coordinate half-space proof for a singleton prescribed contact.
// Shared identity comes only from symbolic corner IDs; direct comparisons of
// represented coordinates do not introduce distance welding or epsilon roots.
fn segment_distance(sample: DVec3, a: DVec3, b: DVec3) -> Result<f64> {
    let edge = b - a;
    let denominator = edge.length_squared();
    if !denominator.is_finite() || denominator <= 0.0 {
        return Err(invalid("feature segment is degenerate"));
    }
    let ratio = ((sample - a).dot(edge) / denominator).clamp(0.0, 1.0);
    Ok((sample - a - edge * ratio).length())
}

// Conservative engineering lower estimate. Ill-conditioned projection refuses;
// an expanded simplex includes the supporting-plane distance whenever projection
// roundoff could change the closest region. Full interval certification is open.
fn vertex_face_distance(sample: DVec3, triangle: [DVec3; 3]) -> Result<f64> {
    let [a, b, c] = triangle;
    let (u, v, w) = (b - a, c - a, sample - a);
    let scale = u.length().max(v.length());
    let (us, vs, ws) = (u / scale, v / scale, w / scale);
    let (uu, uv, vv) = (us.dot(us), us.dot(vs), vs.dot(vs));
    let gram = uu * vv + uv * uv;
    let denominator = uu * vv - uv * uv;
    if !denominator.is_finite() || denominator <= 1e-8 * gram {
        return Err(invalid("vertex-face feature projection is ill-conditioned"));
    }
    let beta = (ws.dot(us) * vv - ws.dot(vs) * uv) / denominator;
    let gamma = (ws.dot(vs) * uu - ws.dot(us) * uv) / denominator;
    let allowance =
        1024.0 * f64::EPSILON * (1.0 + beta.abs() + gamma.abs() + ws.length()) * gram / denominator;
    let mut distance = segment_distance(sample, a, b)?
        .min(segment_distance(sample, b, c)?)
        .min(segment_distance(sample, c, a)?);
    if beta >= -allowance && gamma >= -allowance && beta + gamma <= 1.0 + 2.0 * allowance {
        distance = distance.min(w.dot(u.cross(v).normalize()).abs());
    }
    let error = distance_error(&[sample, a, b, c])
        + 1024.0 * f64::EPSILON * w.length() * (gram / denominator).sqrt();
    if !distance.is_finite() || !error.is_finite() || !allowance.is_finite() {
        return Err(invalid("vertex-face feature distance is not finite"));
    }
    Ok((distance - error).max(0.0))
}

// SAT projections are lower bounds on segment separation. A closest-point axis
// is added to the Cartesian and direction/cross axes; failure to establish a
// positive margin rejects rather than trusting an ill-conditioned division.
fn edge_edge_separation(a: DVec3, b: DVec3, c: DVec3, d: DVec3) -> Result<f64> {
    let (u, v, w) = (b - a, d - c, a - c);
    let (aa, bb, cc, dd, ee) = (u.dot(u), u.dot(v), v.dot(v), u.dot(w), v.dot(w));
    let determinant = aa * cc - bb * bb;
    let mut axes = vec![
        DVec3::X,
        DVec3::Y,
        DVec3::Z,
        u,
        v,
        u.cross(v),
        u.cross(u.cross(v)),
        v.cross(u.cross(v)),
    ];
    if determinant > 1e-8 * (aa * cc + bb * bb) {
        let mut s = ((bb * ee - cc * dd) / determinant).clamp(0.0, 1.0);
        let mut t = (bb * s + ee) / cc;
        if t < 0.0 {
            t = 0.0;
            s = (-dd / aa).clamp(0.0, 1.0);
        } else if t > 1.0 {
            t = 1.0;
            s = ((bb - dd) / aa).clamp(0.0, 1.0);
        }
        axes.push(a + u * s - c - v * t);
    }
    for endpoint in [a, b] {
        let t = ((endpoint - c).dot(v) / cc).clamp(0.0, 1.0);
        axes.push(endpoint - c - v * t);
    }
    for endpoint in [c, d] {
        let s = ((endpoint - a).dot(u) / aa).clamp(0.0, 1.0);
        axes.push(endpoint - a - u * s);
    }
    let mut lower: f64 = 0.0;
    for axis in axes {
        let length = axis.length();
        if !length.is_finite() {
            return Err(invalid("edge-edge axis is not finite"));
        }
        if length <= 0.0 {
            continue;
        }
        let normal = axis / length;
        // Translate before projecting to reduce cancellation at large origins.
        let ap = [0.0, (b - a).dot(normal)];
        let cp = [(c - a).dot(normal), (d - a).dot(normal)];
        let gap = (cp[0].min(cp[1]) - ap[0].max(ap[1])).max(ap[0].min(ap[1]) - cp[0].max(cp[1]));
        lower = lower.max(gap);
    }
    let error = distance_error(&[a, b, c, d]);
    Ok((lower - error).max(0.0))
}

fn topology_and_embedding(
    vertices: &[GeneralBooleanResultVertex],
    triangles: &[GeneralBooleanResultTriangle],
    budget: GeneralBooleanOutputBudget,
    work: &mut Work,
    token: Option<&AtomicBool>,
) -> Result<Vec<(u32, u32)>> {
    let mut unique = BTreeSet::new();
    let mut edges = BTreeMap::<(u32, u32), Vec<(usize, u32, u32)>>::new();
    let mut vertex_faces = vec![Vec::new(); vertices.len()];
    let mut adjacency = vec![BTreeMap::<usize, Vec<usize>>::new(); vertices.len()];
    let mut records = Vec::with_capacity(triangles.len());
    for (index, triangle) in triangles.iter().enumerate() {
        if index % 64 == 0 {
            cancelled(token)?;
        }
        let ids = triangle.vertices;
        if ids.iter().any(|id| *id as usize >= vertices.len()) {
            return Err(invalid("triangle vertex index is out of range"));
        }
        let mut canonical = ids;
        canonical.sort();
        if canonical[0] == canonical[1] || canonical[1] == canonical[2] || !unique.insert(canonical)
        {
            return Err(invalid("duplicate or degenerate output triangle"));
        }
        let positions = ids.map(|id| vertices[id as usize].point);
        let [a, b, c] = positions.map(vec3);
        let altitude_interval = triangle_altitude_interval([a, b, c])?;
        work.min_triangle_altitude_lower_bound = work
            .min_triangle_altitude_lower_bound
            .min(altitude_interval[0]);
        work.max_triangle_altitude_interval_width = work
            .max_triangle_altitude_interval_width
            .max(altitude_interval[1] - altitude_interval[0]);
        if altitude_interval[0] <= budget.min_feature_gap {
            return Err(invalid("output triangle altitude is below feature gap"));
        }
        if triangle
            .uv0
            .is_some_and(|uv| uv.iter().flatten().any(|value| !value.is_finite()))
        {
            return Err(invalid("output UV is not finite"));
        }
        for edge in 0..3 {
            let (from, to) = (ids[edge], ids[(edge + 1) % 3]);
            edges
                .entry((from.min(to), from.max(to)))
                .or_default()
                .push((index, from, to));
            vertex_faces[from as usize].push(index);
        }
        let (min, max) = bounds(&positions);
        records.push(crate::GeneralBooleanTriangle {
            operand: GeneralBooleanOperand::Left,
            source_face_id: ComponentId(index as u64 + 1),
            triangle_index: 0,
            corner_ids: ids.map(|id| ComponentId(u64::from(id) + 1)),
            positions,
            uv0: triangle.uv0,
            material_slot: triangle.material_slot,
            bounds: crate::GeneralBooleanAabb { min, max },
        });
    }
    for (index, ((a, b), uses)) in edges.iter().enumerate() {
        if index % 64 == 0 {
            checkpoint(token, "output.topology.edges")?;
        }
        if uses.len() != 2 || uses[0].1 != uses[1].2 || uses[0].2 != uses[1].1 {
            return Err(invalid("open or inconsistently wound output edge"));
        }
        let (left, right) = (uses[0].0, uses[1].0);
        for vertex in [a, b] {
            adjacency[*vertex as usize]
                .entry(left)
                .or_default()
                .push(right);
            adjacency[*vertex as usize]
                .entry(right)
                .or_default()
                .push(left);
        }
    }
    for (index, faces) in vertex_faces.iter().enumerate() {
        cancelled(token)?;
        if faces.is_empty() {
            return Err(invalid("unused output vertex"));
        }
        let mut visited = BTreeSet::new();
        let mut pending = vec![faces[0]];
        while let Some(face) = pending.pop() {
            checkpoint(token, "output.topology.fan")?;
            if !visited.insert(face) {
                continue;
            }
            let neighbors = adjacency[index]
                .get(&face)
                .ok_or_else(|| invalid("output vertex fan is incomplete"))?;
            if neighbors.len() != 2 {
                return Err(invalid("output vertex fan is not a closed cycle"));
            }
            pending.extend(neighbors);
        }
        if visited.len() != faces.len() {
            return Err(invalid("output has disconnected vertex fans"));
        }
    }
    let tolerance = budget.source_scale.max(1.0) * 1e-9;
    for left in 0..records.len() {
        checkpoint(token, "output.topology.pairs")?;
        for right in left + 1..records.len() {
            charge(
                &mut work.triangle_pairs,
                1,
                work.limits.max_triangle_pair_tests,
                "triangle-pair-test",
            )?;
            if work.triangle_pairs % 64 == 0 {
                checkpoint(token, "output.topology.pairs")?;
            }
            if sat_disjoint(
                triangle_points(&records[left]),
                triangle_points(&records[right]),
                tolerance,
            ) {
                continue;
            }
            let class =
                crate::boolean_general::classify_pair(&records[left], &records[right], tolerance);
            if class == crate::GeneralBooleanPairClass::Disjoint {
                continue;
            }
            let shared = records[left]
                .corner_ids
                .into_iter()
                .filter(|id| records[right].corner_ids.contains(id))
                .collect::<Vec<_>>();
            if !crate::boolean_general::prescribed_shared_contact(
                &records[left],
                &records[right],
                class,
                &shared,
            ) && !crate::boolean_general::exact_separating_shared_contact(
                &records[left],
                &records[right],
                &shared,
            ) {
                return Err(invalid(format!("output surface pair {left}/{right} has unsupported intersection/contact: {class:?}, shared={shared:?}, left={:?}, right={:?}",records[left].positions,records[right].positions)));
            }
        }
    }
    let mut result = Vec::with_capacity(edges.len());
    for (index, edge) in edges.into_keys().enumerate() {
        if index % 64 == 0 {
            checkpoint(token, "output.topology.edge_inventory")?;
        }
        result.push(edge);
    }
    Ok(result)
}

fn feature_separation(
    vertices: &[GeneralBooleanResultVertex],
    triangles: &[GeneralBooleanResultTriangle],
    edges: &[(u32, u32)],
    budget: GeneralBooleanOutputBudget,
    work: &mut Work,
    token: Option<&AtomicBool>,
) -> Result<(f64, f64, f64, f64)> {
    let mut min_vertex_lower = f64::INFINITY;
    let mut max_vertex_width = 0.0_f64;
    let mut min_vertex_face_lower = f64::INFINITY;
    let mut min_edge_edge_lower = f64::INFINITY;
    for left in 0..vertices.len() {
        checkpoint(token, "output.features.vertices")?;
        for right in left + 1..vertices.len() {
            charge(
                &mut work.vertex_pairs,
                1,
                work.limits.max_vertex_pair_tests,
                "vertex-pair-test",
            )?;
            if work.vertex_pairs % 64 == 0 {
                cancelled(token)?;
            }
            let a = vec3(vertices[left].point);
            let b = vec3(vertices[right].point);
            let interval = vertex_separation_interval(a, b)?;
            min_vertex_lower = min_vertex_lower.min(interval[0]);
            max_vertex_width = max_vertex_width.max(interval[1] - interval[0]);
            if interval[0] <= budget.min_feature_gap {
                return Err(invalid("distinct output vertices are below feature gap"));
            }
        }
    }
    for (vertex_index, vertex) in vertices.iter().enumerate() {
        checkpoint(token, "output.features.vertex_face")?;
        for (index, triangle) in triangles.iter().enumerate() {
            if index % 64 == 0 {
                checkpoint(token, "output.features.vertex_face")?;
            }
            if triangle.vertices.contains(&(vertex_index as u32)) {
                continue;
            }
            charge(
                &mut work.features,
                1,
                work.limits.max_feature_tests,
                "feature-test",
            )?;
            if work.features % 64 == 0 {
                cancelled(token)?;
            }
            let points = triangle
                .vertices
                .map(|id| vec3(vertices[id as usize].point));
            let separation = vertex_face_distance(vec3(vertex.point), points)?;
            min_vertex_face_lower = min_vertex_face_lower.min(separation);
            if separation <= budget.min_feature_gap {
                return Err(invalid(
                    "nonincident vertex-face features are below feature gap",
                ));
            }
        }
    }
    for (index, &(a, b)) in edges.iter().enumerate() {
        checkpoint(token, "output.features.edge_edge")?;
        for (pair_index, &(c, d)) in edges[index + 1..].iter().enumerate() {
            if pair_index % 64 == 0 {
                checkpoint(token, "output.features.edge_edge")?;
            }
            if a == c || a == d || b == c || b == d {
                continue;
            }
            charge(
                &mut work.features,
                1,
                work.limits.max_feature_tests,
                "feature-test",
            )?;
            if work.features % 64 == 0 {
                cancelled(token)?;
            }
            let [a, b, c, d] = [a, b, c, d].map(|id| vec3(vertices[id as usize].point));
            let separation = edge_edge_separation(a, b, c, d)?;
            min_edge_edge_lower = min_edge_edge_lower.min(separation);
            if separation <= budget.min_feature_gap {
                return Err(invalid(
                    "nonincident edge-edge features are below feature gap",
                ));
            }
        }
    }
    if !min_vertex_lower.is_finite() {
        min_vertex_lower = 0.0;
    }
    if !min_vertex_face_lower.is_finite() {
        min_vertex_face_lower = 0.0;
    }
    if !min_edge_edge_lower.is_finite() {
        min_edge_edge_lower = 0.0;
    }
    Ok((
        min_vertex_lower,
        max_vertex_width,
        min_vertex_face_lower,
        min_edge_edge_lower,
    ))
}

fn graph_audit(
    vertices: &[GeneralBooleanResultVertex],
    triangles: &[GeneralBooleanResultTriangle],
    budget: GeneralBooleanOutputBudget,
    limits: GeneralBooleanOutputLimits,
    token: Option<&AtomicBool>,
) -> Result<GeneralBooleanOutputAudit> {
    cancelled(token)?;
    let mut work = Work::new(limits)?;
    let budget_values = [
        budget.source_scale,
        budget.coordinate_magnitude,
        budget.max_f32_spacing,
        budget.error_budget,
        budget.min_feature_gap,
        budget.merge_guard,
        budget.construction_allowance,
    ];
    if budget_values
        .iter()
        .any(|value| !value.is_finite() || *value <= 0.0)
        || budget.min_feature_gap < 8.0 * budget.error_budget
        || budget.merge_guard < 2.0 * budget.error_budget
    {
        return Err(invalid(
            "output budget must contain finite positive conservative thresholds",
        ));
    }
    if vertices.is_empty() || triangles.is_empty() {
        return Err(invalid("output graph is empty"));
    }
    if vertices.len() > limits.max_vertices || triangles.len() > limits.max_triangles {
        return Err(invalid("output graph count limit exceeded"));
    }
    let triangle_pairs = pair_count(triangles.len())?
        .checked_mul(2)
        .ok_or_else(|| invalid("triangle-pair-test count overflow"))?;
    let vertex_pairs = pair_count(vertices.len())?
        .checked_mul(2)
        .ok_or_else(|| invalid("vertex-pair-test count overflow"))?;
    if triangle_pairs > limits.max_triangle_pair_tests {
        return Err(invalid("triangle-pair-test limit exceeded"));
    }
    if vertex_pairs > limits.max_vertex_pair_tests {
        return Err(invalid("vertex-pair-test limit exceeded"));
    }
    work.bytes(vertices.len(), 2048)?;
    work.bytes(triangles.len(), 4096)?;
    let mut identities = BTreeSet::new();
    for (index, vertex) in vertices.iter().enumerate() {
        if index % 64 == 0 {
            checkpoint(token, "output.identities")?;
        }
        if !finite_point(vertex.point) {
            return Err(invalid("output f64 vertex is not finite"));
        }
        if !identities.insert(key(vertex)) {
            return Err(invalid("duplicate symbolic output vertex identity"));
        }
        if matches!(
            key(vertex),
            VertexKey::SourceCorner {
                id: ComponentId(0),
                ..
            }
        ) {
            return Err(invalid("source corner ID must be positive"));
        }
    }
    let mut positions_f32 = Vec::with_capacity(vertices.len());
    let mut rounded_vertices = Vec::with_capacity(vertices.len());
    let mut max_roundtrip_error: f64 = 0.0;
    let mut max_roundtrip_interval_bound: f64 = 0.0;
    for vertex in vertices {
        cancelled(token)?;
        let [x_bound, y_bound, z_bound] = vertex.point.map(roundtrip_component_bound);
        let component_bounds = [x_bound?, y_bound?, z_bound?];
        let interval_bound = component_bounds
            .iter()
            .map(|bound| bound * bound)
            .sum::<f64>()
            .sqrt();
        if !interval_bound.is_finite() || interval_bound <= 0.0 {
            return Err(invalid("output roundtrip interval is not finite"));
        }
        let rounded = vertex.point.map(|value| value as f32);
        if rounded.iter().any(|value| !value.is_finite()) {
            return Err(invalid("output downcast is not finite in f32"));
        }
        let restored = rounded.map(f64::from);
        let error = vec3(vertex.point).distance(vec3(restored));
        if !error.is_finite()
            || error > interval_bound + 64.0 * f64::EPSILON * (1.0 + interval_bound)
        {
            return Err(invalid(
                "f32 roundtrip exceeds its finite-neighbor interval",
            ));
        }
        if !error.is_finite()
            || error
                + if matches!(key(vertex), VertexKey::Event(_)) {
                    budget.construction_allowance
                } else {
                    0.0
                }
                > budget.error_budget
        {
            return Err(invalid(
                "f32 roundtrip plus construction allowance exceeds error budget",
            ));
        }
        max_roundtrip_error = max_roundtrip_error.max(error);
        max_roundtrip_interval_bound = max_roundtrip_interval_bound.max(interval_bound);
        positions_f32.push(rounded);
        rounded_vertices.push(GeneralBooleanResultVertex {
            kind: vertex.kind,
            point: restored,
        });
    }
    let edges = topology_and_embedding(vertices, triangles, budget, &mut work, token)?;
    let f64_self_intersection_checked = true;
    let (
        f64_min_vertex_lower,
        f64_max_vertex_width,
        f64_min_vertex_face_lower,
        f64_min_edge_edge_lower,
    ) = feature_separation(vertices, triangles, &edges, budget, &mut work, token)?;
    let rounded_edges =
        topology_and_embedding(&rounded_vertices, triangles, budget, &mut work, token)?;
    let f32_self_intersection_checked = true;
    let (
        f32_min_vertex_lower,
        f32_max_vertex_width,
        f32_min_vertex_face_lower,
        f32_min_edge_edge_lower,
    ) = feature_separation(
        &rounded_vertices,
        triangles,
        &rounded_edges,
        budget,
        &mut work,
        token,
    )?;
    let min_vertex_separation_lower_bound = f64_min_vertex_lower.min(f32_min_vertex_lower);
    let max_vertex_separation_interval_width = f64_max_vertex_width.max(f32_max_vertex_width);
    let min_vertex_face_separation_lower_bound =
        f64_min_vertex_face_lower.min(f32_min_vertex_face_lower);
    let min_edge_edge_separation_lower_bound = f64_min_edge_edge_lower.min(f32_min_edge_edge_lower);
    for (index, triangle) in triangles.iter().enumerate() {
        if index % 64 == 0 {
            checkpoint(token, "output.orientation")?;
        }
        let [a, b, c] = triangle
            .vertices
            .map(|id| vec3(vertices[id as usize].point));
        let [ar, br, cr] = triangle
            .vertices
            .map(|id| vec3(rounded_vertices[id as usize].point));
        let before = (b - a).cross(c - a);
        let after = (br - ar).cross(cr - ar);
        let orientation_interval = triangle_orientation_interval([a, b, c], [ar, br, cr])?;
        work.min_triangle_orientation_lower_bound = work
            .min_triangle_orientation_lower_bound
            .min(orientation_interval[0]);
        if orientation_interval[0] <= 0.0 {
            return Err(invalid(
                "f32 output triangle orientation interval is unresolved or reversed",
            ));
        }
        // Strict positive agreement rejects a face reversal even if the rounded
        // closed graph retains positive total volume and unchanged incidence.
        let dot = before.dot(after);
        if !dot.is_finite() || dot <= 1024.0 * f64::EPSILON * before.length() * after.length() {
            return Err(invalid(
                "f32 output triangle orientation is unresolved or reversed",
            ));
        }
    }
    checkpoint(token, "output.final_publish")?;
    Ok(GeneralBooleanOutputAudit {
        budget,
        positions_f32,
        max_roundtrip_error,
        max_roundtrip_interval_bound,
        min_vertex_separation_lower_bound,
        max_vertex_separation_interval_width,
        min_triangle_altitude_lower_bound: work.min_triangle_altitude_lower_bound,
        max_triangle_altitude_interval_width: work.max_triangle_altitude_interval_width,
        min_vertex_face_separation_lower_bound,
        min_edge_edge_separation_lower_bound,
        f64_self_intersection_checked,
        f32_self_intersection_checked,
        min_triangle_orientation_lower_bound: work.min_triangle_orientation_lower_bound,
        triangle_orientation_interval_checked: true,
        triangle_pair_tests: work.triangle_pairs,
        vertex_pair_tests: work.vertex_pairs,
        feature_tests: work.features,
        geometry_bytes: work.bytes,
        f64_finite_checked: true,
        f64_topology_checked: true,
        f64_embedding_checked: true,
        f32_finite_checked: true,
        f32_roundtrip_checked: true,
        roundtrip_interval_checked: true,
        vertex_separation_interval_checked: true,
        triangle_altitude_interval_checked: true,
        f32_topology_checked: true,
        feature_separation_checked: true,
        provenance_checked: false,
        propagated_error_certified: false,
        output_geometry_qualified: false,
        complete: true,
    })
}

/// Audit represented coordinates, topology, contacts and f32 conversion only.
/// This low-level entry point cannot establish CSG or source provenance.
pub fn general_boolean_output_graph_audit(
    vertices: &[GeneralBooleanResultVertex],
    triangles: &[GeneralBooleanResultTriangle],
    budget: GeneralBooleanOutputBudget,
    limits: GeneralBooleanOutputLimits,
) -> Result<GeneralBooleanOutputAudit> {
    graph_audit(vertices, triangles, budget, limits, None)
}

/// Audit a disposable graph with the same token used by source-bound callers.
pub fn general_boolean_output_graph_audit_with_cancellation(
    vertices: &[GeneralBooleanResultVertex],
    triangles: &[GeneralBooleanResultTriangle],
    budget: GeneralBooleanOutputBudget,
    limits: GeneralBooleanOutputLimits,
    token: &AtomicBool,
) -> Result<GeneralBooleanOutputAudit> {
    graph_audit(vertices, triangles, budget, limits, Some(token))
}

fn audit_sources(
    left: &Mesh,
    right: &Mesh,
    result: &GeneralBooleanResult,
    limits: GeneralBooleanOutputLimits,
    token: Option<&AtomicBool>,
) -> Result<GeneralBooleanOutputAudit> {
    cancelled(token)?;
    Work::new(limits)?;
    if result.vertices.len() > limits.max_vertices || result.triangles.len() > limits.max_triangles
    {
        return Err(invalid("result input count limit exceeded"));
    }
    let fresh = if let Some(token) = token {
        general_boolean_result_with_cancellation(
            left,
            right,
            result.operation,
            limits.result,
            token,
        )?
    } else {
        general_boolean_result(left, right, result.operation, limits.result)?
    };
    // Full diagnostic equality binds all vertex coordinates, fragment selection,
    // provenance, UV/materials and source identities. No serialized Boolean is
    // treated as authority. This deliberately rejects caller-mutated evidence.
    if !result_equal(&fresh, result, token)? {
        return Err(invalid(
            "result differs from fresh source-bound reconstruction",
        ));
    }
    cancelled(token)?;
    let budget = output_budget(left, right, token)?;
    let mut audit = graph_audit(&fresh.vertices, &fresh.triangles, budget, limits, token)?;
    audit.provenance_checked = true;
    Ok(audit)
}

// Destructuring without `..` makes added record fields a compile error here,
// so cancellation cannot silently weaken the full structured-equality contract.
macro_rules! scalar_fields_equal {
    ($record:ident, $left:ident, $right:ident; [$($scalar:ident),*]; [$($variable:ident),*]) => {{
        let crate::$record { $($scalar: _,)* $($variable: _,)* } = $left;
        true $(&& $left.$scalar == $right.$scalar)*
    }};
}

fn result_equal(
    left: &crate::GeneralBooleanResult,
    right: &crate::GeneralBooleanResult,
    token: Option<&AtomicBool>,
) -> Result<bool> {
    checkpoint(token, "output.equal.result")?;
    if !scalar_fields_equal!(GeneralBooleanResult, left, right; [operation, source_triangle_digest, fragment_ledger_digest, signed_volume, volume_error_bound, classification_error_bound, stitching_error_bound, propagated_error_bound, propagated_error_checked, sample_triangle_tests, ray_triangle_tests, ray_attempts, topology_tests, shell_containment_tests, geometry_bytes, closed_topology_checked, shell_containment_checked, output_geometry_qualified, complete]; [left_qualification, right_qualification, vertices, triangles, decisions, shells])
    {
        return Ok(false);
    }
    if !solid_equal(&left.left_qualification, &right.left_qualification, token)? {
        return Ok(false);
    }
    if !solid_equal(&left.right_qualification, &right.right_qualification, token)? {
        return Ok(false);
    }
    if !slice_eq(
        &left.vertices,
        &right.vertices,
        token,
        "output.equal.result.vertices",
    )? {
        return Ok(false);
    }
    if !slice_eq(
        &left.triangles,
        &right.triangles,
        token,
        "output.equal.result.triangles",
    )? {
        return Ok(false);
    }
    if !slice_eq(
        &left.decisions,
        &right.decisions,
        token,
        "output.equal.result.decisions",
    )? {
        return Ok(false);
    }
    if left.shells.len() != right.shells.len() {
        return Ok(false);
    }
    for (left, right) in left.shells.iter().zip(&right.shells) {
        if !result_shell_equal(left, right, token)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn solid_equal(
    left: &crate::GeneralBooleanSolidQualification,
    right: &crate::GeneralBooleanSolidQualification,
    token: Option<&AtomicBool>,
) -> Result<bool> {
    checkpoint(token, "output.equal.solid")?;
    if !scalar_fields_equal!(GeneralBooleanSolidQualification, left, right; [operand, containment_tests, ray_triangle_tests, ray_attempts, complete, shell_containment_checked, occupied_volume]; [source_audit, shells])
    {
        return Ok(false);
    }
    if !source_audit_equal(&left.source_audit, &right.source_audit, token)? {
        return Ok(false);
    }
    if left.shells.len() != right.shells.len() {
        return Ok(false);
    }
    for (left, right) in left.shells.iter().zip(&right.shells) {
        if !source_shell_equal(left, right, token)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn result_shell_equal(
    left: &crate::GeneralBooleanResultShell,
    right: &crate::GeneralBooleanResultShell,
    token: Option<&AtomicBool>,
) -> Result<bool> {
    checkpoint(token, "output.equal.result_shell")?;
    if !scalar_fields_equal!(GeneralBooleanResultShell, left, right; [shell_index, signed_volume, volume_error_bound, containment_depth, parent_shell, outward]; [triangle_indices])
    {
        return Ok(false);
    }
    if !slice_eq(
        &left.triangle_indices,
        &right.triangle_indices,
        token,
        "output.equal.result_shell.triangle_indices",
    )? {
        return Ok(false);
    }
    Ok(true)
}

fn source_shell_equal(
    left: &crate::GeneralBooleanSolidShell,
    right: &crate::GeneralBooleanSolidShell,
    token: Option<&AtomicBool>,
) -> Result<bool> {
    checkpoint(token, "output.equal.source_shell")?;
    if !scalar_fields_equal!(GeneralBooleanSolidShell, left, right; [shell_index, first_source_face_id, signed_volume, volume_error_bound, containment_depth, parent_shell, outward]; [triangle_indices])
    {
        return Ok(false);
    }
    if !slice_eq(
        &left.triangle_indices,
        &right.triangle_indices,
        token,
        "output.equal.source_shell.triangle_indices",
    )? {
        return Ok(false);
    }
    Ok(true)
}

fn source_audit_equal(
    left: &crate::GeneralBooleanSelfIntersectionAudit,
    right: &crate::GeneralBooleanSelfIntersectionAudit,
    token: Option<&AtomicBool>,
) -> Result<bool> {
    checkpoint(token, "output.equal.source_audit")?;
    if !scalar_fields_equal!(GeneralBooleanSelfIntersectionAudit, left, right; [operand, triangle_records_digest, policy, triangle_count, pair_tests, aabb_candidates, prescribed_contacts, unresolved_findings, complete, no_self_intersections_found, shell_containment_checked]; [findings])
    {
        return Ok(false);
    }
    if left.findings.len() != right.findings.len() {
        return Ok(false);
    }
    for (left, right) in left.findings.iter().zip(&right.findings) {
        if !finding_equal(left, right, token)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn finding_equal(
    left: &crate::GeneralBooleanSelfIntersectionFinding,
    right: &crate::GeneralBooleanSelfIntersectionFinding,
    token: Option<&AtomicBool>,
) -> Result<bool> {
    checkpoint(token, "output.equal.finding")?;
    if !scalar_fields_equal!(GeneralBooleanSelfIntersectionFinding, left, right; [triangle_a, triangle_b, source_face_a, source_face_b, class]; [shared_corner_ids])
    {
        return Ok(false);
    }
    if !slice_eq(
        &left.shared_corner_ids,
        &right.shared_corner_ids,
        token,
        "output.equal.finding.shared_corner_ids",
    )? {
        return Ok(false);
    }
    Ok(true)
}

/// Rebuild a result from fresh immutable sources, bind every diagnostic field,
/// then audit both represented f64 and f32 surfaces. No Mesh IDs are allocated.
pub fn general_boolean_output_audit(
    left: &Mesh,
    right: &Mesh,
    result: &GeneralBooleanResult,
    limits: GeneralBooleanOutputLimits,
) -> Result<GeneralBooleanOutputAudit> {
    audit_sources(left, right, result, limits, None)
}

/// Output loops poll cancellation at most every 64 pairs/features, and source
/// reconstruction receives the same token. Checkpoints are cooperative work
/// boundaries; they do not certify a wall-clock cancellation deadline.
pub fn general_boolean_output_audit_with_cancellation(
    left: &Mesh,
    right: &Mesh,
    result: &GeneralBooleanResult,
    limits: GeneralBooleanOutputLimits,
    token: &AtomicBool,
) -> Result<GeneralBooleanOutputAudit> {
    audit_sources(left, right, result, limits, Some(token))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean_cancellation::{set_test_cancel_after, set_test_cancel_in_stage};
    use crate::GeneralBooleanResultVertexKind;

    fn sources() -> (Mesh, Mesh) {
        let (vertices, triangles) = tetra();
        let make = |offset: f64| {
            serde_json::from_value(serde_json::json!({
                "name": "output cancellation",
                "vertices": vertices.iter().enumerate().map(|(i, vertex)|
                    serde_json::json!({"id": i + 1, "position": vertex.point.map(|v| v + offset)}))
                    .collect::<Vec<_>>(),
                "faces": triangles.iter().enumerate().map(|(i, triangle)|
                    serde_json::json!({"id": i + 5, "vertices": triangle.vertices.map(|v| v + 1)}))
                    .collect::<Vec<_>>(),
                "next_component_id": 9
            }))
            .unwrap()
        };
        (make(0.0), make(0.25))
    }

    #[test]
    fn output_graph_and_budget_cancellation_preserve_inputs_and_retry_bytes() {
        let (vertices, triangles) = tetra();
        let before = serde_json::to_vec(&(&vertices, &triangles)).unwrap();
        for (stage, passes) in [
            ("output.identities", 0),
            ("output.topology.edges", 0),
            ("output.topology.fan", 1),
            ("output.topology.pairs", 1),
            ("output.topology.edge_inventory", 0),
            ("output.features.vertices", 1),
            ("output.features.vertex_face", 1),
            ("output.features.edge_edge", 1),
            ("output.orientation", 0),
            ("output.final_publish", 0),
        ] {
            let token = AtomicBool::new(false);
            set_test_cancel_in_stage(stage, passes);
            let result = general_boolean_output_graph_audit_with_cancellation(
                &vertices,
                &triangles,
                budget(),
                GeneralBooleanOutputLimits::default(),
                &token,
            );
            set_test_cancel_after(None);
            let error = result.expect_err(stage);
            assert!(
                matches!(error, EzeeError::InvalidArgument(_)),
                "{stage}: {error}"
            );
            assert!(error.to_string().contains(stage), "{stage}: {error}");
            assert_eq!(
                serde_json::to_vec(&(&vertices, &triangles)).unwrap(),
                before
            );
        }
        let plain = general_boolean_output_graph_audit(
            &vertices,
            &triangles,
            budget(),
            GeneralBooleanOutputLimits::default(),
        )
        .unwrap();
        let retry = general_boolean_output_graph_audit_with_cancellation(
            &vertices,
            &triangles,
            budget(),
            GeneralBooleanOutputLimits::default(),
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(
            serde_json::to_vec(&plain).unwrap(),
            serde_json::to_vec(&retry).unwrap()
        );
        let (left, right) = sources();
        for stage in ["output.budget.vertices", "output.budget.publish"] {
            let token = AtomicBool::new(false);
            set_test_cancel_in_stage(stage, 0);
            let result = general_boolean_output_budget_with_cancellation(&left, &right, &token);
            set_test_cancel_after(None);
            assert!(result.unwrap_err().to_string().contains(stage));
        }
    }

    #[test]
    fn structured_equality_preserves_partial_eq_and_polls_nested_vectors() {
        let (left, right) = sources();
        let result = general_boolean_result(
            &left,
            &right,
            crate::GeneralBooleanResultOperation::Difference,
            crate::GeneralBooleanResultLimits::default(),
        )
        .unwrap();
        assert!(result_equal(&result, &result, None).unwrap());
        for stage in [
            "output.equal.result",
            "output.equal.solid",
            "output.equal.source_audit",
            "output.equal.source_shell",
            "output.equal.source_shell.triangle_indices",
            "output.equal.result.vertices",
            "output.equal.result.triangles",
            "output.equal.result.decisions",
            "output.equal.result_shell",
            "output.equal.result_shell.triangle_indices",
        ] {
            let token = AtomicBool::new(false);
            set_test_cancel_in_stage(stage, 0);
            let equal = result_equal(&result, &result, Some(&token));
            set_test_cancel_after(None);
            assert!(equal.unwrap_err().to_string().contains(stage));
        }
        // Perturb every deserializable scalar leaf: typed equality must agree
        // with derived PartialEq throughout the nested evidence record.
        fn perturb(value: &serde_json::Value) -> Vec<serde_json::Value> {
            use serde_json::Value;
            let mut variants = Vec::new();
            match value {
                Value::Object(fields) => {
                    for (key, child) in fields {
                        for replacement in perturb(child) {
                            let mut changed = value.clone();
                            changed[key] = replacement;
                            variants.push(changed);
                        }
                    }
                }
                Value::Array(items) => {
                    for (index, child) in items.iter().enumerate() {
                        for replacement in perturb(child) {
                            let mut changed = value.clone();
                            changed[index] = replacement;
                            variants.push(changed);
                        }
                    }
                    let mut changed = items.clone();
                    changed.pop();
                    variants.push(Value::Array(changed));
                }
                Value::Number(number) => {
                    if let Some(number) = number.as_u64() {
                        variants.push(serde_json::json!(number + 1));
                    } else {
                        variants.push(serde_json::json!(number.as_f64().unwrap() + 1.0));
                    }
                }
                Value::Bool(flag) => variants.push(Value::Bool(!flag)),
                Value::String(string) => variants.push(Value::String(format!("{string}changed"))),
                Value::Null => variants.push(serde_json::json!(1)),
            }
            variants
        }
        let mut checked = 0;
        for variant in perturb(&serde_json::to_value(&result).unwrap()) {
            if let Ok(changed) = serde_json::from_value::<GeneralBooleanResult>(variant) {
                assert_eq!(
                    result_equal(&result, &changed, None).unwrap(),
                    result == changed
                );
                checked += 1;
            }
        }
        assert!(checked > 100);
        // PartialEq accepts signed zero even though serialized bytes differ.
        let mut plus_zero = result.clone();
        plus_zero.vertices[0].point[0] = 0.0;
        let mut minus_zero = plus_zero.clone();
        minus_zero.vertices[0].point[0] = -0.0;
        assert!(result_equal(&plus_zero, &minus_zero, None).unwrap());

        // Findings are empty for qualified sources; synthetic evidence exercises
        // their nested vector comparison without treating it as CSG authority.
        let mut with_finding = result.clone();
        with_finding.left_qualification.source_audit.findings.push(
            crate::GeneralBooleanSelfIntersectionFinding {
                triangle_a: 0,
                triangle_b: 1,
                source_face_a: ComponentId(5),
                source_face_b: ComponentId(6),
                class: crate::GeneralBooleanPairClass::Ambiguous,
                shared_corner_ids: (1..=130).map(ComponentId).collect(),
            },
        );
        let mut changed = with_finding.clone();
        changed.left_qualification.source_audit.findings[0].shared_corner_ids[129] =
            ComponentId(999);
        assert!(!result_equal(&with_finding, &changed, None).unwrap());
        for (stage, passes) in [
            ("output.equal.finding", 0),
            ("output.equal.finding.shared_corner_ids", 2),
        ] {
            let token = AtomicBool::new(false);
            set_test_cancel_in_stage(stage, passes);
            let compared = result_equal(&with_finding, &with_finding, Some(&token));
            set_test_cancel_after(None);
            assert!(compared.unwrap_err().to_string().contains(stage));
        }
    }

    fn budget() -> GeneralBooleanOutputBudget {
        GeneralBooleanOutputBudget {
            source_scale: 2.0,
            coordinate_magnitude: 2.0,
            max_f32_spacing: 2.384_185_791_015_625e-7,
            error_budget: 1.0e-5,
            min_feature_gap: 8.0e-5,
            merge_guard: 2.0e-5,
            construction_allowance: 1e-9,
        }
    }

    fn tetra() -> (
        Vec<GeneralBooleanResultVertex>,
        Vec<GeneralBooleanResultTriangle>,
    ) {
        let points = [[0., 0., 0.], [2., 0., 0.], [0., 2., 0.], [0., 0., 2.]];
        let vertices = points
            .into_iter()
            .enumerate()
            .map(|(id, point)| GeneralBooleanResultVertex {
                kind: GeneralBooleanResultVertexKind::Event(id as u32),
                point,
            })
            .collect();
        let faces = [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]];
        let triangles = faces
            .into_iter()
            .enumerate()
            .map(|(index, vertices)| GeneralBooleanResultTriangle {
                vertices,
                operand: GeneralBooleanOperand::Left,
                source_face_id: ComponentId(index as u64 + 1),
                source_triangle_index: index as u32,
                triangle_index: index as u32,
                fragment_index: 0,
                reversed: false,
                uv0: None,
                material_slot: None,
            })
            .collect();
        (vertices, triangles)
    }

    #[test]
    fn graph_audit_accepts_closed_tetra_and_keeps_publication_false() {
        let (vertices, triangles) = tetra();
        let audit = general_boolean_output_graph_audit(
            &vertices,
            &triangles,
            budget(),
            GeneralBooleanOutputLimits::default(),
        )
        .unwrap();
        assert!(audit.complete);
        assert!(audit.f64_embedding_checked && audit.f32_topology_checked);
        assert!(audit.roundtrip_interval_checked);
        assert!(audit.max_roundtrip_interval_bound >= audit.max_roundtrip_error);
        assert!(audit.vertex_separation_interval_checked);
        assert!(audit.min_vertex_separation_lower_bound > 0.0);
        assert!(audit.max_vertex_separation_interval_width >= 0.0);
        assert!(audit.triangle_altitude_interval_checked);
        assert!(audit.min_triangle_altitude_lower_bound > 0.0);
        assert!(audit.max_triangle_altitude_interval_width >= 0.0);
        assert!(audit.min_vertex_face_separation_lower_bound > 0.0);
        assert!(audit.min_edge_edge_separation_lower_bound > 0.0);
        assert!(audit.f64_self_intersection_checked);
        assert!(audit.f32_self_intersection_checked);
        assert!(audit.triangle_orientation_interval_checked);
        assert!(audit.min_triangle_orientation_lower_bound > 0.0);
        assert!(!audit.propagated_error_certified);
        assert!(!audit.output_geometry_qualified);
    }

    #[test]
    fn graph_audit_rejects_f32_feature_collapse() {
        let vertices = vec![
            GeneralBooleanResultVertex {
                kind: GeneralBooleanResultVertexKind::Event(1),
                point: [16_777_216.0, 0.0, 0.0],
            },
            GeneralBooleanResultVertex {
                kind: GeneralBooleanResultVertexKind::Event(2),
                point: [16_777_216.5, 0.0, 0.0],
            },
            GeneralBooleanResultVertex {
                kind: GeneralBooleanResultVertexKind::Event(3),
                point: [16_777_216.0, 1.0, 0.0],
            },
        ];
        let triangles = vec![GeneralBooleanResultTriangle {
            vertices: [0, 1, 2],
            operand: GeneralBooleanOperand::Left,
            source_face_id: ComponentId(1),
            source_triangle_index: 0,
            triangle_index: 0,
            fragment_index: 0,
            reversed: false,
            uv0: None,
            material_slot: None,
        }];
        let error = general_boolean_output_graph_audit(
            &vertices,
            &triangles,
            GeneralBooleanOutputBudget {
                source_scale: 1.0,
                coordinate_magnitude: 16_777_216.0,
                max_f32_spacing: 2.0,
                error_budget: 4.0,
                min_feature_gap: 32.0,
                merge_guard: 8.0,
                construction_allowance: 1e-9,
            },
            GeneralBooleanOutputLimits::default(),
        )
        .unwrap_err();
        assert!(error.to_string().contains("feature") || error.to_string().contains("altitude"));
    }

    #[test]
    fn roundtrip_interval_witness_uses_finite_neighbors_and_covers_cast_error() {
        for value in [0.0, f64::from(f32::MIN_POSITIVE), 1.0, 16_777_216.0] {
            let bound = roundtrip_component_bound(value).unwrap();
            let restored = f64::from(value as f32);
            assert!(bound > 0.0);
            assert!((value - restored).abs() <= bound);
        }
        assert!(roundtrip_component_bound(f64::INFINITY).is_err());
        assert!(roundtrip_component_bound(f64::from(f32::MAX) * 2.0).is_err());
    }

    #[test]
    fn vertex_separation_interval_is_outward_and_rejects_overflow() {
        let interval = vertex_separation_interval(DVec3::ZERO, DVec3::X).unwrap();
        assert!(interval[0] <= 1.0 && interval[1] >= 1.0);
        assert!(interval[0] >= 0.0);
        assert!(interval[0] <= interval[1]);
        assert!(
            vertex_separation_interval(DVec3::splat(f64::MAX), DVec3::splat(-f64::MAX),).is_err()
        );
    }

    #[test]
    fn triangle_altitude_interval_is_outward_and_rejects_invalid_geometry() {
        let interval = triangle_altitude_interval([DVec3::ZERO, DVec3::X, DVec3::Y]).unwrap();
        let altitude = 1.0 / 2.0_f64.sqrt();
        assert!(interval[0] <= altitude && interval[1] >= altitude);
        assert!(interval[0] >= 0.0 && interval[0] <= interval[1]);
        assert!(triangle_altitude_interval([DVec3::ZERO; 3]).is_err());
        assert!(triangle_altitude_interval([
            DVec3::splat(f64::MAX),
            DVec3::splat(-f64::MAX),
            DVec3::ZERO,
        ])
        .is_err());
    }

    #[test]
    fn triangle_orientation_interval_rejects_reversal_and_accepts_roundtrip() {
        let original = [DVec3::ZERO, DVec3::X, DVec3::Y];
        let restored = [
            DVec3::new(1.0e-8, 0.0, 0.0),
            DVec3::new(1.0, 1.0e-8, 0.0),
            DVec3::new(0.0, 1.0, 1.0e-8),
        ];
        let interval = triangle_orientation_interval(original, restored).unwrap();
        assert!(interval[0] > 0.0);
        assert!(interval[0] <= interval[1]);

        let tiny = [
            DVec3::ZERO,
            DVec3::new(1.0e-4, 0.0, 0.0),
            DVec3::new(0.0, 1.0e-4, 0.0),
        ];
        let interval = triangle_orientation_interval(tiny, tiny).unwrap();
        assert!(interval[0] > 0.0);

        let reversed = [original[0], original[2], original[1]];
        let interval = triangle_orientation_interval(original, reversed).unwrap();
        assert!(interval[0] <= 0.0);
    }
}
