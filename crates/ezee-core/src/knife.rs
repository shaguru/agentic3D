//! Explicit boundary-to-boundary cuts through convex planar source faces.
use crate::{ComponentId, EdgeRef, EzeeError, Face, Mesh, Result, TopologyChange, Vertex};
use glam::{DVec2, DVec3, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum KnifePoint {
    Vertex {
        vertex_id: ComponentId,
    },
    Edge {
        edge: EdgeRef,
        /// Strictly inside (0,1), measured from the lower endpoint ID.
        position: f32,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KnifeCut {
    pub face_id: ComponentId,
    pub start: KnifePoint,
    pub end: KnifePoint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum PointKey {
    Vertex(ComponentId),
    Edge(EdgeRef, u32),
}

#[derive(Clone)]
struct Corner {
    id: ComponentId,
    uv: Option<[f32; 2]>,
    normal: Option<[f32; 3]>,
}

fn invalid(message: impl Into<String>) -> EzeeError {
    EzeeError::InvalidArgument(message.into())
}

impl Mesh {
    /// Split explicit convex planar source faces with boundary-to-boundary
    /// chords. Edge points are shared across every incident source face while
    /// UVs and normals are interpolated independently on each face's corners.
    /// Chords may share endpoints, intersect internally, and span source faces.
    /// Neighbor faces receive the same split vertices and are triangulated if
    /// necessary to retain them without unsupported collinear polygons.
    pub fn knife(&mut self, cuts: &[KnifeCut]) -> Result<TopologyChange> {
        self.validate()?;
        if !(1..=2048).contains(&cuts.len()) {
            return Err(invalid("knife requires 1–2048 explicit source-face cuts"));
        }
        let faces: BTreeMap<_, _> = self.faces.iter().map(|face| (face.id, face)).collect();
        let mut face_cuts = BTreeMap::<ComponentId, BTreeSet<(PointKey, PointKey)>>::new();
        let mut edge_points = BTreeMap::<EdgeRef, BTreeSet<u32>>::new();
        let mut point_ids = BTreeMap::new();
        for cut in cuts {
            let face = faces
                .get(&cut.face_id)
                .ok_or(EzeeError::FaceNotFound(cut.face_id.0))?;
            let mut endpoints = [point_key(&cut.start, face)?, point_key(&cut.end, face)?];
            endpoints.sort_unstable();
            if endpoints[0] == endpoints[1] {
                return Err(invalid(
                    "knife endpoints must be distinct source boundary points",
                ));
            }
            for index in 0..face.vertices.len() {
                let edge = EdgeRef::new(
                    face.vertices[index],
                    face.vertices[(index + 1) % face.vertices.len()],
                )?;
                if endpoints.iter().all(|point| on_source_edge(*point, edge)) {
                    return Err(invalid(
                        "knife must cross a source face, not follow its existing boundary",
                    ));
                }
            }
            let chords = face_cuts.entry(cut.face_id).or_default();
            if !chords.insert((endpoints[0], endpoints[1])) {
                return Err(invalid("knife contains a duplicate source-face cut"));
            }
            if chords.len() > 128 {
                return Err(invalid("knife supports at most 128 cuts per source face"));
            }
            for point in endpoints {
                match point {
                    PointKey::Vertex(id) => {
                        point_ids.insert(point, id);
                    }
                    PointKey::Edge(edge, bits) => {
                        let points = edge_points.entry(edge).or_default();
                        points.insert(bits);
                        if points.len() > 64 {
                            return Err(invalid(
                                "knife supports at most 64 distinct points per source edge",
                            ));
                        }
                    }
                }
            }
        }
        let source_positions: BTreeMap<_, _> = self
            .vertices
            .iter()
            .map(|vertex| (vertex.id, DVec3::from_array(vertex.position.map(f64::from))))
            .collect();
        let mut candidate = self.clone();
        let mut change = TopologyChange::default();
        let mut intersection_budget = IntersectionBudget::default();
        let mut inserted = BTreeMap::<EdgeRef, Vec<(u32, ComponentId)>>::new();
        for (edge, points) in &edge_points {
            let (a, b) = (source_positions[&edge.from], source_positions[&edge.to]);
            let mut previous = a.as_vec3().to_array();
            let mut entries = Vec::with_capacity(points.len());
            for bits in points {
                let t = f64::from(f32::from_bits(*bits));
                let position = (a + (b - a) * t).as_vec3().to_array();
                if position.iter().any(|value| !value.is_finite())
                    || position == previous
                    || position == b.as_vec3().to_array()
                {
                    return Err(invalid("knife edge points collapse at source f32 precision; use existing vertices or separate the points"));
                }
                let id = candidate.allocate()?;
                candidate.vertices.push(Vertex { id, position });
                point_ids.insert(PointKey::Edge(*edge, *bits), id);
                entries.push((*bits, id));
                change.created_vertices.push(id);
                previous = position;
            }
            let ids: Vec<_> = entries.iter().map(|(_, id)| *id).collect();
            let mut chain = vec![edge.from];
            chain.extend(ids.iter().copied());
            chain.push(edge.to);
            let replacements = chain
                .windows(2)
                .map(|pair| EdgeRef::new(pair[0], pair[1]))
                .collect::<Result<Vec<_>>>()?;
            if ids.len() == 1 {
                change.split_edges.push(crate::EdgeSplit {
                    original: *edge,
                    vertex: ids[0],
                    replacements: [replacements[0], replacements[1]],
                });
            } else {
                change.edge_chains.push(crate::EdgeChainSplit {
                    original: *edge,
                    vertices: ids,
                    replacements,
                });
            }
            change.removed_edges.push(*edge);
            inserted.insert(*edge, entries);
        }
        let mut replacements = Vec::new();
        for (face_id, face) in &faces {
            let touched = face_cuts.contains_key(face_id)
                || (0..face.vertices.len()).any(|index| {
                    inserted.contains_key(
                        &EdgeRef::new(
                            face.vertices[index],
                            face.vertices[(index + 1) % face.vertices.len()],
                        )
                        .expect("validated source edge"),
                    )
                });
            if !touched {
                continue;
            }
            let mut corners = Vec::new();
            for index in 0..face.vertices.len() {
                let vertex = face.vertices[index];
                corners.push(corner(self, face, index, vertex, None)?);
                let edge = EdgeRef::new(vertex, face.vertices[(index + 1) % face.vertices.len()])?;
                if let Some(entries) = inserted.get(&edge) {
                    if vertex == edge.from {
                        for (bits, id) in entries {
                            corners.push(corner(
                                self,
                                face,
                                index,
                                *id,
                                Some(f64::from(f32::from_bits(*bits))),
                            )?);
                        }
                    } else {
                        for (bits, id) in entries.iter().rev() {
                            corners.push(corner(
                                self,
                                face,
                                index,
                                *id,
                                Some(1.0 - f64::from(f32::from_bits(*bits))),
                            )?);
                        }
                    }
                }
            }
            if corners.len() > 256 {
                return Err(invalid(
                    "knife supports at most 256 expanded boundary corners per touched source face",
                ));
            }
            let indices: BTreeMap<_, _> = corners
                .iter()
                .enumerate()
                .map(|(index, corner)| (corner.id, index))
                .collect();
            let chords: Vec<_> = face_cuts
                .get(face_id)
                .into_iter()
                .flatten()
                .map(|(start, end)| {
                    let mut pair = [indices[&point_ids[start]], indices[&point_ids[end]]];
                    pair.sort_unstable();
                    pair
                })
                .collect();
            let crossing = chords.iter().copied().enumerate().any(|(index, [a, b])| {
                chords[..index].iter().copied().any(|[c, d]| {
                    ![a, b].iter().any(|point| *point == c || *point == d)
                        && ((a < c && c < b) != (a < d && d < b))
                })
            });
            let normal = self.normal(face)?.as_dvec3();
            let polygons = if crossing {
                intersecting_polygons(
                    self,
                    &mut candidate,
                    face,
                    &mut corners,
                    &chords,
                    normal,
                    &mut change,
                    &mut intersection_budget,
                )?
            } else {
                // Preserve the exact legacy ordering, IDs and polygon decisions
                // for the existing nonintersecting operation.
                let mut polygons = vec![(0..corners.len()).collect::<Vec<_>>()];
                for [a, b] in &chords {
                    let at = polygons
                        .iter()
                        .position(|polygon| polygon.contains(a) && polygon.contains(b))
                        .ok_or_else(|| {
                            invalid("knife cuts cannot be resolved into simple face regions")
                        })?;
                    let polygon = polygons.remove(at);
                    let mut first = polygon.iter().position(|index| index == a).unwrap();
                    let mut second = polygon.iter().position(|index| index == b).unwrap();
                    if first > second {
                        std::mem::swap(&mut first, &mut second);
                    }
                    let left = polygon[first..=second].to_vec();
                    let mut right = polygon[second..].to_vec();
                    right.extend_from_slice(&polygon[..=first]);
                    if left.len() < 3 || right.len() < 3 {
                        return Err(invalid("knife would create a degenerate child face"));
                    }
                    polygons.insert(at, right);
                    polygons.insert(at, left);
                    change
                        .selected_edges
                        .push(EdgeRef::new(corners[*a].id, corners[*b].id)?);
                }
                polygons
            };
            let mut children = Vec::new();
            for polygon in polygons {
                for polygon in valid_polygons(&candidate, &corners, &polygon, normal, *face_id)? {
                    let id = candidate.allocate()?;
                    candidate.faces.push(Face {
                        id,
                        vertices: polygon.iter().map(|index| corners[*index].id).collect(),
                        material_slot: face.material_slot,
                    });
                    if self.uv0.contains_key(face_id) {
                        candidate.uv0.insert(
                            id,
                            polygon
                                .iter()
                                .map(|index| corners[*index].uv.unwrap())
                                .collect(),
                        );
                    }
                    if self.corner_normals.contains_key(face_id) {
                        candidate.corner_normals.insert(
                            id,
                            polygon
                                .iter()
                                .map(|index| corners[*index].normal.unwrap())
                                .collect(),
                        );
                    }
                    children.push(id);
                    change.created_faces.push(id);
                    if face_cuts.contains_key(face_id) {
                        change.selected_faces.push(id);
                    }
                }
            }
            change.face_remap.insert(*face_id, children);
            change.removed_faces.push(*face_id);
            replacements.push(*face_id);
        }
        let replaced: BTreeSet<_> = replacements.into_iter().collect();
        candidate.faces.retain(|face| !replaced.contains(&face.id));
        candidate.uv0.retain(|id, _| !replaced.contains(id));
        candidate
            .corner_normals
            .retain(|id, _| !replaced.contains(id));
        change.selected_edges.sort_unstable();
        change.selected_edges.dedup();
        candidate.prune_named_uv_sets()?;
        candidate.validate()?;
        *self = candidate;
        Ok(change)
    }
}

fn point_key(point: &KnifePoint, face: &Face) -> Result<PointKey> {
    match point {
        KnifePoint::Vertex { vertex_id } => {
            if !face.vertices.contains(vertex_id) {
                return Err(invalid(format!(
                    "knife vertex {} is not on source face {}",
                    vertex_id.0, face.id.0
                )));
            }
            Ok(PointKey::Vertex(*vertex_id))
        }
        KnifePoint::Edge { edge, position } => {
            if !position.is_finite() || *position <= 0.0 || *position >= 1.0 {
                return Err(invalid("knife edge position must be finite and strictly in (0,1); use a vertex endpoint for 0 or 1"));
            }
            let edge = EdgeRef::new(edge.from, edge.to)?;
            if !(0..face.vertices.len()).any(|index| {
                EdgeRef::new(
                    face.vertices[index],
                    face.vertices[(index + 1) % face.vertices.len()],
                )
                .ok()
                    == Some(edge)
            }) {
                return Err(invalid(format!(
                    "knife edge {}–{} is not on source face {}",
                    edge.from.0, edge.to.0, face.id.0
                )));
            }
            Ok(PointKey::Edge(edge, position.to_bits()))
        }
    }
}

fn on_source_edge(point: PointKey, edge: EdgeRef) -> bool {
    match point {
        PointKey::Vertex(id) => id == edge.from || id == edge.to,
        PointKey::Edge(other, _) => other == edge,
    }
}

fn corner(
    mesh: &Mesh,
    face: &Face,
    index: usize,
    id: ComponentId,
    t: Option<f64>,
) -> Result<Corner> {
    let next = (index + 1) % face.vertices.len();
    let uv = mesh.uv0.get(&face.id).map(|values| {
        t.map_or(values[index], |t| {
            std::array::from_fn(|axis| {
                (f64::from(values[index][axis]) * (1.0 - t) + f64::from(values[next][axis]) * t)
                    as f32
            })
        })
    });
    let normal = mesh
        .corner_normals
        .get(&face.id)
        .map(|values| -> Result<[f32; 3]> {
            let Some(t) = t else {
                return Ok(values[index]);
            };
            let value = Vec3::from(values[index]).as_dvec3() * (1.0 - t)
                + Vec3::from(values[next]).as_dvec3() * t;
            if !value.is_finite() || value.length_squared() <= 1.0e-20 {
                return Err(invalid(format!(
                    "knife interpolated corner normal cancels on source face {}",
                    face.id.0
                )));
            }
            Ok(value.normalize().as_vec3().to_array())
        })
        .transpose()?;
    Ok(Corner { id, uv, normal })
}

const MAX_FACE_INTERSECTIONS: usize = 512;
const MAX_COMMAND_INTERSECTIONS: usize = 4096;
const MAX_FACE_GRAPH_EDGES: usize = 4096;
const MAX_PAIR_CHECKS: usize = 131_072;

#[derive(Default)]
struct IntersectionBudget {
    vertices: usize,
    pairs: usize,
}

#[derive(Clone, Copy)]
struct Projection {
    axes: [usize; 2],
    sign: f64,
}
impl Projection {
    fn new(normal: DVec3) -> Self {
        let n = normal.abs();
        if n.z >= n.x && n.z >= n.y {
            Self {
                axes: [0, 1],
                sign: normal.z.signum(),
            }
        } else if n.x >= n.y {
            Self {
                axes: [1, 2],
                sign: normal.x.signum(),
            }
        } else {
            Self {
                axes: [2, 0],
                sign: normal.y.signum(),
            }
        }
    }
    fn point(self, p: DVec3) -> DVec2 {
        DVec2::new(p[self.axes[0]], p[self.axes[1]] * self.sign)
    }
}

fn orient2(a: DVec2, b: DVec2, c: DVec2) -> f64 {
    robust::orient2d(
        robust::Coord { x: a.x, y: a.y },
        robust::Coord { x: b.x, y: b.y },
        robust::Coord { x: c.x, y: c.y },
    )
}

/// Nonoverlapping floating-point expansions retain the exact binary rational
/// value of products/sums of stored f32 endpoints. In particular, multiway
/// crossings are certified by exact homogeneous equality, never distance-only
/// welding. Products here have degree at most six in bounded source inputs.
#[derive(Clone)]
struct Expansion(Vec<f64>);
impl Expansion {
    fn scalar(x: f64) -> Self {
        if x == 0.0 {
            Self(Vec::new())
        } else {
            Self(vec![x])
        }
    }
    fn grow(&mut self, x: f64) {
        let mut q = x;
        let mut out = Vec::with_capacity(self.0.len() + 1);
        for a in &self.0 {
            let sum = q + *a;
            let b_virtual = sum - q;
            let error = (q - (sum - b_virtual)) + (*a - b_virtual);
            if error != 0.0 {
                out.push(error);
            }
            q = sum;
        }
        if q != 0.0 {
            out.push(q);
        }
        self.0 = out;
    }
    fn add(&self, b: &Self) -> Self {
        let mut out = self.clone();
        for x in &b.0 {
            out.grow(*x);
        }
        out
    }
    fn neg(&self) -> Self {
        Self(self.0.iter().map(|x| -x).collect())
    }
    fn sub(&self, b: &Self) -> Self {
        self.add(&b.neg())
    }
    fn mul(&self, b: &Self) -> Self {
        let mut out = Self(Vec::new());
        for a in &self.0 {
            for b in &b.0 {
                let product = a * b;
                let error = a.mul_add(*b, -product);
                if error != 0.0 {
                    out.grow(error);
                }
                if product != 0.0 {
                    out.grow(product);
                }
            }
        }
        out
    }
    fn estimate(&self) -> f64 {
        self.0.iter().sum()
    }
    fn zero(&self) -> bool {
        self.0.is_empty()
    }
    fn usable(&self) -> bool {
        self.0.len() <= 128 && self.0.iter().all(|v| v.is_finite())
    }
}

#[derive(Clone)]
struct ExactCrossing {
    x: Expansion,
    y: Expansion,
    w: Expansion,
}
impl ExactCrossing {
    fn of(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> Result<Self> {
        let line = |a: DVec2, b: DVec2| {
            let [ax, ay, bx, by] = [a.x, a.y, b.x, b.y].map(Expansion::scalar);
            [ay.sub(&by), bx.sub(&ax), ax.mul(&by).sub(&ay.mul(&bx))]
        };
        let l = line(a, b);
        let m = line(c, d);
        let result = Self {
            x: l[1].mul(&m[2]).sub(&l[2].mul(&m[1])),
            y: l[2].mul(&m[0]).sub(&l[0].mul(&m[2])),
            w: l[0].mul(&m[1]).sub(&l[1].mul(&m[0])),
        };
        if result.w.zero() || ![&result.x, &result.y, &result.w].iter().all(|v| v.usable()) {
            return Err(invalid(
                "knife intersection arithmetic is singular or exceeds its exact expansion bound",
            ));
        }
        Ok(result)
    }
    fn point(&self) -> Result<DVec2> {
        let point = DVec2::new(
            self.x.estimate() / self.w.estimate(),
            self.y.estimate() / self.w.estimate(),
        );
        if !point.is_finite() {
            return Err(invalid("knife intersection is nonfinite"));
        }
        Ok(point)
    }
    fn equals(&self, b: &Self) -> Result<bool> {
        let x = self.x.mul(&b.w).sub(&b.x.mul(&self.w));
        let y = self.y.mul(&b.w).sub(&b.y.mul(&self.w));
        if !x.usable() || !y.usable() {
            return Err(invalid(
                "knife multiway certification exceeds its exact expansion bound",
            ));
        }
        Ok(x.zero() && y.zero())
    }
}

struct CrossingNode {
    exact: ExactCrossing,
    point: DVec2,
    chords: BTreeSet<usize>,
}

/// Build bounded faces of the complete planar chord arrangement. The legacy
/// operation calls this only when source boundary order proves a proper
/// interior crossing exists.
#[allow(clippy::too_many_arguments)]
fn intersecting_polygons(
    source: &Mesh,
    candidate: &mut Mesh,
    face: &Face,
    corners: &mut Vec<Corner>,
    chords: &[[usize; 2]],
    normal: DVec3,
    change: &mut TopologyChange,
    budget: &mut IntersectionBudget,
) -> Result<Vec<Vec<usize>>> {
    let projection = Projection::new(normal);
    let boundary_count = corners.len();
    let positions: BTreeMap<_, _> = candidate
        .vertices
        .iter()
        .map(|v| (v.id, v.position))
        .collect();
    // Canonicalize signed zero for position identity without treating nearby
    // coordinates as equal. Separate source faces keep independent sets.
    let position_key = |p: [f32; 3]| p.map(|v| if v == 0.0 { 0 } else { v.to_bits() });
    let mut occupied: BTreeSet<_> = corners
        .iter()
        .map(|c| position_key(positions[&c.id]))
        .collect();
    let mut points: Vec<_> = corners
        .iter()
        .map(|c| projection.point(Vec3::from(positions[&c.id]).as_dvec3()))
        .collect();
    let origin = points[0];
    let extent = points
        .iter()
        .map(|p| p.distance(origin))
        .fold(0.0_f64, f64::max);
    let separation = extent * 1e-10;
    let mut crossings = Vec::<CrossingNode>::new();
    for (index, [a, b]) in chords.iter().copied().enumerate() {
        for (other, [c, d]) in chords[..index].iter().copied().enumerate() {
            budget.pairs += 1;
            if budget.pairs > MAX_PAIR_CHECKS {
                return Err(invalid(
                    "knife exceeds 131072 intersection pair checks per command",
                ));
            }
            let [pa, pb, pc, pd] = [a, b, c, d].map(|i| points[i]);
            let [o0, o1, o2, o3] = [
                orient2(pa, pb, pc),
                orient2(pa, pb, pd),
                orient2(pc, pd, pa),
                orient2(pc, pd, pb),
            ];
            if [a, b].iter().any(|v| *v == c || *v == d) {
                if o0 == 0.0 && o1 == 0.0 {
                    return Err(invalid("knife contains overlapping collinear cuts"));
                }
                continue;
            }
            let expected = (a < c && c < b) != (a < d && d < b);
            let proper = o0 != 0.0
                && o1 != 0.0
                && o2 != 0.0
                && o3 != 0.0
                && o0.is_sign_positive() != o1.is_sign_positive()
                && o2.is_sign_positive() != o3.is_sign_positive();
            if expected != proper {
                return Err(invalid(
                    "knife crossing is ambiguous or degenerate at source precision",
                ));
            }
            if !proper {
                continue;
            }
            let cross = (pb - pa).perp_dot(pd - pc).abs();
            if cross <= (pb - pa).length() * (pd - pc).length() * 1e-10 {
                return Err(invalid(
                    "knife crossing angle is too small to resolve safely; separate the cuts",
                ));
            }
            let exact = ExactCrossing::of(pa, pb, pc, pd)?;
            let point = exact.point()?;
            if points.iter().any(|p| p.distance(point) <= separation) {
                return Err(invalid(
                    "knife crossing is too close to a boundary endpoint",
                ));
            }
            let mut existing = None;
            for (i, node) in crossings.iter().enumerate() {
                let distance = node.point.distance(point);
                let certification_range = separation.max(
                    64.0 * f64::EPSILON * (1.0 + node.point.abs().max(point.abs()).max_element()),
                );
                if distance <= certification_range {
                    if node.exact.equals(&exact)? {
                        existing = Some(i);
                        break;
                    }
                    if distance <= separation {
                        return Err(invalid("knife has distinct crossings too close to distinguish safely; no snapping is performed"));
                    }
                }
            }
            if let Some(i) = existing {
                crossings[i].chords.extend([index, other]);
            } else {
                if crossings.len() >= MAX_FACE_INTERSECTIONS
                    || budget.vertices >= MAX_COMMAND_INTERSECTIONS
                {
                    return Err(invalid("knife supports at most 512 interior crossing vertices per face and 4096 per command"));
                }
                budget.vertices += 1;
                crossings.push(CrossingNode {
                    exact,
                    point,
                    chords: BTreeSet::from([index, other]),
                });
            }
        }
    }
    if crossings.is_empty() {
        return Err(invalid(
            "knife crossing arrangement has no resolvable interior vertex",
        ));
    }
    // Nodes follow canonical chord pair order. Exact equality above merges
    // only genuinely concurrent lines; nearby distinct crossings reject.
    for node in &crossings {
        let (position, uv, normal) = interior_corner(source, face, projection, node.point)?;
        if !occupied.insert(position_key(position)) {
            return Err(invalid(
                "knife interior crossing collapses to an existing f32 position",
            ));
        }
        let id = candidate.allocate()?;
        candidate.vertices.push(Vertex { id, position });
        change.created_vertices.push(id);
        corners.push(Corner { id, uv, normal });
        let point = projection.point(Vec3::from(position).as_dvec3());
        for chord in &node.chords {
            let [a, b] = chords[*chord];
            if orient2(points[a], points[b], point).abs()
                > extent * (points[b] - points[a]).length() * 2e-6
            {
                return Err(invalid(
                    "knife crossing loses line incidence at source f32 precision",
                ));
            }
        }
        points.push(point);
    }
    let canonical = |a: usize, b: usize| (a.min(b), a.max(b));
    let boundary: BTreeSet<_> = (0..boundary_count)
        .map(|i| canonical(i, (i + 1) % boundary_count))
        .collect();
    let mut edges = boundary.clone();
    let mut cut_edges = BTreeSet::new();
    for (chord, [a, b]) in chords.iter().copied().enumerate() {
        let vector = points[b] - points[a];
        let mut nodes = vec![(0.0, a), (1.0, b)];
        for (i, node) in crossings.iter().enumerate() {
            if node.chords.contains(&chord) {
                let t = (node.point - points[a]).dot(vector) / vector.length_squared();
                if !(0.0..1.0).contains(&t) {
                    return Err(invalid("knife crossing lies outside its chord"));
                }
                nodes.push((t, boundary_count + i));
            }
        }
        nodes.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for pair in nodes.windows(2) {
            if (pair[1].0 - pair[0].0) * vector.length() <= separation {
                return Err(invalid(
                    "knife cut subsegment is too short to resolve safely",
                ));
            }
            let edge = canonical(pair[0].1, pair[1].1);
            if !cut_edges.insert(edge) || !edges.insert(edge) {
                return Err(invalid("knife contains overlapping cut subsegments"));
            }
        }
    }
    if edges.len() > MAX_FACE_GRAPH_EDGES {
        return Err(invalid(
            "knife supports at most 4096 graph edges per intersected face",
        ));
    }
    let mut neighbors = vec![Vec::new(); points.len()];
    for (a, b) in &edges {
        neighbors[*a].push(*b);
        neighbors[*b].push(*a);
    }
    for (node, adjacent) in neighbors.iter_mut().enumerate() {
        if adjacent.len() < 2 {
            return Err(invalid("knife arrangement has a disconnected endpoint"));
        }
        let half = |p: DVec2| p.y < 0.0 || (p.y == 0.0 && p.x < 0.0);
        adjacent.sort_by(|a, b| {
            let x = points[*a] - points[node];
            let y = points[*b] - points[node];
            half(x)
                .cmp(&half(y))
                .then_with(|| {
                    let value = orient2(points[node], points[*b], points[*a]);
                    if value < 0.0 {
                        std::cmp::Ordering::Less
                    } else if value > 0.0 {
                        std::cmp::Ordering::Greater
                    } else {
                        std::cmp::Ordering::Equal
                    }
                })
                .then(a.cmp(b))
        });
        for i in 0..adjacent.len() {
            let a = points[adjacent[i]] - points[node];
            let b = points[adjacent[(i + 1) % adjacent.len()]] - points[node];
            if orient2(DVec2::ZERO, a, b) == 0.0 && a.dot(b) > 0.0 {
                return Err(invalid(
                    "knife arrangement has unresolved overlapping rays at f32 precision",
                ));
            }
        }
    }
    let area = |polygon: &[usize]| -> f64 {
        (1..polygon.len() - 1)
            .map(|i| {
                orient2(
                    points[polygon[0]],
                    points[polygon[i]],
                    points[polygon[i + 1]],
                )
            })
            .sum()
    };
    let mut visited = BTreeSet::new();
    let mut polygons = Vec::new();
    let mut exterior = 0;
    for (a, b) in &edges {
        for start in [(*a, *b), (*b, *a)] {
            if visited.contains(&start) {
                continue;
            }
            let mut current = start;
            let mut polygon = Vec::new();
            loop {
                if !visited.insert(current) {
                    return Err(invalid(
                        "knife graph repeats a halfedge before closing its region",
                    ));
                }
                polygon.push(current.0);
                let adjacent = &neighbors[current.1];
                let index = adjacent
                    .iter()
                    .position(|v| *v == current.0)
                    .expect("symmetric graph");
                current = (
                    current.1,
                    adjacent[(index + adjacent.len() - 1) % adjacent.len()],
                );
                if current == start {
                    break;
                }
                if polygon.len() > edges.len() * 2 {
                    return Err(invalid(
                        "knife graph traversal exceeded its halfedge budget",
                    ));
                }
            }
            if polygon.len() < 3 {
                return Err(invalid("knife graph creates a degenerate region"));
            }
            let signed = area(&polygon);
            if signed < 0.0 {
                exterior += 1;
                continue;
            }
            if signed <= extent * extent * 1e-12
                || polygon.iter().copied().collect::<BTreeSet<_>>().len() != polygon.len()
            {
                return Err(invalid(
                    "knife graph creates a collapsed or repeated-vertex region",
                ));
            }
            let first = polygon
                .iter()
                .enumerate()
                .min_by_key(|(_, v)| **v)
                .unwrap()
                .0;
            polygon.rotate_left(first);
            polygons.push(polygon);
        }
    }
    if exterior != 1
        || Some(polygons.len())
            != edges
                .len()
                .checked_add(1)
                .and_then(|n| n.checked_sub(points.len()))
    {
        return Err(invalid(
            "knife arrangement fails connected planar region accounting",
        ));
    }
    polygons.sort();
    let boundary_polygon: Vec<_> = (0..boundary_count).collect();
    let expected_area = area(&boundary_polygon);
    let actual_area: f64 = polygons.iter().map(|p| area(p)).sum();
    if expected_area <= 0.0 || (actual_area - expected_area).abs() > extent * extent * 1e-10 {
        return Err(invalid(
            "knife arrangement does not preserve source face area",
        ));
    }
    let mut incidence = BTreeMap::<(usize, usize), usize>::new();
    for polygon in &polygons {
        for i in 0..polygon.len() {
            *incidence
                .entry(canonical(polygon[i], polygon[(i + 1) % polygon.len()]))
                .or_default() += 1;
        }
    }
    if incidence.len() != edges.len()
        || edges
            .iter()
            .any(|e| incidence.get(e).copied() != Some(if boundary.contains(e) { 1 } else { 2 }))
    {
        return Err(invalid(
            "knife arrangement does not retain every boundary and cut subsegment",
        ));
    }
    for (a, b) in cut_edges {
        change
            .selected_edges
            .push(EdgeRef::new(corners[a].id, corners[b].id)?);
    }
    Ok(polygons)
}

type InteriorCorner = ([f32; 3], Option<[f32; 2]>, Option<[f32; 3]>);
fn interior_corner(
    source: &Mesh,
    face: &Face,
    projection: Projection,
    point: DVec2,
) -> Result<InteriorCorner> {
    let positions: Vec<_> = face
        .vertices
        .iter()
        .map(|id| {
            Vec3::from(
                source
                    .vertex(*id)
                    .expect("validated source vertex")
                    .position,
            )
            .as_dvec3()
        })
        .collect();
    for i in 1..positions.len() - 1 {
        let indices = [0, i, i + 1];
        let [a, b, c] = indices.map(|j| projection.point(positions[j]));
        let denominator = orient2(a, b, c);
        let weights = [
            orient2(b, c, point) / denominator,
            orient2(c, a, point) / denominator,
            orient2(a, b, point) / denominator,
        ];
        if weights.iter().any(|w| !w.is_finite() || *w < -1e-12) {
            continue;
        }
        let position = indices
            .iter()
            .zip(weights)
            .map(|(j, w)| positions[*j] * w)
            .sum::<DVec3>()
            .as_vec3()
            .to_array();
        if position.iter().any(|v| !v.is_finite()) {
            return Err(invalid("knife interior position is nonfinite"));
        }
        let uv = source.uv0.get(&face.id).map(|values| {
            std::array::from_fn(|axis| {
                indices
                    .iter()
                    .zip(weights)
                    .map(|(j, w)| f64::from(values[*j][axis]) * w)
                    .sum::<f64>() as f32
            })
        });
        let normal = source
            .corner_normals
            .get(&face.id)
            .map(|values| -> Result<[f32; 3]> {
                let value = indices
                    .iter()
                    .zip(weights)
                    .map(|(j, w)| Vec3::from(values[*j]).as_dvec3() * w)
                    .sum::<DVec3>();
                if !value.is_finite() || value.length_squared() <= 1e-20 {
                    return Err(invalid(format!(
                        "knife interpolated interior normal cancels on source face {}",
                        face.id.0
                    )));
                }
                Ok(value.normalize().as_vec3().to_array())
            })
            .transpose()?;
        return Ok((position, uv, normal));
    }
    Err(invalid(
        "knife intersection cannot be located in the original source render fan",
    ))
}

/// Keep a strict convex polygon when possible; otherwise ear-clip its weakly
/// convex boundary, retaining every inserted point and the source winding.
fn valid_polygons(
    mesh: &Mesh,
    corners: &[Corner],
    polygon: &[usize],
    normal: DVec3,
    face_id: ComponentId,
) -> Result<Vec<Vec<usize>>> {
    let points: Vec<_> = polygon
        .iter()
        .map(|index| {
            Vec3::from(
                mesh.vertex(corners[*index].id)
                    .expect("validated corner")
                    .position,
            )
        })
        .collect();
    if Mesh::validate_face_geometry(face_id, &points, true, false).is_ok() {
        return Ok(vec![polygon.to_vec()]);
    }
    let points: Vec<_> = points.iter().map(|point| point.as_dvec3()).collect();
    let turn = |a: usize, b: usize, c: usize| {
        (points[b] - points[a])
            .cross(points[c] - points[a])
            .dot(normal)
    };
    let mut ring: Vec<_> = (0..polygon.len()).collect();
    let mut triangles = Vec::new();
    while ring.len() > 3 {
        let ear = (0..ring.len()).find(|index| {
            let [a,b,c] = [ring[(*index + ring.len() - 1) % ring.len()], ring[*index], ring[(*index + 1) % ring.len()]];
            turn(a,b,c) > 0.0 && !ring.iter().any(|point| {
                ![a,b,c].contains(point) && turn(a,b,*point) >= 0.0 && turn(b,c,*point) >= 0.0 && turn(c,a,*point) >= 0.0
            }) && Mesh::validate_face_geometry(face_id, &[points[a].as_vec3(),points[b].as_vec3(),points[c].as_vec3()],true,false).is_ok()
        }).ok_or_else(|| invalid(format!("knife child on source face {} cannot retain every boundary point without degenerate triangles at f32 precision", face_id.0)))?;
        let indices = [
            ring[(ear + ring.len() - 1) % ring.len()],
            ring[ear],
            ring[(ear + 1) % ring.len()],
        ];
        triangles.push(indices.map(|index| polygon[index]).to_vec());
        ring.remove(ear);
    }
    let points_last: Vec<_> = ring.iter().map(|index| points[*index].as_vec3()).collect();
    Mesh::validate_face_geometry(face_id, &points_last, true, false).map_err(|_| {
        invalid("knife would create a degenerate child triangle at source f32 precision")
    })?;
    triangles.push(ring.iter().map(|index| polygon[*index]).collect());
    Ok(triangles)
}
