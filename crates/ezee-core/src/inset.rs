//! Explicit inset modes; the legacy individual-distance kernel stays intact.
use crate::{ComponentId, EzeeError, Face, Mesh, Result, TopologyChange, Vertex};
use glam::{DVec3, Vec2, Vec3};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

fn invalid(message: &str) -> EzeeError {
    EzeeError::InvalidArgument(message.into())
}

impl Mesh {
    /// Inset source faces individually, or connected coplanar convex regions.
    /// Percentage is a linear shrink fraction, so 0.25 retains 75% of the
    /// region's dimensions. Distance offsets every outside edge by scene units.
    pub fn inset_faces_with_options(
        &mut self,
        ids: &[ComponentId],
        amount: f32,
        percentage: bool,
        individual: bool,
    ) -> Result<TopologyChange> {
        if individual && !percentage {
            return self.inset_faces(ids, amount);
        }
        self.validate()?;
        if !amount.is_finite() || amount <= 1.0e-6 || (percentage && amount >= 1.0) {
            return Err(invalid(if percentage {
                "percentage inset amount must be a finite fraction greater than 0.000001 and less than 1"
            } else {
                "inset amount must be finite and positive"
            }));
        }
        let selected: BTreeSet<_> = ids.iter().copied().collect();
        if selected.is_empty() || selected.len() != ids.len() {
            return Err(invalid("inset requires nonempty, unique source face IDs"));
        }
        for id in &selected {
            self.face(*id)?;
        }
        let half_edges = self.half_edges()?;
        let mut remaining = selected.clone();
        let mut groups = Vec::new();
        while let Some(seed) = remaining.pop_first() {
            let mut group = BTreeSet::from([seed]);
            let mut pending = VecDeque::from([seed]);
            while let Some(face) = pending.pop_front() {
                if individual {
                    continue;
                }
                for edge in half_edges.iter().filter(|edge| edge.face == face) {
                    if let Some(twin) = edge.twin {
                        let neighbor = half_edges[twin].face;
                        if remaining.remove(&neighbor) {
                            group.insert(neighbor);
                            pending.push_back(neighbor);
                        }
                    }
                }
            }
            groups.push(group);
        }

        let old_edges: BTreeSet<_> = self.edges()?.into_iter().map(|entry| entry.edge).collect();
        let mut candidate = self.clone();
        candidate.clear_corner_normals();
        let mut change = TopologyChange {
            removed_faces: selected.iter().copied().collect(),
            ..TopologyChange::default()
        };
        for group in groups {
            let seed = self.face(*group.first().expect("nonempty inset region"))?;
            let normal = self.normal(seed)?;
            let origin = self.positions(seed)?[0];
            let vertices: BTreeSet<_> = group
                .iter()
                .map(|id| self.face(*id))
                .collect::<Result<Vec<_>>>()?
                .iter()
                .flat_map(|face| face.vertices.iter().copied())
                .collect();
            let scale = vertices
                .iter()
                .map(|id| {
                    self.vertex(*id)
                        .map(|v| Vec3::from(v.position).distance(origin))
                })
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .fold(1.0_f32, f32::max);
            for id in &group {
                let face = self.face(*id)?;
                if self.normal(face)?.dot(normal) < 1.0 - 1.0e-5
                    || self
                        .positions(face)?
                        .iter()
                        .any(|p| (*p - origin).dot(normal).abs() > 1.0e-5 * scale)
                {
                    return Err(invalid("region inset requires equally oriented coplanar faces; use individual mode"));
                }
            }

            // A convex disk has one directed boundary and at most one outgoing
            // boundary edge at each vertex. Holes and branches reject atomically.
            let mut outgoing = BTreeMap::new();
            for edge in &half_edges {
                if group.contains(&edge.face)
                    && !edge
                        .twin
                        .is_some_and(|twin| group.contains(&half_edges[twin].face))
                    && outgoing.insert(edge.from, (edge.to, edge.face)).is_some()
                {
                    return Err(invalid(
                        "region inset boundary must be a simple convex loop",
                    ));
                }
            }
            let Some(start) = outgoing.keys().next().copied() else {
                return Err(invalid("region inset needs an outside boundary"));
            };
            let mut boundary = Vec::new();
            let mut owners = Vec::new();
            let mut current = start;
            loop {
                if boundary.contains(&current) {
                    return Err(invalid("region inset boundary self-intersects"));
                }
                boundary.push(current);
                let Some((next, owner)) = outgoing.get(&current).copied() else {
                    return Err(invalid("region inset boundary is open"));
                };
                owners.push(owner);
                current = next;
                if current == start {
                    break;
                }
            }
            if boundary.len() < 3 || boundary.len() != outgoing.len() {
                return Err(invalid(
                    "region inset supports one convex boundary per connected region, without holes",
                ));
            }
            let points: Vec<_> = boundary
                .iter()
                .map(|id| self.vertex(*id).map(|v| Vec3::from(v.position)))
                .collect::<Result<_>>()?;
            for i in 0..points.len() {
                let edge = points[(i + 1) % points.len()] - points[i];
                let inward = normal.cross(edge.normalize());
                if points
                    .iter()
                    .any(|p| (*p - points[i]).dot(inward) < -1.0e-6 * scale)
                {
                    return Err(invalid(
                        "region inset boundary must be convex; use individual mode",
                    ));
                }
            }
            let center = polygon_center(&points, normal)?;
            let inner_boundary = if percentage {
                points
                    .iter()
                    .map(|p| center + (*p - center) * (1.0 - amount))
                    .collect::<Vec<_>>()
            } else {
                offset_boundary(&points, normal, amount)?
            };
            for i in 0..points.len() {
                let next = (i + 1) % points.len();
                let edge = points[next] - points[i];
                let inward = normal.cross(edge.normalize());
                let required = if percentage { 0.0 } else { amount };
                if (inner_boundary[next] - inner_boundary[i]).dot(edge) <= 1.0e-8
                    || inner_boundary
                        .iter()
                        .any(|p| (*p - points[i]).dot(inward) < required - 1.0e-5 * scale)
                {
                    return Err(invalid(
                        "inset would collapse or overlap the region; reduce amount",
                    ));
                }
            }

            let boundary_positions: BTreeMap<_, _> = boundary
                .iter()
                .copied()
                .zip(inner_boundary.iter().copied())
                .collect();
            let mut remap = BTreeMap::new();
            for source in vertices {
                let point = Vec3::from(self.vertex(source)?.position);
                let position = if let Some(point) = boundary_positions.get(&source) {
                    *point
                } else if percentage {
                    center + (point - center) * (1.0 - amount)
                } else {
                    interpolate_boundary(point, &points, &inner_boundary, normal)?
                };
                let id = candidate.allocate()?;
                candidate.vertices.push(Vertex {
                    id,
                    position: position.to_array(),
                });
                change.created_vertices.push(id);
                remap.insert(source, id);
            }
            for i in 0..boundary.len() {
                let next = (i + 1) % boundary.len();
                let source = self.face(owners[i])?;
                let id = candidate.allocate()?;
                candidate.faces.push(Face {
                    id,
                    vertices: vec![
                        boundary[i],
                        boundary[next],
                        remap[&boundary[next]],
                        remap[&boundary[i]],
                    ],
                    material_slot: source.material_slot,
                });
                inherit_inset_uv(&mut candidate, self, source, id)?;
                change.created_faces.push(id);
                change.face_remap.entry(source.id).or_default().push(id);
            }
            for id in group {
                let source = self.face(id)?;
                let id = candidate.allocate()?;
                candidate.faces.push(Face {
                    id,
                    vertices: source.vertices.iter().map(|vertex| remap[vertex]).collect(),
                    material_slot: source.material_slot,
                });
                inherit_inset_uv(&mut candidate, self, source, id)?;
                change.created_faces.push(id);
                change.selected_faces.push(id);
                change.face_remap.entry(source.id).or_default().push(id);
            }
        }
        candidate.faces.retain(|face| !selected.contains(&face.id));
        candidate.remove_unused_vertices();
        candidate.prune_named_uv_sets()?;
        candidate.validate()?;
        let final_vertices: BTreeSet<_> = candidate.vertices.iter().map(|v| v.id).collect();
        change.removed_vertices = self
            .vertices
            .iter()
            .filter(|v| !final_vertices.contains(&v.id))
            .map(|v| v.id)
            .collect();
        let final_edges = candidate
            .edges()?
            .into_iter()
            .map(|entry| entry.edge)
            .collect();
        change.removed_edges = old_edges.difference(&final_edges).copied().collect();
        *self = candidate;
        Ok(change)
    }
}

fn polygon_center(points: &[Vec3], normal: Vec3) -> Result<Vec3> {
    let origin = points[0].as_dvec3();
    let mut weighted = DVec3::ZERO;
    let mut total = 0.0;
    for i in 1..points.len() - 1 {
        let a = points[i].as_dvec3();
        let b = points[i + 1].as_dvec3();
        let area = (a - origin).cross(b - origin).dot(normal.as_dvec3());
        weighted += (origin + a + b) / 3.0 * area;
        total += area;
    }
    if total <= 1.0e-12 {
        return Err(invalid("inset region has zero area"));
    }
    Ok((weighted / total).as_vec3())
}

fn offset_boundary(points: &[Vec3], normal: Vec3, amount: f32) -> Result<Vec<Vec3>> {
    (0..points.len())
        .map(|i| {
            let before = normal
                .cross((points[i] - points[(i + points.len() - 1) % points.len()]).normalize());
            let after = normal.cross((points[(i + 1) % points.len()] - points[i]).normalize());
            let denominator = 1.0 + before.dot(after);
            if denominator <= 1.0e-6 {
                return Err(invalid("inset region has an unstable corner"));
            }
            Ok(points[i] + (before + after) * (amount / denominator))
        })
        .collect()
}

// Mean-value coordinates extend a convex boundary deformation to source
// interior vertices without dropping their stable face tessellation.
fn interpolate_boundary(
    point: Vec3,
    boundary: &[Vec3],
    inner: &[Vec3],
    normal: Vec3,
) -> Result<Vec3> {
    let vectors: Vec<_> = boundary.iter().map(|p| (*p - point).as_dvec3()).collect();
    let lengths: Vec<_> = vectors.iter().map(|v| v.length()).collect();
    let mut tangents = Vec::with_capacity(boundary.len());
    for i in 0..boundary.len() {
        let next = (i + 1) % boundary.len();
        let denominator = lengths[i] * lengths[next] + vectors[i].dot(vectors[next]);
        if denominator <= 1.0e-16 || lengths[i] <= 1.0e-10 {
            return Err(invalid(
                "inset interior vertex has unstable boundary coordinates",
            ));
        }
        tangents.push(vectors[i].cross(vectors[next]).dot(normal.as_dvec3()) / denominator);
    }
    let mut weighted = DVec3::ZERO;
    let mut total = 0.0;
    for i in 0..boundary.len() {
        let weight =
            (tangents[(i + boundary.len() - 1) % boundary.len()] + tangents[i]) / lengths[i];
        weighted += inner[i].as_dvec3() * weight;
        total += weight;
    }
    if total <= 1.0e-12 || !weighted.is_finite() {
        return Err(invalid("inset interior interpolation failed"));
    }
    Ok((weighted / total).as_vec3())
}

// A region can move a cap corner outside its original tessellation cell. UVs
// use the closest source fan triangle for linear extrapolation in that case,
// keeping the face's own chart and material rather than borrowing a neighbor.
fn inherit_inset_uv(
    candidate: &mut Mesh,
    source: &Mesh,
    old: &Face,
    new_id: ComponentId,
) -> Result<()> {
    let Some(uv) = source.uv0.get(&old.id) else {
        return Ok(());
    };
    let positions = source.positions(old)?;
    let points = candidate.positions(candidate.face(new_id)?)?;
    let mut corners = Vec::with_capacity(points.len());
    for point in points {
        let mut best = None;
        for i in 1..positions.len() - 1 {
            let a = (positions[i] - positions[0]).as_dvec3();
            let b = (positions[i + 1] - positions[0]).as_dvec3();
            let delta = (point - positions[0]).as_dvec3();
            let denominator = a.dot(a) * b.dot(b) - a.dot(b).powi(2);
            if denominator <= 0.0 {
                continue;
            }
            let y = (b.dot(b) * delta.dot(a) - a.dot(b) * delta.dot(b)) / denominator;
            let z = (a.dot(a) * delta.dot(b) - a.dot(b) * delta.dot(a)) / denominator;
            let x = 1.0 - y - z;
            let score = x.min(y).min(z);
            if best.as_ref().is_none_or(|(previous, _)| score > *previous) {
                let value = Vec2::from(uv[0]) * x as f32
                    + Vec2::from(uv[i]) * y as f32
                    + Vec2::from(uv[i + 1]) * z as f32;
                best = Some((score, value.to_array()));
            }
        }
        corners.push(
            best.ok_or_else(|| invalid("inset UV interpolation failed"))?
                .1,
        );
    }
    candidate.uv0.insert(new_id, corners);
    Ok(())
}
