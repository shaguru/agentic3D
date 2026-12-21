//! Transactional planar-region dissolve. Geometry and IDs are changed only
//! after a complete candidate passes the existing editable-mesh invariants.
use crate::{ComponentId, EdgeRef, EzeeError, Face, Mesh, Result, TopologyChange};
use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet};

const EPS: f64 = 1e-10;
const MAX_BOUNDARY: usize = 256;

fn invalid(message: impl Into<String>) -> EzeeError {
    EzeeError::InvalidArgument(message.into())
}

impl Mesh {
    /// Remove explicit interior edges and merge their planar face regions.
    /// Boundary vertices survive; source interior vertices made unused retire.
    pub fn dissolve_edges(&mut self, edges: &[EdgeRef]) -> Result<TopologyChange> {
        self.validate_renderable()?;
        let mut selected = BTreeSet::new();
        if edges.is_empty() {
            return Err(invalid(
                "dissolve needs at least one explicit interior edge",
            ));
        }
        let inventory: BTreeMap<_, _> = self
            .edges()?
            .into_iter()
            .map(|e| (e.edge, e.faces))
            .collect();
        let mut links = Vec::new();
        for edge in edges {
            let edge = EdgeRef::new(edge.from, edge.to)?;
            if !selected.insert(edge) {
                return Err(invalid("dissolve edge selection contains duplicates"));
            }
            let faces = inventory.get(&edge).ok_or(EzeeError::EdgeNotFound {
                from: edge.from.0,
                to: edge.to.0,
            })?;
            if faces.len() != 2 {
                return Err(invalid("dissolve edges requires two incident faces; boundary edges cannot be dissolved"));
            }
            links.push((faces[0], faces[1]));
        }
        let regions = connected_regions(&links);
        for region in &regions {
            for (edge, faces) in &inventory {
                if faces.len() == 2
                    && faces.iter().all(|id| region.contains(id))
                    && !selected.contains(edge)
                {
                    return Err(invalid("dissolve region contains an unselected internal edge; select every internal division to remove"));
                }
            }
        }
        self.dissolve_regions(&regions, &BTreeSet::new(), &selected)
    }

    /// Remove explicit vertices by merging their complete incident face fans.
    /// An isolated vertex rejects; boundary and interior fans use the same
    /// simple planar-region contract.
    pub fn dissolve_vertices(&mut self, ids: &[ComponentId]) -> Result<TopologyChange> {
        self.validate_renderable()?;
        let selected: BTreeSet<_> = ids.iter().copied().collect();
        if selected.is_empty() || selected.len() != ids.len() {
            return Err(invalid(
                "dissolve vertices needs unique, nonempty vertex IDs",
            ));
        }
        let mut links = Vec::new();
        for id in &selected {
            self.vertex(*id)?;
            let incident: Vec<_> = self
                .faces
                .iter()
                .filter(|f| f.vertices.contains(id))
                .map(|f| f.id)
                .collect();
            let Some(&first) = incident.first() else {
                return Err(invalid(
                    "dissolve cannot remove an isolated vertex; use Delete",
                ));
            };
            for other in incident {
                links.push((first, other));
            }
        }
        self.dissolve_regions(&connected_regions(&links), &selected, &BTreeSet::new())
    }

    fn dissolve_regions(
        &mut self,
        regions: &[BTreeSet<ComponentId>],
        removed_vertices: &BTreeSet<ComponentId>,
        forbidden_edges: &BTreeSet<EdgeRef>,
    ) -> Result<TopologyChange> {
        let source_edges: BTreeSet<_> = self.edges()?.into_iter().map(|e| e.edge).collect();
        let half_edges = self.half_edges()?;
        let mut candidate = self.clone();
        let mut change = TopologyChange::default();
        let mut touched_vertices = BTreeSet::new();
        for region in regions {
            let faces = region
                .iter()
                .map(|id| self.face(*id))
                .collect::<Result<Vec<_>>>()?;
            let material = faces[0].material_slot;
            if faces.iter().any(|face| face.material_slot != material) {
                return Err(invalid("dissolve crosses incompatible material slots"));
            }
            let normal = self.normal(faces[0])?.as_dvec3();
            let origin =
                DVec3::from_array(self.vertex(faces[0].vertices[0])?.position.map(f64::from));
            let vertices: BTreeSet<_> = faces
                .iter()
                .flat_map(|f| f.vertices.iter().copied())
                .collect();
            touched_vertices.extend(vertices.iter().copied());
            let scale = vertices
                .iter()
                .map(|id| {
                    let p = self.vertex(*id).expect("validated source vertex");
                    DVec3::from_array(p.position.map(f64::from)).distance(origin)
                })
                .fold(0.0, f64::max)
                .max(1.0);
            if vertices.iter().any(|id| {
                let p = DVec3::from_array(
                    self.vertex(*id)
                        .expect("validated source vertex")
                        .position
                        .map(f64::from),
                );
                (p - origin).dot(normal).abs() > scale * 1e-5
            }) || faces.iter().any(|f| {
                self.normal(f)
                    .is_ok_and(|n| n.as_dvec3().dot(normal) < 1.0 - 1e-5)
            }) {
                return Err(invalid(
                    "dissolve requires a planar, consistently wound face region; flatten it first",
                ));
            }
            let mut outgoing = BTreeMap::new();
            let mut incoming = BTreeSet::new();
            for half in half_edges.iter().filter(|h| region.contains(&h.face)) {
                if half
                    .twin
                    .is_some_and(|twin| region.contains(&half_edges[twin].face))
                {
                    continue;
                }
                if outgoing.insert(half.from, half.to).is_some() || !incoming.insert(half.to) {
                    return Err(invalid(
                        "dissolve region boundary branches or touches itself",
                    ));
                }
            }
            if outgoing.is_empty() || outgoing.keys().copied().collect::<BTreeSet<_>>() != incoming
            {
                return Err(invalid(
                    "dissolve region needs one complete simple boundary",
                ));
            }
            let start = *outgoing.first_key_value().expect("nonempty boundary").0;
            let mut current = start;
            let mut boundary = Vec::new();
            loop {
                boundary.push(current);
                current = outgoing
                    .remove(&current)
                    .ok_or_else(|| invalid("dissolve boundary is open or ambiguous"))?;
                if current == start {
                    break;
                }
            }
            if !outgoing.is_empty() {
                return Err(invalid(
                    "dissolve regions with holes or multiple boundaries are unsupported",
                ));
            }
            boundary.retain(|id| !removed_vertices.contains(id));
            if !(3..=MAX_BOUNDARY).contains(&boundary.len()) {
                return Err(invalid(
                    "dissolve requires 3–256 retained boundary vertices per region",
                ));
            }
            let uv = collect_corners(&faces, &self.uv0, "UV")?;
            let normals = collect_corners(&faces, &self.corner_normals, "corner-normal")?;
            let polygons = region_polygons(self, &boundary, normal, forbidden_edges)?;
            candidate.faces.retain(|face| !region.contains(&face.id));
            for id in region {
                candidate.uv0.remove(id);
                candidate.corner_normals.remove(id);
                change.removed_faces.push(*id);
            }
            let mut children = Vec::new();
            for polygon in polygons {
                let id = candidate.allocate()?;
                if let Some(values) = &uv {
                    candidate
                        .uv0
                        .insert(id, polygon.iter().map(|v| values[v]).collect());
                }
                if let Some(values) = &normals {
                    candidate
                        .corner_normals
                        .insert(id, polygon.iter().map(|v| values[v]).collect());
                }
                candidate.faces.push(Face {
                    id,
                    vertices: polygon,
                    material_slot: material,
                });
                children.push(id);
                change.created_faces.push(id);
                change.selected_faces.push(id);
            }
            for old in region {
                change.face_remap.insert(*old, children.clone());
            }
        }
        let used: BTreeSet<_> = candidate
            .faces
            .iter()
            .flat_map(|face| face.vertices.iter().copied())
            .collect();
        candidate
            .vertices
            .retain(|vertex| !touched_vertices.contains(&vertex.id) || used.contains(&vertex.id));
        if removed_vertices
            .iter()
            .any(|id| candidate.vertices.iter().any(|vertex| vertex.id == *id))
        {
            return Err(invalid(
                "dissolve target vertex is still referenced outside its complete face region",
            ));
        }
        candidate.validate_renderable()?;
        let final_edges: BTreeSet<_> = candidate.edges()?.into_iter().map(|e| e.edge).collect();
        if forbidden_edges
            .iter()
            .any(|edge| final_edges.contains(edge))
        {
            return Err(invalid(
                "dissolve would recreate a selected edge; choose a different face region",
            ));
        }
        change.removed_edges = source_edges.difference(&final_edges).copied().collect();
        let retained: BTreeSet<_> = candidate.vertices.iter().map(|v| v.id).collect();
        change.removed_vertices = self
            .vertices
            .iter()
            .map(|v| v.id)
            .filter(|id| !retained.contains(id))
            .collect();
        *self = candidate;
        Ok(change)
    }
}

fn connected_regions(links: &[(ComponentId, ComponentId)]) -> Vec<BTreeSet<ComponentId>> {
    let mut neighbors = BTreeMap::<ComponentId, BTreeSet<ComponentId>>::new();
    for (a, b) in links {
        neighbors.entry(*a).or_default().insert(*b);
        neighbors.entry(*b).or_default().insert(*a);
    }
    let mut regions = Vec::new();
    while let Some((&seed, _)) = neighbors.first_key_value() {
        let mut pending = vec![seed];
        let mut region = BTreeSet::new();
        while let Some(id) = pending.pop() {
            if region.insert(id) {
                if let Some(next) = neighbors.remove(&id) {
                    pending.extend(next);
                }
            }
        }
        regions.push(region);
    }
    regions
}

fn collect_corners<const N: usize>(
    faces: &[&Face],
    data: &BTreeMap<ComponentId, Vec<[f32; N]>>,
    label: &str,
) -> Result<Option<BTreeMap<ComponentId, [f32; N]>>> {
    if faces.iter().all(|f| !data.contains_key(&f.id)) {
        return Ok(None);
    }
    let mut values = BTreeMap::new();
    for face in faces {
        let corners=data.get(&face.id).ok_or_else(||invalid(format!("dissolve crosses missing {label} data; preserve the seam or clear the channel explicitly")))?;
        for (id, value) in face.vertices.iter().zip(corners) {
            if let Some(old) = values.insert(*id, *value) {
                if old.iter().zip(value).any(|(a, b)| (*a - *b).abs() > 1e-6) {
                    return Err(invalid(format!("dissolve crosses a {label} seam; preserve the seam or clear the channel explicitly")));
                }
            }
        }
    }
    Ok(Some(values))
}

fn turn(a: DVec2, b: DVec2, c: DVec2) -> f64 {
    (b - a).perp_dot(c - a)
}
fn on_segment(a: DVec2, b: DVec2, p: DVec2) -> bool {
    turn(a, b, p).abs() <= EPS && (p - a).dot(p - b) <= EPS
}
fn touches(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let (x, y, z, w) = (turn(a, b, c), turn(a, b, d), turn(c, d, a), turn(c, d, b));
    (x * y < -EPS * EPS && z * w < -EPS * EPS)
        || on_segment(a, b, c)
        || on_segment(a, b, d)
        || on_segment(c, d, a)
        || on_segment(c, d, b)
}
fn inside(p: DVec2, points: &[DVec2]) -> bool {
    let mut result = false;
    for i in 0..points.len() {
        let (a, b) = (points[i], points[(i + 1) % points.len()]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            result = !result;
        }
    }
    result
}

/// A deterministic dynamic program avoids greedy ear-choice failures when a
/// selected division is forbidden. O(B³) time, O(B²) memory, B <= 256.
fn region_polygons(
    mesh: &Mesh,
    ids: &[ComponentId],
    normal: DVec3,
    forbidden: &BTreeSet<EdgeRef>,
) -> Result<Vec<Vec<ComponentId>>> {
    let origin = DVec3::from_array(mesh.vertex(ids[0])?.position.map(f64::from));
    let positions = ids
        .iter()
        .map(|id| Ok(DVec3::from_array(mesh.vertex(*id)?.position.map(f64::from)) - origin))
        .collect::<Result<Vec<_>>>()?;
    let scale = positions.iter().map(|p| p.length()).fold(0.0, f64::max);
    if scale <= 1e-8 {
        return Err(invalid("dissolve boundary has zero extent"));
    }
    let axis = normal.abs();
    let points: Vec<_> = positions
        .iter()
        .map(|p| {
            let p = *p / scale;
            if axis.x >= axis.y && axis.x >= axis.z {
                DVec2::new(p.y, p.z)
            } else if axis.y >= axis.z {
                DVec2::new(p.z, p.x)
            } else {
                DVec2::new(p.x, p.y)
            }
        })
        .collect();
    let n = ids.len();
    let area = (0..n)
        .map(|i| points[i].perp_dot(points[(i + 1) % n]))
        .sum::<f64>();
    if area.abs() <= EPS {
        return Err(invalid("dissolve boundary has zero area"));
    }
    let sign = area.signum();
    for i in 0..n {
        if points[i].distance_squared(points[(i + 1) % n]) <= EPS * EPS {
            return Err(invalid("dissolve boundary contains coincident corners"));
        }
        for j in i + 1..n {
            if j == i + 1 || (i == 0 && j == n - 1) {
                continue;
            }
            if touches(
                points[i],
                points[(i + 1) % n],
                points[j],
                points[(j + 1) % n],
            ) {
                return Err(invalid(
                    "dissolve boundary self-intersects or touches itself",
                ));
            }
        }
    }
    if (0..n).all(|i| turn(points[i], points[(i + 1) % n], points[(i + 2) % n]) * sign > EPS) {
        return Ok(vec![ids.to_vec()]);
    }
    let mut allowed = vec![vec![false; n]; n];
    for i in 0..n {
        for j in i + 1..n {
            let edge = EdgeRef::new(ids[i], ids[j])?;
            let adjacent = j == i + 1 || (i == 0 && j == n - 1);
            let clear = adjacent
                || (!(0..n)
                    .any(|k| k != i && k != j && on_segment(points[i], points[j], points[k]))
                    && !(0..n).any(|k| {
                        let l = (k + 1) % n;
                        k != i
                            && k != j
                            && l != i
                            && l != j
                            && touches(points[i], points[j], points[k], points[l])
                    })
                    && inside((points[i] + points[j]) * 0.5, &points));
            allowed[i][j] = clear && !forbidden.contains(&edge);
        }
    }
    let mut split = vec![vec![None; n]; n];
    let mut valid = vec![vec![false; n]; n];
    for i in 0..n - 1 {
        valid[i][i + 1] = allowed[i][i + 1];
    }
    for length in 2..n {
        for i in 0..n - length {
            let j = i + length;
            if !allowed[i][j] {
                continue;
            }
            if let Some(k) = (i + 1..j).find(|k| {
                valid[i][*k] && valid[*k][j] && turn(points[i], points[*k], points[j]) * sign > EPS
            }) {
                valid[i][j] = true;
                split[i][j] = Some(k);
            }
        }
    }
    if !valid[0][n - 1] {
        return Err(invalid("dissolve region cannot be triangulated without recreating selected edges or degeneracy"));
    }
    let mut polygons = Vec::with_capacity(n - 2);
    let mut pending = vec![(0, n - 1)];
    while let Some((i, j)) = pending.pop() {
        if j <= i + 1 {
            continue;
        }
        let k = split[i][j].expect("validated triangulation split");
        polygons.push(vec![ids[i], ids[k], ids[j]]);
        pending.push((k, j));
        pending.push((i, k));
    }
    Ok(polygons)
}
