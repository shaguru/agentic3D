//! Disposable f64 G3 result prototype. No Mesh IDs, document edits, or scene API.
//!
//! Fresh source qualification and G2 fragmentation precede classification.
//! Closed triangle topology and shell nesting are checked here; arbitrary
//! geometric output/f32 publication qualification remains explicitly open.

use crate::{
    boolean_cancellation::{checkpoint, json_digest},
    general_boolean_fragment_ledger, general_boolean_ledger, general_boolean_solid_qualification,
    ComponentId, EzeeError, GeneralBooleanEventLimits, GeneralBooleanFragmentLimits,
    GeneralBooleanFragmentVertexKind, GeneralBooleanLimits, GeneralBooleanOperand,
    GeneralBooleanSolidLimits, GeneralBooleanSolidQualification, GeneralBooleanSource, Mesh,
    Result,
};
use glam::DVec3;
use robust::{orient3d, Coord3D};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicBool;

const DIRECTIONS: [[f64; 3]; 16] = [
    [1., 0., 0.],
    [0., 1., 0.],
    [0., 0., 1.],
    [1., 2., 3.],
    [2., 3., 5.],
    [3., 5., 2.],
    [5., 2., 3.],
    [1., -3., 7.],
    [7., 1., -3.],
    [-3., 7., 1.],
    [2., -5., -7.],
    [-7., 2., -5.],
    [-5., -7., 2.],
    [11., 3., -5.],
    [-5., 11., 3.],
    [3., -5., 11.],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GeneralBooleanResultOperation {
    Union,
    Intersection,
    Difference,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanResultLimits {
    pub source: GeneralBooleanLimits,
    pub events: GeneralBooleanEventLimits,
    pub fragments: GeneralBooleanFragmentLimits,
    pub solids: GeneralBooleanSolidLimits,
    pub max_fragment_classifications: usize,
    pub max_sample_triangle_tests: usize,
    pub max_ray_triangle_tests: usize,
    pub max_ray_attempts_per_sample: usize,
    pub max_output_vertices: usize,
    pub max_output_triangles: usize,
    pub max_topology_tests: usize,
    pub max_shell_containment_tests: usize,
    pub max_geometry_bytes: usize,
}

impl Default for GeneralBooleanResultLimits {
    fn default() -> Self {
        Self {
            source: GeneralBooleanLimits::default(),
            events: GeneralBooleanEventLimits::default(),
            fragments: GeneralBooleanFragmentLimits::default(),
            solids: GeneralBooleanSolidLimits::default(),
            max_fragment_classifications: 524_288,
            max_sample_triangle_tests: 4_194_304,
            max_ray_triangle_tests: 4_194_304,
            max_ray_attempts_per_sample: 16,
            max_output_vertices: 524_288,
            max_output_triangles: 524_288,
            max_topology_tests: 4_194_304,
            max_shell_containment_tests: 65_536,
            max_geometry_bytes: 512 * 1024 * 1024,
        }
    }
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum GeneralBooleanResultVertexKind {
    SourceCorner {
        operand: GeneralBooleanOperand,
        id: ComponentId,
    },
    Event(u32),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanResultVertex {
    pub kind: GeneralBooleanResultVertexKind,
    pub point: [f64; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanResultTriangle {
    pub vertices: [u32; 3],
    pub operand: GeneralBooleanOperand,
    pub source_face_id: ComponentId,
    pub source_triangle_index: u32,
    pub triangle_index: u32,
    pub fragment_index: u32,
    pub reversed: bool,
    pub uv0: Option<[[f32; 2]; 3]>,
    pub material_slot: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanFragmentDecision {
    pub operand: GeneralBooleanOperand,
    pub source_face_id: ComponentId,
    pub source_triangle_index: u32,
    pub triangle_index: u32,
    pub fragment_index: u32,
    pub sample: [f64; 3],
    pub barycentric_sample: [f64; 3],
    pub other_inside: bool,
    pub retained: bool,
    pub reversed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanResultShell {
    pub shell_index: u32,
    pub triangle_indices: Vec<u32>,
    pub signed_volume: f64,
    pub volume_error_bound: f64,
    pub containment_depth: usize,
    pub parent_shell: Option<u32>,
    pub outward: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanResult {
    pub operation: GeneralBooleanResultOperation,
    pub source_triangle_digest: String,
    pub fragment_ledger_digest: String,
    pub left_qualification: GeneralBooleanSolidQualification,
    pub right_qualification: GeneralBooleanSolidQualification,
    pub vertices: Vec<GeneralBooleanResultVertex>,
    pub triangles: Vec<GeneralBooleanResultTriangle>,
    pub decisions: Vec<GeneralBooleanFragmentDecision>,
    pub shells: Vec<GeneralBooleanResultShell>,
    pub signed_volume: f64,
    pub volume_error_bound: f64,
    /// Largest conservative distance uncertainty used by fragment sample
    /// classification. This is an engineering witness, not an exact interval.
    pub classification_error_bound: f64,
    /// Conservative represented-coordinate roundoff envelope for result
    /// stitching and topology assembly. It does not enclose predicate error.
    pub stitching_error_bound: f64,
    /// Finite aggregate volume-scale envelope derived from the three bounded
    /// witnesses above. It is diagnostic evidence, not a propagated certificate.
    pub propagated_error_bound: f64,
    /// True means the finite witness aggregation was checked before publication;
    /// `propagated_error_certified` remains a separate output-audit gate.
    pub propagated_error_checked: bool,
    pub sample_triangle_tests: usize,
    pub ray_triangle_tests: usize,
    pub ray_attempts: usize,
    pub topology_tests: usize,
    pub shell_containment_tests: usize,
    /// Weighted output/scratch accounting; not measured allocator or peak RSS.
    pub geometry_bytes: usize,
    pub closed_topology_checked: bool,
    pub shell_containment_checked: bool,
    /// Remains false: no general output surface/f32 publication audit is claimed.
    pub output_geometry_qualified: bool,
    pub complete: bool,
}

/// Diagnostic, operation-aware enclosure for the classification witnesses
/// carried by a disposable Boolean result. The interval is deliberately
/// separate from `propagated_error_certified`: it records checked finite
/// arithmetic and replay identity without claiming that every robust
/// predicate or construction root has been enclosed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GeneralBooleanClassificationIntervalAudit {
    pub version: u32,
    pub operation: GeneralBooleanResultOperation,
    pub operation_multiplier: f64,
    pub decision_count: usize,
    pub coordinate_scale: f64,
    pub classification_error_bound: f64,
    pub interval: [f64; 2],
    pub complete: bool,
    pub certified: bool,
    pub publication_ready: bool,
    pub mutation_ready: bool,
    pub reasons: Vec<String>,
    pub digest: String,
}

const GENERAL_BOOLEAN_CLASSIFICATION_INTERVAL_VERSION: u32 = 1;

#[derive(Serialize)]
struct ClassificationIntervalIdentity<'a> {
    version: u32,
    operation: GeneralBooleanResultOperation,
    operation_multiplier: f64,
    decision_count: usize,
    coordinate_scale: f64,
    classification_error_bound: f64,
    interval: [f64; 2],
    complete: bool,
    certified: bool,
    publication_ready: bool,
    mutation_ready: bool,
    reasons: &'a [String],
}

fn classification_operation_multiplier(operation: GeneralBooleanResultOperation) -> f64 {
    match operation {
        GeneralBooleanResultOperation::Union => 1.0,
        GeneralBooleanResultOperation::Intersection => 1.0,
        // Difference is ordered: the retained left branch and the reversed
        // right branch both contribute classification uncertainty.
        GeneralBooleanResultOperation::Difference => 2.0,
    }
}

fn classification_coordinate_scale(result: &GeneralBooleanResult) -> Result<ErrorInterval> {
    let mut magnitude = 0.0_f64;
    for vertex in &result.vertices {
        if vertex.point.iter().any(|value| !value.is_finite()) {
            return Err(invalid(
                "classification interval vertex witness is not finite",
            ));
        }
        magnitude = magnitude.max(vertex.point.into_iter().map(f64::abs).fold(0.0, f64::max));
    }
    for decision in &result.decisions {
        if decision.sample.iter().any(|value| !value.is_finite())
            || decision
                .barycentric_sample
                .iter()
                .any(|value| !value.is_finite())
        {
            return Err(invalid(
                "classification interval decision witness is not finite",
            ));
        }
        magnitude = magnitude
            .max(
                decision
                    .sample
                    .into_iter()
                    .map(f64::abs)
                    .fold(0.0, f64::max),
            )
            .max(
                decision
                    .barycentric_sample
                    .into_iter()
                    .map(f64::abs)
                    .fold(0.0, f64::max),
            );
    }
    ErrorInterval::point(1.0)?.add(ErrorInterval::point(magnitude)?)
}

impl GeneralBooleanResult {
    /// Build a checked, deterministic classification interval audit.
    ///
    /// This is a diagnostic witness. `certified`, `publication_ready`, and
    /// `mutation_ready` remain false until the independent robust-predicate,
    /// construction, represented-output, and scene lifecycle proofs close.
    pub fn classification_interval_audit(
        &self,
    ) -> Result<GeneralBooleanClassificationIntervalAudit> {
        if !self.classification_error_bound.is_finite() || self.classification_error_bound < 0.0 {
            return Err(invalid(
                "classification interval bound is not finite or non-negative",
            ));
        }
        let scale = classification_coordinate_scale(self)?;
        let decision_count = self.decisions.len();
        let operation_multiplier = classification_operation_multiplier(self.operation);
        let operation_count = decision_count.max(1) as f64;
        if !operation_count.is_finite() {
            return Err(invalid("classification interval decision count overflow"));
        }
        let arithmetic = ErrorInterval::point(2048.0 * f64::EPSILON)?
            .mul(scale)?
            .mul(ErrorInterval::point(operation_multiplier)?)?
            .mul(ErrorInterval::point(operation_count)?)?;
        let interval = ErrorInterval::point(self.classification_error_bound)?.add(arithmetic)?;
        let mut reasons =
            vec!["exact robust predicate and construction enclosure remains open".to_owned()];
        if !self.complete {
            reasons.push("result construction is incomplete".to_owned());
        }
        reasons.sort();
        reasons.dedup();
        let complete = self.complete && interval.lower <= interval.upper;
        let certified = false;
        let publication_ready = false;
        let mutation_ready = false;
        let identity = ClassificationIntervalIdentity {
            version: GENERAL_BOOLEAN_CLASSIFICATION_INTERVAL_VERSION,
            operation: self.operation,
            operation_multiplier,
            decision_count,
            coordinate_scale: scale.upper,
            classification_error_bound: self.classification_error_bound,
            interval: [interval.lower, interval.upper],
            complete,
            certified,
            publication_ready,
            mutation_ready,
            reasons: &reasons,
        };
        let digest = blake3::hash(&serde_json::to_vec(&identity)?)
            .to_hex()
            .to_string();
        Ok(GeneralBooleanClassificationIntervalAudit {
            version: GENERAL_BOOLEAN_CLASSIFICATION_INTERVAL_VERSION,
            operation: self.operation,
            operation_multiplier,
            decision_count,
            coordinate_scale: scale.upper,
            classification_error_bound: self.classification_error_bound,
            interval: [interval.lower, interval.upper],
            complete,
            certified,
            publication_ready,
            mutation_ready,
            reasons,
            digest,
        })
    }
}

struct Work<'a> {
    token: Option<&'a AtomicBool>,
    limits: GeneralBooleanResultLimits,
    classifications: usize,
    samples: usize,
    rays: usize,
    attempts: usize,
    topology: usize,
    containment: usize,
    bytes: usize,
    classification_error_bound: f64,
}

fn invalid(message: impl Into<String>) -> EzeeError {
    EzeeError::InvalidArgument(format!("general Boolean result: {}", message.into()))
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

impl Work<'_> {
    fn new(limits: GeneralBooleanResultLimits) -> Result<Self> {
        if [
            limits.max_fragment_classifications,
            limits.max_sample_triangle_tests,
            limits.max_ray_triangle_tests,
            limits.max_ray_attempts_per_sample,
            limits.max_output_vertices,
            limits.max_output_triangles,
            limits.max_topology_tests,
            limits.max_shell_containment_tests,
            limits.max_geometry_bytes,
        ]
        .contains(&0)
            || limits.max_ray_attempts_per_sample > 16
            || limits.max_output_vertices > u32::MAX as usize
            || limits.max_output_triangles > u32::MAX as usize
        {
            return Err(invalid(
                "limits must be positive and ray attempts at most sixteen",
            ));
        }
        Ok(Self {
            token: None,
            limits,
            classifications: 0,
            samples: 0,
            rays: 0,
            attempts: 0,
            topology: 0,
            containment: 0,
            bytes: 0,
            classification_error_bound: 0.0,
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
    fn topology(&mut self) -> Result<()> {
        if self.topology % 64 == 0 {
            checkpoint(self.token, "result.topology.work")?;
        }
        charge(
            &mut self.topology,
            1,
            self.limits.max_topology_tests,
            "topology-test",
        )
    }
}

fn cancelled(token: Option<&AtomicBool>) -> Result<()> {
    checkpoint(token, "result.publish")
}

fn orientation(a: [f64; 3], b: [f64; 3], c: [f64; 3], d: [f64; 3]) -> Result<f64> {
    let p = |point: [f64; 3]| Coord3D {
        x: point[0],
        y: point[1],
        z: point[2],
    };
    let sign = orient3d(p(a), p(b), p(c), p(d));
    if !sign.is_finite() {
        return Err(invalid("non-finite exact classification predicate"));
    }
    Ok(sign)
}

enum RayHit {
    Miss,
    Cross,
    Retry,
    Boundary,
}

fn ray_hit(origin: [f64; 3], endpoint: [f64; 3], triangle: [[f64; 3]; 3]) -> Result<RayHit> {
    let [a, b, c] = triangle;
    let start = orientation(a, b, c, origin)?;
    let end = orientation(a, b, c, endpoint)?;
    if start != 0. && end != 0. && start.is_sign_positive() == end.is_sign_positive() {
        return Ok(RayHit::Miss);
    }
    if start == 0. && end == 0. {
        return Ok(RayHit::Retry);
    }
    let sides = [
        orientation(origin, endpoint, a, b)?,
        orientation(origin, endpoint, b, c)?,
        orientation(origin, endpoint, c, a)?,
    ];
    if sides.iter().any(|value| *value > 0.) && sides.iter().any(|value| *value < 0.) {
        return Ok(RayHit::Miss);
    }
    if start == 0. {
        return Ok(RayHit::Boundary);
    }
    if end == 0. {
        return Ok(RayHit::Miss);
    }
    if sides.contains(&0.) {
        return Ok(RayHit::Retry);
    }
    Ok(RayHit::Cross)
}

fn segment_distance(point: DVec3, a: DVec3, b: DVec3) -> f64 {
    let edge = b - a;
    let parameter = ((point - a).dot(edge) / edge.length_squared()).clamp(0., 1.);
    (point - a - edge * parameter).length()
}

fn triangle_distance(point: [f64; 3], triangle: [[f64; 3]; 3]) -> Result<f64> {
    let point = DVec3::from_array(point);
    let [a, b, c] = triangle.map(DVec3::from_array);
    let u = b - a;
    let v = c - a;
    let w = point - a;
    let scale = u.length().max(v.length());
    let (us, vs, ws) = (u / scale, v / scale, w / scale);
    let (uu, uv, vv) = (us.dot(us), us.dot(vs), vs.dot(vs));
    let denominator = uu * vv - uv * uv;
    // The result prototype deliberately accepts a narrower conditioning range
    // than source diagnostics. A near-singular Gram solve must not turn a
    // near-plane interior projection into an apparently distant edge query.
    let gram_scale = uu * vv + uv * uv;
    if !denominator.is_finite() || denominator <= 1.0e-8 * gram_scale {
        return Err(invalid("classification triangle is ill-conditioned"));
    }
    let beta = (ws.dot(us) * vv - ws.dot(vs) * uv) / denominator;
    let gamma = (ws.dot(vs) * uu - ws.dot(us) * uv) / denominator;
    let mut distance = segment_distance(point, a, b)
        .min(segment_distance(point, b, c))
        .min(segment_distance(point, c, a));
    let projection_error =
        512.0 * f64::EPSILON * (1.0 + beta.abs() + gamma.abs() + ws.length()) * gram_scale
            / denominator;
    if !projection_error.is_finite() {
        return Err(invalid(
            "classification projection uncertainty is not finite",
        ));
    }
    if beta >= -projection_error
        && gamma >= -projection_error
        && beta + gamma <= 1.0 + 2.0 * projection_error
    {
        distance = distance.min(w.dot(u.cross(v).normalize()).abs());
    }
    if !distance.is_finite() {
        return Err(invalid("classification distance is not finite"));
    }
    let coordinate_magnitude = point
        .abs()
        .max_element()
        .max(a.abs().max_element())
        .max(b.abs().max_element())
        .max(c.abs().max_element());
    let distance_error = 512.0
        * f64::EPSILON
        * (coordinate_magnitude + w.length() * (gram_scale / denominator).sqrt());
    if !distance_error.is_finite() {
        return Err(invalid("classification distance uncertainty is not finite"));
    }
    Ok((distance - distance_error).max(0.0))
}

/// Outward-rounded interval for the represented distance uncertainty used by
/// fragment sample classification. The lower endpoint is useful evidence for
/// enclosure checks; the upper endpoint is the conservative threshold used by
/// the classifier. This remains an engineering witness until predicate and
/// ray-crossing errors are enclosed independently.
fn classification_uncertainty_interval(
    tolerance: f64,
    coordinate_magnitude: f64,
) -> Result<ErrorInterval> {
    if !tolerance.is_finite() || tolerance < 0.0 {
        return Err(invalid(
            "classification tolerance is not finite or non-negative",
        ));
    }
    if !coordinate_magnitude.is_finite() || coordinate_magnitude < 0.0 {
        return Err(invalid(
            "classification coordinate magnitude is not finite or non-negative",
        ));
    }
    ErrorInterval::point(8.0)?
        .mul(ErrorInterval::point(tolerance)?)?
        .add(
            ErrorInterval::point(256.0)?
                .mul(ErrorInterval::point(f64::EPSILON)?)?
                .mul(ErrorInterval::point(coordinate_magnitude)?)?,
        )
}

fn bounds(triangles: &[[[f64; 3]; 3]], token: Option<&AtomicBool>) -> Result<([f64; 3], [f64; 3])> {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for (index, point) in triangles.iter().flatten().enumerate() {
        if index % 64 == 0 {
            checkpoint(token, "result.bounds")?;
        }
        for axis in 0..3 {
            min[axis] = min[axis].min(point[axis]);
            max[axis] = max[axis].max(point[axis]);
        }
    }
    Ok((min, max))
}

fn inside(
    point: [f64; 3],
    triangles: &[[[f64; 3]; 3]],
    tolerance: f64,
    work: &mut Work<'_>,
    token: Option<&AtomicBool>,
) -> Result<bool> {
    if triangles.is_empty() {
        return Err(invalid("classification surface is empty"));
    }
    let (min, max) = bounds(triangles, token)?;
    let diagonal = DVec3::from_array(max).distance(DVec3::from_array(min));
    let magnitude = point
        .into_iter()
        .map(f64::abs)
        .fold(0., f64::max)
        .max(min.into_iter().chain(max).map(f64::abs).fold(0., f64::max));
    let uncertainty_interval = classification_uncertainty_interval(tolerance, magnitude)?;
    let uncertainty = uncertainty_interval.upper;
    work.classification_error_bound = work.classification_error_bound.max(uncertainty);
    // A bounded closed solid is contained in its complete surface AABB. An
    // outward-rounded gap larger than the sample uncertainty therefore proves
    // outside membership without constructing a ray. This also covers samples
    // far from a small opposite solid: a fixed step based only on that solid's
    // diagonal could otherwise end inside its bounds and falsely reject.
    if (0..3).any(|axis| {
        point[axis] < next_down(min[axis] - uncertainty)
            || point[axis] > next_up(max[axis] + uncertainty)
    }) {
        return Ok(false);
    }
    // A represented nonzero plane sign does not authorize a sample within its
    // construction uncertainty of the opposite surface. No voting fallback.
    for (index, triangle) in triangles.iter().enumerate() {
        if index % 64 == 0 {
            checkpoint(token, "result.classify.surface")?;
        }
        charge(
            &mut work.samples,
            1,
            work.limits.max_sample_triangle_tests,
            "sample-triangle-test",
        )?;
        let (triangle_min, triangle_max) = bounds(std::slice::from_ref(triangle), token)?;
        if (0..3).all(|axis| {
            point[axis] >= triangle_min[axis] - uncertainty
                && point[axis] <= triangle_max[axis] + uncertainty
        }) {
            let [a, b, c] = triangle.map(DVec3::from_array);
            let (u, v, w) = (b - a, c - a, DVec3::from_array(point) - a);
            let normal = u.cross(v);
            let length = normal.length();
            let conditioning = u.length() * v.length() / length;
            let plane_error = 64.0
                * f64::EPSILON
                * (conditioning * w.length() + magnitude + a.abs().max_element());
            if !length.is_finite() || length <= 0.0 || !plane_error.is_finite() {
                return Err(invalid(
                    "classification supporting plane is ill-conditioned",
                ));
            }
            // Expanded AABB + supporting-plane proximity is a deliberately
            // conservative necessary near-surface test, independent of the
            // projected nearest-point solve and its simplex decisions.
            if w.dot(normal / length).abs() <= uncertainty + plane_error {
                return Err(invalid(
                    "fragment sample is ambiguously close to the opposite surface",
                ));
            }
        }
        if triangle_distance(point, *triangle)? <= uncertainty {
            return Err(invalid(
                "fragment sample is ambiguously close to the opposite surface",
            ));
        }
    }
    let scale = diagonal.max(1.) * 4.;
    for direction in DIRECTIONS
        .iter()
        .take(work.limits.max_ray_attempts_per_sample)
    {
        work.attempts = work
            .attempts
            .checked_add(1)
            .ok_or_else(|| invalid("ray-attempt overflow"))?;
        let endpoint = std::array::from_fn(|axis| point[axis] + direction[axis] * scale);
        if endpoint.iter().any(|value| !value.is_finite())
            || !(0..3).any(|axis| endpoint[axis] < min[axis] || endpoint[axis] > max[axis])
        {
            return Err(invalid(
                "classification ray endpoint is not outside complete bounds",
            ));
        }
        let mut crossings = 0usize;
        let mut retry = false;
        for (index, triangle) in triangles.iter().enumerate() {
            if index % 64 == 0 {
                checkpoint(token, "result.classify.rays")?;
            }
            charge(
                &mut work.rays,
                1,
                work.limits.max_ray_triangle_tests,
                "ray-triangle-test",
            )?;
            match ray_hit(point, endpoint, *triangle)? {
                RayHit::Miss => {}
                RayHit::Cross => crossings += 1,
                RayHit::Retry => {
                    retry = true;
                    break;
                }
                RayHit::Boundary => {
                    return Err(invalid("fragment sample lies on the opposite boundary"))
                }
            }
        }
        if !retry {
            return Ok(crossings % 2 == 1);
        }
    }
    Err(invalid(
        "fragment classification is ambiguous after bounded ray retries",
    ))
}

fn truth(
    operation: GeneralBooleanResultOperation,
    operand: GeneralBooleanOperand,
    inside: bool,
) -> (bool, bool) {
    match operation {
        GeneralBooleanResultOperation::Union => (!inside, false),
        GeneralBooleanResultOperation::Intersection => (inside, false),
        GeneralBooleanResultOperation::Difference => match operand {
            GeneralBooleanOperand::Left => (!inside, false),
            GeneralBooleanOperand::Right => (inside, inside),
        },
    }
}

struct PendingTriangle {
    keys: [GeneralBooleanResultVertexKind; 3],
    record: GeneralBooleanResultTriangle,
}

fn source_positions(
    source: &GeneralBooleanSource,
    token: Option<&AtomicBool>,
) -> Result<Vec<[[f64; 3]; 3]>> {
    let mut positions = Vec::with_capacity(source.triangles.len());
    for (index, triangle) in source.triangles.iter().enumerate() {
        if index % 64 == 0 {
            checkpoint(token, "result.source_positions")?;
        }
        positions.push(triangle.positions);
    }
    Ok(positions)
}

type ResultEdgeUses = BTreeMap<(u32, u32), Vec<(usize, u32, u32)>>;

fn stitch(
    vertices: &[GeneralBooleanResultVertex],
    triangles: &[GeneralBooleanResultTriangle],
    work: &mut Work<'_>,
    token: Option<&AtomicBool>,
) -> Result<Vec<Vec<usize>>> {
    let mut edges = ResultEdgeUses::new();
    let mut vertex_faces = vec![Vec::new(); vertices.len()];
    let mut unique = BTreeSet::new();
    for (index, triangle) in triangles.iter().enumerate() {
        if index % 64 == 0 {
            checkpoint(token, "result.topology.triangles")?;
        }
        work.topology()?;
        let mut sorted = triangle.vertices;
        sorted.sort();
        if sorted[0] == sorted[1] || sorted[1] == sorted[2] || !unique.insert(sorted) {
            return Err(invalid("duplicate or degenerate stitched triangle"));
        }
        let [a, b, c] = triangle
            .vertices
            .map(|id| DVec3::from_array(vertices[id as usize].point));
        if !(b - a).cross(c - a).is_finite() || (b - a).cross(c - a).length() <= f64::MIN_POSITIVE {
            return Err(invalid("stitched triangle has zero geometric area"));
        }
        for edge in 0..3 {
            let (a, b) = (triangle.vertices[edge], triangle.vertices[(edge + 1) % 3]);
            edges
                .entry((a.min(b), a.max(b)))
                .or_default()
                .push((index, a, b));
            vertex_faces[a as usize].push(index);
        }
    }
    let mut face_neighbors = vec![Vec::new(); triangles.len()];
    let mut vertex_neighbors = vec![BTreeMap::<usize, Vec<usize>>::new(); vertices.len()];
    for (index, ((a, b), uses)) in edges.iter().enumerate() {
        if index % 64 == 0 {
            checkpoint(token, "result.topology.edges")?;
        }
        work.topology()?;
        if uses.len() != 2 || uses[0].1 != uses[1].2 || uses[0].2 != uses[1].1 {
            return Err(invalid(
                "stitched result has an open or inconsistently wound edge",
            ));
        }
        let (left, right) = (uses[0].0, uses[1].0);
        face_neighbors[left].push(right);
        face_neighbors[right].push(left);
        for vertex in [a, b] {
            vertex_neighbors[*vertex as usize]
                .entry(left)
                .or_default()
                .push(right);
            vertex_neighbors[*vertex as usize]
                .entry(right)
                .or_default()
                .push(left);
        }
    }
    for (vertex, faces) in vertex_faces.iter().enumerate() {
        if vertex % 64 == 0 {
            checkpoint(token, "result.topology.fans")?;
        }
        if faces.is_empty() {
            return Err(invalid("stitched result contains an unused vertex"));
        }
        let mut visited = BTreeSet::new();
        let mut pending = vec![faces[0]];
        while let Some(face) = pending.pop() {
            work.topology()?;
            if !visited.insert(face) {
                continue;
            }
            let neighbors = vertex_neighbors[vertex]
                .get(&face)
                .ok_or_else(|| invalid("stitched vertex fan is incomplete"))?;
            if neighbors.len() != 2 {
                return Err(invalid("stitched vertex fan is not a closed cycle"));
            }
            pending.extend(neighbors);
        }
        if visited.len() != faces.len() {
            return Err(invalid("stitched result has disconnected vertex fans"));
        }
    }
    let mut visited = BTreeSet::new();
    let mut shells = Vec::new();
    for start in 0..triangles.len() {
        if start % 64 == 0 {
            checkpoint(token, "result.topology.shells")?;
        }
        if visited.contains(&start) {
            continue;
        }
        let mut shell = Vec::new();
        let mut pending = vec![start];
        while let Some(face) = pending.pop() {
            work.topology()?;
            if !visited.insert(face) {
                continue;
            }
            shell.push(face);
            pending.extend(&face_neighbors[face]);
        }
        crate::boolean_general::cancellable_sort_by(
            &mut shell,
            usize::cmp,
            token,
            "result.topology.sort",
        )?;
        shells.push(shell);
    }
    Ok(shells)
}

// Same represented-geometry measurement policy as source-solid qualification:
// TwoDiff translation residuals plus all six absolute determinant products.
// This measures output coordinates; it is not an ideal-CSG error certificate.
fn measured_volume(triangles: &[[[f64; 3]; 3]], token: Option<&AtomicBool>) -> Result<(f64, f64)> {
    let origin = triangles[0][0];
    let difference = |a: f64, b: f64| {
        let value = a - b;
        let b_virtual = a - value;
        let a_virtual = value + b_virtual;
        (value, (a - a_virtual) + (b_virtual - b))
    };
    let mut determinant_sum = 0.0;
    let mut absolute_sum = 0.0;
    let mut input_error_sum = 0.0;
    for (index, triangle) in triangles.iter().enumerate() {
        if index % 64 == 0 {
            checkpoint(token, "result.volume")?;
        }
        let mut values = [[0.0; 3]; 3];
        let mut errors = [[0.0; 3]; 3];
        for corner in 0..3 {
            for (axis, origin_value) in origin.iter().enumerate() {
                let (value, error) = difference(triangle[corner][axis], *origin_value);
                values[corner][axis] = value;
                errors[corner][axis] = error.abs();
            }
        }
        for (axes, sign) in [
            ([0, 1, 2], 1.0),
            ([1, 2, 0], 1.0),
            ([2, 0, 1], 1.0),
            ([2, 1, 0], -1.0),
            ([1, 0, 2], -1.0),
            ([0, 2, 1], -1.0),
        ] {
            let [x, y, z] = std::array::from_fn(|corner| values[corner][axes[corner]]);
            let [ex, ey, ez] = std::array::from_fn(|corner| errors[corner][axes[corner]]);
            let product = x * y * z;
            determinant_sum += sign * product;
            absolute_sum += product.abs();
            input_error_sum += ex * (y.abs() + ey) * (z.abs() + ez)
                + x.abs() * ey * (z.abs() + ez)
                + x.abs() * y.abs() * ez;
        }
    }
    let operations = triangles.len() as f64 * 6.0 + 128.0;
    let error = (input_error_sum + operations * f64::EPSILON * absolute_sum) * 4.0;
    Ok((determinant_sum / 6.0, error / 6.0))
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ErrorInterval {
    lower: f64,
    upper: f64,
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

fn next_down(value: f64) -> f64 {
    if value.is_nan() || value == f64::NEG_INFINITY {
        return value;
    }
    if value == 0.0 {
        return -f64::from_bits(1);
    }
    let bits = value.to_bits();
    if value > 0.0 {
        f64::from_bits(bits - 1)
    } else {
        f64::from_bits(bits + 1)
    }
}

impl ErrorInterval {
    fn point(value: f64) -> Result<Self> {
        if !value.is_finite() || value < 0.0 {
            return Err(invalid("error interval endpoint is not finite"));
        }
        Ok(Self {
            lower: value,
            upper: value,
        })
    }

    fn checked(self) -> Result<Self> {
        if !self.lower.is_finite()
            || !self.upper.is_finite()
            || self.lower < 0.0
            || self.lower > self.upper
        {
            return Err(invalid("error interval is not finite or ordered"));
        }
        Ok(self)
    }

    fn add(self, other: Self) -> Result<Self> {
        self.checked()?;
        other.checked()?;
        let lower = (self.lower + other.lower).max(0.0);
        let upper = self.upper + other.upper;
        if !lower.is_finite() || !upper.is_finite() {
            return Err(invalid("error interval addition overflow"));
        }
        let rounded_upper = next_up(upper);
        if !rounded_upper.is_finite() {
            return Err(invalid("error interval addition overflow"));
        }
        Self {
            lower: next_down(lower).max(0.0),
            upper: rounded_upper,
        }
        .checked()
    }

    fn mul(self, other: Self) -> Result<Self> {
        self.checked()?;
        other.checked()?;
        let lower = self.lower * other.lower;
        let upper = self.upper * other.upper;
        if !lower.is_finite() || !upper.is_finite() {
            return Err(invalid("error interval multiplication overflow"));
        }
        let rounded_upper = next_up(upper);
        if !rounded_upper.is_finite() {
            return Err(invalid("error interval multiplication overflow"));
        }
        Self {
            lower: next_down(lower).max(0.0),
            upper: rounded_upper,
        }
        .checked()
    }
}

/// Enclose the shell-volume accumulation used by the final result ambiguity
/// gate. The previous scalar sum could round downward before the aggregate
/// coordinate allowance was added. Keeping the shell measurement and the
/// magnitude-scaled arithmetic allowance in the same outward-rounded interval
/// makes the bound monotonic under every finite input while retaining the
/// existing diagnostic-only publication policy.
fn shell_volume_error_bound(
    shells: &[GeneralBooleanResultShell],
    token: Option<&AtomicBool>,
) -> Result<f64> {
    let mut measured = ErrorInterval::point(0.0)?;
    let mut absolute_volume = ErrorInterval::point(0.0)?;
    for (index, shell) in shells.iter().enumerate() {
        if index % 64 == 0 {
            checkpoint(token, "result.volume_error_intervals")?;
        }
        if !shell.signed_volume.is_finite() {
            return Err(invalid("shell volume witness is not finite"));
        }
        if !shell.volume_error_bound.is_finite() || shell.volume_error_bound < 0.0 {
            return Err(invalid(
                "shell volume error witness is not finite or non-negative",
            ));
        }
        measured = measured.add(ErrorInterval::point(shell.volume_error_bound)?)?;
        absolute_volume = absolute_volume.add(ErrorInterval::point(shell.signed_volume.abs())?)?;
    }
    let shell_count = ErrorInterval::point(shells.len() as f64)?;
    let arithmetic_allowance = shell_count
        .mul(ErrorInterval::point(f64::EPSILON)?)?
        .mul(absolute_volume)?;
    measured
        .add(arithmetic_allowance)
        .map(|interval| interval.upper)
}

/// Aggregate finite, represented-coordinate witnesses for the result phase.
/// Classification uncertainty is a distance; stitching uncertainty is a
/// distance envelope for the arithmetic/topology assembly. The final bound
/// converts both to a conservative volume-scale allowance using outward
/// rounded non-negative intervals. This deliberately does not claim that
/// robust predicate or exact construction error has been enclosed.
fn propagated_error_intervals(
    vertices: &[GeneralBooleanResultVertex],
    triangles: &[GeneralBooleanResultTriangle],
    decisions: usize,
    volume_error_bound: f64,
    classification_error_bound: f64,
    token: Option<&AtomicBool>,
) -> Result<(ErrorInterval, ErrorInterval)> {
    let mut coordinate_magnitude = 0.0_f64;
    for (index, vertex) in vertices.iter().enumerate() {
        if index % 64 == 0 {
            checkpoint(token, "result.error_witness.vertices")?;
        }
        if !vertex.point.iter().all(|value| value.is_finite()) {
            return Err(invalid("result error witness found a non-finite vertex"));
        }
        coordinate_magnitude =
            coordinate_magnitude.max(vertex.point.into_iter().map(f64::abs).fold(0.0, f64::max));
    }
    for (index, triangle) in triangles.iter().enumerate() {
        if index % 64 == 0 {
            checkpoint(token, "result.error_witness.triangles")?;
        }
        if triangle
            .vertices
            .iter()
            .any(|vertex| *vertex as usize >= vertices.len())
        {
            return Err(invalid(
                "result error witness found an invalid triangle index",
            ));
        }
    }
    if !volume_error_bound.is_finite()
        || !classification_error_bound.is_finite()
        || classification_error_bound < 0.0
    {
        return Err(invalid("result error witness is not finite"));
    }
    let operations = triangles
        .len()
        .checked_mul(64)
        .and_then(|value| value.checked_add(1))
        .map(|value| value as f64)
        .ok_or_else(|| invalid("result error witness operation count overflow"))?;
    let coordinate_scale =
        ErrorInterval::point(1.0)?.add(ErrorInterval::point(coordinate_magnitude)?)?;
    let stitching = ErrorInterval::point(operations)?
        .mul(ErrorInterval::point(64.0)?)?
        .mul(ErrorInterval::point(f64::EPSILON)?)?
        .mul(coordinate_scale)?;
    let predicate = predicate_error_interval(vertices, triangles, operations, token)?;
    let scale_squared = coordinate_scale.mul(coordinate_scale)?;
    // The robust predicate path is exact for its returned sign, but the
    // construction/classification pipeline still carries a finite scale
    // envelope for the coordinates and operation count that feed those
    // predicates. Keep this witness separate from the stitching interval so
    // downstream audits can see that the aggregate includes all three
    // diagnostic components without treating it as a publication certificate.
    let uncertainty = ErrorInterval::point(classification_error_bound)?
        .add(stitching)?
        .add(predicate)?;
    let propagated = ErrorInterval::point(volume_error_bound)?.add(
        ErrorInterval::point(64.0)?
            .mul(uncertainty)?
            .mul(scale_squared)?
            .mul(ErrorInterval::point(decisions.max(1) as f64)?)?,
    )?;
    Ok((stitching, propagated))
}

/// Bound the finite coordinate scale that feeds robust orientation/ray
/// predicates during result classification. This is deliberately an
/// engineering witness: it does not claim that every predicate branch or
/// construction root has been enclosed. The interval is nevertheless checked
/// for finite inputs, ordered arithmetic, and overflow before it can affect the
/// aggregate propagated bound.
fn predicate_error_interval(
    vertices: &[GeneralBooleanResultVertex],
    triangles: &[GeneralBooleanResultTriangle],
    operations: f64,
    token: Option<&AtomicBool>,
) -> Result<ErrorInterval> {
    if !operations.is_finite() || operations < 1.0 {
        return Err(invalid("predicate error operation scale is not finite"));
    }
    let mut coordinate_magnitude = 0.0_f64;
    for (index, vertex) in vertices.iter().enumerate() {
        if index % 64 == 0 {
            checkpoint(token, "result.error_witness.predicate_vertices")?;
        }
        if vertex.point.iter().any(|value| !value.is_finite()) {
            return Err(invalid("predicate error witness found a non-finite vertex"));
        }
        coordinate_magnitude =
            coordinate_magnitude.max(vertex.point.into_iter().map(f64::abs).fold(0.0, f64::max));
    }
    for (index, triangle) in triangles.iter().enumerate() {
        if index % 64 == 0 {
            checkpoint(token, "result.error_witness.predicate_triangles")?;
        }
        if triangle
            .vertices
            .iter()
            .any(|vertex| *vertex as usize >= vertices.len())
        {
            return Err(invalid(
                "predicate error witness found an invalid triangle index",
            ));
        }
    }
    let scale = ErrorInterval::point(1.0)?.add(ErrorInterval::point(coordinate_magnitude)?)?;
    let scale_squared = scale.mul(scale)?;
    let scale_cubed = scale_squared.mul(scale)?;
    ErrorInterval::point(2048.0 * f64::EPSILON)?
        .mul(scale_cubed)?
        .mul(ErrorInterval::point(operations)?)
}

fn propagated_error_witness(
    vertices: &[GeneralBooleanResultVertex],
    triangles: &[GeneralBooleanResultTriangle],
    decisions: usize,
    volume_error_bound: f64,
    classification_error_bound: f64,
    token: Option<&AtomicBool>,
) -> Result<(f64, f64)> {
    let (stitching, propagated) = propagated_error_intervals(
        vertices,
        triangles,
        decisions,
        volume_error_bound,
        classification_error_bound,
        token,
    )?;
    Ok((stitching.upper, propagated.upper))
}

fn shell_inventory(
    vertices: &[GeneralBooleanResultVertex],
    triangles: &[GeneralBooleanResultTriangle],
    components: &[Vec<usize>],
    tolerance: f64,
    work: &mut Work<'_>,
    token: Option<&AtomicBool>,
) -> Result<Vec<GeneralBooleanResultShell>> {
    let shell_pair_count = components
        .len()
        .checked_mul(components.len().saturating_sub(1))
        .ok_or_else(|| invalid("shell containment-test counter overflow"))?;
    if shell_pair_count > work.limits.max_shell_containment_tests {
        return Err(invalid(format!(
            "shell-containment-test limit exceeded: {}",
            work.limits.max_shell_containment_tests
        )));
    }
    let matrix_entries = components
        .len()
        .checked_mul(components.len())
        .ok_or_else(|| invalid("shell containment-matrix overflow"))?;
    work.bytes(matrix_entries, 8)?;
    let mut positions = Vec::with_capacity(components.len());
    for component in components {
        checkpoint(token, "result.shell_positions")?;
        let mut points = Vec::with_capacity(component.len());
        for (index, triangle) in component.iter().enumerate() {
            if index % 64 == 0 {
                checkpoint(token, "result.shell_positions")?;
            }
            points.push(
                triangles[*triangle]
                    .vertices
                    .map(|id| vertices[id as usize].point),
            );
        }
        positions.push(points);
    }
    let mut contained = vec![vec![false; components.len()]; components.len()];
    for first in 0..components.len() {
        if first % 16 == 0 {
            checkpoint(token, "result.containment")?;
        }
        for second in 0..components.len() {
            if second % 64 == 0 {
                checkpoint(token, "result.containment")?;
            }
            if first != second {
                charge(
                    &mut work.containment,
                    1,
                    work.limits.max_shell_containment_tests,
                    "shell-containment-test",
                )?;
                contained[first][second] = inside(
                    positions[first][0][0],
                    &positions[second],
                    tolerance,
                    work,
                    token,
                )?;
            }
        }
    }
    let mut depths = Vec::with_capacity(contained.len());
    for containers in &contained {
        let mut depth = 0;
        for (index, inside) in containers.iter().enumerate() {
            if index % 64 == 0 {
                checkpoint(token, "result.shell_depths")?;
            }
            depth += usize::from(*inside);
        }
        depths.push(depth);
    }
    let mut parents = Vec::with_capacity(contained.len());
    for containers in &contained {
        let mut parent = None;
        for (index, inside) in containers.iter().enumerate() {
            if index % 64 == 0 {
                checkpoint(token, "result.shell_parents")?;
            }
            // Iterator::max_by_key selects the last equally deep container.
            if *inside && parent.is_none_or(|previous| depths[index] >= depths[previous]) {
                parent = Some(index);
            }
        }
        parents.push(parent);
    }
    let mut output = Vec::new();
    for (index, component) in components.iter().enumerate() {
        if index % 16 == 0 {
            checkpoint(token, "result.shells")?;
        }
        let mut ancestors = BTreeSet::new();
        let mut parent = parents[index];
        while let Some(next) = parent {
            checkpoint(token, "result.shell_ancestors")?;
            if next == index || !ancestors.insert(next) || ancestors.len() > depths[index] {
                return Err(invalid("result shell containment is cyclic"));
            }
            parent = parents[next];
        }
        let mut strict_tree = ancestors.len() == depths[index];
        if strict_tree {
            for other in 0..components.len() {
                if other % 64 == 0 {
                    checkpoint(token, "result.shell_tree")?;
                }
                if contained[index][other] != ancestors.contains(&other) {
                    strict_tree = false;
                    break;
                }
            }
        }
        if !strict_tree {
            return Err(invalid("result shell containment is not a strict tree"));
        }
        let (volume, error) = measured_volume(&positions[index], token)?;
        let (min, max) = bounds(&positions[index], token)?;
        let diagonal = DVec3::from_array(max).distance(DVec3::from_array(min));
        if !volume.is_finite()
            || !error.is_finite()
            || volume.abs() <= 8. * error.max(diagonal.powi(3) * 1.0e-12)
        {
            return Err(invalid("result shell volume is ambiguous"));
        }
        let outward = volume > 0.;
        if outward != (depths[index] % 2 == 0) {
            return Err(invalid("result shell winding disagrees with containment"));
        }
        let mut triangle_indices = Vec::with_capacity(component.len());
        for (offset, triangle) in component.iter().enumerate() {
            if offset % 64 == 0 {
                checkpoint(token, "result.shell_indices")?;
            }
            triangle_indices.push(*triangle as u32);
        }
        output.push(GeneralBooleanResultShell {
            shell_index: index as u32,
            triangle_indices,
            signed_volume: volume,
            volume_error_bound: error,
            containment_depth: depths[index],
            parent_shell: parents[index].map(|index| index as u32),
            outward,
        });
    }
    Ok(output)
}

/// Build a disposable prototype from fresh immutable source meshes.
pub fn general_boolean_result(
    left: &Mesh,
    right: &Mesh,
    operation: GeneralBooleanResultOperation,
    limits: GeneralBooleanResultLimits,
) -> Result<GeneralBooleanResult> {
    build(left, right, operation, limits, None)
}

/// Cooperatively cancel source qualification, events/fragments, classification,
/// stitching, shell checks, and digest writes with one shared token. This
/// guarantees checked work boundaries, not a wall-clock cancellation deadline.
pub fn general_boolean_result_with_cancellation(
    left: &Mesh,
    right: &Mesh,
    operation: GeneralBooleanResultOperation,
    limits: GeneralBooleanResultLimits,
    token: &AtomicBool,
) -> Result<GeneralBooleanResult> {
    build(left, right, operation, limits, Some(token))
}

fn build(
    left: &Mesh,
    right: &Mesh,
    operation: GeneralBooleanResultOperation,
    limits: GeneralBooleanResultLimits,
    token: Option<&AtomicBool>,
) -> Result<GeneralBooleanResult> {
    cancelled(token)?;
    let mut work = Work::new(limits)?;
    work.token = token;
    let left_qualification = if let Some(token) = token {
        crate::general_boolean_solid_qualification_with_cancellation(
            left,
            GeneralBooleanOperand::Left,
            limits.solids,
            token,
        )?
    } else {
        general_boolean_solid_qualification(left, GeneralBooleanOperand::Left, limits.solids)?
    };
    cancelled(token)?;
    let right_qualification = if let Some(token) = token {
        crate::general_boolean_solid_qualification_with_cancellation(
            right,
            GeneralBooleanOperand::Right,
            limits.solids,
            token,
        )?
    } else {
        general_boolean_solid_qualification(right, GeneralBooleanOperand::Right, limits.solids)?
    };
    cancelled(token)?;
    let source = if let Some(token) = token {
        crate::general_boolean_ledger_with_cancellation(left, right, limits.source, token)?
    } else {
        general_boolean_ledger(left, right, limits.source)?
    };
    let fragments = if let Some(token) = token {
        crate::general_boolean_fragment_ledger_with_cancellation(
            left,
            right,
            limits.source,
            limits.events,
            limits.fragments,
            token,
        )?
    } else {
        general_boolean_fragment_ledger(
            left,
            right,
            limits.source,
            limits.events,
            limits.fragments,
        )?
    };
    cancelled(token)?;
    work.bytes(
        source
            .left
            .triangles
            .len()
            .checked_add(source.right.triangles.len())
            .ok_or_else(|| invalid("source count overflow"))?,
        8192,
    )?;
    work.bytes(fragments.vertex_count, 2048)?;
    work.bytes(fragments.fragment_count, 2048)?;
    let left_digest = json_digest(&source.left.triangles, token, "result.digest.left")?;
    let right_digest = json_digest(&source.right.triangles, token, "result.digest.right")?;
    let source_digest = json_digest(
        &(&source.left.triangles, &source.right.triangles),
        token,
        "result.digest.source",
    )?;
    if left_digest != left_qualification.source_audit.triangle_records_digest
        || right_digest != right_qualification.source_audit.triangle_records_digest
        || source_digest != fragments.source_triangle_digest
    {
        return Err(invalid(
            "fresh qualification/source/fragment identities disagree",
        ));
    }
    let fragment_ledger_digest = json_digest(&fragments, token, "result.digest.fragments")?;
    let left_positions = source_positions(&source.left, token)?;
    let right_positions = source_positions(&source.right, token)?;
    let mut decisions = Vec::new();
    let mut pending = Vec::new();
    let mut points = BTreeMap::new();
    for (patch_index, patch) in fragments.triangles.iter().enumerate() {
        if patch_index % 64 == 0 {
            checkpoint(token, "result.classify.fragments")?;
        }
        let own = if patch.operand == GeneralBooleanOperand::Left {
            &source.left
        } else {
            &source.right
        };
        let other = if patch.operand == GeneralBooleanOperand::Left {
            &right_positions
        } else {
            &left_positions
        };
        let original = &own.triangles[patch.source_triangle_index as usize];
        for (fragment_index, fragment) in patch.fragments.iter().enumerate() {
            if fragment_index % 64 == 0 {
                checkpoint(token, "result.classify.fragments")?;
            }
            charge(
                &mut work.classifications,
                1,
                limits.max_fragment_classifications,
                "fragment-classification",
            )?;
            let local = fragment
                .vertices
                .map(|index| &patch.vertices[index as usize]);
            let barycentric_sample = std::array::from_fn(|corner| {
                local
                    .iter()
                    .map(|vertex| vertex.barycentric[corner] / 3.)
                    .sum::<f64>()
            });
            if barycentric_sample
                .iter()
                .any(|value| !value.is_finite() || *value < 0. || *value > 1.)
            {
                return Err(invalid("fragment sample barycentrics are invalid"));
            }
            let sample = original
                .positions
                .into_iter()
                .zip(barycentric_sample)
                .map(|(point, weight)| DVec3::from_array(point) * weight)
                .sum::<DVec3>()
                .to_array();
            let other_inside = inside(sample, other, fragments.tolerance, &mut work, token)?;
            let (retained, reversed) = truth(operation, patch.operand, other_inside);
            let fragment_index =
                u32::try_from(fragment_index).map_err(|_| invalid("fragment index overflow"))?;
            decisions.push(GeneralBooleanFragmentDecision {
                operand: patch.operand,
                source_face_id: patch.source_face_id,
                source_triangle_index: patch.source_triangle_index,
                triangle_index: patch.triangle_index,
                fragment_index,
                sample,
                barycentric_sample,
                other_inside,
                retained,
                reversed,
            });
            if !retained {
                continue;
            }
            if pending.len() >= limits.max_output_triangles {
                return Err(invalid("output-triangle limit exceeded"));
            }
            work.bytes(1, 4096)?;
            let mut keys = local.map(|vertex| match vertex.kind {
                GeneralBooleanFragmentVertexKind::SourceCorner(id) => {
                    GeneralBooleanResultVertexKind::SourceCorner {
                        operand: patch.operand,
                        id,
                    }
                }
                GeneralBooleanFragmentVertexKind::Event(id) => {
                    GeneralBooleanResultVertexKind::Event(id)
                }
            });
            for (key, vertex) in keys.into_iter().zip(local) {
                if let Some(previous) = points.get(&key) {
                    if *previous != vertex.point {
                        return Err(invalid(
                            "symbolic output vertex maps to distinct canonical points",
                        ));
                    }
                } else {
                    if points.len() >= limits.max_output_vertices {
                        return Err(invalid("output-vertex limit exceeded"));
                    }
                    work.bytes(1, 2048)?;
                    points.insert(key, vertex.point);
                }
            }
            let mut uv0 = if local.iter().all(|vertex| vertex.uv0.is_some()) {
                Some(local.map(|vertex| vertex.uv0.unwrap_or([0.; 2])))
            } else {
                None
            };
            if reversed {
                keys.swap(1, 2);
                if let Some(uv) = &mut uv0 {
                    uv.swap(1, 2);
                }
            }
            pending.push(PendingTriangle {
                keys,
                record: GeneralBooleanResultTriangle {
                    vertices: [0; 3],
                    operand: patch.operand,
                    source_face_id: patch.source_face_id,
                    source_triangle_index: patch.source_triangle_index,
                    triangle_index: patch.triangle_index,
                    fragment_index,
                    reversed,
                    uv0,
                    material_slot: patch.material_slot,
                },
            });
        }
    }
    cancelled(token)?;
    if pending.is_empty() {
        return Err(invalid(
            "empty result is unsupported by the first result constructor",
        ));
    }
    let mut vertices = Vec::with_capacity(points.len());
    for (index, (kind, point)) in points.iter().enumerate() {
        if index % 64 == 0 {
            checkpoint(token, "result.stitch.vertices")?;
        }
        vertices.push(GeneralBooleanResultVertex {
            kind: *kind,
            point: *point,
        });
    }
    let mut indexes = BTreeMap::new();
    for (index, vertex) in vertices.iter().enumerate() {
        if index % 64 == 0 {
            checkpoint(token, "result.stitch.indexes")?;
        }
        indexes.insert(vertex.kind, index as u32);
    }
    let mut triangles = Vec::with_capacity(pending.len());
    for (index, mut pending) in pending.into_iter().enumerate() {
        if index % 64 == 0 {
            checkpoint(token, "result.stitch.triangles")?;
        }
        pending.record.vertices = pending.keys.map(|key| indexes[&key]);
        triangles.push(pending.record);
    }
    let components = stitch(&vertices, &triangles, &mut work, token)?;
    cancelled(token)?;
    let shells = shell_inventory(
        &vertices,
        &triangles,
        &components,
        fragments.tolerance,
        &mut work,
        token,
    )?;
    let mut signed_volume = 0.0;
    for (index, shell) in shells.iter().enumerate() {
        if index % 64 == 0 {
            checkpoint(token, "result.volume_total")?;
        }
        signed_volume += shell.signed_volume;
    }
    let volume_error_bound = shell_volume_error_bound(&shells, token)?;
    if !signed_volume.is_finite() || signed_volume <= 8. * volume_error_bound {
        return Err(invalid("occupied result volume is ambiguous"));
    }
    let (stitching_error_bound, propagated_error_bound) = propagated_error_witness(
        &vertices,
        &triangles,
        decisions.len(),
        volume_error_bound,
        work.classification_error_bound,
        token,
    )?;
    checkpoint(token, "result.final_publish")?;
    Ok(GeneralBooleanResult {
        operation,
        source_triangle_digest: source_digest,
        fragment_ledger_digest,
        left_qualification,
        right_qualification,
        vertices,
        triangles,
        decisions,
        shells,
        signed_volume,
        volume_error_bound,
        classification_error_bound: work.classification_error_bound,
        stitching_error_bound,
        propagated_error_bound,
        propagated_error_checked: true,
        sample_triangle_tests: work.samples,
        ray_triangle_tests: work.rays,
        ray_attempts: work.attempts,
        topology_tests: work.topology,
        shell_containment_tests: work.containment,
        geometry_bytes: work.bytes,
        closed_topology_checked: true,
        shell_containment_checked: true,
        output_geometry_qualified: false,
        complete: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean_cancellation::{set_test_cancel_after, set_test_cancel_in_stage};

    fn tetrahedron(side: f32, offset: f32) -> Mesh {
        let positions = [
            [offset; 3],
            [side + offset, offset, offset],
            [offset, side + offset, offset],
            [offset, offset, side + offset],
        ];
        let faces = [[1, 3, 2], [1, 2, 4], [1, 4, 3], [2, 3, 4]];
        serde_json::from_value(serde_json::json!({
            "name": "result cancellation",
            "vertices": positions.iter().enumerate().map(|(i, p)|
                serde_json::json!({"id": i + 1, "position": p})).collect::<Vec<_>>(),
            "faces": faces.iter().enumerate().map(|(i, v)|
                serde_json::json!({"id": i + 5, "vertices": v})).collect::<Vec<_>>(),
            "next_component_id": 9
        }))
        .unwrap()
    }

    #[test]
    fn cancellation_reaches_upstream_classification_topology_shells_and_final_publication() {
        let left = tetrahedron(6.0, 0.0);
        let right = tetrahedron(1.0, 1.0);
        let before = serde_json::to_vec(&(&left, &right)).unwrap();
        let limits = GeneralBooleanResultLimits::default();
        let complete = general_boolean_result(
            &left,
            &right,
            GeneralBooleanResultOperation::Difference,
            limits,
        )
        .unwrap();
        assert_eq!(complete.shells.len(), 2);
        assert!(complete
            .shells
            .iter()
            .any(|shell| shell.containment_depth == 1));
        for stage in [
            "source.extract.vertices",
            "solid.shell.edges",
            "intersection.pairs",
            "fragments.triangles.item",
            "result.digest.left",
            "result.digest.right",
            "result.digest.source",
            "result.digest.fragments",
            "result.source_positions",
            "result.classify.fragments",
            "result.classify.surface",
            "result.classify.rays",
            "result.stitch.vertices",
            "result.stitch.indexes",
            "result.stitch.triangles",
            "result.topology.triangles",
            "result.topology.edges",
            "result.topology.fans",
            "result.topology.work",
            "result.topology.shells",
            "result.topology.sort",
            "result.shell_positions",
            "result.containment",
            "result.shell_depths",
            "result.shell_parents",
            "result.shell_ancestors",
            "result.shell_tree",
            "result.shell_indices",
            "result.volume",
            "result.volume_total",
            "result.final_publish",
        ] {
            let token = AtomicBool::new(false);
            let passes = if stage.starts_with("result.digest.") {
                2
            } else if matches!(
                stage,
                "result.topology.work"
                    | "result.classify.fragments"
                    | "result.classify.surface"
                    | "result.classify.rays"
                    | "result.shell_positions"
                    | "result.shell_depths"
                    | "result.shell_parents"
                    | "result.shell_indices"
                    | "result.volume"
            ) {
                1
            } else {
                0
            };
            set_test_cancel_in_stage(stage, passes);
            let result = general_boolean_result_with_cancellation(
                &left,
                &right,
                GeneralBooleanResultOperation::Difference,
                limits,
                &token,
            );
            set_test_cancel_after(None);
            let error = result.expect_err(stage);
            assert!(
                matches!(error, EzeeError::InvalidArgument(_)),
                "{stage}: {error}"
            );
            assert!(error.to_string().contains(stage), "{stage}: {error}");
            assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);
        }
        let retry = general_boolean_result_with_cancellation(
            &left,
            &right,
            GeneralBooleanResultOperation::Difference,
            limits,
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(
            serde_json::to_vec(&complete).unwrap(),
            serde_json::to_vec(&retry).unwrap()
        );
    }

    #[test]
    fn sliver_projection_cannot_authorize_near_surface_classification() {
        let triangle = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0e-6, 0.0]];
        let sample = [0.5, 2.5e-7, 1.0e-12];
        let mut work = Work::new(GeneralBooleanResultLimits::default()).unwrap();
        let error = inside(sample, &[triangle], 1.0e-9, &mut work, None).unwrap_err();
        assert!(error.to_string().contains("ambiguously close"));
        assert_eq!(work.rays, 0);
    }

    #[test]
    fn represented_nonzero_plane_sign_does_not_override_sample_uncertainty() {
        let triangle = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let sample = [0.25, 0.25, 1.0e-12];
        assert_ne!(
            orientation(triangle[0], triangle[1], triangle[2], sample).unwrap(),
            0.0
        );
        let mut work = Work::new(GeneralBooleanResultLimits::default()).unwrap();
        let error = inside(sample, &[triangle], 1.0e-9, &mut work, None).unwrap_err();
        assert!(error.to_string().contains("ambiguously close"));
        assert_eq!(work.rays, 0);
    }

    #[test]
    fn classification_uncertainty_interval_is_outward_and_rejects_invalid_inputs() {
        let interval = classification_uncertainty_interval(1.0e-9, 3.0).unwrap();
        let scalar = 8.0 * 1.0e-9 + 256.0 * f64::EPSILON * 3.0;
        assert!(interval.lower <= scalar);
        assert!(interval.upper >= scalar);
        assert!(interval.lower.is_finite());
        assert!(interval.upper.is_finite());
        assert!(interval.lower >= 0.0);
        assert!(interval.lower <= interval.upper);

        assert!(classification_uncertainty_interval(-1.0, 0.0).is_err());
        assert!(classification_uncertainty_interval(f64::NAN, 0.0).is_err());
        assert!(classification_uncertainty_interval(0.0, f64::NAN).is_err());
        assert!(classification_uncertainty_interval(f64::MAX, 0.0).is_err());
    }

    #[test]
    fn predicate_error_interval_is_finite_outward_and_rejects_malformed_geometry() {
        let vertices = vec![
            GeneralBooleanResultVertex {
                kind: GeneralBooleanResultVertexKind::Event(0),
                point: [0.0, 0.0, 0.0],
            },
            GeneralBooleanResultVertex {
                kind: GeneralBooleanResultVertexKind::Event(1),
                point: [1.0, 0.0, 0.0],
            },
            GeneralBooleanResultVertex {
                kind: GeneralBooleanResultVertexKind::Event(2),
                point: [0.0, 1.0, 0.0],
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
        let interval = predicate_error_interval(&vertices, &triangles, 65.0, None).unwrap();
        assert!(interval.lower >= 0.0);
        assert!(interval.lower <= interval.upper);
        assert!(interval.upper.is_finite() && interval.upper > 0.0);

        let mut invalid_vertex = vertices.clone();
        invalid_vertex[0].point[0] = f64::NAN;
        let error = predicate_error_interval(&invalid_vertex, &triangles, 65.0, None).unwrap_err();
        assert!(error.to_string().contains("non-finite vertex"));

        let mut invalid_triangle = triangles.clone();
        invalid_triangle[0].vertices[2] = 99;
        let error = predicate_error_interval(&vertices, &invalid_triangle, 65.0, None).unwrap_err();
        assert!(error.to_string().contains("invalid triangle index"));

        let huge_vertices = vertices
            .into_iter()
            .map(|mut vertex| {
                vertex.point = [f64::MAX; 3];
                vertex
            })
            .collect::<Vec<_>>();
        let error = predicate_error_interval(&huge_vertices, &triangles, 65.0, None).unwrap_err();
        assert!(error.to_string().contains("overflow") || error.to_string().contains("finite"));
    }

    #[test]
    fn propagated_error_witness_is_finite_bounded_and_rejects_invalid_inputs() {
        let left = tetrahedron(6.0, 0.0);
        let right = tetrahedron(1.0, 1.0);
        let result = general_boolean_result(
            &left,
            &right,
            GeneralBooleanResultOperation::Difference,
            GeneralBooleanResultLimits::default(),
        )
        .unwrap();
        assert!(result.propagated_error_checked);
        assert!(result.classification_error_bound.is_finite());
        assert!(result.stitching_error_bound.is_finite());
        assert!(result.propagated_error_bound.is_finite());
        assert!(result.classification_error_bound >= 0.0);
        assert!(result.stitching_error_bound >= 0.0);
        assert!(result.propagated_error_bound >= result.volume_error_bound);

        let (stitching, propagated) = propagated_error_intervals(
            &result.vertices,
            &result.triangles,
            result.decisions.len(),
            result.volume_error_bound,
            result.classification_error_bound,
            None,
        )
        .unwrap();
        assert!(stitching.lower <= result.stitching_error_bound);
        assert_eq!(stitching.upper, result.stitching_error_bound);
        assert!(propagated.lower <= result.propagated_error_bound);
        assert_eq!(propagated.upper, result.propagated_error_bound);
        assert!(propagated.lower <= propagated.upper);
        assert!(next_down(1.0) < 1.0);
        assert!(next_up(1.0) > 1.0);

        let (vertices, triangles) = {
            let points = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
            let vertices = points
                .into_iter()
                .map(|point| GeneralBooleanResultVertex {
                    kind: GeneralBooleanResultVertexKind::Event(1),
                    point,
                })
                .collect::<Vec<_>>();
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
            (vertices, triangles)
        };
        let error =
            propagated_error_witness(&vertices, &triangles, 1, f64::NAN, 0.0, None).unwrap_err();
        assert!(error.to_string().contains("error witness"));
        let mut invalid_triangles = triangles.clone();
        invalid_triangles[0].vertices[2] = 99;
        let error =
            propagated_error_witness(&vertices, &invalid_triangles, 1, 0.0, 0.0, None).unwrap_err();
        assert!(error.to_string().contains("invalid triangle index"));

        let error = propagated_error_intervals(&vertices, &triangles, 1, f64::MAX, f64::MAX, None)
            .unwrap_err();
        assert!(error.to_string().contains("overflow") || error.to_string().contains("finite"));
    }

    #[test]
    fn shell_volume_error_bound_is_outward_and_rejects_invalid_shells() {
        let shells = vec![
            GeneralBooleanResultShell {
                shell_index: 0,
                triangle_indices: Vec::new(),
                signed_volume: 2.0,
                volume_error_bound: 1.0e-12,
                containment_depth: 0,
                parent_shell: None,
                outward: true,
            },
            GeneralBooleanResultShell {
                shell_index: 1,
                triangle_indices: Vec::new(),
                signed_volume: -3.0,
                volume_error_bound: 2.0e-12,
                containment_depth: 1,
                parent_shell: Some(0),
                outward: false,
            },
        ];
        let bound = shell_volume_error_bound(&shells, None).unwrap();
        let naive = 3.0e-12 + 2.0 * f64::EPSILON * 5.0;
        assert!(bound >= naive);
        assert!(bound.is_finite());

        let mut invalid = shells.clone();
        invalid[0].volume_error_bound = -1.0;
        let error = shell_volume_error_bound(&invalid, None).unwrap_err();
        assert!(error.to_string().contains("non-negative"));

        let mut non_finite = shells.clone();
        non_finite[0].signed_volume = f64::NAN;
        let error = shell_volume_error_bound(&non_finite, None).unwrap_err();
        assert!(error.to_string().contains("not finite"));

        let mut overflow = shells;
        overflow[0].volume_error_bound = f64::MAX;
        let error = shell_volume_error_bound(&overflow, None).unwrap_err();
        assert!(error.to_string().contains("overflow") || error.to_string().contains("finite"));
    }
}
