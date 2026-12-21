//! General Boolean G0/G1 groundwork.
//!
//! This module deliberately stops at qualification, broad-phase candidates,
//! and a conservative triangle-pair ledger. It does not split faces, classify
//! fragments against a solid, stitch loops, or return a Boolean mesh. The
//! bounded axis-aligned box kernel in [`crate::boolean_axis_aligned_boxes`]
//! retains its exact box contract. The checked general runtime and scene
//! modifier are documented in `GENERAL_BOOLEAN_RUNTIME.md`.

use crate::boolean_cancellation::{checkpoint, json_digest};
use crate::{ComponentId, EzeeError, Mesh, Result};
use glam::DVec3;
use robust::{orient2d, orient3d, Coord, Coord3D};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicBool;

const DEFAULT_MAX_TRIANGLES: usize = 16_384;
const DEFAULT_MAX_CANDIDATE_PAIRS: usize = 1_000_000;
const DEFAULT_MAX_LEDGER_EVENTS: usize = 262_144;
const RELATIVE_TOLERANCE: f64 = 1.0e-9;
const MIN_FEATURE_SCALE: f64 = 1.0e-12;

/// Which source contributed a triangle record.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum GeneralBooleanOperand {
    Left,
    Right,
}

/// Conservative result of testing one candidate triangle pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GeneralBooleanPairClass {
    /// A separating axis or plane proves that the pair cannot meet.
    Disjoint,
    /// The pair has a positive-length non-coplanar intersection candidate.
    Transverse,
    /// The supporting planes coincide and the projected triangles overlap in
    /// positive area. This requires a coplanar policy before it can be split.
    CoplanarOverlap,
    /// The pair meets only at a boundary, tangent, point, or zero-length
    /// segment at the declared tolerance.
    Tangent,
    /// A finite, deterministic sign could not be established. Ambiguous
    /// geometry must never be silently treated as disjoint.
    Ambiguous,
}

/// Explicit limits for the qualification and ledger phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanLimits {
    pub max_triangles_per_operand: usize,
    /// Bounds full AABB overlap tests after deterministic X-axis sweeping,
    /// even if no candidate is retained.
    pub max_aabb_tests: usize,
    pub max_candidate_pairs: usize,
    /// Non-disjoint pair entries, not constructed intersection endpoints.
    pub max_ledger_events: usize,
}

impl Default for GeneralBooleanLimits {
    fn default() -> Self {
        Self {
            max_triangles_per_operand: DEFAULT_MAX_TRIANGLES,
            max_aabb_tests: DEFAULT_MAX_CANDIDATE_PAIRS,
            max_candidate_pairs: DEFAULT_MAX_CANDIDATE_PAIRS,
            max_ledger_events: DEFAULT_MAX_LEDGER_EVENTS,
        }
    }
}

impl GeneralBooleanLimits {
    fn validate(self) -> Result<Self> {
        if self.max_triangles_per_operand == 0
            || self.max_triangles_per_operand > u32::MAX as usize
            || self.max_aabb_tests == 0
            || self.max_candidate_pairs == 0
            || self.max_ledger_events == 0
        {
            return Err(EzeeError::InvalidArgument(
                "general Boolean work limits must be positive and triangle indexes must fit u32"
                    .into(),
            ));
        }
        Ok(self)
    }
}

/// Inclusive f64 bounds used by deterministic broad-phase ordering.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanAabb {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

/// Source provenance and geometry for one fan-triangulated source face.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanTriangle {
    pub operand: GeneralBooleanOperand,
    pub source_face_id: ComponentId,
    pub triangle_index: u32,
    pub corner_ids: [ComponentId; 3],
    pub positions: [[f64; 3]; 3],
    pub uv0: Option<[[f32; 2]; 3]>,
    pub material_slot: Option<u32>,
    pub bounds: GeneralBooleanAabb,
}

/// Locally validated, closed source and deterministic source triangulation.
/// Distant surface self-intersection/containment qualification is explicitly
/// incomplete; this record cannot be used as proof of an accepted CSG solid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanSource {
    pub operand: GeneralBooleanOperand,
    pub triangles: Vec<GeneralBooleanTriangle>,
    pub bounds: GeneralBooleanAabb,
    pub signed_volume: f64,
    pub tolerance: f64,
    pub self_intersections_checked: bool,
}

/// Stable broad-phase candidate identity. Indexes point into the sorted source
/// triangle arrays, never into source mesh storage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanCandidate {
    pub left_triangle: u32,
    pub right_triangle: u32,
}

/// One conservative candidate classification. No intersection coordinates are
/// constructed at this stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanPair {
    pub candidate: GeneralBooleanCandidate,
    pub class: GeneralBooleanPairClass,
}

/// G0/G1 output: locally validated sources and a deterministic pair ledger.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanLedger {
    pub left: GeneralBooleanSource,
    pub right: GeneralBooleanSource,
    pub tolerance: f64,
    pub candidates: Vec<GeneralBooleanCandidate>,
    pub pairs: Vec<GeneralBooleanPair>,
    pub event_count: usize,
    pub aabb_tests: usize,
}

/// Explicit handling of source self-intersection findings. Neither policy
/// upgrades an ordinary diagnostic ledger into a qualified CSG result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GeneralBooleanSourceAuditPolicy {
    ReportFindings,
    RejectFindings,
}

/// Separate deterministic budgets for one source's optional surface audit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanSourceAuditLimits {
    pub max_triangles_per_operand: usize,
    /// Counts every unordered triangle pair, including AABB misses.
    pub max_pair_tests: usize,
    pub max_candidate_pairs: usize,
    pub max_findings: usize,
}

impl Default for GeneralBooleanSourceAuditLimits {
    fn default() -> Self {
        Self {
            max_triangles_per_operand: DEFAULT_MAX_TRIANGLES,
            max_pair_tests: DEFAULT_MAX_CANDIDATE_PAIRS,
            max_candidate_pairs: DEFAULT_MAX_CANDIDATE_PAIRS,
            max_findings: DEFAULT_MAX_LEDGER_EVENTS,
        }
    }
}

/// A contact/crossing not proved to be prescribed shared source topology.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanSelfIntersectionFinding {
    pub triangle_a: u32,
    pub triangle_b: u32,
    pub source_face_a: ComponentId,
    pub source_face_b: ComponentId,
    pub class: GeneralBooleanPairClass,
    pub shared_corner_ids: Vec<ComponentId>,
}

/// Result of the optional, bounded global triangle-pair audit. The ordinary
/// ledger leaves `self_intersections_checked` false; callers must opt into this
/// audit and retain its evidence. Even a clean surface audit does not check
/// shell containment/orientation and cannot qualify an arbitrary CSG solid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanSelfIntersectionAudit {
    pub operand: GeneralBooleanOperand,
    pub triangle_records_digest: String,
    pub policy: GeneralBooleanSourceAuditPolicy,
    pub triangle_count: usize,
    pub pair_tests: usize,
    pub aabb_candidates: usize,
    pub prescribed_contacts: usize,
    pub findings: Vec<GeneralBooleanSelfIntersectionFinding>,
    pub unresolved_findings: usize,
    /// Every unordered pair was considered. An unresolved finding still
    /// prevents `no_self_intersections_found` from becoming true.
    pub complete: bool,
    pub no_self_intersections_found: bool,
    pub shell_containment_checked: bool,
}

fn invalid(message: impl Into<String>) -> EzeeError {
    EzeeError::InvalidArgument(message.into())
}

fn vec3(point: [f64; 3]) -> DVec3 {
    DVec3::from_array(point)
}

fn source_bounds(
    triangles: &[GeneralBooleanTriangle],
    token: Option<&AtomicBool>,
) -> Result<GeneralBooleanAabb> {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for triangle in triangles {
        checkpoint(token, "source.extract.bounds")?;
        for axis in 0..3 {
            min[axis] = min[axis].min(triangle.bounds.min[axis]);
            max[axis] = max[axis].max(triangle.bounds.max[axis]);
        }
    }
    Ok(GeneralBooleanAabb { min, max })
}

fn triangle_bounds(points: [[f64; 3]; 3]) -> GeneralBooleanAabb {
    let mut min = points[0];
    let mut max = points[0];
    for point in points.iter().skip(1) {
        for axis in 0..3 {
            min[axis] = min[axis].min(point[axis]);
            max[axis] = max[axis].max(point[axis]);
        }
    }
    GeneralBooleanAabb { min, max }
}

fn bounds_diagonal(bounds: GeneralBooleanAabb) -> f64 {
    (vec3(bounds.max) - vec3(bounds.min)).length()
}

fn aabb_overlaps(left: GeneralBooleanAabb, right: GeneralBooleanAabb, tolerance: f64) -> bool {
    (0..3).all(|axis| {
        left.max[axis] >= right.min[axis] - tolerance
            && right.max[axis] >= left.min[axis] - tolerance
    })
}

/// Prove a gap between represented triangles along a separating axis. Axis
/// construction need not be exact: every finite direction is a valid axis,
/// and the projection gap must exceed both tolerance and a conservative dot
/// product roundoff envelope. This shared check keeps source qualification and
/// output qualification consistent for nearly coplanar, disjoint triangles.
pub(crate) fn represented_triangles_disjoint(
    left: [DVec3; 3],
    right: [DVec3; 3],
    tolerance: f64,
) -> bool {
    if !tolerance.is_finite()
        || tolerance < 0.0
        || left.iter().chain(&right).any(|point| !point.is_finite())
    {
        return false;
    }
    let left_edges = [left[1] - left[0], left[2] - left[1], left[0] - left[2]];
    let right_edges = [
        right[1] - right[0],
        right[2] - right[1],
        right[0] - right[2],
    ];
    let left_normal = left_edges[0].cross(left_edges[1]);
    let right_normal = right_edges[0].cross(right_edges[1]);
    let mut axes = vec![DVec3::X, DVec3::Y, DVec3::Z, left_normal, right_normal];
    for left_edge in left_edges {
        axes.push(left_edge.cross(left_normal));
        for right_edge in right_edges {
            axes.push(left_edge.cross(right_edge));
        }
    }
    for right_edge in right_edges {
        axes.push(right_edge.cross(right_normal));
    }
    let error = 1024.0
        * f64::EPSILON
        * left
            .iter()
            .chain(&right)
            .map(|point| point.abs().max_element())
            .fold(0.0, f64::max);
    axes.into_iter().any(|axis| {
        let length = axis.length();
        if !length.is_finite() || length <= 0.0 {
            return false;
        }
        let normal = axis / length;
        let left_projection = left.map(|point| point.dot(normal));
        let right_projection = right.map(|point| point.dot(normal));
        let left_min = left_projection.into_iter().fold(f64::INFINITY, f64::min);
        let left_max = left_projection
            .into_iter()
            .fold(f64::NEG_INFINITY, f64::max);
        let right_min = right_projection.into_iter().fold(f64::INFINITY, f64::min);
        let right_max = right_projection
            .into_iter()
            .fold(f64::NEG_INFINITY, f64::max);
        left_max < right_min - tolerance - error || right_max < left_min - tolerance - error
    })
}

fn triangle_plane_normal(points: [[f64; 3]; 3]) -> DVec3 {
    (vec3(points[1]) - vec3(points[0])).cross(vec3(points[2]) - vec3(points[0]))
}

fn coordinate3(point: [f64; 3]) -> Coord3D<f64> {
    Coord3D {
        x: point[0],
        y: point[1],
        z: point[2],
    }
}

fn exact_plane_signs(plane: [[f64; 3]; 3], points: [[f64; 3]; 3]) -> [f64; 3] {
    points.map(|point| {
        -orient3d(
            coordinate3(plane[0]),
            coordinate3(plane[1]),
            coordinate3(plane[2]),
            coordinate3(point),
        )
    })
}

fn projected_coplanar_class(
    left: [[f64; 3]; 3],
    right: [[f64; 3]; 3],
    normal: DVec3,
) -> GeneralBooleanPairClass {
    let drop_axis = (0..3)
        .max_by(|a, b| normal[*a].abs().total_cmp(&normal[*b].abs()))
        .unwrap_or(2);
    let project = |point: [f64; 3]| match drop_axis {
        0 => Coord {
            x: point[1],
            y: point[2],
        },
        1 => Coord {
            x: point[0],
            y: point[2],
        },
        _ => Coord {
            x: point[0],
            y: point[1],
        },
    };
    let mut touching = false;
    for (triangle, other) in [(left, right), (right, left)] {
        for i in 0..3 {
            let a = project(triangle[i]);
            let b = project(triangle[(i + 1) % 3]);
            let own = orient2d(a, b, project(triangle[(i + 2) % 3]));
            let signs = other.map(|point| orient2d(a, b, project(point)));
            if own == 0.0 || !own.is_finite() || signs.iter().any(|sign| !sign.is_finite()) {
                return GeneralBooleanPairClass::Ambiguous;
            }
            let opposite =
                |sign: f64| sign != 0.0 && sign.is_sign_positive() != own.is_sign_positive();
            if signs.iter().all(|sign| opposite(*sign)) {
                return GeneralBooleanPairClass::Disjoint;
            }
            if signs.iter().all(|sign| *sign == 0.0 || opposite(*sign)) {
                touching = true;
            }
        }
    }
    if touching {
        GeneralBooleanPairClass::Tangent
    } else {
        GeneralBooleanPairClass::CoplanarOverlap
    }
}

#[derive(Clone, Copy)]
struct PlaneCut {
    min: f64,
    max: f64,
    crosses_interior: bool,
}

#[derive(Clone, Copy)]
struct CutPlane {
    origin: DVec3,
    normal: DVec3,
    normal_error: f64,
}

fn normal_error(points: [[f64; 3]; 3], normal_length: f64) -> f64 {
    let u = vec3(points[1]) - vec3(points[0]);
    let v = vec3(points[2]) - vec3(points[0]);
    64.0 * f64::EPSILON * u.length() * v.length() / normal_length
}

fn plane_cut(
    triangle: [[f64; 3]; 3],
    plane: CutPlane,
    line_direction: DVec3,
    projection_origin: DVec3,
    signs: [f64; 3],
    tolerance: f64,
) -> std::result::Result<Option<PlaneCut>, ()> {
    let deltas = triangle.map(|point| vec3(point) - plane.origin);
    let mut distances = deltas.map(|delta| delta.dot(plane.normal));
    let mut distance_errors = triangle.map(|point| {
        let input_roundoff = 16.0
            * f64::EPSILON
            * (vec3(point).abs().max_element() + plane.origin.abs().max_element());
        plane.normal_error * (vec3(point) - plane.origin).length() + input_roundoff
    });
    if distances.iter().any(|distance| !distance.is_finite()) {
        return Err(());
    }
    if signs.iter().all(|sign| *sign > 0.0) || signs.iter().all(|sign| *sign < 0.0) {
        return Ok(None);
    }
    for index in 0..3 {
        if signs[index] == 0.0 {
            distances[index] = 0.0;
            distance_errors[index] = 0.0;
        } else if distances[index].abs() <= tolerance.max(distance_errors[index] * 8.0)
            || distances[index].is_sign_positive() != signs[index].is_sign_positive()
        {
            return Err(());
        }
    }
    let projections = triangle.map(|point| (vec3(point) - projection_origin).dot(line_direction));
    let projection_errors = triangle.map(|point| {
        32.0 * f64::EPSILON
            * (vec3(point).abs().max_element() + projection_origin.abs().max_element())
    });
    if projections.iter().any(|value| !value.is_finite()) {
        return Err(());
    }
    let mut cuts = Vec::with_capacity(3);
    for index in 0..3 {
        let next = (index + 1) % 3;
        if distances[index] == 0.0 {
            if projection_errors[index] > tolerance * 0.125 {
                return Err(());
            }
            cuts.push(projections[index]);
        }
        if distances[index].is_sign_positive() != distances[next].is_sign_positive()
            && distances[index] != 0.0
            && distances[next] != 0.0
        {
            let denominator = distances[index] - distances[next];
            let denominator_error = distance_errors[index] + distance_errors[next];
            if denominator.abs() <= denominator_error {
                return Err(());
            }
            let ratio = distances[index] / denominator;
            let ratio_error = (distance_errors[index] + ratio.abs() * denominator_error)
                / (denominator.abs() - denominator_error);
            let cut = projections[index] + ratio * (projections[next] - projections[index]);
            let cut_error = projection_errors[index]
                + ratio.abs() * (projection_errors[index] + projection_errors[next])
                + ratio_error * (projections[next] - projections[index]).abs()
                + 16.0 * f64::EPSILON * cut.abs();
            if !cut.is_finite() || !cut_error.is_finite() || cut_error > tolerance * 0.125 {
                return Err(());
            }
            cuts.push(cut);
        }
    }
    if cuts.is_empty() {
        return Ok(None);
    }
    cuts.sort_by(f64::total_cmp);
    Ok(Some(PlaneCut {
        min: cuts[0],
        max: cuts[cuts.len() - 1],
        crosses_interior: distances.iter().any(|distance| *distance > tolerance)
            && distances.iter().any(|distance| *distance < -tolerance),
    }))
}

pub(crate) fn classify_pair(
    left: &GeneralBooleanTriangle,
    right: &GeneralBooleanTriangle,
    tolerance: f64,
) -> GeneralBooleanPairClass {
    if !aabb_overlaps(left.bounds, right.bounds, tolerance) {
        return GeneralBooleanPairClass::Disjoint;
    }
    let left_points = left.positions;
    let right_points = right.positions;
    let right_signs = exact_plane_signs(left_points, right_points);
    let left_signs = exact_plane_signs(right_points, left_points);
    if right_signs
        .iter()
        .chain(&left_signs)
        .any(|sign| !sign.is_finite())
    {
        return GeneralBooleanPairClass::Ambiguous;
    }
    if [left_signs, right_signs]
        .iter()
        .any(|signs| signs.iter().all(|sign| *sign > 0.0) || signs.iter().all(|sign| *sign < 0.0))
    {
        return GeneralBooleanPairClass::Disjoint;
    }
    let left_normal = triangle_plane_normal(left_points);
    let right_normal = triangle_plane_normal(right_points);
    let left_length = left_normal.length();
    let right_length = right_normal.length();
    if !left_length.is_finite()
        || !right_length.is_finite()
        || left_length <= MIN_FEATURE_SCALE
        || right_length <= MIN_FEATURE_SCALE
    {
        return GeneralBooleanPairClass::Ambiguous;
    }
    let left_normal = left_normal / left_length;
    let right_normal = right_normal / right_length;
    if right_signs.iter().all(|sign| *sign == 0.0) && left_signs.iter().all(|sign| *sign == 0.0) {
        return projected_coplanar_class(left_points, right_points, left_normal);
    }
    let line = left_normal.cross(right_normal);
    let left_normal_error = normal_error(left_points, left_length);
    let right_normal_error = normal_error(right_points, right_length);
    if !line.is_finite()
        || line.length() <= 1.0e-12_f64.max((left_normal_error + right_normal_error) * 8.0)
    {
        return GeneralBooleanPairClass::Ambiguous;
    }
    let line = line.normalize();
    let origin = vec3(left_points[0]);
    let left_cut = plane_cut(
        left_points,
        CutPlane {
            origin: vec3(right_points[0]),
            normal: right_normal,
            normal_error: right_normal_error,
        },
        line,
        origin,
        left_signs,
        tolerance,
    );
    let right_cut = plane_cut(
        right_points,
        CutPlane {
            origin,
            normal: left_normal,
            normal_error: left_normal_error,
        },
        line,
        origin,
        right_signs,
        tolerance,
    );
    match (left_cut, right_cut) {
        (Err(()), _) | (_, Err(())) => GeneralBooleanPairClass::Ambiguous,
        (Ok(None), _) | (_, Ok(None)) => GeneralBooleanPairClass::Disjoint,
        (Ok(Some(a)), Ok(Some(b))) => {
            let width = a.max.min(b.max) - a.min.max(b.min);
            if width < -tolerance {
                GeneralBooleanPairClass::Disjoint
            } else if width.abs() <= tolerance {
                if width == 0.0 {
                    GeneralBooleanPairClass::Tangent
                } else {
                    GeneralBooleanPairClass::Ambiguous
                }
            } else if a.crosses_interior && b.crosses_interior {
                GeneralBooleanPairClass::Transverse
            } else {
                GeneralBooleanPairClass::Tangent
            }
        }
    }
}

pub(crate) fn cancellable_sort_by<T: Clone>(
    values: &mut [T],
    compare: impl Fn(&T, &T) -> std::cmp::Ordering,
    token: Option<&AtomicBool>,
    stage: &'static str,
) -> Result<()> {
    for chunk in values.chunks_mut(64) {
        checkpoint(token, stage)?;
        chunk.sort_by(|a, b| compare(a, b));
    }
    if values.len() <= 64 {
        return checkpoint(token, stage);
    }
    let mut buffer = Vec::with_capacity(values.len());
    for value in values.iter() {
        checkpoint(token, stage)?;
        buffer.push(value.clone());
    }
    let mut width = 64usize;
    while width < values.len() {
        checkpoint(token, stage)?;
        let step = width
            .checked_mul(2)
            .ok_or_else(|| invalid("sort merge width overflow"))?;
        for start in (0..values.len()).step_by(step) {
            let middle = start.saturating_add(width).min(values.len());
            let end = start.saturating_add(step).min(values.len());
            let (mut left, mut right) = (start, middle);
            for slot in &mut buffer[start..end] {
                checkpoint(token, stage)?;
                let take_left = right == end
                    || (left < middle
                        && compare(&values[left], &values[right]) != std::cmp::Ordering::Greater);
                let from = if take_left {
                    let index = left;
                    left += 1;
                    index
                } else {
                    let index = right;
                    right += 1;
                    index
                };
                slot.clone_from(&values[from]);
            }
        }
        for (value, temporary) in values.iter_mut().zip(&buffer) {
            checkpoint(token, stage)?;
            value.clone_from(temporary);
        }
        width = step;
    }
    checkpoint(token, stage)
}

pub(crate) fn extract_source(
    mesh: &Mesh,
    operand: GeneralBooleanOperand,
    limits: GeneralBooleanLimits,
) -> Result<GeneralBooleanSource> {
    extract_source_with_cancellation(mesh, operand, limits, None)
}

pub(crate) fn extract_source_with_cancellation(
    mesh: &Mesh,
    operand: GeneralBooleanOperand,
    limits: GeneralBooleanLimits,
    token: Option<&AtomicBool>,
) -> Result<GeneralBooleanSource> {
    checkpoint(token, "source.extract.start")?;
    let vertex_limit = limits
        .max_triangles_per_operand
        .checked_mul(3)
        .ok_or_else(|| invalid("general Boolean source vertex limit overflow"))?;
    if mesh.vertices.len() > vertex_limit {
        return Err(invalid(format!(
            "general Boolean source vertex limit exceeded: {vertex_limit}"
        )));
    }
    if mesh.faces.len() > limits.max_triangles_per_operand {
        return Err(invalid(format!(
            "general Boolean source face-record limit exceeded: {}",
            limits.max_triangles_per_operand
        )));
    }
    if mesh.uv0.len() > mesh.faces.len() || mesh.corner_normals.len() > mesh.faces.len() {
        return Err(invalid(
            "general Boolean source attribute-record limit exceeded",
        ));
    }
    let mut triangle_count = 0usize;
    for face in &mesh.faces {
        checkpoint(token, "source.extract.preflight")?;
        if face.vertices.len() < 3 {
            return Err(invalid(
                "general Boolean source faces require at least three corners",
            ));
        }
        triangle_count = triangle_count
            .checked_add(face.vertices.len().saturating_sub(2))
            .ok_or_else(|| invalid("general Boolean triangle count overflow"))?;
        if triangle_count > limits.max_triangles_per_operand {
            return Err(invalid(format!(
                "general Boolean triangle limit exceeded: {}",
                limits.max_triangles_per_operand
            )));
        }
    }
    checkpoint(token, "source.extract.mesh_validate.before")?;
    let stats = mesh.validate_with_cancellation(token)?;
    checkpoint(token, "source.extract.mesh_validate.after")?;
    if stats.boundary_edges != 0 {
        return Err(invalid("general Boolean source must be a closed manifold"));
    }
    let mut referenced = BTreeSet::new();
    for face in &mesh.faces {
        checkpoint(token, "source.extract.references")?;
        for id in &face.vertices {
            checkpoint(token, "source.extract.references")?;
            referenced.insert(*id);
        }
    }
    if referenced.len() != mesh.vertices.len() {
        return Err(invalid("general Boolean source contains orphan vertices"));
    }
    let mut vertices = BTreeMap::new();
    for vertex in &mesh.vertices {
        checkpoint(token, "source.extract.vertices")?;
        vertices.insert(vertex.id, vertex.position.map(f64::from));
    }
    let mut triangles = Vec::new();
    let mut faces = Vec::with_capacity(mesh.faces.len());
    for face in &mesh.faces {
        checkpoint(token, "source.extract.face_records")?;
        faces.push(face);
    }
    cancellable_sort_by(
        &mut faces,
        |a, b| a.id.cmp(&b.id),
        token,
        "source.extract.face_sort",
    )?;
    for face in faces {
        checkpoint(token, "source.extract.faces")?;
        let mut corners = Vec::with_capacity(face.vertices.len());
        for id in &face.vertices {
            checkpoint(token, "source.extract.corners")?;
            let point = vertices.get(id).copied().ok_or_else(|| {
                invalid(format!(
                    "general Boolean face {} references missing vertex",
                    face.id.0
                ))
            })?;
            if point.iter().any(|value| !value.is_finite()) {
                return Err(invalid(format!(
                    "general Boolean face {} has non-finite geometry",
                    face.id.0
                )));
            }
            corners.push((*id, point));
        }
        let source_uv = mesh.uv0.get(&face.id);
        if let Some(uv) = source_uv {
            if uv.len() != face.vertices.len() {
                return Err(invalid(format!(
                    "general Boolean UVs for face {} are malformed",
                    face.id.0
                )));
            }
            for value in uv.iter().flatten() {
                checkpoint(token, "source.extract.uv")?;
                if !value.is_finite() {
                    return Err(invalid(format!(
                        "general Boolean UVs for face {} are malformed",
                        face.id.0
                    )));
                }
            }
        }
        for triangle_index in 1..corners.len().saturating_sub(1) {
            checkpoint(token, "source.extract.triangles")?;
            if triangles.len() >= limits.max_triangles_per_operand {
                return Err(invalid(format!(
                    "general Boolean triangle limit exceeded: {}",
                    limits.max_triangles_per_operand
                )));
            }
            let points = [
                corners[0].1,
                corners[triangle_index].1,
                corners[triangle_index + 1].1,
            ];
            let normal = triangle_plane_normal(points);
            if !normal.is_finite() || normal.length() <= MIN_FEATURE_SCALE {
                return Err(invalid(format!(
                    "general Boolean face {} contains a degenerate triangle",
                    face.id.0
                )));
            }
            let uv0 = source_uv.map(|uv| [uv[0], uv[triangle_index], uv[triangle_index + 1]]);
            triangles.push(GeneralBooleanTriangle {
                operand,
                source_face_id: face.id,
                triangle_index: u32::try_from(triangle_index - 1)
                    .map_err(|_| invalid("general Boolean triangle index overflow"))?,
                corner_ids: [
                    corners[0].0,
                    corners[triangle_index].0,
                    corners[triangle_index + 1].0,
                ],
                positions: points,
                uv0,
                material_slot: face.material_slot,
                bounds: triangle_bounds(points),
            });
        }
    }
    if triangles.is_empty() {
        return Err(invalid("general Boolean source contains no triangles"));
    }
    let bounds = source_bounds(&triangles, token)?;
    let diagonal = bounds_diagonal(bounds);
    if !diagonal.is_finite() || diagonal <= MIN_FEATURE_SCALE {
        return Err(invalid(
            "general Boolean source requires finite non-zero bounds",
        ));
    }
    let tolerance = (diagonal.max(1.0) * RELATIVE_TOLERANCE).max(MIN_FEATURE_SCALE);
    let origin = vec3(triangles[0].positions[0]);
    let mut signed_volume = 0.0;
    for triangle in &triangles {
        checkpoint(token, "source.extract.volume")?;
        let [a, b, c] = triangle.positions.map(|point| vec3(point) - origin);
        signed_volume += a.dot(b.cross(c)) / 6.0;
    }
    if !signed_volume.is_finite() || signed_volume <= diagonal.powi(3) * 1.0e-12 {
        return Err(invalid(
            "general Boolean source requires outward non-zero-volume winding",
        ));
    }
    checkpoint(token, "source.extract.publish")?;
    Ok(GeneralBooleanSource {
        operand,
        bounds,
        triangles,
        signed_volume,
        tolerance,
        self_intersections_checked: false,
    })
}

fn audit_limits_to_general(
    limits: GeneralBooleanSourceAuditLimits,
) -> Result<GeneralBooleanLimits> {
    if limits.max_triangles_per_operand == 0
        || limits.max_triangles_per_operand > u32::MAX as usize
        || limits.max_pair_tests == 0
        || limits.max_candidate_pairs == 0
        || limits.max_findings == 0
    {
        return Err(invalid(
            "general Boolean source-audit work limits must be positive and triangle indexes must fit u32",
        ));
    }
    Ok(GeneralBooleanLimits {
        max_triangles_per_operand: limits.max_triangles_per_operand,
        max_aabb_tests: limits.max_pair_tests,
        max_candidate_pairs: limits.max_candidate_pairs,
        max_ledger_events: limits.max_findings,
    })
}

fn triangle_records_digest(
    source: &GeneralBooleanSource,
    token: Option<&AtomicBool>,
) -> Result<String> {
    json_digest(&source.triangles, token, "source.audit.digest")
}

fn shared_corner_ids(
    left: &GeneralBooleanTriangle,
    right: &GeneralBooleanTriangle,
) -> Vec<ComponentId> {
    let left_ids = left.corner_ids.into_iter().collect::<BTreeSet<_>>();
    let mut shared = right
        .corner_ids
        .into_iter()
        .filter(|id| left_ids.contains(id))
        .collect::<Vec<_>>();
    shared.sort();
    shared.dedup();
    shared
}

fn plane_cuts_only_shared_vertex(
    triangle: &GeneralBooleanTriangle,
    plane: &GeneralBooleanTriangle,
    shared: ComponentId,
) -> bool {
    let signs = exact_plane_signs(plane.positions, triangle.positions);
    let others = (0..3)
        .filter(|index| triangle.corner_ids[*index] != shared)
        .map(|index| signs[index])
        .collect::<Vec<_>>();
    others.len() == 2
        && others[0] != 0.0
        && others[1] != 0.0
        && others[0].is_sign_positive() == others[1].is_sign_positive()
}

// Both point sets must already be proved to lie on the same exact line.
// A nonconstant coordinate is then an injective line parameter. Comparing
// represented source coordinates needs no constructed cut or epsilon.
fn source_line_contact_only_at(left: &[[f64; 3]], right: &[[f64; 3]], shared: [f64; 3]) -> bool {
    if left.is_empty() || right.is_empty() {
        return false;
    }
    for axis in 0..3 {
        if left
            .iter()
            .chain(right)
            .any(|point| point[axis] != shared[axis])
        {
            let interval = |points: &[[f64; 3]]| {
                points
                    .iter()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(min, max), point| {
                        (min.min(point[axis]), max.max(point[axis]))
                    })
            };
            let (left_min, left_max) = interval(left);
            let (right_min, right_max) = interval(right);
            return left_min.max(right_min) == shared[axis]
                && left_max.min(right_max) == shared[axis];
        }
    }
    true
}

fn supporting_plane_cuts_only_shared_vertex(
    left: &GeneralBooleanTriangle,
    right: &GeneralBooleanTriangle,
    shared: ComponentId,
) -> bool {
    let mut cuts = Vec::with_capacity(2);
    for (triangle, plane) in [(left, right), (right, left)] {
        let signs = exact_plane_signs(plane.positions, triangle.positions);
        // Noncoplanar supporting planes must restrict each convex triangle
        // to its exact on-plane source edge or vertex. A crossing would need
        // a constructed cut and is outside this prescribed-contact proof.
        if signs.iter().any(|sign| !sign.is_finite())
            || signs.iter().all(|sign| *sign == 0.0)
            || (signs.iter().any(|sign| *sign > 0.0) && signs.iter().any(|sign| *sign < 0.0))
        {
            return false;
        }
        cuts.push(
            triangle
                .positions
                .into_iter()
                .zip(signs)
                .filter_map(|(point, sign)| (sign == 0.0).then_some(point))
                .collect::<Vec<_>>(),
        );
    }
    let Some(index) = left.corner_ids.iter().position(|id| *id == shared) else {
        return false;
    };
    source_line_contact_only_at(&cuts[0], &cuts[1], left.positions[index])
}

fn coplanar_contact_only_shared_vertex(
    left: &GeneralBooleanTriangle,
    right: &GeneralBooleanTriangle,
    shared: ComponentId,
) -> bool {
    let normal = triangle_plane_normal(left.positions);
    let drop_axis = (0..3)
        .max_by(|a, b| normal[*a].abs().total_cmp(&normal[*b].abs()))
        .unwrap_or(2);
    let project = |point: [f64; 3]| match drop_axis {
        0 => Coord {
            x: point[1],
            y: point[2],
        },
        1 => Coord {
            x: point[0],
            y: point[2],
        },
        _ => Coord {
            x: point[0],
            y: point[1],
        },
    };
    for (triangle, other) in [(left, right), (right, left)] {
        for index in 0..3 {
            let a = project(triangle.positions[index]);
            let b = project(triangle.positions[(index + 1) % 3]);
            let own = orient2d(a, b, project(triangle.positions[(index + 2) % 3]));
            let signs = other.positions.map(|point| orient2d(a, b, project(point)));
            if own == 0.0 || !own.is_finite() || signs.iter().any(|sign| !sign.is_finite()) {
                continue;
            }
            let all_outside_or_zero = signs
                .iter()
                .all(|sign| *sign == 0.0 || sign.is_sign_positive() != own.is_sign_positive());
            let zero_indexes = (0..3).filter(|i| signs[*i] == 0.0).collect::<Vec<_>>();
            if all_outside_or_zero && !zero_indexes.is_empty() {
                if zero_indexes.iter().all(|i| other.corner_ids[*i] == shared) {
                    return true;
                }
                // The exact edge line separates the triangle interiors.
                // Collinear source edges may extend in opposite directions
                // from their shared vertex; compare their closed intervals
                // to prove the remaining contact is exactly that vertex.
                let Some(shared_index) = triangle.corner_ids.iter().position(|id| *id == shared)
                else {
                    continue;
                };
                if shared_index != index && shared_index != (index + 1) % 3 {
                    continue;
                }
                let own_edge = [
                    triangle.positions[index],
                    triangle.positions[(index + 1) % 3],
                ];
                let other_edge = zero_indexes
                    .iter()
                    .map(|i| other.positions[*i])
                    .collect::<Vec<_>>();
                if source_line_contact_only_at(
                    &own_edge,
                    &other_edge,
                    triangle.positions[shared_index],
                ) {
                    return true;
                }
            }
        }
    }
    false
}

pub(crate) fn exact_separating_shared_contact(
    left: &crate::GeneralBooleanTriangle,
    right: &crate::GeneralBooleanTriangle,
    shared: &[ComponentId],
) -> bool {
    if shared.is_empty() || shared.len() > 2 {
        return false;
    }
    let mut common = Vec::new();
    for id in shared {
        let Some(a) = left.corner_ids.iter().position(|candidate| candidate == id) else {
            return false;
        };
        let Some(b) = right
            .corner_ids
            .iter()
            .position(|candidate| candidate == id)
        else {
            return false;
        };
        if left.positions[a] != right.positions[b] {
            return false;
        }
        common.push(vec3(left.positions[a]));
    }
    let a = left
        .corner_ids
        .into_iter()
        .zip(left.positions)
        .filter(|(id, _)| !shared.contains(id))
        .map(|(_, value)| vec3(value))
        .collect::<Vec<_>>();
    let b = right
        .corner_ids
        .into_iter()
        .zip(right.positions)
        .filter(|(id, _)| !shared.contains(id))
        .map(|(_, value)| vec3(value))
        .collect::<Vec<_>>();
    if a.len() != 3 - shared.len() || b.len() != 3 - shared.len() {
        return false;
    }
    if common.len() == 1 {
        let center = common[0];
        // Direct represented-coordinate comparisons are an exact axis-plane
        // proof. One triangle must meet the plane only at the shared vertex.
        if (0..3).any(|axis| {
            (a.iter().all(|p| p[axis] <= center[axis])
                && b.iter().all(|p| p[axis] >= center[axis])
                && (a.iter().all(|p| p[axis] < center[axis])
                    || b.iter().all(|p| p[axis] > center[axis])))
                || (a.iter().all(|p| p[axis] >= center[axis])
                    && b.iter().all(|p| p[axis] <= center[axis])
                    && (a.iter().all(|p| p[axis] > center[axis])
                        || b.iter().all(|p| p[axis] < center[axis])))
        }) {
            return true;
        }
    }
    let certify = |plane: [DVec3; 3]| {
        if plane.iter().any(|p| !p.is_finite()) {
            return false;
        }
        let coord = |p: DVec3| Coord3D {
            x: p.x,
            y: p.y,
            z: p.z,
        };
        let signs = |points: &[DVec3]| {
            points
                .iter()
                .map(|p| orient3d(coord(plane[0]), coord(plane[1]), coord(plane[2]), coord(*p)))
                .collect::<Vec<_>>()
        };
        let sa = signs(&a);
        let sb = signs(&b);
        if sa.iter().chain(&sb).any(|value| !value.is_finite()) {
            return false;
        }
        // Shared points are the actual first (and, for an edge, second)
        // defining plane coordinates. A common vertex with every other point
        // of either triangle strictly on one side has no other plane contact.
        (sa.iter().all(|s| *s >= 0.0)
            && sb.iter().all(|s| *s <= 0.0)
            && (sa.iter().all(|s| *s > 0.0) || sb.iter().all(|s| *s < 0.0)))
            || (sa.iter().all(|s| *s <= 0.0)
                && sb.iter().all(|s| *s >= 0.0)
                && (sa.iter().all(|s| *s < 0.0) || sb.iter().all(|s| *s > 0.0)))
    };
    if common.len() == 2 {
        // Plane contains both exact shared endpoints; strict opposite signs
        // limit both triangles' contact to that same represented shared edge.
        for point in left.positions.into_iter().chain(right.positions) {
            if certify([common[0], common[1], vec3(point)]) {
                return true;
            }
        }
        for axis in [DVec3::X, DVec3::Y, DVec3::Z] {
            if certify([common[0], common[1], common[0] + axis]) {
                return true;
            }
        }
        return false;
    }
    let center = common[0];
    // A candidate plane may be constructed inexactly: exact orient3d signs
    // certify its actual represented half-spaces. No construction approximation
    // or epsilon membership is used as an authorization.
    let scale = a
        .iter()
        .chain(&b)
        .map(|p| p.distance(center))
        .fold(0.0, f64::max);
    let mut normals = vec![DVec3::X, DVec3::Y, DVec3::Z, (a[0] + a[1] - b[0] - b[1])];
    for own in [&a, &b] {
        let other = if std::ptr::eq(own, &a) { &b } else { &a };
        if certify([center, own[0], own[1]]) {
            return true;
        }
        for anchor in own {
            let third = *anchor + (other[1] - other[0]);
            if certify([center, *anchor, third]) {
                return true;
            }
            for other_anchor in other {
                normals.push((*anchor - center).cross(*other_anchor - center));
            }
        }
    }
    for normal in normals {
        if !normal.is_finite() || normal.length() <= 0.0 {
            continue;
        }
        let normal = normal.normalize();
        let axis = if normal.x.abs() < 0.75 {
            DVec3::X
        } else {
            DVec3::Y
        };
        let u = normal.cross(axis).normalize() * scale;
        let v = normal.cross(u).normalize() * scale;
        if certify([center, center + u, center + v]) {
            return true;
        }
    }
    false
}

pub(crate) fn prescribed_shared_contact(
    left: &GeneralBooleanTriangle,
    right: &GeneralBooleanTriangle,
    class: GeneralBooleanPairClass,
    shared: &[ComponentId],
) -> bool {
    let left_signs = exact_plane_signs(right.positions, left.positions);
    let right_signs = exact_plane_signs(left.positions, right.positions);
    let legacy = match shared {
        [_, _] => {
            // Two non-coplanar supporting planes meet on exactly the known
            // shared edge. Coplanar neighbors still require a disjoint-interior
            // classification; adjacency cannot excuse positive-area overlap.
            let non_coplanar = left_signs.iter().any(|sign| *sign != 0.0)
                && right_signs.iter().any(|sign| *sign != 0.0);
            non_coplanar || class == GeneralBooleanPairClass::Tangent
        }
        [vertex] => {
            plane_cuts_only_shared_vertex(left, right, *vertex)
                || plane_cuts_only_shared_vertex(right, left, *vertex)
                || supporting_plane_cuts_only_shared_vertex(left, right, *vertex)
                || (class == GeneralBooleanPairClass::Tangent
                    && left_signs.iter().all(|sign| *sign == 0.0)
                    && right_signs.iter().all(|sign| *sign == 0.0)
                    && coplanar_contact_only_shared_vertex(left, right, *vertex))
        }
        _ => false,
    };
    legacy || exact_separating_shared_contact(left, right, shared)
}

/// Run a bounded same-source triangle-pair audit.
///
/// Prescribed shared source vertex/edge contacts are accepted only after
/// checking that the triangle intersection is limited to that topology. Other
/// non-disjoint pairs, including extra overlap between adjacent triangles, are
/// findings. `ReportFindings`
/// returns the complete record for review; `RejectFindings` converts a record
/// containing findings into a structured invalid-argument error. This audit is independent of
/// `general_boolean_ledger` and intentionally does not change its diagnostic
/// `self_intersections_checked: false` field.
pub fn general_boolean_source_audit(
    mesh: &Mesh,
    operand: GeneralBooleanOperand,
    limits: GeneralBooleanSourceAuditLimits,
    policy: GeneralBooleanSourceAuditPolicy,
) -> Result<GeneralBooleanSelfIntersectionAudit> {
    source_audit(mesh, operand, limits, policy, None)
}

/// Cooperative source-surface audit. The token is polled in extraction and
/// every pair test; cancellation publishes no partial findings record.
pub fn general_boolean_source_audit_with_cancellation(
    mesh: &Mesh,
    operand: GeneralBooleanOperand,
    limits: GeneralBooleanSourceAuditLimits,
    policy: GeneralBooleanSourceAuditPolicy,
    token: &AtomicBool,
) -> Result<GeneralBooleanSelfIntersectionAudit> {
    source_audit(mesh, operand, limits, policy, Some(token))
}

fn source_audit(
    mesh: &Mesh,
    operand: GeneralBooleanOperand,
    limits: GeneralBooleanSourceAuditLimits,
    policy: GeneralBooleanSourceAuditPolicy,
    token: Option<&AtomicBool>,
) -> Result<GeneralBooleanSelfIntersectionAudit> {
    checkpoint(token, "source.audit.start")?;
    let general_limits = audit_limits_to_general(limits)?;
    let source = extract_source_with_cancellation(mesh, operand, general_limits, token)?;
    let triangle_count = source.triangles.len();
    let pair_tests = triangle_count
        .checked_mul(triangle_count.saturating_sub(1))
        .and_then(|value| value.checked_div(2))
        .ok_or_else(|| invalid("general Boolean source-audit pair counter overflow"))?;
    if pair_tests > limits.max_pair_tests {
        return Err(invalid(format!(
            "general Boolean source-audit pair-test limit exceeded: {}",
            limits.max_pair_tests
        )));
    }
    let mut candidates = 0usize;
    let mut prescribed_contacts = 0usize;
    let mut findings = Vec::new();
    let tolerance = source.tolerance;
    for left_index in 0..triangle_count {
        checkpoint(token, "source.audit.outer")?;
        for right_index in (left_index + 1)..triangle_count {
            checkpoint(token, "source.audit.pair")?;
            let left = &source.triangles[left_index];
            let right = &source.triangles[right_index];
            if !aabb_overlaps(left.bounds, right.bounds, tolerance) {
                continue;
            }
            candidates = candidates.checked_add(1).ok_or_else(|| {
                invalid("general Boolean source-audit candidate counter overflow")
            })?;
            if candidates > limits.max_candidate_pairs {
                return Err(invalid(format!(
                    "general Boolean source-audit candidate limit exceeded: {}",
                    limits.max_candidate_pairs
                )));
            }
            let class = classify_pair(left, right, tolerance);
            if class == GeneralBooleanPairClass::Disjoint
                || represented_triangles_disjoint(
                    left.positions.map(vec3),
                    right.positions.map(vec3),
                    tolerance,
                )
            {
                continue;
            }
            let shared = shared_corner_ids(left, right);
            if prescribed_shared_contact(left, right, class, &shared) {
                prescribed_contacts = prescribed_contacts.checked_add(1).ok_or_else(|| {
                    invalid("general Boolean source-audit contact counter overflow")
                })?;
                continue;
            }
            if findings.len() >= limits.max_findings {
                return Err(invalid(format!(
                    "general Boolean source-audit finding limit exceeded: {}",
                    limits.max_findings
                )));
            }
            findings.push(GeneralBooleanSelfIntersectionFinding {
                triangle_a: u32::try_from(left_index)
                    .map_err(|_| invalid("general Boolean source-audit triangle index overflow"))?,
                triangle_b: u32::try_from(right_index)
                    .map_err(|_| invalid("general Boolean source-audit triangle index overflow"))?,
                source_face_a: left.source_face_id,
                source_face_b: right.source_face_id,
                class,
                shared_corner_ids: shared,
            });
        }
    }
    let mut unresolved_findings = 0;
    for finding in &findings {
        checkpoint(token, "source.audit.findings")?;
        if matches!(
            finding.class,
            GeneralBooleanPairClass::Tangent | GeneralBooleanPairClass::Ambiguous
        ) {
            unresolved_findings += 1;
        }
    }
    let digest = triangle_records_digest(&source, token)?;
    if policy == GeneralBooleanSourceAuditPolicy::RejectFindings && !findings.is_empty() {
        return Err(invalid(format!(
            "general Boolean source self-intersection audit found {} unsupported pair(s)",
            findings.len()
        )));
    }
    checkpoint(token, "source.audit.publish")?;
    Ok(GeneralBooleanSelfIntersectionAudit {
        operand,
        triangle_records_digest: digest,
        policy,
        triangle_count,
        pair_tests,
        aabb_candidates: candidates,
        prescribed_contacts,
        unresolved_findings,
        complete: true,
        no_self_intersections_found: findings.is_empty(),
        shell_containment_checked: false,
        findings,
    })
}

#[derive(Clone, Copy)]
struct SweepInterval {
    operand: usize,
    triangle: usize,
    min_x: f64,
    max_x: f64,
}

fn cross_source_candidates(
    left: &GeneralBooleanSource,
    right: &GeneralBooleanSource,
    tolerance: f64,
    limits: GeneralBooleanLimits,
    token: Option<&AtomicBool>,
) -> Result<(Vec<GeneralBooleanCandidate>, usize)> {
    checkpoint(token, "source.sweep.start")?;
    if !aabb_overlaps(left.bounds, right.bounds, tolerance) {
        return Ok((Vec::new(), 0));
    }
    // Sorting and active-set maintenance are bounded by the source triangle
    // cap. Only X-overlapping intervals reach the full primitive AABB test;
    // each unordered cross-source pair is considered at most once.
    let sources = [left, right];
    let mut starts = Vec::new();
    for (operand, source) in sources.iter().enumerate() {
        for (triangle, record) in source.triangles.iter().enumerate() {
            checkpoint(token, "source.sweep.records")?;
            starts.push(SweepInterval {
                operand,
                triangle,
                min_x: record.bounds.min[0],
                max_x: record.bounds.max[0],
            });
        }
    }
    let mut ends = Vec::with_capacity(starts.len());
    for interval in &starts {
        checkpoint(token, "source.sweep.records")?;
        ends.push(*interval);
    }
    cancellable_sort_by(
        &mut starts,
        |a, b| {
            a.min_x
                .total_cmp(&b.min_x)
                .then_with(|| (a.operand, a.triangle).cmp(&(b.operand, b.triangle)))
        },
        token,
        "source.sweep.sort",
    )?;
    cancellable_sort_by(
        &mut ends,
        |a, b| {
            a.max_x
                .total_cmp(&b.max_x)
                .then_with(|| (a.operand, a.triangle).cmp(&(b.operand, b.triangle)))
        },
        token,
        "source.sweep.sort",
    )?;
    let mut active = [BTreeSet::<usize>::new(), BTreeSet::<usize>::new()];
    let mut end_cursor = 0usize;
    let mut aabb_tests = 0usize;
    let mut candidates = Vec::new();
    for start in starts {
        checkpoint(token, "source.sweep.starts")?;
        while end_cursor < ends.len() && ends[end_cursor].max_x < start.min_x - tolerance {
            checkpoint(token, "source.sweep.expire")?;
            let end = ends[end_cursor];
            active[end.operand].remove(&end.triangle);
            end_cursor += 1;
        }
        for other in &active[1 - start.operand] {
            checkpoint(token, "source.sweep.pair")?;
            if aabb_tests >= limits.max_aabb_tests {
                return Err(invalid(format!(
                    "general Boolean AABB-test limit exceeded: {}",
                    limits.max_aabb_tests
                )));
            }
            aabb_tests = aabb_tests
                .checked_add(1)
                .ok_or_else(|| invalid("general Boolean AABB-test counter overflow"))?;
            let (left_index, right_index) = if start.operand == 0 {
                (start.triangle, *other)
            } else {
                (*other, start.triangle)
            };
            if aabb_overlaps(
                left.triangles[left_index].bounds,
                right.triangles[right_index].bounds,
                tolerance,
            ) {
                if candidates.len() >= limits.max_candidate_pairs {
                    return Err(invalid(format!(
                        "general Boolean candidate-pair limit exceeded: {}",
                        limits.max_candidate_pairs
                    )));
                }
                candidates.push(GeneralBooleanCandidate {
                    left_triangle: u32::try_from(left_index)
                        .map_err(|_| invalid("general Boolean left triangle index overflow"))?,
                    right_triangle: u32::try_from(right_index)
                        .map_err(|_| invalid("general Boolean right triangle index overflow"))?,
                });
            }
        }
        active[start.operand].insert(start.triangle);
    }
    cancellable_sort_by(
        &mut candidates,
        |a, b| (a.left_triangle, a.right_triangle).cmp(&(b.left_triangle, b.right_triangle)),
        token,
        "source.sweep.candidate_sort",
    )?;
    Ok((candidates, aabb_tests))
}

/// Qualify both sources, build stable AABB candidates, and classify each pair.
///
/// This is intentionally not a Boolean operation. No source or candidate mesh
/// is mutated, no IDs are allocated, and no triangle intersections are
/// constructed. Ambiguous and unsupported pair classes remain in the ledger
/// so later stages can apply an explicit contact policy.
pub fn general_boolean_ledger(
    left: &Mesh,
    right: &Mesh,
    limits: GeneralBooleanLimits,
) -> Result<GeneralBooleanLedger> {
    ledger(left, right, limits, None)
}

/// Cooperative ledger construction. A cancellation error returns no partial
/// source, candidate, or classification ledger.
pub fn general_boolean_ledger_with_cancellation(
    left: &Mesh,
    right: &Mesh,
    limits: GeneralBooleanLimits,
    token: &AtomicBool,
) -> Result<GeneralBooleanLedger> {
    ledger(left, right, limits, Some(token))
}

fn ledger(
    left: &Mesh,
    right: &Mesh,
    limits: GeneralBooleanLimits,
    token: Option<&AtomicBool>,
) -> Result<GeneralBooleanLedger> {
    checkpoint(token, "source.ledger.start")?;
    let limits = limits.validate()?;
    let left = extract_source_with_cancellation(left, GeneralBooleanOperand::Left, limits, token)?;
    let right =
        extract_source_with_cancellation(right, GeneralBooleanOperand::Right, limits, token)?;
    let scale = bounds_diagonal(left.bounds)
        .max(bounds_diagonal(right.bounds))
        .max(1.0);
    let tolerance = (scale * RELATIVE_TOLERANCE).max(MIN_FEATURE_SCALE);
    let (candidates, aabb_tests) =
        cross_source_candidates(&left, &right, tolerance, limits, token)?;
    let mut pairs = Vec::with_capacity(candidates.len());
    let mut event_count = 0usize;
    for candidate in &candidates {
        checkpoint(token, "source.ledger.classify")?;
        let class = classify_pair(
            &left.triangles[candidate.left_triangle as usize],
            &right.triangles[candidate.right_triangle as usize],
            tolerance,
        );
        if class != GeneralBooleanPairClass::Disjoint {
            if event_count >= limits.max_ledger_events {
                return Err(invalid(format!(
                    "general Boolean ledger event limit exceeded: {}",
                    limits.max_ledger_events
                )));
            }
            event_count = event_count
                .checked_add(1)
                .ok_or_else(|| invalid("general Boolean ledger event counter overflow"))?;
        }
        pairs.push(GeneralBooleanPair {
            candidate: *candidate,
            class,
        });
    }
    checkpoint(token, "source.ledger.publish")?;
    Ok(GeneralBooleanLedger {
        left,
        right,
        tolerance,
        event_count,
        aabb_tests,
        candidates,
        pairs,
    })
}

#[cfg(test)]
mod source_cancellation_tests {
    use super::*;
    use crate::boolean_cancellation::{set_test_cancel_after, set_test_cancel_in_stage};

    fn source_mesh() -> Mesh {
        let mut mesh = Mesh::cube("source-cancellation", 2.0).unwrap();
        for face in &mesh.faces {
            mesh.uv0
                .insert(face.id, vec![[0.0; 2]; face.vertices.len()]);
        }
        mesh
    }

    fn assert_cancelled<T: std::fmt::Debug>(result: Result<T>, stage: &'static str) {
        set_test_cancel_after(None);
        let error = result.expect_err("selected source stage must cancel");
        assert!(matches!(error, EzeeError::InvalidArgument(_)), "{error}");
        assert!(error.to_string().contains(stage), "{stage}: {error}");
    }

    #[test]
    fn extraction_cancels_inside_source_record_loops_without_mutation() {
        let mesh = source_mesh();
        let before = serde_json::to_vec(&mesh).unwrap();
        for stage in [
            "source.extract.preflight",
            "source.extract.references",
            "source.extract.vertices",
            "source.extract.face_records",
            "source.extract.face_sort",
            "source.extract.faces",
            "source.extract.corners",
            "source.extract.uv",
            "source.extract.triangles",
            "source.extract.bounds",
            "source.extract.volume",
        ] {
            let token = AtomicBool::new(false);
            set_test_cancel_in_stage(stage, 1);
            assert_cancelled(
                extract_source_with_cancellation(
                    &mesh,
                    GeneralBooleanOperand::Left,
                    GeneralBooleanLimits::default(),
                    Some(&token),
                ),
                stage,
            );
            assert_eq!(serde_json::to_vec(&mesh).unwrap(), before);
        }
    }

    #[test]
    fn source_audit_cancels_during_pairs_digest_and_final_publication() {
        let mesh = source_mesh();
        let before = serde_json::to_vec(&mesh).unwrap();
        for (stage, checkpoints) in [
            ("source.audit.outer", 1),
            ("source.audit.pair", 2),
            ("source.audit.digest", 3),
            ("source.audit.publish", 0),
        ] {
            let token = AtomicBool::new(false);
            set_test_cancel_in_stage(stage, checkpoints);
            assert_cancelled(
                general_boolean_source_audit_with_cancellation(
                    &mesh,
                    GeneralBooleanOperand::Left,
                    GeneralBooleanSourceAuditLimits::default(),
                    GeneralBooleanSourceAuditPolicy::RejectFindings,
                    &token,
                ),
                stage,
            );
            assert_eq!(serde_json::to_vec(&mesh).unwrap(), before);
        }
    }

    #[test]
    fn source_ledger_cancels_during_sweep_sort_pairs_and_classification() {
        let left = source_mesh();
        let mut right = source_mesh();
        for vertex in &mut right.vertices {
            for coordinate in &mut vertex.position {
                *coordinate += 0.25;
            }
        }
        let before = serde_json::to_vec(&(&left, &right)).unwrap();
        for stage in [
            "source.sweep.records",
            "source.sweep.sort",
            "source.sweep.starts",
            "source.sweep.pair",
            "source.sweep.candidate_sort",
            "source.ledger.classify",
        ] {
            let token = AtomicBool::new(false);
            set_test_cancel_in_stage(stage, 1);
            assert_cancelled(
                general_boolean_ledger_with_cancellation(
                    &left,
                    &right,
                    GeneralBooleanLimits::default(),
                    &token,
                ),
                stage,
            );
            assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);
        }
    }

    #[test]
    fn chunk_merge_sort_preserves_stability_and_cancels_during_merging() {
        let records = (0..513).map(|index| (index % 7, index)).collect::<Vec<_>>();
        let mut expected = records.clone();
        expected.sort_by_key(|record| record.0);
        let mut actual = records;
        let token = AtomicBool::new(false);
        cancellable_sort_by(
            &mut actual,
            |left, right| left.0.cmp(&right.0),
            Some(&token),
            "source.test.sort",
        )
        .unwrap();
        assert_eq!(actual, expected);
        // Nine sorted chunks, 513 cloned records and a merge-pass checkpoint
        // precede this cancellation, so this reaches actual merge work.
        set_test_cancel_in_stage("source.test.sort", 550);
        assert_cancelled(
            cancellable_sort_by(
                &mut actual,
                |left, right| left.0.cmp(&right.0),
                Some(&token),
                "source.test.sort",
            ),
            "source.test.sort",
        );
    }
}

#[cfg(test)]
mod source_vertex_contact_tests {
    use super::*;

    fn triangle(points: [[f64; 3]; 3], ids: [u64; 3]) -> GeneralBooleanTriangle {
        GeneralBooleanTriangle {
            operand: GeneralBooleanOperand::Left,
            source_face_id: ComponentId(ids[1] + 100),
            triangle_index: 0,
            corner_ids: ids.map(ComponentId),
            positions: points,
            uv0: None,
            material_slot: None,
            bounds: triangle_bounds(points),
        }
    }

    #[test]
    fn noncoplanar_opposite_cut_edges_share_only_the_source_vertex() {
        let left = triangle(
            [[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 1.0]],
            [1, 2, 3],
        );
        for (edge_end, accepted) in [(2.0, true), (0.5, false)] {
            let right = triangle(
                [[0.0, 1.0, 1.0], [1.0, edge_end, 1.0], [0.0, edge_end, 1.0]],
                [3, 4, 5],
            );
            let class = classify_pair(&left, &right, 1.0e-9);
            assert_eq!(class, GeneralBooleanPairClass::Tangent);
            assert_eq!(
                prescribed_shared_contact(&left, &right, class, &[ComponentId(3)]),
                accepted
            );
            assert_eq!(
                prescribed_shared_contact(&right, &left, class, &[ComponentId(3)]),
                accepted
            );
        }
    }

    #[test]
    fn coplanar_collinear_opposite_edges_do_not_excuse_segment_overlap() {
        let left = triangle(
            [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            [1, 2, 3],
        );
        for (edge_end, accepted) in [(-1.0, true), (0.5, false)] {
            let right = triangle(
                [[0.0, 0.0, 0.0], [edge_end, 0.0, 0.0], [0.0, -1.0, 0.0]],
                [1, 4, 5],
            );
            let class = classify_pair(&left, &right, 1.0e-9);
            assert_eq!(class, GeneralBooleanPairClass::Tangent);
            assert_eq!(
                prescribed_shared_contact(&left, &right, class, &[ComponentId(1)]),
                accepted
            );
            assert_eq!(
                prescribed_shared_contact(&right, &left, class, &[ComponentId(1)]),
                accepted
            );
        }
    }

    #[test]
    fn represented_rounded_tetra_contacts_have_exact_separating_planes() {
        let left = triangle(
            [[0.0, 0.0, 2.0], [0.25, 0.25, 1.5], [0.25, 1.5, 0.25]],
            [1, 2, 3],
        );
        let right = triangle(
            [[0.25, 0.25, 2.25], [0.25, 0.25, 1.5], [1.5, 0.25, 0.25]],
            [4, 2, 5],
        );
        assert!(exact_separating_shared_contact(
            &left,
            &right,
            &[ComponentId(2)]
        ));
        assert!(exact_separating_shared_contact(
            &right,
            &left,
            &[ComponentId(2)]
        ));
        let left = triangle(
            [[2.0, 0.0, 0.0], [0.25, 1.5, 0.25], [1.5, 0.25, 0.25]],
            [1, 2, 3],
        );
        let right = triangle(
            [[0.25, 0.25, 0.25], [0.25, 0.25, 1.5], [1.5, 0.25, 0.25]],
            [4, 5, 3],
        );
        assert!(exact_separating_shared_contact(
            &left,
            &right,
            &[ComponentId(3)]
        ));
        assert!(exact_separating_shared_contact(
            &right,
            &left,
            &[ComponentId(3)]
        ));
    }

    #[test]
    fn exact_shared_plane_proof_rejects_an_extra_folded_vertex_crossing() {
        // The second triangle's first edge crosses x+y+z=1 at
        // (1/13,6/13,6/13), in the strict interior of the first triangle.
        // Their shared source corner [0,1,0] cannot excuse that extra contact.
        let left = triangle(
            [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            [1, 2, 3],
        );
        let right = triangle(
            [[0.75, 0.75, 0.75], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            [4, 5, 3],
        );
        assert!(!exact_separating_shared_contact(
            &left,
            &right,
            &[ComponentId(3)]
        ));
        assert!(!exact_separating_shared_contact(
            &right,
            &left,
            &[ComponentId(3)]
        ));
        let class = classify_pair(&left, &right, 1.0e-9);
        assert!(!prescribed_shared_contact(
            &left,
            &right,
            class,
            &[ComponentId(3)]
        ));
    }

    #[test]
    fn contact_classification_matrix_is_deterministic_and_conservative() {
        let left = triangle(
            [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [0.0, 1.0, 0.0]],
            [1, 2, 3],
        );
        let cases = vec![
            (
                "disjoint",
                triangle(
                    [[2.0, -0.5, 0.0], [3.0, -0.5, 0.0], [2.5, 0.5, 0.0]],
                    [4, 5, 6],
                ),
                GeneralBooleanPairClass::Disjoint,
            ),
            (
                "transverse",
                triangle(
                    [[0.0, -0.8, -1.0], [0.0, -0.8, 1.0], [0.0, 0.8, 0.0]],
                    [7, 8, 9],
                ),
                GeneralBooleanPairClass::Transverse,
            ),
            (
                "coplanar_overlap",
                triangle(
                    [[-0.5, -0.5, 0.0], [0.5, -0.5, 0.0], [0.0, 0.5, 0.0]],
                    [10, 11, 12],
                ),
                GeneralBooleanPairClass::CoplanarOverlap,
            ),
            (
                "tangent_shared_vertex",
                triangle(
                    [[0.0, 1.0, 0.0], [0.5, 1.5, 1.0], [1.0, 1.0, 1.0]],
                    [3, 13, 14],
                ),
                GeneralBooleanPairClass::Tangent,
            ),
            (
                "ambiguous_near_parallel",
                triangle(
                    [
                        [-0.8, -0.5, -1.0e-14],
                        [0.8, -0.5, 1.0e-14],
                        [0.0, 0.7, -1.0e-14],
                    ],
                    [15, 16, 17],
                ),
                GeneralBooleanPairClass::Ambiguous,
            ),
        ];

        let classify = || {
            cases
                .iter()
                .map(|(name, right, expected)| {
                    let actual = classify_pair(&left, right, 1.0e-9);
                    assert_eq!(
                        actual, *expected,
                        "contact matrix case {name} classified as {actual:?}"
                    );
                    (name.to_string(), actual)
                })
                .collect::<Vec<_>>()
        };
        let first = classify();
        assert_eq!(first, classify());
    }

    #[test]
    fn prescribed_edge_contact_requires_the_frozen_topology_policy() {
        let left = triangle(
            [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            [1, 2, 3],
        );
        let noncoplanar_neighbor = triangle(
            [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            [1, 2, 4],
        );
        let tangent = classify_pair(&left, &noncoplanar_neighbor, 1.0e-9);
        assert_eq!(tangent, GeneralBooleanPairClass::Tangent);
        assert!(prescribed_shared_contact(
            &left,
            &noncoplanar_neighbor,
            tangent,
            &[ComponentId(1), ComponentId(2)]
        ));

        let coplanar_overlap = triangle(
            [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.25, 0.25, 0.0]],
            [1, 2, 5],
        );
        let overlap = classify_pair(&left, &coplanar_overlap, 1.0e-9);
        assert_eq!(overlap, GeneralBooleanPairClass::CoplanarOverlap);
        assert!(!prescribed_shared_contact(
            &left,
            &coplanar_overlap,
            overlap,
            &[ComponentId(1), ComponentId(2)]
        ));
    }
}
