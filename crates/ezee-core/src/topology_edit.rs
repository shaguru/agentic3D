//! Deterministic edge Connect, caps, and face triangulation on the editable source cage.
use crate::{
    ComponentId, EdgeChainSplit, EdgeRef, EdgeSplit, EzeeError, Face, Mesh, Result, TopologyChange,
    Vertex,
};
use glam::{DVec2, DVec3, Vec3};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const EPS: f64 = 1.0e-10;

fn invalid(message: impl Into<String>) -> EzeeError {
    EzeeError::InvalidArgument(message.into())
}

struct Cap {
    ids: Vec<ComponentId>,
    origin: DVec3,
    scale: f64,
    normal: DVec3,
    drop_axis: usize,
    points: Vec<DVec2>,
    triangles: Vec<[usize; 3]>,
}

impl Cap {
    fn project(&self, point: DVec3) -> DVec2 {
        let p = (point - self.origin) / self.scale;
        match self.drop_axis {
            0 => DVec2::new(p.y, p.z),
            1 => DVec2::new(p.z, p.x),
            _ => DVec2::new(p.x, p.y),
        }
    }

    fn new(mesh: &Mesh, ids: Vec<ComponentId>) -> Result<Self> {
        let positions = ids
            .iter()
            .map(|id| Ok(glam::Vec3::from(mesh.vertex(*id)?.position).as_dvec3()))
            .collect::<Result<Vec<_>>>()?;
        let origin = positions[0];
        let scale = positions
            .iter()
            .map(|p| p.distance(origin))
            .fold(0.0, f64::max);
        if !scale.is_finite() || scale <= 1.0e-8 {
            return Err(invalid("fill boundary has zero extent"));
        }
        let positions: Vec<_> = positions.iter().map(|p| (*p - origin) / scale).collect();
        let normal = (0..positions.len())
            .map(|i| positions[i].cross(positions[(i + 1) % positions.len()]))
            .sum::<DVec3>();
        if normal.length_squared() <= EPS * EPS {
            return Err(invalid("fill boundary has zero area or self-intersects"));
        }
        let normal = normal.normalize();
        if positions.iter().any(|p| p.dot(normal).abs() > 1.0e-5) {
            return Err(invalid(
                "fill requires planar boundary loops; flatten the boundary or use Bridge",
            ));
        }
        let a = normal.abs();
        let drop_axis = if a.x >= a.y && a.x >= a.z {
            0
        } else if a.y >= a.z {
            1
        } else {
            2
        };
        let mut cap = Self {
            ids,
            origin,
            scale,
            normal,
            drop_axis,
            points: Vec::new(),
            triangles: Vec::new(),
        };
        cap.points = positions
            .iter()
            .map(|p| cap.project(origin + *p * scale))
            .collect();
        cap.triangles = triangulate_polygon(&cap.points)?;
        Ok(cap)
    }

    fn coplanar(&self, positions: &[DVec3]) -> bool {
        positions
            .iter()
            .all(|p| (*p - self.origin).dot(self.normal).abs() <= self.scale * 1.0e-5)
    }

    fn overlaps_triangles(&self, other: &[[DVec2; 3]]) -> bool {
        self.triangles.iter().any(|tri| {
            let a = tri.map(|i| self.points[i]);
            other.iter().any(|b| triangles_overlap(a, *b))
        })
    }

    fn convex(&self) -> bool {
        let sign = signed_area(&self.points).signum();
        (0..self.points.len()).all(|i| {
            let n = self.points.len();
            turn(
                self.points[i],
                self.points[(i + 1) % n],
                self.points[(i + 2) % n],
            ) * sign
                > EPS
        })
    }
}

fn turn(a: DVec2, b: DVec2, c: DVec2) -> f64 {
    (b - a).perp_dot(c - a)
}

fn signed_area(p: &[DVec2]) -> f64 {
    (0..p.len())
        .map(|i| p[i].perp_dot(p[(i + 1) % p.len()]))
        .sum::<f64>()
        * 0.5
}

fn on_segment(a: DVec2, b: DVec2, p: DVec2) -> bool {
    turn(a, b, p).abs() <= EPS && (p - a).dot(p - b) <= EPS
}

fn segments_touch(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let (ab_c, ab_d, cd_a, cd_b) = (turn(a, b, c), turn(a, b, d), turn(c, d, a), turn(c, d, b));
    (ab_c * ab_d < -EPS * EPS && cd_a * cd_b < -EPS * EPS)
        || on_segment(a, b, c)
        || on_segment(a, b, d)
        || on_segment(c, d, a)
        || on_segment(c, d, b)
}

/// Inclusive point tests prevent a diagonal from skipping a collinear boundary vertex.
fn inside_triangle(p: DVec2, a: DVec2, b: DVec2, c: DVec2, sign: f64) -> bool {
    turn(a, b, p) * sign >= -EPS && turn(b, c, p) * sign >= -EPS && turn(c, a, p) * sign >= -EPS
}

fn triangulate_polygon(points: &[DVec2]) -> Result<Vec<[usize; 3]>> {
    let n = points.len();
    let area = signed_area(points);
    if area.abs() <= EPS {
        return Err(invalid("fill boundary has zero projected area"));
    }
    for i in 0..n {
        if points[i].distance_squared(points[(i + 1) % n]) <= EPS * EPS {
            return Err(invalid(
                "fill boundary contains coincident adjacent vertices",
            ));
        }
        for j in i + 1..n {
            if j == i + 1 || (i == 0 && j == n - 1) {
                continue;
            }
            if segments_touch(
                points[i],
                points[(i + 1) % n],
                points[j],
                points[(j + 1) % n],
            ) {
                return Err(invalid("fill boundary self-intersects or touches itself"));
            }
        }
    }
    let sign = area.signum();
    let mut ring: Vec<_> = (0..n).collect();
    let mut triangles = Vec::with_capacity(n - 2);
    while ring.len() > 3 {
        let ear = (0..ring.len())
            .find(|&i| {
                let (a, b, c) = (
                    ring[(i + ring.len() - 1) % ring.len()],
                    ring[i],
                    ring[(i + 1) % ring.len()],
                );
                turn(points[a], points[b], points[c]) * sign > EPS
                    && !ring.iter().any(|&v| {
                        v != a
                            && v != b
                            && v != c
                            && inside_triangle(points[v], points[a], points[b], points[c], sign)
                    })
            })
            .ok_or_else(|| {
                invalid("fill boundary cannot be triangulated without degenerate triangles")
            })?;
        triangles.push([
            ring[(ear + ring.len() - 1) % ring.len()],
            ring[ear],
            ring[(ear + 1) % ring.len()],
        ]);
        ring.remove(ear);
    }
    if turn(points[ring[0]], points[ring[1]], points[ring[2]]) * sign <= EPS {
        return Err(invalid("fill would create a zero-area triangle"));
    }
    triangles.push([ring[0], ring[1], ring[2]]);
    Ok(triangles)
}

/// Strict separating-axis test: edge/vertex contact has no positive-area overlap.
fn triangles_overlap(a: [DVec2; 3], b: [DVec2; 3]) -> bool {
    [a, b].iter().all(|triangle| {
        (0..3).all(|i| {
            let edge = triangle[(i + 1) % 3] - triangle[i];
            let axis = DVec2::new(-edge.y, edge.x).normalize_or_zero();
            let interval = |p: [DVec2; 3]| {
                p.map(|v| v.dot(axis))
                    .into_iter()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                        (lo.min(v), hi.max(v))
                    })
            };
            let (al, ah) = interval(a);
            let (bl, bh) = interval(b);
            ah.min(bh) - al.max(bl) > EPS
        })
    })
}

#[derive(Clone)]
struct ConnectCorner {
    id: ComponentId,
    uv: Option<[f32; 2]>,
    normal: Option<[f32; 3]>,
}

fn connect_corner(
    source: &Mesh,
    face: &Face,
    index: usize,
    id: ComponentId,
    position: Option<f64>,
) -> Result<ConnectCorner> {
    let next = (index + 1) % face.vertices.len();
    let uv = source.uv0.get(&face.id).map(|values| {
        position.map_or(values[index], |t| {
            std::array::from_fn(|axis| {
                (f64::from(values[index][axis]) * (1.0 - t) + f64::from(values[next][axis]) * t)
                    as f32
            })
        })
    });
    let normal = source
        .corner_normals
        .get(&face.id)
        .map(|values| -> Result<[f32; 3]> {
            let Some(t) = position else {
                return Ok(values[index]);
            };
            let value = Vec3::from(values[index]).as_dvec3() * (1.0 - t)
                + Vec3::from(values[next]).as_dvec3() * t;
            if !value.is_finite() || value.length_squared() <= 1.0e-20 {
                return Err(invalid(format!(
                    "connect interpolated corner normal cancels on face {}",
                    face.id.0
                )));
            }
            Ok(value.normalize().as_vec3().to_array())
        })
        .transpose()?;
    Ok(ConnectCorner { id, uv, normal })
}

impl Mesh {
    /// Split only the explicitly selected edges, connecting their points in
    /// incident faces containing exactly two selected edges. No unselected
    /// edge is traversed or split. Endpoint faces are triangulated to retain
    /// the inserted boundary vertices without introducing collinear ngons.
    pub fn connect_edges(
        &mut self,
        edges: &[EdgeRef],
        segments: u32,
        slide: f32,
    ) -> Result<TopologyChange> {
        self.validate()?;
        if !(2..=2048).contains(&edges.len()) {
            return Err(invalid("connect requires 2–2048 explicit source edges"));
        }
        if !(1..=64).contains(&segments) {
            return Err(invalid("connect segments must be in [1, 64]"));
        }
        if !slide.is_finite() || !(-0.99..=0.99).contains(&slide) {
            return Err(invalid("connect slide must be finite and in [-0.99, 0.99]"));
        }
        let selected: BTreeSet<_> = edges
            .iter()
            .map(|edge| EdgeRef::new(edge.from, edge.to))
            .collect::<Result<_>>()?;
        if selected.len() != edges.len() {
            return Err(invalid("connect edge selection contains duplicates"));
        }
        let adjacency: BTreeMap<_, _> = self
            .edges()?
            .into_iter()
            .map(|entry| (entry.edge, entry.faces))
            .collect();
        for edge in &selected {
            if !adjacency.contains_key(edge) {
                return Err(EzeeError::EdgeNotFound {
                    from: edge.from.0,
                    to: edge.to.0,
                });
            }
        }
        let source_faces: BTreeMap<_, _> = self.faces.iter().map(|face| (face.id, face)).collect();
        let mut touched = BTreeMap::<ComponentId, Vec<(usize, EdgeRef)>>::new();
        let mut links = BTreeMap::<EdgeRef, Vec<(EdgeRef, ComponentId)>>::new();
        for (face_id, face) in &source_faces {
            let crossed: Vec<_> = (0..face.vertices.len())
                .map(|index| {
                    Ok((
                        index,
                        EdgeRef::new(
                            face.vertices[index],
                            face.vertices[(index + 1) % face.vertices.len()],
                        )?,
                    ))
                })
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .filter(|(_, edge)| selected.contains(edge))
                .collect();
            if crossed.len() > 2 {
                return Err(invalid(format!(
                    "connect face {} contains more than two selected edges; branching is ambiguous",
                    face_id.0
                )));
            }
            if crossed.len() == 2 {
                links
                    .entry(crossed[0].1)
                    .or_default()
                    .push((crossed[1].1, *face_id));
                links
                    .entry(crossed[1].1)
                    .or_default()
                    .push((crossed[0].1, *face_id));
            }
            if !crossed.is_empty() {
                touched.insert(*face_id, crossed);
            }
        }
        if selected.iter().any(|edge| !links.contains_key(edge)) {
            return Err(invalid(
                "every selected connect edge must share a face with exactly one other selected edge",
            ));
        }

        // Orient only the selected graph. The smallest canonical edge fixes
        // the side of each connected set, independently of request order.
        let mut starts = BTreeMap::<EdgeRef, ComponentId>::new();
        for root in &selected {
            if starts.contains_key(root) {
                continue;
            }
            starts.insert(*root, root.from);
            let mut pending = VecDeque::from([*root]);
            while let Some(edge) = pending.pop_front() {
                for (other, face_id) in &links[&edge] {
                    let face = source_faces[face_id];
                    let crossed = &touched[face_id];
                    let index = crossed.iter().find(|(_, found)| *found == edge).unwrap().0;
                    let other_index = crossed.iter().find(|(_, found)| found == other).unwrap().0;
                    let other_start = if starts[&edge] == face.vertices[index] {
                        face.vertices[(other_index + 1) % face.vertices.len()]
                    } else {
                        face.vertices[other_index]
                    };
                    if let Some(existing) = starts.get(other) {
                        if *existing != other_start {
                            return Err(invalid(
                                "connect selected ring has a twisted side orientation",
                            ));
                        }
                    } else {
                        starts.insert(*other, other_start);
                        pending.push_back(*other);
                    }
                }
            }
        }
        let denominator = f64::from(segments) + 1.0;
        let fractions: Vec<_> = (1..=segments)
            .map(|index| (f64::from(index) + f64::from(slide)) / denominator)
            .collect();
        if fractions
            .iter()
            .any(|t| !(1.0e-5..=1.0 - 1.0e-5).contains(t))
        {
            return Err(invalid(
                "connect slide places a cut outside [0.00001, 0.99999]",
            ));
        }
        let mut candidate = self.clone();
        let mut change = TopologyChange {
            removed_edges: selected.iter().copied().collect(),
            removed_faces: touched.keys().copied().collect(),
            ..TopologyChange::default()
        };
        let mut inserted = BTreeMap::<EdgeRef, Vec<ComponentId>>::new();
        for edge in &selected {
            let start = starts[edge];
            let end = if start == edge.from {
                edge.to
            } else {
                edge.from
            };
            let a = Vec3::from(self.vertex(start)?.position).as_dvec3();
            let b = Vec3::from(self.vertex(end)?.position).as_dvec3();
            let mut ids = Vec::with_capacity(segments as usize);
            for t in &fractions {
                let id = candidate.allocate()?;
                candidate.vertices.push(Vertex {
                    id,
                    position: (a * (1.0 - t) + b * *t).as_vec3().to_array(),
                });
                ids.push(id);
                change.created_vertices.push(id);
            }
            let mut canonical_ids = ids.clone();
            if start != edge.from {
                canonical_ids.reverse();
            }
            if segments == 1 {
                change.split_edges.push(EdgeSplit {
                    original: *edge,
                    vertex: ids[0],
                    replacements: [
                        EdgeRef::new(edge.from, ids[0])?,
                        EdgeRef::new(ids[0], edge.to)?,
                    ],
                });
            } else {
                let mut chain = vec![edge.from];
                chain.extend(canonical_ids.iter().copied());
                chain.push(edge.to);
                change.edge_chains.push(EdgeChainSplit {
                    original: *edge,
                    vertices: canonical_ids,
                    replacements: chain
                        .windows(2)
                        .map(|pair| EdgeRef::new(pair[0], pair[1]))
                        .collect::<Result<_>>()?,
                });
            }
            inserted.insert(*edge, ids);
        }
        candidate
            .faces
            .retain(|face| !touched.contains_key(&face.id));
        candidate.uv0.retain(|id, _| !touched.contains_key(id));
        candidate
            .corner_normals
            .retain(|id, _| !touched.contains_key(id));
        for (face_id, crossed) in &touched {
            let face = source_faces[face_id];
            let mut corners = Vec::<ConnectCorner>::new();
            for (index, vertex) in face.vertices.iter().enumerate() {
                corners.push(connect_corner(self, face, index, *vertex, None)?);
                let edge = EdgeRef::new(*vertex, face.vertices[(index + 1) % face.vertices.len()])?;
                if let Some(ids) = inserted.get(&edge) {
                    let values: Vec<_> = ids.iter().zip(&fractions).collect();
                    if starts[&edge] == *vertex {
                        for (id, t) in values {
                            corners.push(connect_corner(self, face, index, *id, Some(*t))?);
                        }
                    } else {
                        for (id, t) in values.into_iter().rev() {
                            corners.push(connect_corner(self, face, index, *id, Some(1.0 - t))?);
                        }
                    }
                }
            }
            let polygons = if crossed.len() == 1 {
                let cap = Cap::new(&candidate, corners.iter().map(|corner| corner.id).collect())
                    .map_err(|error| {
                        invalid(format!("connect endpoint face {}: {error}", face_id.0))
                    })?;
                cap.triangles
                    .iter()
                    .map(|triangle| triangle.to_vec())
                    .collect::<Vec<_>>()
            } else {
                let corner_indices: BTreeMap<_, _> = corners
                    .iter()
                    .enumerate()
                    .map(|(i, corner)| (corner.id, i))
                    .collect();
                let mut polygons = vec![(0..corners.len()).collect::<Vec<_>>()];
                for (a, b) in inserted[&crossed[0].1].iter().zip(&inserted[&crossed[1].1]) {
                    let (a, b) = (corner_indices[a], corner_indices[b]);
                    let polygon_index = polygons
                        .iter()
                        .position(|polygon| polygon.contains(&a) && polygon.contains(&b))
                        .ok_or_else(|| invalid("connect chords cross inside a source face"))?;
                    let polygon = polygons.remove(polygon_index);
                    let mut first = polygon.iter().position(|i| *i == a).unwrap();
                    let mut second = polygon.iter().position(|i| *i == b).unwrap();
                    if first > second {
                        std::mem::swap(&mut first, &mut second);
                    }
                    let left = polygon[first..=second].to_vec();
                    let mut right = polygon[second..].to_vec();
                    right.extend_from_slice(&polygon[..=first]);
                    if left.len() < 3 || right.len() < 3 {
                        return Err(invalid("connect would create a degenerate child face"));
                    }
                    polygons.insert(polygon_index, right);
                    polygons.insert(polygon_index, left);
                    change
                        .selected_edges
                        .push(EdgeRef::new(corners[a].id, corners[b].id)?);
                }
                polygons
            };
            let mut children = Vec::with_capacity(polygons.len());
            for polygon in polygons {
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
            }
            change.face_remap.insert(*face_id, children);
        }
        change.selected_edges.sort();
        candidate.prune_named_uv_sets()?;
        candidate.validate()?;
        *self = candidate;
        Ok(change)
    }

    /// Connect exactly two disjoint open boundary edges with one planar quad.
    ///
    /// This is deliberately narrower than a general edge connect tool: edges
    /// must be boundary edges from different faces, must have four distinct
    /// endpoints, and the resulting quad must be planar, non-degenerate, and
    /// free of existing cross edges. Source faces and vertices are retained;
    /// UV and authored corner-normal values are copied by endpoint lineage.
    pub fn connect_boundary_edges(&mut self, edges: &[EdgeRef]) -> Result<TopologyChange> {
        self.validate()?;
        if edges.len() != 2 {
            return Err(invalid(
                "connect requires exactly two selected boundary edges",
            ));
        }
        let mut selected = [
            EdgeRef::new(edges[0].from, edges[0].to)?,
            EdgeRef::new(edges[1].from, edges[1].to)?,
        ];
        selected.sort();
        if selected[0] == selected[1] {
            return Err(invalid("connect boundary edges must be distinct"));
        }
        let half_edges = self.half_edges()?;
        let boundary: BTreeMap<_, _> = half_edges
            .iter()
            .filter(|half| half.twin.is_none())
            .map(|half| (EdgeRef::new(half.from, half.to).expect("valid edge"), half))
            .collect();
        let first = boundary
            .get(&selected[0])
            .ok_or_else(|| invalid("connect edges must be open boundary edges"))?;
        let second = boundary
            .get(&selected[1])
            .ok_or_else(|| invalid("connect edges must be open boundary edges"))?;
        if first.face == second.face {
            return Err(invalid(
                "connect boundary edges must belong to different source faces",
            ));
        }
        // Reverse each source boundary edge so the new face becomes its twin.
        let endpoints = [first.to, first.from, second.to, second.from];
        if endpoints
            .iter()
            .enumerate()
            .any(|(index, id)| endpoints[..index].contains(id))
        {
            return Err(invalid(
                "connect boundary edges must have four distinct endpoints",
            ));
        }
        let source_first = self.face(first.face)?.clone();
        let source_second = self.face(second.face)?.clone();
        if source_first.material_slot != source_second.material_slot {
            return Err(invalid("connect requires matching source material slots"));
        }
        let points: Vec<Vec3> = endpoints
            .iter()
            .map(|id| Ok(Vec3::from(self.vertex(*id)?.position)))
            .collect::<Result<_>>()?;
        let normal = (points[1] - points[0]).cross(points[2] - points[0])
            + (points[2] - points[0]).cross(points[3] - points[0]);
        let normal_length = normal.length();
        if !normal_length.is_finite() || normal_length <= 1.0e-8 {
            return Err(invalid("connect would create a zero-area quad"));
        }
        let normal = normal / normal_length;
        let scale = points
            .iter()
            .map(|point| point.distance(points[0]))
            .fold(1.0_f32, f32::max);
        if points
            .iter()
            .any(|point| (*point - points[0]).dot(normal).abs() > 1.0e-5 * scale)
        {
            return Err(invalid("connect requires a planar boundary pair"));
        }
        let existing: BTreeSet<_> = half_edges
            .iter()
            .map(|half| EdgeRef::new(half.from, half.to).expect("valid edge"))
            .collect();
        for edge in [
            EdgeRef::new(first.from, second.to)?,
            EdgeRef::new(second.from, first.to)?,
        ] {
            if existing.contains(&edge) {
                return Err(invalid("connect would reuse an existing cross edge"));
            }
        }
        let first_indices = |face: &crate::Face, id: ComponentId| {
            face.vertices
                .iter()
                .position(|vertex| *vertex == id)
                .ok_or_else(|| invalid("connect boundary corner is missing from its source face"))
        };
        let first_from = first_indices(&source_first, first.from)?;
        let first_to = first_indices(&source_first, first.to)?;
        let second_from = first_indices(&source_second, second.from)?;
        let second_to = first_indices(&source_second, second.to)?;
        let mut candidate = self.clone();
        let id = candidate.allocate()?;
        candidate.faces.push(crate::Face {
            id,
            vertices: endpoints.to_vec(),
            material_slot: source_first.material_slot,
        });
        let uv_values = match (
            self.uv0.get(&source_first.id),
            self.uv0.get(&source_second.id),
        ) {
            (Some(first_values), Some(second_values)) => Some(vec![
                first_values[first_to],
                first_values[first_from],
                second_values[second_to],
                second_values[second_from],
            ]),
            (None, None) => None,
            _ => {
                return Err(invalid(
                    "connect requires complete UV lineage on both source edges",
                ))
            }
        };
        if let Some(values) = uv_values {
            candidate.uv0.insert(id, values);
        }
        let normal_values = match (
            self.corner_normals.get(&source_first.id),
            self.corner_normals.get(&source_second.id),
        ) {
            (Some(first_values), Some(second_values)) => Some(vec![
                first_values[first_to],
                first_values[first_from],
                second_values[second_to],
                second_values[second_from],
            ]),
            (None, None) => None,
            _ => {
                return Err(invalid(
                    "connect requires complete corner-normal lineage on both source edges",
                ))
            }
        };
        if let Some(values) = normal_values {
            candidate.corner_normals.insert(id, values);
        }
        let mut change = TopologyChange::default();
        change.created_faces.push(id);
        change.selected_faces.push(id);
        candidate.prune_named_uv_sets()?;
        candidate.validate()?;
        *self = candidate;
        Ok(change)
    }

    /// Cap explicit, complete disjoint boundary loops. Preserves source vertices,
    /// faces, UV seams and normals; ambiguous coplanar overlap is rejected.
    pub fn fill_holes(
        &mut self,
        edges: &[EdgeRef],
        triangulate: bool,
        material_slot: Option<u32>,
    ) -> Result<TopologyChange> {
        self.validate()?;
        if !(3..=2048).contains(&edges.len()) {
            return Err(invalid(
                "fill requires 3–2048 explicit edges forming complete boundary loops",
            ));
        }
        let boundary: BTreeMap<_, _> = self
            .half_edges()?
            .into_iter()
            .filter(|e| e.twin.is_none())
            .map(|e| (EdgeRef::new(e.from, e.to).expect("valid edge"), e))
            .collect();
        let mut selected = BTreeSet::new();
        let mut outgoing = BTreeMap::new();
        let mut incoming = BTreeSet::new();
        for edge in edges {
            let canonical = EdgeRef::new(edge.from, edge.to)?;
            if !selected.insert(canonical) {
                return Err(invalid("fill edge selection contains duplicates"));
            }
            let half = boundary.get(&canonical).ok_or_else(|| {
                invalid(format!(
                    "fill edge {} / {} must exist on an open boundary",
                    edge.from.0, edge.to.0
                ))
            })?;
            // Reverse source half-edge winding to make the new surface its twin.
            if outgoing.insert(half.to, half.from).is_some() || !incoming.insert(half.from) {
                return Err(invalid("fill boundaries must not branch or touch"));
            }
        }
        if outgoing.keys().copied().collect::<BTreeSet<_>>() != incoming {
            return Err(invalid(
                "select complete closed boundary loops before filling",
            ));
        }
        let mut caps = Vec::new();
        while let Some((&start, _)) = outgoing.first_key_value() {
            let mut current = start;
            let mut ids = Vec::new();
            loop {
                ids.push(current);
                current = outgoing
                    .remove(&current)
                    .ok_or_else(|| invalid("fill boundary is not a closed disjoint loop"))?;
                if current == start {
                    break;
                }
            }
            if ids.len() < 3 {
                return Err(invalid("fill boundary needs at least three vertices"));
            }
            caps.push(Cap::new(self, ids)?);
        }
        for (index, cap) in caps.iter().enumerate() {
            for other in &caps[..index] {
                let positions = other
                    .ids
                    .iter()
                    .map(|id| Ok(glam::Vec3::from(self.vertex(*id)?.position).as_dvec3()))
                    .collect::<Result<Vec<_>>>()?;
                if cap.coplanar(&positions) {
                    let projected: Vec<_> = positions.into_iter().map(|p| cap.project(p)).collect();
                    let triangles: Vec<_> = other
                        .triangles
                        .iter()
                        .map(|t| t.map(|i| projected[i]))
                        .collect();
                    if cap.overlaps_triangles(&triangles) {
                        return Err(invalid("selected fill loops overlap or are nested; select a single hole or use Bridge for an annulus"));
                    }
                }
            }
            for face in &self.faces {
                let positions: Vec<_> = self
                    .positions(face)?
                    .into_iter()
                    .map(|p| p.as_dvec3())
                    .collect();
                if cap.coplanar(&positions) {
                    let points: Vec<_> = positions.into_iter().map(|p| cap.project(p)).collect();
                    let triangles: Vec<_> = (1..points.len() - 1)
                        .map(|i| [points[0], points[i], points[i + 1]])
                        .collect();
                    if cap.overlaps_triangles(&triangles) {
                        return Err(invalid(format!("fill would overlap existing coplanar face {}; select the inner hole rather than the sheet's outer boundary",face.id.0)));
                    }
                }
            }
        }
        let mut candidate = self.clone();
        let mut change = TopologyChange::default();
        let mapped = !self.uv0.is_empty();
        for cap in caps {
            let polygons: Vec<Vec<usize>> = if !triangulate && cap.convex() {
                vec![(0..cap.ids.len()).collect()]
            } else {
                cap.triangles.iter().map(|t| t.to_vec()).collect()
            };
            for polygon in polygons {
                let id = candidate.allocate()?;
                candidate.faces.push(Face {
                    id,
                    vertices: polygon.iter().map(|i| cap.ids[*i]).collect(),
                    material_slot,
                });
                if mapped {
                    candidate.uv0.insert(
                        id,
                        polygon
                            .iter()
                            .map(|i| (cap.points[*i] * cap.scale).as_vec2().to_array())
                            .collect(),
                    );
                }
                change.created_faces.push(id);
            }
        }
        candidate.prune_named_uv_sets()?;
        candidate.validate()?;
        change.selected_faces = change.created_faces.clone();
        *self = candidate;
        Ok(change)
    }

    /// Match render-mesh fan diagonals and preserve each selected face's UV and
    /// authored normal corners. Existing triangles keep their IDs and attributes.
    pub fn triangulate_faces(&mut self, ids: &[ComponentId]) -> Result<TopologyChange> {
        self.validate_renderable()?;
        let selected: BTreeSet<_> = ids.iter().copied().collect();
        if selected.is_empty() || selected.len() != ids.len() {
            return Err(invalid(
                "triangulate needs a nonempty list of unique source face IDs",
            ));
        }
        let mut candidate = self.clone();
        let mut change = TopologyChange::default();
        for id in selected {
            let face = self.face(id)?;
            if face.vertices.len() == 3 {
                change.selected_faces.push(id);
                continue;
            }
            candidate.faces.retain(|f| f.id != id);
            candidate.uv0.remove(&id);
            candidate.corner_normals.remove(&id);
            change.removed_faces.push(id);
            let mut children = Vec::new();
            for i in 1..face.vertices.len() - 1 {
                let indices = [0, i, i + 1];
                let child = candidate.allocate()?;
                candidate.faces.push(Face {
                    id: child,
                    vertices: indices.map(|i| face.vertices[i]).to_vec(),
                    material_slot: face.material_slot,
                });
                if let Some(uv) = self.uv0.get(&id) {
                    candidate.uv0.insert(child, indices.map(|i| uv[i]).to_vec());
                }
                if let Some(normals) = self.corner_normals.get(&id) {
                    candidate
                        .corner_normals
                        .insert(child, indices.map(|i| normals[i]).to_vec());
                }
                children.push(child);
                change.created_faces.push(child);
                change.selected_faces.push(child);
            }
            change.face_remap.insert(id, children);
        }
        candidate.validate_renderable()?;
        change.selected_faces.sort();
        *self = candidate;
        Ok(change)
    }
}
