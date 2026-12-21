//! Bounded source-shell qualification, independent of Boolean construction.
//!
//! Surface pairs must first pass the conservative source audit. This module
//! then groups oriented edge-connected shells, determines their containment
//! with exact-predicate segment crossing, and checks alternating winding.
//! It neither constructs a Boolean mesh nor upgrades the ordinary ledger.

use crate::{
    boolean_cancellation::checkpoint,
    boolean_general::{
        extract_source, extract_source_with_cancellation,
        general_boolean_source_audit_with_cancellation,
    },
    general_boolean_source_audit, ComponentId, EzeeError, GeneralBooleanLimits,
    GeneralBooleanOperand, GeneralBooleanSelfIntersectionAudit, GeneralBooleanSource,
    GeneralBooleanSourceAuditLimits, GeneralBooleanSourceAuditPolicy, GeneralBooleanTriangle, Mesh,
    Result,
};
use robust::{orient3d, Coord3D};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicBool;

// The represented endpoint, rather than an ideal unrounded direction, defines
// each exact-predicate segment. The endpoint is checked to be outside the
// complete source bounds. Axis rays deliberately precede oblique retries.
const RAY_DIRECTIONS: [[f64; 3]; 16] = [
    [1.0, 0.0, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, 0.0, 1.0],
    [1.0, 2.0, 3.0],
    [2.0, 3.0, 5.0],
    [3.0, 5.0, 2.0],
    [5.0, 2.0, 3.0],
    [1.0, -3.0, 7.0],
    [7.0, 1.0, -3.0],
    [-3.0, 7.0, 1.0],
    [2.0, -5.0, -7.0],
    [-7.0, 2.0, -5.0],
    [-5.0, -7.0, 2.0],
    [11.0, 3.0, -5.0],
    [-5.0, 11.0, 3.0],
    [3.0, -5.0, 11.0],
];

/// Independent deterministic work limits for source-solid qualification.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanSolidLimits {
    pub source_audit: GeneralBooleanSourceAuditLimits,
    pub max_shells: usize,
    /// Every ordered distinct-shell query, including AABB-separated shells.
    pub max_containment_tests: usize,
    /// Every segment/triangle test, including failed ray-direction retries.
    pub max_ray_triangle_tests: usize,
    /// Number of directions from the fixed sixteen-direction sequence.
    pub max_ray_attempts_per_query: usize,
}

impl Default for GeneralBooleanSolidLimits {
    fn default() -> Self {
        Self {
            source_audit: GeneralBooleanSourceAuditLimits::default(),
            max_shells: 256,
            max_containment_tests: 65_536,
            max_ray_triangle_tests: 1_000_000,
            max_ray_attempts_per_query: RAY_DIRECTIONS.len(),
        }
    }
}

impl GeneralBooleanSolidLimits {
    fn validate(self) -> Result<Self> {
        if self.max_shells == 0
            || self.max_shells > u32::MAX as usize
            || self.max_containment_tests == 0
            || self.max_ray_triangle_tests == 0
            || self.max_ray_attempts_per_query == 0
            || self.max_ray_attempts_per_query > RAY_DIRECTIONS.len()
        {
            return Err(invalid(
                "limits must be positive, shell indexes must fit u32, and ray attempts must be at most sixteen",
            ));
        }
        Ok(self)
    }
}

/// An edge-connected shell in deterministic source-triangle order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanSolidShell {
    pub shell_index: u32,
    pub first_source_face_id: ComponentId,
    /// Indexes into the ordinary sorted source triangle array.
    pub triangle_indices: Vec<u32>,
    pub signed_volume: f64,
    /// Conservative absolute roundoff bound for the measured signed volume.
    pub volume_error_bound: f64,
    pub containment_depth: usize,
    pub parent_shell: Option<u32>,
    pub outward: bool,
}

/// A source-only qualification record. There is no Boolean mesh output.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanSolidQualification {
    pub operand: GeneralBooleanOperand,
    /// Retained immutable surface-audit evidence. Its own shell flag remains
    /// false because that record only describes the prerequisite audit.
    pub source_audit: GeneralBooleanSelfIntersectionAudit,
    pub shells: Vec<GeneralBooleanSolidShell>,
    pub containment_tests: usize,
    pub ray_triangle_tests: usize,
    pub ray_attempts: usize,
    pub complete: bool,
    pub shell_containment_checked: bool,
    pub occupied_volume: f64,
}

fn invalid(message: impl Into<String>) -> EzeeError {
    EzeeError::InvalidArgument(format!(
        "general Boolean solid qualification: {}",
        message.into()
    ))
}

fn root(parents: &mut [usize], mut index: usize, token: Option<&AtomicBool>) -> Result<usize> {
    while parents[index] != index {
        checkpoint(token, "solid.shell.root")?;
        parents[index] = parents[parents[index]];
        index = parents[index];
    }
    Ok(index)
}

fn shell_components(
    source: &GeneralBooleanSource,
    max_shells: usize,
    token: Option<&AtomicBool>,
) -> Result<Vec<Vec<usize>>> {
    let mut parents = Vec::with_capacity(source.triangles.len());
    for index in 0..source.triangles.len() {
        checkpoint(token, "solid.shell.initialize")?;
        parents.push(index);
    }
    let mut edges = BTreeMap::new();
    for (index, triangle) in source.triangles.iter().enumerate() {
        checkpoint(token, "solid.shell.edges")?;
        for edge in 0..3 {
            let from = triangle.corner_ids[edge];
            let to = triangle.corner_ids[(edge + 1) % 3];
            let key = (from.min(to), from.max(to));
            match edges.entry(key) {
                std::collections::btree_map::Entry::Vacant(entry) => {
                    entry.insert((index, from, to, false));
                }
                std::collections::btree_map::Entry::Occupied(mut entry) => {
                    let (other, other_from, other_to, matched) = entry.get_mut();
                    if *matched || *other_from != to || *other_to != from {
                        return Err(invalid(
                            "source triangle edges are not an oriented manifold",
                        ));
                    }
                    *matched = true;
                    let left = root(&mut parents, index, token)?;
                    let right = root(&mut parents, *other, token)?;
                    parents[left.max(right)] = left.min(right);
                }
            }
        }
    }
    for (_, _, _, matched) in edges.values() {
        checkpoint(token, "solid.shell.matches")?;
        if !matched {
            return Err(invalid("source shell has an unmatched triangle edge"));
        }
    }
    let mut components = BTreeMap::<usize, Vec<usize>>::new();
    for index in 0..source.triangles.len() {
        checkpoint(token, "solid.shell.components")?;
        let component = root(&mut parents, index, token)?;
        if !components.contains_key(&component) && components.len() >= max_shells {
            return Err(invalid(format!("shell limit exceeded: {max_shells}")));
        }
        components.entry(component).or_default().push(index);
    }
    let mut result = Vec::with_capacity(components.len());
    for component in components.into_values() {
        checkpoint(token, "solid.shell.collect")?;
        result.push(component);
    }
    Ok(result)
}

// Error-free TwoDiff decomposition: a - b is exactly value + residual for the
// finite source range. Only the high component enters the volume measurement;
// the residual is included in its explicit error bound.
fn difference(a: f64, b: f64) -> (f64, f64) {
    let value = a - b;
    let b_virtual = a - value;
    let a_virtual = value + b_virtual;
    let b_roundoff = b_virtual - b;
    let a_roundoff = a - a_virtual;
    (value, a_roundoff + b_roundoff)
}

fn measured_shell_volume(
    source: &GeneralBooleanSource,
    indexes: &[usize],
    token: Option<&AtomicBool>,
) -> Result<(f64, f64)> {
    let origin = source.triangles[indexes[0]].positions[0];
    let mut min = origin;
    let mut max = origin;
    let mut determinant_sum = 0.0;
    let mut absolute_sum = 0.0;
    let mut input_error_sum = 0.0;
    for index in indexes {
        checkpoint(token, "solid.volume.triangles")?;
        let triangle = &source.triangles[*index];
        let mut values = [[0.0; 3]; 3];
        let mut errors = [[0.0; 3]; 3];
        for corner in 0..3 {
            for axis in 0..3 {
                let point = triangle.positions[corner][axis];
                min[axis] = min[axis].min(point);
                max[axis] = max[axis].max(point);
                let (value, error) = difference(point, origin[axis]);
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
    // Six terms per triangle, plus a generous guard for product/error-bound
    // arithmetic. Reject a volume whose sign is not separated from the bound.
    let operations = indexes.len() as f64 * 6.0 + 128.0;
    let error = (input_error_sum + operations * f64::EPSILON * absolute_sum) * 4.0;
    let diagonal = (0..3)
        .map(|axis| (max[axis] - min[axis]).powi(2))
        .sum::<f64>()
        .sqrt();
    let geometric_floor = diagonal.powi(3) * 1.0e-12;
    if !determinant_sum.is_finite()
        || !error.is_finite()
        || !geometric_floor.is_finite()
        || determinant_sum.abs() / 6.0 <= geometric_floor.max(error * 8.0 / 6.0)
    {
        return Err(invalid(
            "shell volume sign is zero or numerically ambiguous",
        ));
    }
    Ok((determinant_sum / 6.0, error / 6.0))
}

fn coordinate(point: [f64; 3]) -> Coord3D<f64> {
    Coord3D {
        x: point[0],
        y: point[1],
        z: point[2],
    }
}

fn orientation(a: [f64; 3], b: [f64; 3], c: [f64; 3], d: [f64; 3]) -> Result<f64> {
    let value = orient3d(coordinate(a), coordinate(b), coordinate(c), coordinate(d));
    if !value.is_finite() {
        return Err(invalid("non-finite exact ray predicate"));
    }
    Ok(value)
}

enum SegmentTriangle {
    Miss,
    Cross,
    Retry,
    OriginOnSurface,
}

fn segment_triangle(
    origin: [f64; 3],
    endpoint: [f64; 3],
    triangle: &GeneralBooleanTriangle,
) -> Result<SegmentTriangle> {
    let [a, b, c] = triangle.positions;
    let start_side = orientation(a, b, c, origin)?;
    let end_side = orientation(a, b, c, endpoint)?;
    if start_side != 0.0
        && end_side != 0.0
        && start_side.is_sign_positive() == end_side.is_sign_positive()
    {
        return Ok(SegmentTriangle::Miss);
    }
    if start_side == 0.0 && end_side == 0.0 {
        return Ok(SegmentTriangle::Retry);
    }
    // The oriented planes through the segment and each triangle edge decide
    // whether the plane intersection is inside the triangle. No intersection
    // coordinate, division, tolerance, or approximate winding is required.
    let sides = [
        orientation(origin, endpoint, a, b)?,
        orientation(origin, endpoint, b, c)?,
        orientation(origin, endpoint, c, a)?,
    ];
    if sides.iter().any(|side| *side > 0.0) && sides.iter().any(|side| *side < 0.0) {
        return Ok(SegmentTriangle::Miss);
    }
    if start_side == 0.0 {
        return Ok(SegmentTriangle::OriginOnSurface);
    }
    // The endpoint is outside the complete source AABB; an intersection at
    // that endpoint cannot lie on any source triangle.
    if end_side == 0.0 {
        return Ok(SegmentTriangle::Miss);
    }
    if sides.contains(&0.0) {
        return Ok(SegmentTriangle::Retry);
    }
    Ok(SegmentTriangle::Cross)
}

#[derive(Default)]
struct RayWork {
    triangle_tests: usize,
    attempts: usize,
}

fn inside_shell(
    origin: [f64; 3],
    shell: &[usize],
    source: &GeneralBooleanSource,
    limits: GeneralBooleanSolidLimits,
    work: &mut RayWork,
    token: Option<&AtomicBool>,
) -> Result<bool> {
    checkpoint(token, "solid.ray.start")?;
    let diagonal = (0..3)
        .map(|axis| (source.bounds.max[axis] - source.bounds.min[axis]).powi(2))
        .sum::<f64>()
        .sqrt();
    let scale = diagonal.max(1.0) * 4.0;
    for direction in RAY_DIRECTIONS
        .iter()
        .take(limits.max_ray_attempts_per_query)
    {
        checkpoint(token, "solid.ray.attempts")?;
        work.attempts = work
            .attempts
            .checked_add(1)
            .ok_or_else(|| invalid("ray attempt counter overflow"))?;
        let endpoint = std::array::from_fn(|axis| origin[axis] + direction[axis] * scale);
        if endpoint.iter().any(|value| !value.is_finite())
            || !(0..3).any(|axis| {
                endpoint[axis] < source.bounds.min[axis] || endpoint[axis] > source.bounds.max[axis]
            })
        {
            return Err(invalid(
                "ray endpoint is not provably outside source bounds",
            ));
        }
        let mut crossings = 0usize;
        let mut retry = false;
        for index in shell {
            checkpoint(token, "solid.ray.triangles")?;
            if work.triangle_tests >= limits.max_ray_triangle_tests {
                return Err(invalid(format!(
                    "ray-triangle-test limit exceeded: {}",
                    limits.max_ray_triangle_tests
                )));
            }
            work.triangle_tests += 1;
            match segment_triangle(origin, endpoint, &source.triangles[*index])? {
                SegmentTriangle::Miss => {}
                SegmentTriangle::Cross => crossings += 1,
                SegmentTriangle::Retry => {
                    retry = true;
                    break;
                }
                SegmentTriangle::OriginOnSurface => {
                    return Err(invalid(
                        "shell containment query touches another source shell",
                    ));
                }
            }
        }
        if !retry {
            return Ok(crossings % 2 == 1);
        }
    }
    Err(invalid(
        "shell containment remains ambiguous after bounded ray retries",
    ))
}

/// Qualify disjoint source surfaces as an alternately oriented solid.
///
/// Runs the complete bounded surface audit with `RejectFindings`, builds
/// oriented edge-connected shells, then tests one original source vertex per
/// shell against every other shell. A connected shell disjoint from another
/// shell has constant containment; the prerequisite audit is essential here.
/// Every container must form a strict parent chain. Outer/disconnected shells
/// wind outward, odd-depth cavity shells inward, and even-depth islands outward.
/// Contact, unresolved rays/volume signs, invalid nesting, and resource caps
/// reject without mutation. This function returns no Boolean mesh and does not
/// change `general_boolean_ledger`'s `self_intersections_checked: false`.
pub fn general_boolean_solid_qualification(
    mesh: &Mesh,
    operand: GeneralBooleanOperand,
    limits: GeneralBooleanSolidLimits,
) -> Result<GeneralBooleanSolidQualification> {
    solid_qualification(mesh, operand, limits, None)
}

/// Cooperative solid qualification with the same geometry and record ordering
/// as the ordinary API. Cancellation discards all local qualification work.
pub fn general_boolean_solid_qualification_with_cancellation(
    mesh: &Mesh,
    operand: GeneralBooleanOperand,
    limits: GeneralBooleanSolidLimits,
    token: &AtomicBool,
) -> Result<GeneralBooleanSolidQualification> {
    solid_qualification(mesh, operand, limits, Some(token))
}

fn solid_qualification(
    mesh: &Mesh,
    operand: GeneralBooleanOperand,
    limits: GeneralBooleanSolidLimits,
    token: Option<&AtomicBool>,
) -> Result<GeneralBooleanSolidQualification> {
    checkpoint(token, "solid.qualification.start")?;
    let limits = limits.validate()?;
    let source_audit = match token {
        Some(token) => general_boolean_source_audit_with_cancellation(
            mesh,
            operand,
            limits.source_audit,
            GeneralBooleanSourceAuditPolicy::RejectFindings,
            token,
        )?,
        None => general_boolean_source_audit(
            mesh,
            operand,
            limits.source_audit,
            GeneralBooleanSourceAuditPolicy::RejectFindings,
        )?,
    };
    let source_limits = GeneralBooleanLimits {
        max_triangles_per_operand: limits.source_audit.max_triangles_per_operand,
        max_aabb_tests: limits.source_audit.max_pair_tests,
        max_candidate_pairs: limits.source_audit.max_candidate_pairs,
        max_ledger_events: limits.source_audit.max_findings,
    };
    let source = match token {
        Some(token) => extract_source_with_cancellation(mesh, operand, source_limits, Some(token))?,
        None => extract_source(mesh, operand, source_limits)?,
    };
    let components = shell_components(&source, limits.max_shells, token)?;
    let count = components.len();
    let containment_tests = count
        .checked_mul(count.saturating_sub(1))
        .ok_or_else(|| invalid("containment-test counter overflow"))?;
    if containment_tests > limits.max_containment_tests {
        return Err(invalid(format!(
            "containment-test limit exceeded: {}",
            limits.max_containment_tests
        )));
    }
    // Matrix allocation and all later nesting work are O(shell_count squared),
    // bounded by the prechecked ordered containment-test budget.
    let mut contained = Vec::with_capacity(count);
    for _ in 0..count {
        checkpoint(token, "solid.containment.initialize")?;
        contained.push(vec![false; count]);
    }
    let mut ray_work = RayWork::default();
    let mut volumes = Vec::with_capacity(count);
    for (index, component) in components.iter().enumerate() {
        checkpoint(token, "solid.containment.shells")?;
        volumes.push(measured_shell_volume(&source, component, token)?);
        let origin = source.triangles[component[0]].positions[0];
        for (other, other_component) in components.iter().enumerate() {
            checkpoint(token, "solid.containment.pairs")?;
            if index != other {
                contained[index][other] = inside_shell(
                    origin,
                    other_component,
                    &source,
                    limits,
                    &mut ray_work,
                    token,
                )?;
            }
        }
    }
    let mut depths = Vec::with_capacity(count);
    for containers in &contained {
        let mut depth = 0;
        for inside in containers {
            checkpoint(token, "solid.nesting.depth")?;
            depth += usize::from(*inside);
        }
        depths.push(depth);
    }
    let mut parents = Vec::with_capacity(count);
    for containers in &contained {
        let mut parent = None;
        for (index, inside) in containers.iter().enumerate() {
            checkpoint(token, "solid.nesting.parents")?;
            if *inside && parent.is_none_or(|previous| depths[index] >= depths[previous]) {
                parent = Some(index);
            }
        }
        parents.push(parent);
    }
    let mut shells = Vec::with_capacity(count);
    for index in 0..count {
        checkpoint(token, "solid.nesting.shells")?;
        let mut ancestors = BTreeSet::new();
        let mut ancestor = parents[index];
        while let Some(parent) = ancestor {
            checkpoint(token, "solid.nesting.ancestors")?;
            if parent == index || !ancestors.insert(parent) || ancestors.len() > depths[index] {
                return Err(invalid("shell containment is cyclic or inconsistent"));
            }
            ancestor = parents[parent];
        }
        if ancestors.len() != depths[index] {
            return Err(invalid(
                "shell containment does not form a strict parent chain",
            ));
        }
        for other in 0..count {
            checkpoint(token, "solid.nesting.chain")?;
            if contained[index][other] != ancestors.contains(&other) {
                return Err(invalid(
                    "shell containment does not form a strict parent chain",
                ));
            }
        }
        let (signed_volume, volume_error_bound) = volumes[index];
        let outward = signed_volume > 0.0;
        if outward != (depths[index] % 2 == 0) {
            return Err(invalid(format!(
                "shell {index} winding disagrees with containment depth {}",
                depths[index]
            )));
        }
        let mut triangle_indices = Vec::with_capacity(components[index].len());
        for triangle in &components[index] {
            checkpoint(token, "solid.qualification.output_triangles")?;
            triangle_indices.push(
                u32::try_from(*triangle).map_err(|_| invalid("source triangle index overflow"))?,
            );
        }
        shells.push(GeneralBooleanSolidShell {
            shell_index: u32::try_from(index).map_err(|_| invalid("shell index overflow"))?,
            first_source_face_id: source.triangles[components[index][0]].source_face_id,
            triangle_indices,
            signed_volume,
            volume_error_bound,
            containment_depth: depths[index],
            parent_shell: parents[index]
                .map(|parent| {
                    u32::try_from(parent).map_err(|_| invalid("parent shell index overflow"))
                })
                .transpose()?,
            outward,
        });
    }
    let mut occupied_volume = 0.0;
    for shell in &shells {
        checkpoint(token, "solid.qualification.occupied_volume")?;
        occupied_volume += shell.signed_volume;
    }
    let mut occupied_error = 0.0;
    for shell in &shells {
        checkpoint(token, "solid.qualification.occupied_error")?;
        occupied_error += shell.volume_error_bound;
    }
    let mut absolute_volume = 0.0;
    for shell in &shells {
        checkpoint(token, "solid.qualification.absolute_volume")?;
        absolute_volume += shell.signed_volume.abs();
    }
    occupied_error += count as f64 * f64::EPSILON * absolute_volume;
    if !occupied_volume.is_finite() || occupied_volume <= occupied_error * 8.0 {
        return Err(invalid(
            "occupied solid volume is zero or numerically ambiguous",
        ));
    }
    checkpoint(token, "solid.qualification.finish")?;
    Ok(GeneralBooleanSolidQualification {
        operand,
        source_audit,
        shells,
        containment_tests,
        ray_triangle_tests: ray_work.triangle_tests,
        ray_attempts: ray_work.attempts,
        complete: true,
        shell_containment_checked: true,
        occupied_volume,
    })
}

#[cfg(test)]
mod cancellation_tests {
    use super::*;
    use crate::boolean_cancellation::set_test_cancel_in_stage;
    use std::sync::atomic::AtomicBool;

    fn cancelled_at(mesh: &Mesh, stage: &'static str, checkpoints: usize) {
        let before = serde_json::to_vec(mesh).unwrap();
        let token = AtomicBool::new(false);
        set_test_cancel_in_stage(stage, checkpoints);
        let result = general_boolean_solid_qualification_with_cancellation(
            mesh,
            GeneralBooleanOperand::Left,
            GeneralBooleanSolidLimits::default(),
            &token,
        );
        crate::boolean_cancellation::set_test_cancel_after(None);
        let error = result.expect_err("selected solid stage should cancel");
        assert!(matches!(error, EzeeError::InvalidArgument(_)));
        assert!(error.to_string().contains(stage), "{stage}: {error}");
        assert_eq!(serde_json::to_vec(mesh).unwrap(), before);
        // The cancelled attempt leaves no source mutation or poisoned state.
        general_boolean_solid_qualification(
            mesh,
            GeneralBooleanOperand::Left,
            GeneralBooleanSolidLimits::default(),
        )
        .unwrap();
    }

    #[test]
    fn cancellation_is_deterministic_during_shell_grouping() {
        let mesh = Mesh::cube("solid-cancellation", 2.0).unwrap();
        for stage in [
            "solid.shell.initialize",
            "solid.shell.edges",
            "solid.shell.root",
            "solid.shell.matches",
            "solid.shell.components",
        ] {
            cancelled_at(&mesh, stage, 1);
        }
    }

    #[test]
    fn cancellation_is_deterministic_during_volume_measurement() {
        let mesh = Mesh::cube("solid-cancellation", 2.0).unwrap();
        cancelled_at(&mesh, "solid.volume.triangles", 1);
    }

    #[test]
    fn cancellation_is_deterministic_during_nesting_output() {
        let mesh = Mesh::cube("solid-cancellation", 2.0).unwrap();
        cancelled_at(&mesh, "solid.qualification.output_triangles", 1);
        cancelled_at(&mesh, "solid.qualification.finish", 0);
    }

    fn nested_shells() -> Mesh {
        let outer = Mesh::cube("outer", 6.0).unwrap();
        let mut inner = Mesh::cube("inner", 2.0).unwrap();
        for vertex in &mut inner.vertices {
            vertex.position[0] += 10.0;
        }
        let mut combined = crate::boolean_union_disjoint(&outer, &inner).unwrap();
        let mut inner_ids = BTreeSet::new();
        for vertex in &mut combined.vertices {
            if vertex.position[0] > 5.0 {
                vertex.position[0] -= 10.0;
                inner_ids.insert(vertex.id);
            }
        }
        for face in &mut combined.faces {
            if inner_ids.contains(&face.vertices[0]) {
                face.vertices.reverse();
            }
        }
        combined.uv0.clear();
        combined.corner_normals.clear();
        combined
    }

    #[test]
    fn cancellation_interrupts_containment_rays_and_parent_chains() {
        let mesh = nested_shells();
        let complete = general_boolean_solid_qualification(
            &mesh,
            GeneralBooleanOperand::Left,
            GeneralBooleanSolidLimits::default(),
        )
        .unwrap();
        assert_eq!(complete.shells.len(), 2);
        assert!(complete
            .shells
            .iter()
            .any(|shell| shell.containment_depth == 1));
        for stage in [
            "solid.containment.initialize",
            "solid.containment.shells",
            "solid.containment.pairs",
            "solid.ray.attempts",
            "solid.ray.triangles",
            "solid.nesting.depth",
            "solid.nesting.parents",
            "solid.nesting.chain",
        ] {
            cancelled_at(&mesh, stage, 1);
        }
        cancelled_at(&mesh, "solid.nesting.ancestors", 0);
    }
}
