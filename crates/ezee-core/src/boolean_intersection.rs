//! Guarded G1 transverse triangle intersection events.
//!
//! This module constructs only intersection segments and their endpoint
//! provenance. It does not split source faces, classify fragments, weld
//! unrelated points, or return a Boolean mesh. The constructor recomputes the
//! validated G0 ledger from source meshes so deserialized or caller-mutated
//! classifications cannot authorize geometry work.

use crate::boolean_cancellation::{checkpoint, json_digest};
use crate::{
    general_boolean_ledger, general_boolean_ledger_with_cancellation, ComponentId, EzeeError,
    GeneralBooleanCandidate, GeneralBooleanLedger, GeneralBooleanLimits, GeneralBooleanOperand,
    GeneralBooleanPairClass, GeneralBooleanTriangle, Mesh, Result,
};
use glam::DVec3;
use robust::{orient3d, Coord3D};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

const DEFAULT_MAX_TRANSVERSE_PAIRS: usize = 262_144;
const DEFAULT_MAX_EVENTS: usize = 524_288;
const DEFAULT_MAX_PARTICIPANTS: usize = 1_048_576;
const DEFAULT_MAX_CLOSE_EVENT_TESTS: usize = 1_048_576;
const CONSTRUCTION_ERROR_FRACTION: f64 = 0.125;
const BARYCENTRIC_MIN_TOLERANCE: f64 = 1.0e-12;

/// Limits for one guarded event-ledger construction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanEventLimits {
    pub max_transverse_pairs: usize,
    pub max_events: usize,
    pub max_event_participants: usize,
    pub max_close_event_tests: usize,
}

impl Default for GeneralBooleanEventLimits {
    fn default() -> Self {
        Self {
            max_transverse_pairs: DEFAULT_MAX_TRANSVERSE_PAIRS,
            max_events: DEFAULT_MAX_EVENTS,
            max_event_participants: DEFAULT_MAX_PARTICIPANTS,
            max_close_event_tests: DEFAULT_MAX_CLOSE_EVENT_TESTS,
        }
    }
}

impl GeneralBooleanEventLimits {
    fn validate(self) -> Result<Self> {
        if self.max_transverse_pairs == 0
            || self.max_events == 0
            || self.max_event_participants == 0
            || self.max_close_event_tests == 0
        {
            return Err(EzeeError::InvalidArgument(
                "general Boolean event limits must be positive".into(),
            ));
        }
        Ok(self)
    }
}

/// A boundary support or an uncut triangle interior for one event endpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GeneralBooleanSupportKind {
    Vertex(ComponentId),
    Edge { from: ComponentId, to: ComponentId },
    TriangleInterior,
}

/// Per-participant source provenance. The support key intentionally excludes
/// incident face/triangle IDs for source vertices and edges; those identities
/// are carried separately for fragment consumers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanSupport {
    pub operand: GeneralBooleanOperand,
    pub source_face_id: ComponentId,
    pub triangle_index: u32,
    pub kind: GeneralBooleanSupportKind,
}

/// One canonical endpoint shared by all incident triangle participants.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanIntersectionEvent {
    pub id: u32,
    pub point: [f64; 3],
    pub construction_error: f64,
    /// Outward-rounded nonnegative interval enclosing the scalar construction
    /// error. The lower endpoint is zero because this stage only has an upper
    /// uncertainty witness; it does not certify the exact construction.
    #[serde(default)]
    pub construction_error_interval: [f64; 2],
    pub left_barycentric: [f64; 3],
    pub right_barycentric: [f64; 3],
    pub left_support: GeneralBooleanSupport,
    pub right_support: GeneralBooleanSupport,
}

/// A transverse segment for one source triangle pair. Both source participants
/// retain their own barycentric coordinates and support provenance even when an
/// endpoint reuses a globally canonical event ID.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanIntersectionSegment {
    pub candidate: GeneralBooleanCandidate,
    pub event_ids: [u32; 2],
    pub left_barycentric: [[f64; 3]; 2],
    pub right_barycentric: [[f64; 3]; 2],
    pub left_supports: [GeneralBooleanSupport; 2],
    pub right_supports: [GeneralBooleanSupport; 2],
    pub left_uv0: Option<[[f32; 2]; 2]>,
    pub right_uv0: Option<[[f32; 2]; 2]>,
}

/// Deterministic G1 event ledger. No output mesh is present or implied.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanIntersectionLedger {
    pub source_triangle_digest: String,
    pub tolerance: f64,
    pub transverse_pairs: usize,
    pub events: Vec<GeneralBooleanIntersectionEvent>,
    pub segments: Vec<GeneralBooleanIntersectionSegment>,
    pub shared_event_reuses: usize,
    pub event_participants: usize,
    pub close_event_tests: usize,
    pub complete: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum SupportKey {
    Vertex(GeneralBooleanOperand, ComponentId),
    Edge(GeneralBooleanOperand, ComponentId, ComponentId),
    Triangle(GeneralBooleanOperand, ComponentId, u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct EventKey {
    first: SupportKey,
    second: SupportKey,
}

#[derive(Clone, Copy, Debug)]
struct CutPoint {
    point: DVec3,
    support: GeneralBooleanSupportKind,
    parameter: f64,
    error: f64,
}

struct EventCandidate {
    key: EventKey,
    point: DVec3,
    left_support: GeneralBooleanSupport,
    right_support: GeneralBooleanSupport,
    left_barycentric: [f64; 3],
    right_barycentric: [f64; 3],
    construction_error: f64,
}

fn next_up(value: f64) -> f64 {
    if value.is_nan() || value == f64::INFINITY {
        return value;
    }
    if value == 0.0 {
        return f64::from_bits(1);
    }
    let bits = value.to_bits();
    if value > 0.0 {
        f64::from_bits(bits + 1)
    } else {
        f64::from_bits(bits - 1)
    }
}

fn construction_error_interval(error: f64) -> Result<[f64; 2]> {
    if !error.is_finite() || error < 0.0 {
        return Err(invalid(
            "general Boolean event construction error is not finite",
        ));
    }
    let upper = next_up(error);
    if !upper.is_finite() {
        return Err(invalid(
            "general Boolean event construction error interval overflow",
        ));
    }
    Ok([0.0, upper])
}

/// Add two nonnegative uncertainty witnesses with an outward-rounded upper
/// endpoint. Rust's ordinary `f64` addition can silently produce infinity;
/// that would make a downstream event appear usable while losing the proof
/// that its construction uncertainty is bounded. Treat every non-finite,
/// negative, or overflowing operand as a deterministic refusal instead.
fn outward_add_nonnegative(left: f64, right: f64, label: &str) -> Result<f64> {
    if !left.is_finite() || left < 0.0 || !right.is_finite() || right < 0.0 {
        return Err(invalid(format!(
            "general Boolean {label} uncertainty is not finite and nonnegative"
        )));
    }
    let sum = left + right;
    if !sum.is_finite() {
        return Err(invalid(format!(
            "general Boolean {label} uncertainty accumulation overflow"
        )));
    }
    let upper = next_up(sum);
    if !upper.is_finite() {
        return Err(invalid(format!(
            "general Boolean {label} outward uncertainty overflow"
        )));
    }
    Ok(upper)
}

/// Aggregate an existing event interval, a newly reconstructed endpoint, and
/// the input roundoff charged to comparing their represented points.
fn accumulate_construction_error_interval(
    existing: [f64; 2],
    incoming: [f64; 2],
    input_error: f64,
) -> Result<[f64; 2]> {
    validate_construction_error_interval(existing)?;
    validate_construction_error_interval(incoming)?;
    let first = outward_add_nonnegative(existing[1], incoming[1], "event construction error")?;
    let upper = outward_add_nonnegative(first, input_error, "event input roundoff")?;
    let interval = [0.0, upper];
    validate_construction_error_interval(interval)?;
    Ok(interval)
}

fn validate_construction_error_interval(interval: [f64; 2]) -> Result<()> {
    if !interval[0].is_finite()
        || !interval[1].is_finite()
        || interval[0] < 0.0
        || interval[0] > interval[1]
    {
        return Err(invalid(
            "general Boolean event construction error interval is not finite or ordered",
        ));
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct EventControl<'a> {
    limits: GeneralBooleanEventLimits,
    token: Option<&'a AtomicBool>,
}

fn invalid(message: impl Into<String>) -> EzeeError {
    EzeeError::InvalidArgument(message.into())
}

fn dvec(point: [f64; 3]) -> DVec3 {
    DVec3::from_array(point)
}

fn coord(point: [f64; 3]) -> Coord3D<f64> {
    Coord3D {
        x: point[0],
        y: point[1],
        z: point[2],
    }
}

fn source_digest(ledger: &GeneralBooleanLedger, token: Option<&AtomicBool>) -> Result<String> {
    json_digest(
        &(&ledger.left.triangles, &ledger.right.triangles),
        token,
        "intersection.source_digest",
    )
}

fn support_key(
    operand: GeneralBooleanOperand,
    triangle: &GeneralBooleanTriangle,
    kind: GeneralBooleanSupportKind,
) -> SupportKey {
    match kind {
        GeneralBooleanSupportKind::Vertex(id) => SupportKey::Vertex(operand, id),
        GeneralBooleanSupportKind::Edge { from, to } => {
            let (from, to) = if from <= to { (from, to) } else { (to, from) };
            SupportKey::Edge(operand, from, to)
        }
        GeneralBooleanSupportKind::TriangleInterior => {
            SupportKey::Triangle(operand, triangle.source_face_id, triangle.triangle_index)
        }
    }
}

fn event_key(
    left: &GeneralBooleanTriangle,
    right: &GeneralBooleanTriangle,
    left_kind: GeneralBooleanSupportKind,
    right_kind: GeneralBooleanSupportKind,
) -> EventKey {
    let left = support_key(left.operand, left, left_kind);
    let right = support_key(right.operand, right, right_kind);
    if left <= right {
        EventKey {
            first: left,
            second: right,
        }
    } else {
        EventKey {
            first: right,
            second: left,
        }
    }
}

fn triangle_normal(triangle: &GeneralBooleanTriangle) -> Result<(DVec3, f64)> {
    let normal = (dvec(triangle.positions[1]) - dvec(triangle.positions[0]))
        .cross(dvec(triangle.positions[2]) - dvec(triangle.positions[0]));
    let length = normal.length();
    if !normal.is_finite() || !length.is_finite() || length <= f64::MIN_POSITIVE {
        return Err(invalid(
            "general Boolean event triangle has an invalid normal",
        ));
    }
    Ok((normal / length, length))
}

fn exact_plane_signs(
    plane: &GeneralBooleanTriangle,
    triangle: &GeneralBooleanTriangle,
) -> [f64; 3] {
    triangle.positions.map(|point| {
        -orient3d(
            coord(plane.positions[0]),
            coord(plane.positions[1]),
            coord(plane.positions[2]),
            coord(point),
        )
    })
}

fn input_roundoff(point: DVec3, origin: DVec3) -> f64 {
    16.0 * f64::EPSILON * (point.abs().max_element() + origin.abs().max_element())
}

fn cut_points(
    triangle: &GeneralBooleanTriangle,
    plane: &GeneralBooleanTriangle,
    line_direction: DVec3,
    origin: DVec3,
    tolerance: f64,
    close_event_tests: &mut usize,
    control: EventControl<'_>,
) -> Result<Vec<CutPoint>> {
    let EventControl { limits, token } = control;
    checkpoint(token, "intersection.cut.start")?;
    let (plane_normal, plane_length) = triangle_normal(plane)?;
    let plane_u = dvec(plane.positions[1]) - dvec(plane.positions[0]);
    let plane_v = dvec(plane.positions[2]) - dvec(plane.positions[0]);
    let normal_error = 64.0 * f64::EPSILON * plane_u.length() * plane_v.length() / plane_length;
    let distances = triangle
        .positions
        .map(|point| (dvec(point) - dvec(plane.positions[0])).dot(plane_normal));
    let signs = exact_plane_signs(plane, triangle);
    if signs.iter().any(|sign| !sign.is_finite())
        || distances.iter().any(|distance| !distance.is_finite())
    {
        return Err(invalid("general Boolean event plane sign is not finite"));
    }
    let mut result = Vec::new();
    let mut errors = [0.0; 3];
    for index in 0..3 {
        checkpoint(token, "intersection.cut.signs")?;
        let point = dvec(triangle.positions[index]);
        errors[index] = normal_error * (point - dvec(plane.positions[0])).length()
            + input_roundoff(point, dvec(plane.positions[0]));
        if signs[index] != 0.0
            && (distances[index].abs() <= errors[index] * 8.0
                || distances[index].is_sign_positive() != signs[index].is_sign_positive())
        {
            return Err(invalid(
                "general Boolean event source sign and construction distance disagree",
            ));
        }
    }
    for index in 0..3 {
        checkpoint(token, "intersection.cut.edges")?;
        let next = (index + 1) % 3;
        let p0 = dvec(triangle.positions[index]);
        let p1 = dvec(triangle.positions[next]);
        if signs[index] == 0.0 {
            result.push(CutPoint {
                point: p0,
                support: GeneralBooleanSupportKind::Vertex(triangle.corner_ids[index]),
                parameter: (p0 - origin).dot(line_direction),
                error: 0.0,
            });
        }
        if signs[index] != 0.0
            && signs[next] != 0.0
            && signs[index].is_sign_positive() != signs[next].is_sign_positive()
        {
            let denominator = distances[index] - distances[next];
            let denominator_error = errors[index] + errors[next];
            if denominator.abs() <= denominator_error {
                return Err(invalid(
                    "general Boolean transverse event has an ill-conditioned edge cut",
                ));
            }
            let ratio = distances[index] / denominator;
            if !ratio.is_finite() || ratio <= 0.0 || ratio >= 1.0 {
                return Err(invalid(
                    "general Boolean transverse event edge cut is not representable",
                ));
            }
            let point = p0 + (p1 - p0) * ratio;
            let ratio_error = (errors[index] + ratio.abs() * denominator_error)
                / (denominator.abs() - denominator_error);
            let point_error = (p1 - p0).length() * ratio_error
                + input_roundoff(p0, p1) * ratio.abs()
                + input_roundoff(point, p0);
            *close_event_tests = close_event_tests
                .checked_add(1)
                .ok_or_else(|| invalid("general Boolean close-event counter overflow"))?;
            if *close_event_tests > limits.max_close_event_tests {
                return Err(invalid("general Boolean close-event limit exceeded"));
            }
            if point_error > tolerance * CONSTRUCTION_ERROR_FRACTION {
                return Err(invalid(
                    "general Boolean transverse event edge cut is ambiguous at tolerance",
                ));
            }
            result.push(CutPoint {
                point,
                support: GeneralBooleanSupportKind::Edge {
                    from: triangle.corner_ids[index],
                    to: triangle.corner_ids[next],
                },
                parameter: (point - origin).dot(line_direction),
                error: point_error,
            });
        }
    }
    result.sort_by(|a, b| a.parameter.total_cmp(&b.parameter));
    let mut unique: Vec<CutPoint> = Vec::with_capacity(result.len());
    for point in result {
        checkpoint(token, "intersection.cut.unique")?;
        if let Some(previous) = unique.last() {
            let distance = (point.point - previous.point).length();
            *close_event_tests = close_event_tests
                .checked_add(1)
                .ok_or_else(|| invalid("general Boolean close-event counter overflow"))?;
            if *close_event_tests > limits.max_close_event_tests {
                return Err(invalid("general Boolean close-event limit exceeded"));
            }
            if !distance.is_finite() || distance <= tolerance {
                if distance == 0.0 && point.support == previous.support {
                    continue;
                }
                return Err(invalid(
                    "general Boolean transverse event endpoints are too close to distinguish",
                ));
            }
        }
        unique.push(point);
    }
    if unique.len() != 2 {
        return Err(invalid(
            "general Boolean transverse pair did not produce exactly two cut endpoints",
        ));
    }
    Ok(unique)
}

fn barycentric(
    point: DVec3,
    triangle: &GeneralBooleanTriangle,
    tolerance: f64,
) -> Result<[f64; 3]> {
    let a = dvec(triangle.positions[0]);
    let u = dvec(triangle.positions[1]) - a;
    let v = dvec(triangle.positions[2]) - a;
    let scale = u.length().max(v.length());
    let u = u / scale;
    let v = v / scale;
    let w = (point - a) / scale;
    let uu = u.dot(u);
    let uv = u.dot(v);
    let vv = v.dot(v);
    let wu = w.dot(u);
    let wv = w.dot(v);
    let denominator = uu * vv - uv * uv;
    if !denominator.is_finite() || denominator <= 128.0 * f64::EPSILON * (uu * vv + uv * uv) {
        return Err(invalid(
            "general Boolean event barycentric basis is ill-conditioned",
        ));
    }
    let beta = (wu * vv - wv * uv) / denominator;
    let gamma = (wv * uu - wu * uv) / denominator;
    let alpha = 1.0 - beta - gamma;
    let result = [alpha, beta, gamma];
    let barycentric_tolerance =
        (tolerance / scale / denominator.sqrt()).max(BARYCENTRIC_MIN_TOLERANCE);
    if barycentric_tolerance > 0.125
        || result.iter().any(|value| {
            !value.is_finite()
                || *value < -barycentric_tolerance
                || *value > 1.0 + barycentric_tolerance
        })
    {
        return Err(invalid(
            "general Boolean event barycentric point is outside its source triangle",
        ));
    }
    let reconstructed = triangle
        .positions
        .into_iter()
        .zip(result)
        .map(|(p, b)| dvec(p) * b)
        .sum::<DVec3>();
    let plane_distance = (point - a).dot(u.cross(v).normalize()).abs();
    if !reconstructed.is_finite()
        || (reconstructed - point).length() > tolerance * CONSTRUCTION_ERROR_FRACTION
        || plane_distance > tolerance * CONSTRUCTION_ERROR_FRACTION
    {
        return Err(invalid(
            "general Boolean event barycentrics do not reconstruct the guarded point",
        ));
    }
    Ok(result)
}

fn interior_support_from_barycentric(
    triangle: &GeneralBooleanTriangle,
    barycentric: [f64; 3],
    tolerance: f64,
) -> Result<GeneralBooleanSupportKind> {
    let a = dvec(triangle.positions[0]);
    let u = dvec(triangle.positions[1]) - a;
    let v = dvec(triangle.positions[2]) - a;
    let longest_edge = u.length().max(v.length()).max((u - v).length());
    let altitude = u.cross(v).length() / longest_edge;
    let margin = (4.0 * tolerance / altitude).max(BARYCENTRIC_MIN_TOLERANCE);
    if !margin.is_finite()
        || margin > 0.125
        || barycentric
            .iter()
            .any(|value| !value.is_finite() || *value <= margin || *value >= 1.0 - margin)
    {
        return Err(invalid(
            "general Boolean event participant is near a source boundary without an exact support",
        ));
    }
    Ok(GeneralBooleanSupportKind::TriangleInterior)
}

fn endpoint_from_cuts(
    parameter: f64,
    left_cuts: &[CutPoint],
    right_cuts: &[CutPoint],
    tolerance: f64,
    close_event_tests: &mut usize,
    control: EventControl<'_>,
) -> Result<(
    DVec3,
    Option<GeneralBooleanSupportKind>,
    Option<GeneralBooleanSupportKind>,
    f64,
)> {
    let EventControl { limits, token } = control;
    checkpoint(token, "intersection.endpoint.start")?;
    // `parameter` is selected directly from a cut endpoint by min/max. Its
    // contributor must therefore match exactly; proximity never grants a
    // boundary support. A nearby opposite boundary remains an ambiguous root.
    let exact = |cuts: &[CutPoint]| cuts.iter().find(|cut| cut.parameter == parameter).copied();
    let left = exact(left_cuts);
    let right = exact(right_cuts);
    let selected = left.or(right).ok_or_else(|| {
        invalid("general Boolean event endpoint does not have a guarded source boundary")
    })?;
    for opposite in left_cuts.iter().chain(right_cuts.iter()) {
        checkpoint(token, "intersection.endpoint.proximity")?;
        if (opposite.parameter - parameter).abs() > tolerance {
            continue;
        }
        *close_event_tests = close_event_tests
            .checked_add(1)
            .ok_or_else(|| invalid("general Boolean close-event counter overflow"))?;
        if *close_event_tests > limits.max_close_event_tests {
            return Err(invalid("general Boolean close-event limit exceeded"));
        }
        if opposite.parameter != parameter {
            return Err(invalid(
                "general Boolean endpoint has distinct source boundaries too close to distinguish",
            ));
        }
    }
    let (point, left_support, right_support, error) = match (left, right) {
        (None, None) => unreachable!("a selected cut contributor was checked above"),
        (Some(left), None) => (left.point, Some(left.support), None, left.error),
        (None, Some(right)) => (right.point, None, Some(right.support), right.error),
        (Some(left), Some(right)) => {
            // Identical input vertices are an exact same-root witness. General
            // edge/edge and vertex/edge coincidences require an exact support
            // intersection proof, which this bounded G1 stage does not invent
            // from equal rounded construction points or parameters.
            if !matches!(left.support, GeneralBooleanSupportKind::Vertex(_))
                || !matches!(right.support, GeneralBooleanSupportKind::Vertex(_))
                || left.point != right.point
            {
                return Err(invalid(
                    "general Boolean endpoint boundary coincidence lacks an exact same-root witness",
                ));
            }
            (
                left.point,
                Some(left.support),
                Some(right.support),
                left.error.max(right.error),
            )
        }
    };
    debug_assert_eq!(point, selected.point);
    Ok((point, left_support, right_support, error))
}

fn support_record(
    triangle: &GeneralBooleanTriangle,
    kind: GeneralBooleanSupportKind,
) -> GeneralBooleanSupport {
    let kind = match kind {
        GeneralBooleanSupportKind::Edge { from, to } if from > to => {
            GeneralBooleanSupportKind::Edge { from: to, to: from }
        }
        kind => kind,
    };
    GeneralBooleanSupport {
        operand: triangle.operand,
        source_face_id: triangle.source_face_id,
        triangle_index: triangle.triangle_index,
        kind,
    }
}

fn uv_at(triangle: &GeneralBooleanTriangle, barycentric: [f64; 3]) -> Result<Option<[f32; 2]>> {
    triangle
        .uv0
        .map(|uv| {
            let result = [
                (uv[0][0] as f64 * barycentric[0]
                    + uv[1][0] as f64 * barycentric[1]
                    + uv[2][0] as f64 * barycentric[2]) as f32,
                (uv[0][1] as f64 * barycentric[0]
                    + uv[1][1] as f64 * barycentric[1]
                    + uv[2][1] as f64 * barycentric[2]) as f32,
            ];
            if result.iter().any(|value| !value.is_finite()) {
                return Err(invalid("general Boolean interpolated UV is not finite"));
            }
            Ok(result)
        })
        .transpose()
}

fn validate_ledger(ledger: &GeneralBooleanLedger, token: Option<&AtomicBool>) -> Result<()> {
    if !ledger.tolerance.is_finite() || ledger.tolerance <= 0.0 {
        return Err(invalid(
            "general Boolean event ledger has invalid tolerance",
        ));
    }
    if ledger.left.operand != GeneralBooleanOperand::Left
        || ledger.right.operand != GeneralBooleanOperand::Right
    {
        return Err(invalid(
            "general Boolean event ledger has invalid operand provenance",
        ));
    }
    if ledger.candidates.len() != ledger.pairs.len() {
        return Err(invalid(
            "general Boolean event ledger candidate/pair lengths disagree",
        ));
    }
    for (index, pair) in ledger.pairs.iter().enumerate() {
        checkpoint(token, "intersection.validate.pairs")?;
        if pair.candidate != ledger.candidates[index] {
            return Err(invalid(
                "general Boolean event ledger pair order is not canonical",
            ));
        }
        let left = ledger
            .left
            .triangles
            .get(pair.candidate.left_triangle as usize);
        let right = ledger
            .right
            .triangles
            .get(pair.candidate.right_triangle as usize);
        let (Some(left), Some(right)) = (left, right) else {
            return Err(invalid(
                "general Boolean event ledger candidate references an unknown triangle",
            ));
        };
        if left.operand != GeneralBooleanOperand::Left
            || right.operand != GeneralBooleanOperand::Right
        {
            return Err(invalid(
                "general Boolean event ledger candidate has incorrect operand",
            ));
        }
        for point in left.positions.iter().chain(right.positions.iter()) {
            if point.iter().any(|value| !value.is_finite()) {
                return Err(invalid(
                    "general Boolean event ledger contains non-finite source geometry",
                ));
            }
        }
    }
    Ok(())
}

fn add_event(
    candidate: EventCandidate,
    tolerance: f64,
    events: &mut Vec<GeneralBooleanIntersectionEvent>,
    keys: &mut BTreeMap<EventKey, u32>,
    shared_reuses: &mut usize,
    close_event_tests: &mut usize,
    control: EventControl<'_>,
) -> Result<u32> {
    let EventControl { limits, token } = control;
    checkpoint(token, "intersection.event.start")?;
    let EventCandidate {
        key,
        point,
        left_support,
        right_support,
        left_barycentric,
        right_barycentric,
        construction_error,
    } = candidate;
    if !point.is_finite() {
        return Err(invalid("general Boolean event construction is not finite"));
    }
    let construction_error_interval = construction_error_interval(construction_error)?;
    if let Some(id) = keys.get(&key).copied() {
        let (event_point, event_interval) = {
            let event = &events[id as usize];
            validate_construction_error_interval(event.construction_error_interval)?;
            (dvec(event.point), event.construction_error_interval)
        };
        let distance = (event_point - point).length();
        *close_event_tests = close_event_tests
            .checked_add(1)
            .ok_or_else(|| invalid("general Boolean close-event counter overflow"))?;
        if *close_event_tests > limits.max_close_event_tests {
            return Err(invalid("general Boolean close-event limit exceeded"));
        }
        let accumulated_interval = accumulate_construction_error_interval(
            event_interval,
            construction_error_interval,
            input_roundoff(event_point, point),
        )?;
        let error_bound = accumulated_interval[1];
        if !distance.is_finite()
            || !error_bound.is_finite()
            || error_bound > tolerance * CONSTRUCTION_ERROR_FRACTION
            || distance > error_bound
        {
            return Err(invalid("general Boolean event key maps to distinct points"));
        }
        events[id as usize].construction_error_interval = accumulated_interval;
        *shared_reuses = shared_reuses
            .checked_add(1)
            .ok_or_else(|| invalid("general Boolean event-reuse counter overflow"))?;
        return Ok(id);
    }
    for event in events.iter() {
        checkpoint(token, "intersection.event.proximity")?;
        let distance = (dvec(event.point) - point).length();
        *close_event_tests = close_event_tests
            .checked_add(1)
            .ok_or_else(|| invalid("general Boolean close-event counter overflow"))?;
        if *close_event_tests > limits.max_close_event_tests {
            return Err(invalid("general Boolean close-event limit exceeded"));
        }
        if !distance.is_finite() {
            return Err(invalid("general Boolean event point is not finite"));
        }
        if distance <= tolerance {
            return Err(invalid(
                "distinct general Boolean event keys are indistinguishable at tolerance",
            ));
        }
    }
    if events.len() >= limits.max_events {
        return Err(invalid(format!(
            "general Boolean event limit exceeded: {}",
            limits.max_events
        )));
    }
    let id = u32::try_from(events.len())
        .map_err(|_| invalid("general Boolean event ID space exhausted"))?;
    keys.insert(key, id);
    events.push(GeneralBooleanIntersectionEvent {
        id,
        point: point.to_array(),
        construction_error,
        construction_error_interval,
        left_barycentric,
        right_barycentric,
        left_support,
        right_support,
    });
    Ok(id)
}

/// Build guarded transverse segments from fresh source meshes.
///
/// The G0 ledger is recomputed from the meshes and then validated locally, so
/// callers cannot deserialize a ledger and mutate its pair classes into a
/// geometry authorization. Coplanar, tangent, and ambiguous candidates reject
/// explicitly; only positive-length transverse segments are constructed.
pub fn general_boolean_intersection_ledger(
    left: &Mesh,
    right: &Mesh,
    source_limits: GeneralBooleanLimits,
    limits: GeneralBooleanEventLimits,
) -> Result<GeneralBooleanIntersectionLedger> {
    build_intersection(left, right, source_limits, limits, None)
}

/// Cancellation-aware event-ledger construction. The source ledger remains
/// immutable and no partial event ledger is returned if cancellation is set.
pub fn general_boolean_intersection_ledger_with_cancellation(
    left: &Mesh,
    right: &Mesh,
    source_limits: GeneralBooleanLimits,
    limits: GeneralBooleanEventLimits,
    token: &AtomicBool,
) -> Result<GeneralBooleanIntersectionLedger> {
    build_intersection(left, right, source_limits, limits, Some(token))
}

fn build_intersection(
    left: &Mesh,
    right: &Mesh,
    source_limits: GeneralBooleanLimits,
    limits: GeneralBooleanEventLimits,
    token: Option<&AtomicBool>,
) -> Result<GeneralBooleanIntersectionLedger> {
    checkpoint(token, "intersection.start")?;
    let limits = limits.validate()?;
    let control = EventControl { limits, token };
    let ledger = match token {
        Some(token) => general_boolean_ledger_with_cancellation(left, right, source_limits, token)?,
        None => general_boolean_ledger(left, right, source_limits)?,
    };
    checkpoint(token, "intersection.source_complete")?;
    validate_ledger(&ledger, token)?;
    let source_triangle_digest = source_digest(&ledger, token)?;
    let mut transverse_pairs = 0usize;
    let mut events = Vec::new();
    let mut event_keys = BTreeMap::new();
    let mut segments = Vec::new();
    let mut shared_event_reuses = 0usize;
    let mut event_participants = 0usize;
    let mut close_event_tests = 0usize;
    for pair in &ledger.pairs {
        checkpoint(token, "intersection.pairs")?;
        match pair.class {
            GeneralBooleanPairClass::Disjoint => continue,
            GeneralBooleanPairClass::Transverse => {}
            GeneralBooleanPairClass::CoplanarOverlap => {
                return Err(invalid(
                    "general Boolean event ledger rejects unsupported coplanar overlap",
                ));
            }
            GeneralBooleanPairClass::Tangent => {
                return Err(invalid(
                    "general Boolean event ledger rejects tangent contact",
                ));
            }
            GeneralBooleanPairClass::Ambiguous => {
                return Err(invalid(
                    "general Boolean event ledger rejects ambiguous contact",
                ));
            }
        }
        transverse_pairs = transverse_pairs
            .checked_add(1)
            .ok_or_else(|| invalid("general Boolean transverse-pair counter overflow"))?;
        if transverse_pairs > limits.max_transverse_pairs {
            return Err(invalid(format!(
                "general Boolean transverse-pair limit exceeded: {}",
                limits.max_transverse_pairs
            )));
        }
        let left_triangle = &ledger.left.triangles[pair.candidate.left_triangle as usize];
        let right_triangle = &ledger.right.triangles[pair.candidate.right_triangle as usize];
        let (left_normal, _) = triangle_normal(left_triangle)?;
        let (right_normal, _) = triangle_normal(right_triangle)?;
        let mut line = left_normal.cross(right_normal);
        if !line.is_finite() || line.length() <= f64::MIN_POSITIVE {
            return Err(invalid(
                "general Boolean transverse event line is ill-conditioned",
            ));
        }
        line = line.normalize();
        if line.x < 0.0 || (line.x == 0.0 && (line.y < 0.0 || (line.y == 0.0 && line.z < 0.0))) {
            line = -line;
        }
        let origin = dvec(left_triangle.positions[0]);
        let left_cuts = cut_points(
            left_triangle,
            right_triangle,
            line,
            origin,
            ledger.tolerance,
            &mut close_event_tests,
            control,
        )?;
        let right_cuts = cut_points(
            right_triangle,
            left_triangle,
            line,
            origin,
            ledger.tolerance,
            &mut close_event_tests,
            control,
        )?;
        let left_range = (left_cuts[0].parameter, left_cuts[1].parameter);
        let right_range = (right_cuts[0].parameter, right_cuts[1].parameter);
        let low = left_range.0.max(right_range.0);
        let high = left_range.1.min(right_range.1);
        let width = high - low;
        if !width.is_finite() || width <= ledger.tolerance {
            return Err(invalid(
                "general Boolean transverse event has no resolvable positive-length segment",
            ));
        }
        let endpoint_parameters = [low, high];
        let mut event_ids = [0_u32; 2];
        let mut left_barycentric = [[0.0; 3]; 2];
        let mut right_barycentric = [[0.0; 3]; 2];
        let mut left_supports = [GeneralBooleanSupportKind::TriangleInterior; 2];
        let mut right_supports = [GeneralBooleanSupportKind::TriangleInterior; 2];
        for (endpoint_index, parameter) in endpoint_parameters.into_iter().enumerate() {
            checkpoint(token, "intersection.endpoints")?;
            let (point, left_cut_support, right_cut_support, endpoint_error) = endpoint_from_cuts(
                parameter,
                &left_cuts,
                &right_cuts,
                ledger.tolerance,
                &mut close_event_tests,
                control,
            )?;
            left_barycentric[endpoint_index] = barycentric(point, left_triangle, ledger.tolerance)?;
            right_barycentric[endpoint_index] =
                barycentric(point, right_triangle, ledger.tolerance)?;
            left_supports[endpoint_index] = match left_cut_support {
                Some(support) => support,
                None => interior_support_from_barycentric(
                    left_triangle,
                    left_barycentric[endpoint_index],
                    ledger.tolerance,
                )?,
            };
            right_supports[endpoint_index] = match right_cut_support {
                Some(support) => support,
                None => interior_support_from_barycentric(
                    right_triangle,
                    right_barycentric[endpoint_index],
                    ledger.tolerance,
                )?,
            };
            let left_support = support_record(left_triangle, left_supports[endpoint_index]);
            let right_support = support_record(right_triangle, right_supports[endpoint_index]);
            let key = event_key(
                left_triangle,
                right_triangle,
                left_supports[endpoint_index],
                right_supports[endpoint_index],
            );
            event_ids[endpoint_index] = add_event(
                EventCandidate {
                    key,
                    point,
                    left_support,
                    right_support,
                    left_barycentric: left_barycentric[endpoint_index],
                    right_barycentric: right_barycentric[endpoint_index],
                    construction_error: endpoint_error,
                },
                ledger.tolerance,
                &mut events,
                &mut event_keys,
                &mut shared_event_reuses,
                &mut close_event_tests,
                control,
            )?;
            // Reused keys retain their first canonical point. Every segment
            // participant must reconstruct that point rather than the later
            // candidate that passed the same-root/error consistency guard.
            let canonical = dvec(events[event_ids[endpoint_index] as usize].point);
            left_barycentric[endpoint_index] =
                barycentric(canonical, left_triangle, ledger.tolerance)?;
            right_barycentric[endpoint_index] =
                barycentric(canonical, right_triangle, ledger.tolerance)?;
            if left_cut_support.is_none() {
                interior_support_from_barycentric(
                    left_triangle,
                    left_barycentric[endpoint_index],
                    ledger.tolerance,
                )?;
            }
            if right_cut_support.is_none() {
                interior_support_from_barycentric(
                    right_triangle,
                    right_barycentric[endpoint_index],
                    ledger.tolerance,
                )?;
            }
            event_participants = event_participants
                .checked_add(2)
                .ok_or_else(|| invalid("general Boolean event-participant counter overflow"))?;
            if event_participants > limits.max_event_participants {
                return Err(invalid("general Boolean event-participant limit exceeded"));
            }
        }
        let left_uv0 = match (
            uv_at(left_triangle, left_barycentric[0])?,
            uv_at(left_triangle, left_barycentric[1])?,
        ) {
            (Some(first), Some(second)) => Some([first, second]),
            (None, None) => None,
            _ => {
                return Err(invalid(
                    "general Boolean event has inconsistent left UV provenance",
                ))
            }
        };
        let right_uv0 = match (
            uv_at(right_triangle, right_barycentric[0])?,
            uv_at(right_triangle, right_barycentric[1])?,
        ) {
            (Some(first), Some(second)) => Some([first, second]),
            (None, None) => None,
            _ => {
                return Err(invalid(
                    "general Boolean event has inconsistent right UV provenance",
                ))
            }
        };
        segments.push(GeneralBooleanIntersectionSegment {
            candidate: pair.candidate,
            event_ids,
            left_barycentric,
            right_barycentric,
            left_supports: left_supports.map(|kind| support_record(left_triangle, kind)),
            right_supports: right_supports.map(|kind| support_record(right_triangle, kind)),
            left_uv0,
            right_uv0,
        });
    }
    checkpoint(token, "intersection.publish")?;
    Ok(GeneralBooleanIntersectionLedger {
        source_triangle_digest,
        tolerance: ledger.tolerance,
        transverse_pairs,
        events,
        segments,
        shared_event_reuses,
        event_participants,
        close_event_tests,
        complete: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean_cancellation::{set_test_cancel_after, set_test_cancel_in_stage};

    fn control(limits: GeneralBooleanEventLimits) -> EventControl<'static> {
        EventControl {
            limits,
            token: None,
        }
    }

    fn edge(from: u64, to: u64) -> GeneralBooleanSupportKind {
        GeneralBooleanSupportKind::Edge {
            from: ComponentId(from),
            to: ComponentId(to),
        }
    }

    fn cut(parameter: f64, support: GeneralBooleanSupportKind) -> CutPoint {
        CutPoint {
            point: DVec3::new(parameter, 0.0, 0.0),
            support,
            parameter,
            error: 1.0e-15,
        }
    }

    #[test]
    fn nearby_cut_parameters_never_grant_dual_boundary_support() {
        let left = [cut(0.0, edge(1, 2)), cut(2.0, edge(2, 3))];
        let right = [cut(1.0e-8, edge(4, 5)), cut(3.0, edge(5, 6))];
        let mut work = 0;
        let error = endpoint_from_cuts(
            right[0].parameter,
            &left,
            &right,
            1.0e-6,
            &mut work,
            control(GeneralBooleanEventLimits::default()),
        )
        .unwrap_err();
        assert!(error.to_string().contains("distinct source boundaries"));
    }

    #[test]
    fn equal_rounded_edge_points_are_not_an_exact_same_root_witness() {
        let left = [cut(0.0, edge(1, 2))];
        let right = [cut(0.0, edge(3, 4))];
        let mut work = 0;
        let error = endpoint_from_cuts(
            0.0,
            &left,
            &right,
            1.0e-6,
            &mut work,
            control(GeneralBooleanEventLimits::default()),
        )
        .unwrap_err();
        assert!(error.to_string().contains("exact same-root witness"));
    }

    #[test]
    fn negative_and_over_one_barycentrics_cannot_be_triangle_interior() {
        let triangle = GeneralBooleanTriangle {
            operand: GeneralBooleanOperand::Left,
            source_face_id: ComponentId(4),
            triangle_index: 0,
            corner_ids: [ComponentId(1), ComponentId(2), ComponentId(3)],
            positions: [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            uv0: None,
            material_slot: None,
            bounds: crate::GeneralBooleanAabb {
                min: [0.0, 0.0, 0.0],
                max: [1.0, 1.0, 0.0],
            },
        };
        for barycentric in [
            [-1.0e-10, 0.5, 0.500_000_000_1],
            [1.000_000_000_1, -0.1, 0.099_999_999_9],
            [0.0, 0.5, 0.5],
        ] {
            assert!(interior_support_from_barycentric(&triangle, barycentric, 1.0e-12).is_err());
        }
        assert_eq!(
            interior_support_from_barycentric(&triangle, [0.2, 0.3, 0.5], 1.0e-12).unwrap(),
            GeneralBooleanSupportKind::TriangleInterior,
        );
    }

    fn candidate(point: DVec3, edge_end: u64) -> EventCandidate {
        let left_support = GeneralBooleanSupport {
            operand: GeneralBooleanOperand::Left,
            source_face_id: ComponentId(3),
            triangle_index: 0,
            kind: edge(1, edge_end),
        };
        let right_support = GeneralBooleanSupport {
            operand: GeneralBooleanOperand::Right,
            source_face_id: ComponentId(6),
            triangle_index: 0,
            kind: GeneralBooleanSupportKind::TriangleInterior,
        };
        EventCandidate {
            key: EventKey {
                first: SupportKey::Edge(
                    GeneralBooleanOperand::Left,
                    ComponentId(1),
                    ComponentId(edge_end),
                ),
                second: SupportKey::Triangle(GeneralBooleanOperand::Right, ComponentId(6), 0),
            },
            point,
            left_support,
            right_support,
            left_barycentric: [0.5, 0.5, 0.0],
            right_barycentric: [0.25, 0.25, 0.5],
            construction_error: 1.0e-15,
        }
    }

    #[test]
    fn same_key_reuse_requires_construction_error_consistency() {
        let mut events = Vec::new();
        let mut keys = BTreeMap::new();
        let mut reuses = 0;
        let mut work = 0;
        let limits = GeneralBooleanEventLimits::default();
        assert_eq!(
            add_event(
                candidate(DVec3::ZERO, 2),
                1.0e-6,
                &mut events,
                &mut keys,
                &mut reuses,
                &mut work,
                control(limits)
            )
            .unwrap(),
            0,
        );
        assert_eq!(
            add_event(
                candidate(DVec3::ZERO, 2),
                1.0e-6,
                &mut events,
                &mut keys,
                &mut reuses,
                &mut work,
                control(limits)
            )
            .unwrap(),
            0,
        );
        assert_eq!(events[0].construction_error_interval[0], 0.0);
        assert!(events[0].construction_error_interval[1] >= events[0].construction_error);
        assert_eq!(reuses, 1);
        let error = add_event(
            candidate(DVec3::new(1.0e-10, 0.0, 0.0), 2),
            1.0e-6,
            &mut events,
            &mut keys,
            &mut reuses,
            &mut work,
            control(limits),
        )
        .unwrap_err();
        assert!(error.to_string().contains("key maps to distinct points"));
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].point, [0.0; 3]);
    }

    #[test]
    fn construction_error_interval_is_outward_and_rejects_invalid_witnesses() {
        let mut events = Vec::new();
        let mut keys = BTreeMap::new();
        let mut reuses = 0;
        let mut close = 0;
        add_event(
            candidate(DVec3::ZERO, 2),
            1.0e-6,
            &mut events,
            &mut keys,
            &mut reuses,
            &mut close,
            control(GeneralBooleanEventLimits::default()),
        )
        .unwrap();
        let interval = events[0].construction_error_interval;
        assert_eq!(interval[0], 0.0);
        assert!(interval[1] >= events[0].construction_error);
        assert!(interval[1].is_finite());
        assert!(construction_error_interval(-1.0).is_err());
        assert!(construction_error_interval(f64::NAN).is_err());
        assert!(validate_construction_error_interval([1.0, 0.0]).is_err());
        assert!(validate_construction_error_interval([f64::NAN, 1.0]).is_err());
    }

    #[test]
    fn construction_error_accumulation_is_outward_monotonic_and_checked() {
        let first = construction_error_interval(1.0e-15).unwrap();
        let second = construction_error_interval(2.0e-15).unwrap();
        let accumulated = accumulate_construction_error_interval(first, second, 3.0e-15).unwrap();
        assert_eq!(accumulated[0], 0.0);
        assert!(accumulated[1] > first[1]);
        assert!(accumulated[1] > second[1]);
        assert!(accumulated[1].is_finite());
        assert!(accumulate_construction_error_interval([0.0, f64::MAX], [0.0, 1.0], 0.0,).is_err());
        assert!(accumulate_construction_error_interval([0.0, 1.0], [0.0, 1.0], f64::NAN,).is_err());
        assert!(accumulate_construction_error_interval([0.0, -1.0], [0.0, 1.0], 0.0,).is_err());
    }

    #[test]
    fn same_key_reuse_persists_the_aggregated_interval() {
        let mut events = Vec::new();
        let mut keys = BTreeMap::new();
        let mut reuses = 0;
        let mut close = 0;
        let limits = GeneralBooleanEventLimits::default();
        add_event(
            candidate(DVec3::ZERO, 2),
            1.0e-6,
            &mut events,
            &mut keys,
            &mut reuses,
            &mut close,
            control(limits),
        )
        .unwrap();
        let initial = events[0].construction_error_interval[1];
        add_event(
            candidate(DVec3::new(1.0e-18, 0.0, 0.0), 2),
            1.0e-6,
            &mut events,
            &mut keys,
            &mut reuses,
            &mut close,
            control(limits),
        )
        .unwrap();
        assert_eq!(reuses, 1);
        assert!(events[0].construction_error_interval[1] > initial);
        assert!(events[0].construction_error_interval[1].is_finite());
    }

    #[test]
    fn distinct_keys_at_the_same_point_reject_instead_of_welding() {
        let mut events = Vec::new();
        let mut keys = BTreeMap::new();
        let mut reuses = 0;
        let mut work = 0;
        let limits = GeneralBooleanEventLimits::default();
        add_event(
            candidate(DVec3::ZERO, 2),
            1.0e-6,
            &mut events,
            &mut keys,
            &mut reuses,
            &mut work,
            control(limits),
        )
        .unwrap();
        let error = add_event(
            candidate(DVec3::ZERO, 3),
            1.0e-6,
            &mut events,
            &mut keys,
            &mut reuses,
            &mut work,
            control(limits),
        )
        .unwrap_err();
        assert!(error
            .to_string()
            .contains("distinct general Boolean event keys"));
        assert_eq!(events.len(), 1);
        assert_eq!(reuses, 0);
    }

    #[test]
    fn cancellation_is_observed_inside_cut_and_event_work() {
        let triangle = GeneralBooleanTriangle {
            operand: GeneralBooleanOperand::Left,
            source_face_id: ComponentId(10),
            triangle_index: 0,
            corner_ids: [ComponentId(1), ComponentId(2), ComponentId(3)],
            positions: [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [0.0, 1.0, 0.0]],
            uv0: None,
            material_slot: None,
            bounds: crate::GeneralBooleanAabb {
                min: [-1.0, -1.0, 0.0],
                max: [1.0, 1.0, 0.0],
            },
        };
        let plane = GeneralBooleanTriangle {
            operand: GeneralBooleanOperand::Right,
            source_face_id: ComponentId(20),
            triangle_index: 0,
            corner_ids: [ComponentId(4), ComponentId(5), ComponentId(6)],
            positions: [[0.0, -1.0, -1.0], [0.0, 1.0, -1.0], [0.0, 0.0, 1.0]],
            uv0: None,
            material_slot: None,
            bounds: crate::GeneralBooleanAabb {
                min: [0.0, -1.0, -1.0],
                max: [0.0, 1.0, 1.0],
            },
        };
        let token = AtomicBool::new(false);
        set_test_cancel_in_stage("intersection.cut.edges", 0);
        let mut close = 0;
        let cut_error = cut_points(
            &triangle,
            &plane,
            DVec3::Y,
            DVec3::ZERO,
            1.0e-6,
            &mut close,
            EventControl {
                limits: GeneralBooleanEventLimits::default(),
                token: Some(&token),
            },
        )
        .unwrap_err();
        assert!(cut_error.to_string().contains("intersection.cut.edges"));

        token.store(false, std::sync::atomic::Ordering::Release);
        set_test_cancel_in_stage("intersection.event.proximity", 0);
        let mut events = Vec::new();
        let mut keys = BTreeMap::new();
        let mut reuses = 0;
        let event_error = add_event(
            candidate(DVec3::ZERO, 2),
            1.0e-6,
            &mut events,
            &mut keys,
            &mut reuses,
            &mut close,
            EventControl {
                limits: GeneralBooleanEventLimits::default(),
                token: Some(&token),
            },
        );
        // The proximity stage is reached only after the first event exists.
        assert!(event_error.is_ok());
        let event_error = add_event(
            candidate(DVec3::new(2.0, 0.0, 0.0), 3),
            1.0e-6,
            &mut events,
            &mut keys,
            &mut reuses,
            &mut close,
            EventControl {
                limits: GeneralBooleanEventLimits::default(),
                token: Some(&token),
            },
        )
        .unwrap_err();
        assert!(event_error
            .to_string()
            .contains("intersection.event.proximity"));
        set_test_cancel_after(None);
    }

    fn tetrahedron(offset: f32) -> Mesh {
        let positions = [
            [offset, offset, offset],
            [offset + 2.0, offset, offset],
            [offset, offset + 2.0, offset],
            [offset, offset, offset + 2.0],
        ];
        let faces = [[1, 3, 2], [1, 2, 4], [1, 4, 3], [2, 3, 4]];
        serde_json::from_value(serde_json::json!({
            "name": "intersection cancellation tetrahedron",
            "vertices": positions.into_iter().enumerate()
                .map(|(index, position)| serde_json::json!({"id":index+1,"position":position}))
                .collect::<Vec<_>>(),
            "faces": faces.into_iter().enumerate()
                .map(|(index, vertices)| serde_json::json!({"id":index+5,"vertices":vertices}))
                .collect::<Vec<_>>(),
            "uv0": {}, "corner_normals": {}, "next_component_id": 9
        }))
        .unwrap()
    }

    #[test]
    fn cancellation_at_intersection_stages_leaves_sources_and_allocators_unchanged() {
        let left = tetrahedron(0.0);
        let right = tetrahedron(0.25);
        let before = serde_json::to_vec(&(&left, &right)).unwrap();
        let stages = [
            ("intersection.validate.pairs", 1),
            ("intersection.source_digest", 2),
            ("intersection.pairs", 1),
            ("intersection.cut.signs", 1),
            ("intersection.cut.edges", 1),
            ("intersection.cut.unique", 1),
            ("intersection.endpoint.proximity", 1),
            ("intersection.event.proximity", 0),
            ("intersection.publish", 0),
        ];
        for (stage, count) in stages {
            let token = AtomicBool::new(false);
            set_test_cancel_in_stage(stage, count);
            let error = general_boolean_intersection_ledger_with_cancellation(
                &left,
                &right,
                GeneralBooleanLimits::default(),
                GeneralBooleanEventLimits::default(),
                &token,
            )
            .unwrap_err();
            set_test_cancel_after(None);
            assert!(error.to_string().contains(stage), "{stage}: {error}");
            assert!(token.load(std::sync::atomic::Ordering::Acquire));
            assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);
        }
        let token = AtomicBool::new(false);
        let ordinary = general_boolean_intersection_ledger(
            &left,
            &right,
            GeneralBooleanLimits::default(),
            GeneralBooleanEventLimits::default(),
        )
        .unwrap();
        let cooperative = general_boolean_intersection_ledger_with_cancellation(
            &left,
            &right,
            GeneralBooleanLimits::default(),
            GeneralBooleanEventLimits::default(),
            &token,
        )
        .unwrap();
        assert_eq!(
            serde_json::to_vec(&ordinary).unwrap(),
            serde_json::to_vec(&cooperative).unwrap()
        );
    }
}
