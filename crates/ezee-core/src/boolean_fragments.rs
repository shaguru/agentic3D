//! Immutable G2 constrained triangulation diagnostics, with fresh G0/G1 input.
//!
//! All source triangles, including the interior of closed intersection loops,
//! are covered. No inside/outside classification or output mesh is produced.

use crate::boolean_cancellation::{checkpoint, json_digest};
use crate::boolean_general::cancellable_sort_by;
use crate::{
    general_boolean_intersection_ledger, general_boolean_intersection_ledger_with_cancellation,
    general_boolean_ledger, general_boolean_ledger_with_cancellation, ComponentId, EzeeError,
    GeneralBooleanCandidate, GeneralBooleanEventLimits, GeneralBooleanIntersectionLedger,
    GeneralBooleanLimits, GeneralBooleanOperand, GeneralBooleanSupportKind, GeneralBooleanTriangle,
    Mesh, Result,
};
use glam::{DVec2, DVec3};
use robust::{orient2d, Coord};
use serde::{Deserialize, Serialize};
use spade::{ConstrainedDelaunayTriangulation, HasPosition, Point2, Triangulation};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicBool;

const VERTEX_BYTES: usize = 4096;
const CONSTRAINT_BYTES: usize = 1024;
const FRAGMENT_BYTES: usize = 512;
const TRIANGLE_BYTES: usize = 1024;

/// Checked output/scratch accounting, not a process RSS or allocator measurement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanFragmentLimits {
    pub max_fragments: usize,
    pub max_vertices: usize,
    pub max_constraints: usize,
    pub max_planar_tests: usize,
    pub max_geometry_bytes: usize,
}

impl Default for GeneralBooleanFragmentLimits {
    fn default() -> Self {
        Self {
            max_fragments: 524_288,
            max_vertices: 524_288,
            max_constraints: 1_048_576,
            max_planar_tests: 4_194_304,
            max_geometry_bytes: 512 * 1024 * 1024,
        }
    }
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum GeneralBooleanFragmentVertexKind {
    SourceCorner(ComponentId),
    Event(u32),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanFragmentVertex {
    pub kind: GeneralBooleanFragmentVertexKind,
    /// Canonical G1 point for events; never distance-welded or replaced.
    pub point: [f64; 3],
    /// Source-boundary zeros follow symbolic edge support, with residual guard.
    pub barycentric: [f64; 3],
    pub uv0: Option<[f32; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GeneralBooleanFragmentConstraintKind {
    SourceBoundary {
        from: ComponentId,
        to: ComponentId,
    },
    Intersection {
        segment_index: u32,
        event_ids: [u32; 2],
        candidate: GeneralBooleanCandidate,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanFragmentConstraint {
    pub vertices: [u32; 2],
    pub kind: GeneralBooleanFragmentConstraintKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanFragment {
    /// Indices in the enclosing source-triangle vertex table, preserving winding.
    pub vertices: [u32; 3],
    /// Area in normalized (beta, gamma) coordinates; source triangle area is 0.5.
    pub normalized_area: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanFragmentFrame {
    pub origin: [f64; 3],
    pub basis_u: [f64; 3],
    pub basis_v: [f64; 3],
    pub max_roundtrip_error: f64,
    pub max_combined_event_error: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanTriangleFragments {
    pub operand: GeneralBooleanOperand,
    pub source_triangle_index: u32,
    pub source_face_id: ComponentId,
    pub triangle_index: u32,
    pub material_slot: Option<u32>,
    pub frame: GeneralBooleanFragmentFrame,
    pub vertices: Vec<GeneralBooleanFragmentVertex>,
    pub constraints: Vec<GeneralBooleanFragmentConstraint>,
    pub fragments: Vec<GeneralBooleanFragment>,
    pub normalized_area_sum: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeneralBooleanFragmentLedger {
    pub source_triangle_digest: String,
    pub event_ledger_digest: String,
    pub tolerance: f64,
    pub triangles: Vec<GeneralBooleanTriangleFragments>,
    pub vertex_count: usize,
    pub constraint_count: usize,
    pub fragment_count: usize,
    pub planar_tests: usize,
    pub geometry_bytes: usize,
    pub complete: bool,
}

struct Budget<'a> {
    limits: GeneralBooleanFragmentLimits,
    vertices: usize,
    constraints: usize,
    fragments: usize,
    planar_tests: usize,
    bytes: usize,
    token: Option<&'a AtomicBool>,
}

fn invalid(message: impl Into<String>) -> EzeeError {
    EzeeError::InvalidArgument(message.into())
}

fn checked_add(value: &mut usize, count: usize, cap: usize, label: &str) -> Result<()> {
    *value = value
        .checked_add(count)
        .ok_or_else(|| invalid(format!("general Boolean fragment {label} overflow")))?;
    if *value > cap {
        return Err(invalid(format!(
            "general Boolean fragment {label} limit exceeded: {cap}"
        )));
    }
    Ok(())
}

impl<'a> Budget<'a> {
    #[cfg(test)]
    fn new(limits: GeneralBooleanFragmentLimits) -> Result<Self> {
        Self::with_token(limits, None)
    }

    fn with_token(
        limits: GeneralBooleanFragmentLimits,
        token: Option<&'a AtomicBool>,
    ) -> Result<Self> {
        if [
            limits.max_fragments,
            limits.max_vertices,
            limits.max_constraints,
            limits.max_planar_tests,
            limits.max_geometry_bytes,
        ]
        .contains(&0)
        {
            return Err(invalid("general Boolean fragment limits must be positive"));
        }
        Ok(Self {
            limits,
            vertices: 0,
            constraints: 0,
            fragments: 0,
            planar_tests: 0,
            bytes: 0,
            token,
        })
    }

    fn checkpoint(&self, stage: &'static str) -> Result<()> {
        checkpoint(self.token, stage)
    }

    fn bytes(&mut self, count: usize, size: usize) -> Result<()> {
        self.checkpoint("fragments.budget.bytes")?;
        let amount = count
            .checked_mul(size)
            .ok_or_else(|| invalid("general Boolean fragment geometry-byte overflow"))?;
        checked_add(
            &mut self.bytes,
            amount,
            self.limits.max_geometry_bytes,
            "geometry-byte",
        )
    }

    fn vertices(&mut self, count: usize) -> Result<()> {
        self.checkpoint("fragments.budget.vertices")?;
        checked_add(
            &mut self.vertices,
            count,
            self.limits.max_vertices,
            "vertex",
        )?;
        self.bytes(count, VERTEX_BYTES)
    }

    fn constraint(&mut self) -> Result<()> {
        self.checkpoint("fragments.budget.constraint")?;
        checked_add(
            &mut self.constraints,
            1,
            self.limits.max_constraints,
            "constraint",
        )?;
        self.bytes(1, CONSTRAINT_BYTES)
    }

    fn fragment(&mut self) -> Result<()> {
        self.checkpoint("fragments.budget.fragment")?;
        checked_add(&mut self.fragments, 1, self.limits.max_fragments, "count")?;
        self.bytes(1, FRAGMENT_BYTES)
    }

    fn test(&mut self) -> Result<()> {
        self.checkpoint("fragments.budget.test")?;
        checked_add(
            &mut self.planar_tests,
            1,
            self.limits.max_planar_tests,
            "planar-test",
        )
    }
}

fn p2(vertex: &GeneralBooleanFragmentVertex) -> DVec2 {
    DVec2::new(vertex.barycentric[1], vertex.barycentric[2])
}

fn orientation(a: DVec2, b: DVec2, c: DVec2) -> f64 {
    orient2d(
        Coord { x: a.x, y: a.y },
        Coord { x: b.x, y: b.y },
        Coord { x: c.x, y: c.y },
    )
}

fn edge_key(from: ComponentId, to: ComponentId) -> (ComponentId, ComponentId) {
    if from < to {
        (from, to)
    } else {
        (to, from)
    }
}

fn local_edge(from: u32, to: u32) -> (u32, u32) {
    if from < to {
        (from, to)
    } else {
        (to, from)
    }
}

fn interpolate_uv(
    triangle: &GeneralBooleanTriangle,
    barycentric: [f64; 3],
) -> Result<Option<[f32; 2]>> {
    triangle
        .uv0
        .map(|uv| {
            let output = [0, 1].map(|axis| {
                (0..3)
                    .map(|corner| uv[corner][axis] as f64 * barycentric[corner])
                    .sum::<f64>() as f32
            });
            if output.iter().any(|value| !value.is_finite()) {
                return Err(invalid(
                    "general Boolean fragment UV interpolation is not finite",
                ));
            }
            Ok(output)
        })
        .transpose()
}

fn frame(
    triangle: &GeneralBooleanTriangle,
    tolerance: f64,
) -> Result<(GeneralBooleanFragmentFrame, f64)> {
    let origin = DVec3::from_array(triangle.positions[0]);
    let u = DVec3::from_array(triangle.positions[1]) - origin;
    let v = DVec3::from_array(triangle.positions[2]) - origin;
    let scale = u.length().max(v.length()).max((u - v).length());
    let altitude = u.cross(v).length() / scale;
    let margin = (8.0 * tolerance / altitude).max(1024.0 * f64::EPSILON);
    if !origin.is_finite()
        || !u.is_finite()
        || !v.is_finite()
        || !scale.is_finite()
        || !altitude.is_finite()
        || altitude <= 0.0
        || !margin.is_finite()
        || margin >= 0.0625
    {
        return Err(invalid(
            "general Boolean fragment local frame is ill-conditioned",
        ));
    }
    Ok((
        GeneralBooleanFragmentFrame {
            origin: origin.to_array(),
            basis_u: u.to_array(),
            basis_v: v.to_array(),
            max_roundtrip_error: 0.0,
            max_combined_event_error: 0.0,
        },
        margin,
    ))
}

fn barycentric_from_point(point: DVec3, frame: &GeneralBooleanFragmentFrame) -> Result<[f64; 3]> {
    let u = DVec3::from_array(frame.basis_u);
    let v = DVec3::from_array(frame.basis_v);
    let scale = u.length().max(v.length());
    let (u, v, w) = (
        u / scale,
        v / scale,
        (point - DVec3::from_array(frame.origin)) / scale,
    );
    let (uu, uv, vv) = (u.dot(u), u.dot(v), v.dot(v));
    let denominator = uu * vv - uv * uv;
    if !denominator.is_finite() || denominator <= 128.0 * f64::EPSILON * (uu * vv + uv * uv) {
        return Err(invalid(
            "general Boolean fragment barycentric basis is ill-conditioned",
        ));
    }
    let beta = (w.dot(u) * vv - w.dot(v) * uv) / denominator;
    let gamma = (w.dot(v) * uu - w.dot(u) * uv) / denominator;
    Ok([1.0 - beta - gamma, beta, gamma])
}

type EdgeEvents = BTreeMap<(GeneralBooleanOperand, ComponentId, ComponentId), BTreeSet<u32>>;
type TriangleSegments = BTreeMap<(GeneralBooleanOperand, u32), Vec<usize>>;

fn incidence(
    events: &GeneralBooleanIntersectionLedger,
    budget: &mut Budget<'_>,
) -> Result<(EdgeEvents, TriangleSegments)> {
    // Accounts for the BTree nodes, incidence lists, event sets, and their temporary clones.
    budget.bytes(events.events.len(), 1024)?;
    budget.bytes(events.segments.len(), 2048)?;
    let mut edges = EdgeEvents::new();
    let mut triangles = TriangleSegments::new();
    for (index, segment) in events.segments.iter().enumerate() {
        budget.checkpoint("fragments.incidence.segment")?;
        for (operand, triangle_index, supports) in [
            (
                GeneralBooleanOperand::Left,
                segment.candidate.left_triangle,
                segment.left_supports,
            ),
            (
                GeneralBooleanOperand::Right,
                segment.candidate.right_triangle,
                segment.right_supports,
            ),
        ] {
            triangles
                .entry((operand, triangle_index))
                .or_default()
                .push(index);
            for (id, support) in segment.event_ids.into_iter().zip(supports) {
                match support.kind {
                    GeneralBooleanSupportKind::Edge { from, to } => {
                        let (from, to) = edge_key(from, to);
                        edges.entry((operand, from, to)).or_default().insert(id);
                    }
                    GeneralBooleanSupportKind::Vertex(_) => {
                        return Err(invalid(
                            "general Boolean fragment source-corner event aliases are unsupported",
                        ));
                    }
                    GeneralBooleanSupportKind::TriangleInterior => {}
                }
            }
        }
    }
    Ok((edges, triangles))
}

fn event_vertex(
    triangle: &GeneralBooleanTriangle,
    id: u32,
    events: &GeneralBooleanIntersectionLedger,
    edges: &EdgeEvents,
    local_frame: &mut GeneralBooleanFragmentFrame,
    margin: f64,
) -> Result<GeneralBooleanFragmentVertex> {
    let event = events
        .events
        .get(id as usize)
        .ok_or_else(|| invalid("general Boolean fragment references an unknown event"))?;
    if event.id != id {
        return Err(invalid(
            "general Boolean fragment event index/identity mismatch",
        ));
    }
    let point = DVec3::from_array(event.point);
    let mut support_edge = None;
    for first in 0..3 {
        let second = (first + 1) % 3;
        let (from, to) = edge_key(triangle.corner_ids[first], triangle.corner_ids[second]);
        if edges
            .get(&(triangle.operand, from, to))
            .is_some_and(|ids| ids.contains(&id))
            && support_edge.replace((first, second)).is_some()
        {
            return Err(invalid(
                "general Boolean fragment event has ambiguous source-edge support",
            ));
        }
    }
    let barycentric = if let Some((first, second)) = support_edge {
        let a = DVec3::from_array(triangle.positions[first]);
        let edge = DVec3::from_array(triangle.positions[second]) - a;
        let t = (point - a).dot(edge) / edge.length_squared();
        // Symbolic support authorizes this edge parameterization. Paired
        // complements preserve exact represented beta+gamma=1 collinearity;
        // the resulting world-space change is charged to the residual below.
        let first_weight = 1.0 - t;
        let t = 1.0 - first_weight;
        if !t.is_finite() || t <= margin || t >= 1.0 - margin {
            return Err(invalid(
                "general Boolean fragment edge event is too close to a source corner",
            ));
        }
        let mut barycentric = [0.0; 3];
        barycentric[first] = first_weight;
        barycentric[second] = t;
        barycentric
    } else {
        let barycentric = barycentric_from_point(point, local_frame)?;
        if barycentric
            .iter()
            .any(|value| !value.is_finite() || *value <= margin || *value >= 1.0 - margin)
        {
            return Err(invalid(
                "general Boolean fragment interior event is near an unsupported source boundary",
            ));
        }
        barycentric
    };
    for value in [barycentric[1], barycentric[2]] {
        spade::validate_coordinate(value).map_err(|error| {
            invalid(format!(
                "general Boolean fragment local coordinate is unsupported: {error}"
            ))
        })?;
    }
    let reconstructed = DVec3::from_array(local_frame.origin)
        + DVec3::from_array(local_frame.basis_u) * barycentric[1]
        + DVec3::from_array(local_frame.basis_v) * barycentric[2];
    let residual = (reconstructed - point).length();
    let arithmetic_error = 16.0
        * f64::EPSILON
        * (DVec3::from_array(local_frame.origin).abs().max_element()
            + DVec3::from_array(local_frame.basis_u).abs().max_element()
            + DVec3::from_array(local_frame.basis_v).abs().max_element());
    let combined_error = event.construction_error + residual + arithmetic_error;
    if !residual.is_finite()
        || !combined_error.is_finite()
        || combined_error > events.tolerance * 0.125
    {
        return Err(invalid(
            "general Boolean fragment local-frame reconstruction exceeds the guarded event budget",
        ));
    }
    local_frame.max_roundtrip_error = local_frame.max_roundtrip_error.max(residual);
    local_frame.max_combined_event_error = local_frame.max_combined_event_error.max(combined_error);
    Ok(GeneralBooleanFragmentVertex {
        kind: GeneralBooleanFragmentVertexKind::Event(id),
        point: event.point,
        barycentric,
        uv0: interpolate_uv(triangle, barycentric)?,
    })
}

fn point_segment_distance(point: DVec2, from: DVec2, to: DVec2) -> f64 {
    let edge = to - from;
    let t = ((point - from).dot(edge) / edge.length_squared()).clamp(0.0, 1.0);
    (point - (from + edge * t)).length()
}

fn on_segment(point: DVec2, from: DVec2, to: DVec2) -> bool {
    orientation(from, to, point) == 0.0
        && point.x >= from.x.min(to.x)
        && point.x <= from.x.max(to.x)
        && point.y >= from.y.min(to.y)
        && point.y <= from.y.max(to.y)
}

fn proper_crossing(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let (ab_c, ab_d, cd_a, cd_b) = (
        orientation(a, b, c),
        orientation(a, b, d),
        orientation(c, d, a),
        orientation(c, d, b),
    );
    ab_c != 0.0
        && ab_d != 0.0
        && cd_a != 0.0
        && cd_b != 0.0
        && ab_c.is_sign_positive() != ab_d.is_sign_positive()
        && cd_a.is_sign_positive() != cd_b.is_sign_positive()
}

fn split_constraint(
    from: u32,
    to: u32,
    kind: GeneralBooleanFragmentConstraintKind,
    vertices: &[GeneralBooleanFragmentVertex],
    constraints: &mut Vec<GeneralBooleanFragmentConstraint>,
    margin: f64,
    budget: &mut Budget<'_>,
) -> Result<()> {
    let (a, b) = (p2(&vertices[from as usize]), p2(&vertices[to as usize]));
    let delta = b - a;
    if from == to || !delta.is_finite() || delta.length() <= margin {
        return Err(invalid(
            "general Boolean fragment has a degenerate constraint",
        ));
    }
    let mut split = vec![(0.0, from), (1.0, to)];
    for (index, vertex) in vertices.iter().enumerate() {
        if index == from as usize || index == to as usize {
            continue;
        }
        budget.test()?;
        let p = p2(vertex);
        if on_segment(p, a, b) {
            split.push(((p - a).dot(delta) / delta.length_squared(), index as u32));
        } else if point_segment_distance(p, a, b) <= margin {
            return Err(invalid(
                "general Boolean fragment vertex is ambiguously close to a constraint",
            ));
        }
    }
    cancellable_sort_by(
        &mut split,
        |a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)),
        budget.token,
        "fragments.constraint.split_sort",
    )?;
    for pair in split.windows(2) {
        if (pair[1].0 - pair[0].0) * delta.length() <= margin {
            return Err(invalid(
                "general Boolean fragment constraint split points are too close",
            ));
        }
        budget.constraint()?;
        constraints.push(GeneralBooleanFragmentConstraint {
            vertices: [pair[0].1, pair[1].1],
            kind,
        });
    }
    Ok(())
}

fn validate_constraints(
    vertices: &[GeneralBooleanFragmentVertex],
    constraints: &[GeneralBooleanFragmentConstraint],
    budget: &mut Budget<'_>,
) -> Result<()> {
    let mut unique = BTreeSet::new();
    for constraint in constraints {
        budget.checkpoint("fragments.constraints.unique")?;
        if !unique.insert(local_edge(constraint.vertices[0], constraint.vertices[1])) {
            return Err(invalid(
                "general Boolean fragment has duplicate or overlapping constraints",
            ));
        }
    }
    for (index, first) in constraints.iter().enumerate() {
        budget.checkpoint("fragments.constraints.pair")?;
        for second in &constraints[index + 1..] {
            budget.test()?;
            let [a, b] = first.vertices;
            let [c, d] = second.vertices;
            let (pa, pb, pc, pd) = (
                p2(&vertices[a as usize]),
                p2(&vertices[b as usize]),
                p2(&vertices[c as usize]),
                p2(&vertices[d as usize]),
            );
            if proper_crossing(pa, pb, pc, pd) {
                return Err(invalid("general Boolean fragment constraints cross without an existing canonical event"));
            }
            // An endpoint in another edge interior would have been split above;
            // a repeated collinear interval is never silently inserted.
            for (id, p) in [(a, pa), (b, pb)] {
                if id != c && id != d && on_segment(p, pc, pd) {
                    return Err(invalid("general Boolean fragment constraints overlap or have an unresolved T junction"));
                }
            }
            for (id, p) in [(c, pc), (d, pd)] {
                if id != a && id != b && on_segment(p, pa, pb) {
                    return Err(invalid("general Boolean fragment constraints overlap or have an unresolved T junction"));
                }
            }
        }
    }
    let mut cut_degree = vec![0usize; vertices.len()];
    let mut boundary_vertices = BTreeSet::new();
    for constraint in constraints {
        budget.checkpoint("fragments.constraints.graph")?;
        match constraint.kind {
            GeneralBooleanFragmentConstraintKind::SourceBoundary { .. } => {
                boundary_vertices.extend(constraint.vertices);
            }
            GeneralBooleanFragmentConstraintKind::Intersection { .. } => {
                for index in constraint.vertices {
                    cut_degree[index as usize] += 1;
                }
            }
        }
    }
    for (index, vertex) in vertices.iter().enumerate() {
        budget.checkpoint("fragments.constraints.degree")?;
        if !matches!(vertex.kind, GeneralBooleanFragmentVertexKind::Event(_)) {
            continue;
        }
        let degree = cut_degree[index];
        if (boundary_vertices.contains(&(index as u32)) && degree > 1)
            || (!boundary_vertices.contains(&(index as u32)) && degree != 2)
        {
            return Err(invalid(
                "general Boolean fragment intersection graph has a dangling or branched event",
            ));
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct CdtVertex {
    position: Point2<f64>,
    index: u32,
}

impl HasPosition for CdtVertex {
    type Scalar = f64;
    fn position(&self) -> Point2<f64> {
        self.position
    }
}

fn triangulate(
    vertices: &[GeneralBooleanFragmentVertex],
    constraints: &[GeneralBooleanFragmentConstraint],
    budget: &mut Budget<'_>,
) -> Result<Vec<GeneralBooleanFragment>> {
    let mut cdt = ConstrainedDelaunayTriangulation::<CdtVertex>::new();
    let mut handles = BTreeMap::new();
    let mut vertex_order = Vec::with_capacity(vertices.len());
    for index in 0..vertices.len() {
        budget.checkpoint("fragments.cdt.vertex_order")?;
        vertex_order.push(index);
    }
    cancellable_sort_by(
        &mut vertex_order,
        |a, b| vertices[*a].kind.cmp(&vertices[*b].kind),
        budget.token,
        "fragments.cdt.vertex_sort",
    )?;
    for (inserted_count, index) in vertex_order.into_iter().enumerate() {
        budget.checkpoint("fragments.cdt.insert")?;
        let vertex = &vertices[index];
        let p = p2(vertex);
        let handle = cdt
            .insert(CdtVertex {
                position: Point2::new(p.x, p.y),
                index: index as u32,
            })
            .map_err(|error| {
                invalid(format!(
                    "general Boolean fragment CDT insertion failed: {error}"
                ))
            })?;
        if cdt.num_vertices() != inserted_count + 1 {
            return Err(invalid(
                "general Boolean fragment CDT merged distinct symbolic vertices",
            ));
        }
        handles.insert(index, handle);
    }
    let mut constraint_order = Vec::with_capacity(constraints.len());
    for constraint in constraints {
        budget.checkpoint("fragments.cdt.constraint_order")?;
        constraint_order.push(constraint);
    }
    cancellable_sort_by(
        &mut constraint_order,
        |first, second| {
            let key = |constraint: &GeneralBooleanFragmentConstraint| {
                let a = vertices[constraint.vertices[0] as usize].kind;
                let b = vertices[constraint.vertices[1] as usize].kind;
                if a < b {
                    (a, b)
                } else {
                    (b, a)
                }
            };
            key(first).cmp(&key(second))
        },
        budget.token,
        "fragments.cdt.constraint_sort",
    )?;
    for constraint in constraint_order {
        budget.checkpoint("fragments.cdt.constraint")?;
        let [a, b] = constraint.vertices;
        let inserted = cdt.try_add_constraint(handles[&(a as usize)], handles[&(b as usize)]);
        if inserted.len() != 1
            || !cdt.exists_constraint(handles[&(a as usize)], handles[&(b as usize)])
        {
            return Err(invalid(
                "general Boolean fragment CDT did not preserve an exact pre-split constraint",
            ));
        }
    }
    let mut output = Vec::new();
    for face in cdt.inner_faces() {
        budget.fragment()?;
        let mut ids = face.vertices().map(|vertex| vertex.data().index);
        let (a, b, c) = (
            p2(&vertices[ids[0] as usize]),
            p2(&vertices[ids[1] as usize]),
            p2(&vertices[ids[2] as usize]),
        );
        let area = orientation(a, b, c) * 0.5;
        if !area.is_finite() || area <= 1024.0 * f64::EPSILON {
            return Err(invalid(
                "general Boolean fragment CDT contains a degenerate or unresolved sliver",
            ));
        }
        let smallest = (0..3).min_by_key(|index| ids[*index]).unwrap_or(0);
        ids.rotate_left(smallest);
        output.push(GeneralBooleanFragment {
            vertices: ids,
            normalized_area: area,
        });
    }
    cancellable_sort_by(
        &mut output,
        |a, b| a.vertices.cmp(&b.vertices),
        budget.token,
        "fragments.cdt.output_sort",
    )?;
    Ok(output)
}

fn strictly_inside(point: DVec2, triangle: [DVec2; 3]) -> bool {
    orientation(triangle[0], triangle[1], point) > 0.0
        && orientation(triangle[1], triangle[2], point) > 0.0
        && orientation(triangle[2], triangle[0], point) > 0.0
}

fn coverage(
    vertices: &[GeneralBooleanFragmentVertex],
    constraints: &[GeneralBooleanFragmentConstraint],
    fragments: &[GeneralBooleanFragment],
    budget: &mut Budget<'_>,
) -> Result<f64> {
    let mut incidence: BTreeMap<(u32, u32), Vec<(u32, u32)>> = BTreeMap::new();
    let mut boundary = BTreeSet::new();
    for constraint in constraints {
        budget.checkpoint("fragments.coverage.boundary")?;
        if matches!(
            constraint.kind,
            GeneralBooleanFragmentConstraintKind::SourceBoundary { .. }
        ) {
            boundary.insert(local_edge(constraint.vertices[0], constraint.vertices[1]));
        }
    }
    let mut sum = 0.0;
    for fragment in fragments {
        budget.checkpoint("fragments.coverage.incidence")?;
        sum += fragment.normalized_area;
        for index in 0..3 {
            let (a, b) = (fragment.vertices[index], fragment.vertices[(index + 1) % 3]);
            incidence.entry(local_edge(a, b)).or_default().push((a, b));
        }
    }
    for (edge, uses) in &incidence {
        budget.checkpoint("fragments.coverage.edges")?;
        if boundary.contains(edge) {
            if uses.len() != 1 {
                return Err(invalid(
                    "general Boolean fragment boundary coverage has incorrect incidence",
                ));
            }
        } else if uses.len() != 2 || uses[0].0 != uses[1].1 || uses[0].1 != uses[1].0 {
            return Err(invalid(
                "general Boolean fragment internal coverage has a gap or overlapping winding",
            ));
        }
    }
    for constraint in constraints {
        budget.checkpoint("fragments.coverage.constraints")?;
        if !incidence.contains_key(&local_edge(constraint.vertices[0], constraint.vertices[1])) {
            return Err(invalid(
                "general Boolean fragment output dropped a source constraint",
            ));
        }
    }
    for (index, first) in fragments.iter().enumerate() {
        let a = first.vertices.map(|id| p2(&vertices[id as usize]));
        for second in &fragments[index + 1..] {
            budget.test()?;
            let b = second.vertices.map(|id| p2(&vertices[id as usize]));
            if first.vertices == second.vertices
                || a.iter().any(|point| strictly_inside(*point, b))
                || b.iter().any(|point| strictly_inside(*point, a))
            {
                return Err(invalid("general Boolean fragment interiors overlap"));
            }
            for edge_a in 0..3 {
                for edge_b in 0..3 {
                    budget.checkpoint("fragments.coverage.crossings")?;
                    if proper_crossing(
                        a[edge_a],
                        a[(edge_a + 1) % 3],
                        b[edge_b],
                        b[(edge_b + 1) % 3],
                    ) {
                        return Err(invalid("general Boolean fragment edges cross"));
                    }
                }
            }
        }
    }
    let sum_error = (fragments.len() as f64 * 64.0 * f64::EPSILON).max(1.0e-12);
    if !sum.is_finite() || (sum - 0.5).abs() > sum_error {
        return Err(invalid(
            "general Boolean fragments do not cover the complete source triangle",
        ));
    }
    Ok(sum)
}

fn split_triangle(
    triangle: &GeneralBooleanTriangle,
    source_triangle_index: u32,
    event_ledger: &GeneralBooleanIntersectionLedger,
    edge_events: &EdgeEvents,
    segments: &[usize],
    budget: &mut Budget<'_>,
) -> Result<GeneralBooleanTriangleFragments> {
    budget.bytes(1, TRIANGLE_BYTES)?;
    let (mut local_frame, margin) = frame(triangle, event_ledger.tolerance)?;
    let mut event_ids = BTreeSet::new();
    for &index in segments {
        budget.checkpoint("fragments.triangle.events")?;
        event_ids.extend(event_ledger.segments[index].event_ids);
    }
    for first in 0..3 {
        budget.checkpoint("fragments.triangle.boundary")?;
        let (from, to) = edge_key(
            triangle.corner_ids[first],
            triangle.corner_ids[(first + 1) % 3],
        );
        if let Some(ids) = edge_events.get(&(triangle.operand, from, to)) {
            for id in ids {
                budget.checkpoint("fragments.triangle.edge_events")?;
                event_ids.insert(*id);
            }
        }
    }
    budget.vertices(
        3usize
            .checked_add(event_ids.len())
            .ok_or_else(|| invalid("general Boolean fragment vertex count overflow"))?,
    )?;
    let mut vertices = Vec::with_capacity(3 + event_ids.len());
    for index in 0..3 {
        let mut barycentric = [0.0; 3];
        barycentric[index] = 1.0;
        vertices.push(GeneralBooleanFragmentVertex {
            kind: GeneralBooleanFragmentVertexKind::SourceCorner(triangle.corner_ids[index]),
            point: triangle.positions[index],
            barycentric,
            uv0: interpolate_uv(triangle, barycentric)?,
        });
    }
    let mut event_indices = BTreeMap::new();
    for id in event_ids {
        budget.checkpoint("fragments.triangle.event_vertex")?;
        let index = u32::try_from(vertices.len())
            .map_err(|_| invalid("general Boolean fragment local vertex index overflow"))?;
        vertices.push(event_vertex(
            triangle,
            id,
            event_ledger,
            edge_events,
            &mut local_frame,
            margin,
        )?);
        event_indices.insert(id, index);
    }
    for (index, first) in vertices.iter().enumerate() {
        for second in &vertices[index + 1..] {
            budget.test()?;
            if (p2(first) - p2(second)).length() <= margin {
                return Err(invalid("general Boolean fragment symbolic vertices are indistinguishable in the local frame"));
            }
        }
    }
    let mut constraints = Vec::new();
    for first in 0..3 {
        let second = (first + 1) % 3;
        split_constraint(
            first as u32,
            second as u32,
            GeneralBooleanFragmentConstraintKind::SourceBoundary {
                from: triangle.corner_ids[first],
                to: triangle.corner_ids[second],
            },
            &vertices,
            &mut constraints,
            margin,
            budget,
        )?;
    }
    for &index in segments {
        let segment = &event_ledger.segments[index];
        split_constraint(
            event_indices[&segment.event_ids[0]],
            event_indices[&segment.event_ids[1]],
            GeneralBooleanFragmentConstraintKind::Intersection {
                segment_index: u32::try_from(index)
                    .map_err(|_| invalid("general Boolean fragment segment index overflow"))?,
                event_ids: segment.event_ids,
                candidate: segment.candidate,
            },
            &vertices,
            &mut constraints,
            margin,
            budget,
        )?;
    }
    cancellable_sort_by(
        &mut constraints,
        |a, b| {
            local_edge(a.vertices[0], a.vertices[1]).cmp(&local_edge(b.vertices[0], b.vertices[1]))
        },
        budget.token,
        "fragments.triangle.constraint_sort",
    )?;
    validate_constraints(&vertices, &constraints, budget)?;
    let fragments = triangulate(&vertices, &constraints, budget)?;
    let normalized_area_sum = coverage(&vertices, &constraints, &fragments, budget)?;
    Ok(GeneralBooleanTriangleFragments {
        operand: triangle.operand,
        source_triangle_index,
        source_face_id: triangle.source_face_id,
        triangle_index: triangle.triangle_index,
        material_slot: triangle.material_slot,
        frame: local_frame,
        vertices,
        constraints,
        fragments,
        normalized_area_sum,
    })
}

/// Recompute G0/G1 from immutable source meshes, then triangulate their PSLGs.
/// Serialized diagnostics are never trusted as construction authorization.
pub fn general_boolean_fragment_ledger(
    left: &Mesh,
    right: &Mesh,
    source_limits: GeneralBooleanLimits,
    event_limits: GeneralBooleanEventLimits,
    limits: GeneralBooleanFragmentLimits,
) -> Result<GeneralBooleanFragmentLedger> {
    build_fragments(left, right, source_limits, event_limits, limits, None)
}

/// Cooperative cancellation-aware constrained-fragment construction. All
/// source/event ledgers are rebuilt from immutable meshes and no partial
/// result is published after a checkpoint observes cancellation.
pub fn general_boolean_fragment_ledger_with_cancellation(
    left: &Mesh,
    right: &Mesh,
    source_limits: GeneralBooleanLimits,
    event_limits: GeneralBooleanEventLimits,
    limits: GeneralBooleanFragmentLimits,
    token: &AtomicBool,
) -> Result<GeneralBooleanFragmentLedger> {
    build_fragments(
        left,
        right,
        source_limits,
        event_limits,
        limits,
        Some(token),
    )
}

fn build_fragments(
    left: &Mesh,
    right: &Mesh,
    source_limits: GeneralBooleanLimits,
    event_limits: GeneralBooleanEventLimits,
    limits: GeneralBooleanFragmentLimits,
    token: Option<&AtomicBool>,
) -> Result<GeneralBooleanFragmentLedger> {
    checkpoint(token, "fragments.start")?;
    let mut budget = Budget::with_token(limits, token)?;
    let source = match token {
        Some(token) => general_boolean_ledger_with_cancellation(left, right, source_limits, token)?,
        None => general_boolean_ledger(left, right, source_limits)?,
    };
    checkpoint(token, "fragments.source_complete")?;
    let events = match token {
        Some(token) => general_boolean_intersection_ledger_with_cancellation(
            left,
            right,
            source_limits,
            event_limits,
            token,
        )?,
        None => general_boolean_intersection_ledger(left, right, source_limits, event_limits)?,
    };
    checkpoint(token, "fragments.events_complete")?;
    // Weighted reservations include fresh ledgers and serialized identity
    // buffers. They are deterministic accounting, not measured allocator/RSS.
    let source_count = source
        .left
        .triangles
        .len()
        .checked_add(source.right.triangles.len())
        .ok_or_else(|| invalid("general Boolean fragment source count overflow"))?;
    budget.bytes(source_count, 4096)?;
    budget.bytes(events.events.len(), 4096)?;
    budget.bytes(events.segments.len(), 4096)?;
    let source_triangle_digest = json_digest(
        &(&source.left.triangles, &source.right.triangles),
        token,
        "fragments.source_digest",
    )?;
    if source_triangle_digest != events.source_triangle_digest {
        return Err(invalid(
            "general Boolean fragment fresh source/event identities disagree",
        ));
    }
    let event_ledger_digest = json_digest(&events, token, "fragments.event_digest")?;
    let (edges, segments) = incidence(&events, &mut budget)?;
    let mut triangles = Vec::new();
    for source in [&source.left, &source.right] {
        checkpoint(token, "fragments.triangles.operand")?;
        for (index, triangle) in source.triangles.iter().enumerate() {
            checkpoint(token, "fragments.triangles.item")?;
            let index = u32::try_from(index)
                .map_err(|_| invalid("general Boolean fragment source index overflow"))?;
            let triangle_segments = segments
                .get(&(triangle.operand, index))
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            triangles.push(split_triangle(
                triangle,
                index,
                &events,
                &edges,
                triangle_segments,
                &mut budget,
            )?);
        }
    }
    checkpoint(token, "fragments.publish")?;
    Ok(GeneralBooleanFragmentLedger {
        source_triangle_digest,
        event_ledger_digest,
        tolerance: events.tolerance,
        triangles,
        vertex_count: budget.vertices,
        constraint_count: budget.constraints,
        fragment_count: budget.fragments,
        planar_tests: budget.planar_tests,
        geometry_bytes: budget.bytes,
        complete: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean_cancellation::{set_test_cancel_after, set_test_cancel_in_stage};

    fn next_permutation(order: &mut [usize]) -> bool {
        let Some(pivot) = (0..order.len().saturating_sub(1))
            .rev()
            .find(|index| order[*index] < order[*index + 1])
        else {
            return false;
        };
        let successor = (pivot + 1..order.len())
            .rev()
            .find(|index| order[pivot] < order[*index])
            .unwrap();
        order.swap(pivot, successor);
        order[pivot + 1..].reverse();
        true
    }

    fn vertex(
        beta: f64,
        gamma: f64,
        kind: GeneralBooleanFragmentVertexKind,
    ) -> GeneralBooleanFragmentVertex {
        GeneralBooleanFragmentVertex {
            kind,
            point: [beta, gamma, 0.0],
            barycentric: [1.0 - beta - gamma, beta, gamma],
            uv0: None,
        }
    }

    fn boundary_constraints() -> Vec<GeneralBooleanFragmentConstraint> {
        [
            (
                0,
                1,
                GeneralBooleanFragmentConstraintKind::SourceBoundary {
                    from: ComponentId(1),
                    to: ComponentId(2),
                },
            ),
            (
                1,
                2,
                GeneralBooleanFragmentConstraintKind::SourceBoundary {
                    from: ComponentId(2),
                    to: ComponentId(3),
                },
            ),
            (
                2,
                0,
                GeneralBooleanFragmentConstraintKind::SourceBoundary {
                    from: ComponentId(3),
                    to: ComponentId(1),
                },
            ),
        ]
        .into_iter()
        .map(|(from, to, kind)| GeneralBooleanFragmentConstraint {
            vertices: [from, to],
            kind,
        })
        .collect()
    }

    #[test]
    fn cdt_is_stable_under_constraint_insertion_and_endpoint_reversal() {
        let vertices = vec![
            vertex(
                0.0,
                0.0,
                GeneralBooleanFragmentVertexKind::SourceCorner(ComponentId(1)),
            ),
            vertex(
                1.0,
                0.0,
                GeneralBooleanFragmentVertexKind::SourceCorner(ComponentId(2)),
            ),
            vertex(
                0.0,
                1.0,
                GeneralBooleanFragmentVertexKind::SourceCorner(ComponentId(3)),
            ),
            vertex(0.2, 0.2, GeneralBooleanFragmentVertexKind::Event(10)),
            vertex(0.6, 0.2, GeneralBooleanFragmentVertexKind::Event(11)),
            vertex(0.2, 0.6, GeneralBooleanFragmentVertexKind::Event(12)),
        ];
        let mut first = boundary_constraints();
        first.extend([
            GeneralBooleanFragmentConstraint {
                vertices: [3, 4],
                kind: GeneralBooleanFragmentConstraintKind::Intersection {
                    segment_index: 0,
                    event_ids: [10, 11],
                    candidate: GeneralBooleanCandidate {
                        left_triangle: 0,
                        right_triangle: 0,
                    },
                },
            },
            GeneralBooleanFragmentConstraint {
                vertices: [4, 5],
                kind: GeneralBooleanFragmentConstraintKind::Intersection {
                    segment_index: 1,
                    event_ids: [11, 12],
                    candidate: GeneralBooleanCandidate {
                        left_triangle: 0,
                        right_triangle: 0,
                    },
                },
            },
            GeneralBooleanFragmentConstraint {
                vertices: [5, 3],
                kind: GeneralBooleanFragmentConstraintKind::Intersection {
                    segment_index: 2,
                    event_ids: [12, 10],
                    candidate: GeneralBooleanCandidate {
                        left_triangle: 0,
                        right_triangle: 0,
                    },
                },
            },
        ]);
        let mut second = first.clone();
        second.reverse();
        for constraint in &mut second {
            constraint.vertices.swap(0, 1);
        }
        let mut first_budget = Budget::new(GeneralBooleanFragmentLimits::default()).unwrap();
        validate_constraints(&vertices, &first, &mut first_budget).unwrap();
        let mut second_budget = Budget::new(GeneralBooleanFragmentLimits::default()).unwrap();
        validate_constraints(&vertices, &second, &mut second_budget).unwrap();
        let first_fragments = triangulate(&vertices, &first, &mut first_budget).unwrap();
        let second_fragments = triangulate(&vertices, &second, &mut second_budget).unwrap();
        assert_eq!(first_fragments, second_fragments);
        let order = [5, 2, 4, 1, 3, 0];
        let permuted = order.map(|index| vertices[index].clone());
        let mut inverse = [0_u32; 6];
        for (new, old) in order.into_iter().enumerate() {
            inverse[old] = new as u32;
        }
        let mut permuted_constraints = second.clone();
        for constraint in &mut permuted_constraints {
            constraint.vertices = constraint.vertices.map(|old| inverse[old as usize]);
        }
        let mut permuted_budget = Budget::new(GeneralBooleanFragmentLimits::default()).unwrap();
        validate_constraints(&permuted, &permuted_constraints, &mut permuted_budget).unwrap();
        let permuted_fragments =
            triangulate(&permuted, &permuted_constraints, &mut permuted_budget).unwrap();
        let canonical = |table: &[GeneralBooleanFragmentVertex],
                         fragments: &[GeneralBooleanFragment]| {
            let mut result = fragments
                .iter()
                .map(|fragment| {
                    let mut kinds = fragment.vertices.map(|index| table[index as usize].kind);
                    let smallest = (0..3).min_by_key(|index| kinds[*index]).unwrap();
                    kinds.rotate_left(smallest);
                    kinds
                })
                .collect::<Vec<_>>();
            result.sort();
            result
        };
        assert_eq!(
            canonical(&vertices, &first_fragments),
            canonical(&permuted, &permuted_fragments)
        );
        let expected = canonical(&vertices, &first_fragments);
        let mut node_order = [0, 1, 2, 3, 4, 5];
        let mut node_cases = 0;
        loop {
            let table = node_order.map(|index| vertices[index].clone());
            let mut inverse = [0_u32; 6];
            for (new, old) in node_order.into_iter().enumerate() {
                inverse[old] = new as u32;
            }
            let mut constraints = first.clone();
            for (index, constraint) in constraints.iter_mut().enumerate() {
                constraint.vertices = constraint.vertices.map(|old| inverse[old as usize]);
                if node_cases & (1 << index) != 0 {
                    constraint.vertices.reverse();
                }
            }
            let mut work = Budget::new(GeneralBooleanFragmentLimits::default()).unwrap();
            validate_constraints(&table, &constraints, &mut work).unwrap();
            let actual = triangulate(&table, &constraints, &mut work).unwrap();
            assert_eq!(
                canonical(&table, &actual),
                expected,
                "node case {node_cases}"
            );
            coverage(&table, &constraints, &actual, &mut work).unwrap();
            node_cases += 1;
            if !next_permutation(&mut node_order) {
                break;
            }
        }
        assert_eq!(node_cases, 720);

        let mut constraint_order = [0, 1, 2, 3, 4, 5];
        let mut constraint_cases = 0;
        loop {
            let mut constraints = constraint_order.map(|index| first[index].clone());
            for (index, constraint) in constraints.iter_mut().enumerate() {
                if constraint_cases & (1 << index) != 0 {
                    constraint.vertices.reverse();
                }
            }
            let mut work = Budget::new(GeneralBooleanFragmentLimits::default()).unwrap();
            validate_constraints(&vertices, &constraints, &mut work).unwrap();
            let actual = triangulate(&vertices, &constraints, &mut work).unwrap();
            assert_eq!(
                canonical(&vertices, &actual),
                expected,
                "constraint case {constraint_cases}"
            );
            coverage(&vertices, &constraints, &actual, &mut work).unwrap();
            constraint_cases += 1;
            if !next_permutation(&mut constraint_order) {
                break;
            }
        }
        assert_eq!(constraint_cases, 720);
        coverage(
            &permuted,
            &permuted_constraints,
            &permuted_fragments,
            &mut permuted_budget,
        )
        .unwrap();
        assert!(
            (first_fragments
                .iter()
                .map(|fragment| fragment.normalized_area)
                .sum::<f64>()
                - 0.5)
                .abs()
                < 1.0e-12
        );
    }

    #[test]
    fn unresolved_crossing_and_duplicate_constraints_reject_before_cdt() {
        let vertices = vec![
            vertex(
                0.0,
                0.0,
                GeneralBooleanFragmentVertexKind::SourceCorner(ComponentId(1)),
            ),
            vertex(
                1.0,
                0.0,
                GeneralBooleanFragmentVertexKind::SourceCorner(ComponentId(2)),
            ),
            vertex(
                0.0,
                1.0,
                GeneralBooleanFragmentVertexKind::SourceCorner(ComponentId(3)),
            ),
            vertex(0.1, 0.1, GeneralBooleanFragmentVertexKind::Event(10)),
            vertex(0.5, 0.1, GeneralBooleanFragmentVertexKind::Event(11)),
            vertex(0.1, 0.5, GeneralBooleanFragmentVertexKind::Event(12)),
            vertex(0.4, 0.4, GeneralBooleanFragmentVertexKind::Event(13)),
        ];
        let mut crossing = boundary_constraints();
        crossing.extend([
            GeneralBooleanFragmentConstraint {
                vertices: [3, 6],
                kind: GeneralBooleanFragmentConstraintKind::Intersection {
                    segment_index: 0,
                    event_ids: [10, 13],
                    candidate: GeneralBooleanCandidate {
                        left_triangle: 0,
                        right_triangle: 0,
                    },
                },
            },
            GeneralBooleanFragmentConstraint {
                vertices: [4, 5],
                kind: GeneralBooleanFragmentConstraintKind::Intersection {
                    segment_index: 1,
                    event_ids: [11, 12],
                    candidate: GeneralBooleanCandidate {
                        left_triangle: 0,
                        right_triangle: 0,
                    },
                },
            },
        ]);
        let mut budget = Budget::new(GeneralBooleanFragmentLimits::default()).unwrap();
        let error = validate_constraints(&vertices, &crossing, &mut budget).unwrap_err();
        assert!(error.to_string().contains("cross") || error.to_string().contains("duplicate"));
        let mut duplicate = boundary_constraints();
        duplicate.push(duplicate[0].clone());
        let error = validate_constraints(&vertices, &duplicate, &mut budget).unwrap_err();
        assert!(error.to_string().contains("duplicate"));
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
            "name": "fragment cancellation tetrahedron",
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
    fn cancellation_at_fragment_stages_leaves_sources_and_allocators_unchanged() {
        let left = tetrahedron(0.0);
        let right = tetrahedron(0.25);
        let before = serde_json::to_vec(&(&left, &right)).unwrap();
        let stages = [
            ("fragments.source_digest", 2),
            ("fragments.event_digest", 2),
            ("fragments.incidence.segment", 1),
            ("fragments.triangle.edge_events", 0),
            ("fragments.triangle.event_vertex", 1),
            ("fragments.triangle.boundary", 1),
            ("fragments.constraint.split_sort", 1),
            ("fragments.constraints.unique", 1),
            ("fragments.constraints.pair", 1),
            ("fragments.constraints.graph", 1),
            ("fragments.constraints.degree", 1),
            ("fragments.cdt.vertex_order", 1),
            ("fragments.cdt.vertex_sort", 1),
            ("fragments.cdt.insert", 1),
            ("fragments.cdt.constraint_order", 1),
            ("fragments.cdt.constraint_sort", 1),
            ("fragments.cdt.constraint", 1),
            ("fragments.cdt.output_sort", 1),
            ("fragments.coverage.boundary", 1),
            ("fragments.coverage.incidence", 1),
            ("fragments.coverage.edges", 1),
            ("fragments.coverage.constraints", 1),
            ("fragments.coverage.crossings", 1),
            ("fragments.publish", 0),
        ];
        for (stage, count) in stages {
            let token = AtomicBool::new(false);
            set_test_cancel_in_stage(stage, count);
            let error = general_boolean_fragment_ledger_with_cancellation(
                &left,
                &right,
                GeneralBooleanLimits::default(),
                GeneralBooleanEventLimits::default(),
                GeneralBooleanFragmentLimits::default(),
                &token,
            )
            .unwrap_err();
            set_test_cancel_after(None);
            assert!(error.to_string().contains(stage), "{stage}: {error}");
            assert!(token.load(std::sync::atomic::Ordering::Acquire));
            assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);
        }
        let token = AtomicBool::new(false);
        let ordinary = general_boolean_fragment_ledger(
            &left,
            &right,
            GeneralBooleanLimits::default(),
            GeneralBooleanEventLimits::default(),
            GeneralBooleanFragmentLimits::default(),
        )
        .unwrap();
        let cooperative = general_boolean_fragment_ledger_with_cancellation(
            &left,
            &right,
            GeneralBooleanLimits::default(),
            GeneralBooleanEventLimits::default(),
            GeneralBooleanFragmentLimits::default(),
            &token,
        )
        .unwrap();
        assert_eq!(
            serde_json::to_vec(&ordinary).unwrap(),
            serde_json::to_vec(&cooperative).unwrap()
        );
    }
}
