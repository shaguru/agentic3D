//! Winding-preserving bridge surfaces between two selected boundary loops.
use crate::{ComponentId, EdgeRef, EzeeError, Face, Mesh, Result, TopologyChange, Vertex};
use glam::Vec3;
use std::collections::{BTreeMap, BTreeSet};

struct Loop {
    vertices: Vec<ComponentId>,
    positions: Vec<Vec3>,
    materials: Vec<Option<u32>>,
}

impl Loop {
    fn sample(&self, u: f32) -> Vec3 {
        let at = u * self.positions.len() as f32;
        let i = at.floor() as usize;
        self.positions[i % self.positions.len()]
            .lerp(self.positions[(i + 1) % self.positions.len()], at.fract())
    }
}

impl Mesh {
    /// Join exactly two disjoint, closed boundary loops. Unequal vertex counts
    /// use deterministic triangle/quad strips; source topology stays intact.
    /// `twist` offsets the automatic second-loop alignment in vertex steps.
    /// `spans` includes the end strips. `taper` scales the middle rings while
    /// leaving the two boundaries fixed (1 is a straight bridge).
    pub fn bridge_edge_loops(
        &mut self,
        edges: &[EdgeRef],
        spans: u32,
        twist: i32,
        taper: f32,
    ) -> Result<TopologyChange> {
        if !(1..=64).contains(&spans) || !taper.is_finite() || !(0.01..=10.0).contains(&taper) {
            return Err(EzeeError::InvalidArgument(
                "bridge spans must be 1–64 and taper must be finite in 0.01–10".into(),
            ));
        }
        self.validate()?;
        let [a, mut b] = self.bridge_loops(edges)?;
        // Opposite the second boundary's source winding, retaining its anchor.
        b.vertices[1..].reverse();
        b.positions[1..].reverse();
        let count = a.vertices.len().max(b.vertices.len());
        let mut best = (f64::INFINITY, 0);
        for offset in 0..b.vertices.len() {
            let cost: f64 = (0..count)
                .map(|i| {
                    let u = i as f32 / count as f32;
                    let p = a.sample(u).as_dvec3();
                    let q = b
                        .sample(u + offset as f32 / b.vertices.len() as f32)
                        .as_dvec3();
                    p.distance_squared(q)
                })
                .sum();
            if cost < best.0 {
                best = (cost, offset);
            }
        }
        let offset =
            (best.1 as i64 + i64::from(twist)).rem_euclid(b.vertices.len() as i64) as usize;
        b.vertices.rotate_left(offset);
        b.positions.rotate_left(offset);

        let mut candidate = self.clone();
        candidate.clear_corner_normals();
        let mut change = TopologyChange::default();
        let center = |ring: &Loop| {
            (0..count)
                .map(|i| ring.sample(i as f32 / count as f32))
                .sum::<Vec3>()
                / count as f32
        };
        let center_a = center(&a);
        let center_b = center(&b);
        let mut rings = vec![a.vertices.clone()];
        for span in 1..spans {
            let t = span as f32 / spans as f32;
            let center = center_a.lerp(center_b, t);
            let scale = 1.0 + (taper - 1.0) * (std::f32::consts::PI * t).sin();
            let mut ring = Vec::with_capacity(count);
            for i in 0..count {
                let u = i as f32 / count as f32;
                let position = a.sample(u).lerp(b.sample(u), t);
                let id = candidate.allocate()?;
                candidate.vertices.push(Vertex {
                    id,
                    position: (center + (position - center) * scale).to_array(),
                });
                ring.push(id);
                change.created_vertices.push(id);
            }
            rings.push(ring);
        }
        rings.push(b.vertices);
        let positions: BTreeMap<_, _> = candidate
            .vertices
            .iter()
            .map(|v| (v.id, Vec3::from(v.position)))
            .collect();
        let mapped = !self.uv0.is_empty();
        for (span, pair) in rings.windows(2).enumerate() {
            let (a_ids, b_ids) = (&pair[0], &pair[1]);
            let (n, m) = (a_ids.len(), b_ids.len());
            let (mut i, mut j) = (0, 0);
            let t0 = span as f32 / spans as f32;
            let t1 = (span + 1) as f32 / spans as f32;
            while i < n || j < m {
                let a0 = a_ids[i % n];
                let a1 = a_ids[(i + 1) % n];
                let b0 = b_ids[j % m];
                let b1 = b_ids[(j + 1) % m];
                let u0 = i as f32 / n as f32;
                let u1 = (i + 1) as f32 / n as f32;
                let v0 = j as f32 / m as f32;
                let v1 = (j + 1) as f32 / m as f32;
                let (vertices, uv) = match ((i + 1) * m).cmp(&((j + 1) * n)) {
                    std::cmp::Ordering::Equal => {
                        i += 1;
                        j += 1;
                        (
                            vec![a1, a0, b0, b1],
                            vec![[u1, t0], [u0, t0], [v0, t1], [v1, t1]],
                        )
                    }
                    std::cmp::Ordering::Less => {
                        i += 1;
                        (vec![a1, a0, b0], vec![[u1, t0], [u0, t0], [v0, t1]])
                    }
                    std::cmp::Ordering::Greater => {
                        j += 1;
                        (vec![a0, b0, b1], vec![[u0, t0], [v0, t1], [v1, t1]])
                    }
                };
                let material = a.materials
                    [((u0 * a.materials.len() as f32) as usize).min(a.materials.len() - 1)];
                for corners in patch_polygons(&vertices, &positions)? {
                    let id = candidate.allocate()?;
                    candidate.faces.push(Face {
                        id,
                        vertices: corners.iter().map(|i| vertices[*i]).collect(),
                        material_slot: material,
                    });
                    if mapped {
                        candidate
                            .uv0
                            .insert(id, corners.iter().map(|i| uv[*i]).collect());
                    }
                    change.created_faces.push(id);
                }
            }
        }
        candidate.prune_named_uv_sets()?;
        candidate.validate()?;
        change.selected_faces = change.created_faces.clone();
        *self = candidate;
        Ok(change)
    }

    fn bridge_loops(&self, edges: &[EdgeRef]) -> Result<[Loop; 2]> {
        if !(6..=2048).contains(&edges.len()) {
            return Err(EzeeError::InvalidArgument(
                "bridge requires two complete boundary loops (6–2048 total edges)".into(),
            ));
        }
        let mut selected = BTreeSet::new();
        for edge in edges {
            if !selected.insert(EdgeRef::new(edge.from, edge.to)?) {
                return Err(EzeeError::InvalidArgument(
                    "bridge edge selection contains duplicates".into(),
                ));
            }
        }
        let inventory: BTreeMap<_, _> = self
            .half_edges()?
            .into_iter()
            .filter(|e| e.twin.is_none())
            .map(|e| (EdgeRef::new(e.from, e.to).expect("valid boundary"), e))
            .collect();
        let mut outgoing = BTreeMap::new();
        let mut incoming = BTreeSet::new();
        for edge in selected {
            let half = inventory.get(&edge).ok_or_else(|| {
                EzeeError::InvalidArgument(format!(
                    "bridge edge {} / {} must exist on an open boundary",
                    edge.from.0, edge.to.0
                ))
            })?;
            if outgoing.insert(half.from, (half.to, half.face)).is_some()
                || !incoming.insert(half.to)
            {
                return Err(EzeeError::InvalidArgument(
                    "bridge boundaries must not branch or touch".into(),
                ));
            }
        }
        if outgoing.keys().copied().collect::<BTreeSet<_>>() != incoming {
            return Err(EzeeError::InvalidArgument(
                "select complete closed boundary loops before bridging".into(),
            ));
        }
        let mut loops = Vec::new();
        while let Some((&start, _)) = outgoing.first_key_value() {
            let mut vertices = Vec::new();
            let mut materials = Vec::new();
            let mut current = start;
            loop {
                let (next, face) = outgoing.remove(&current).ok_or_else(|| {
                    EzeeError::InvalidArgument(
                        "bridge boundaries must be disjoint closed loops".into(),
                    )
                })?;
                vertices.push(current);
                materials.push(self.face(face)?.material_slot);
                current = next;
                if current == start {
                    break;
                }
            }
            let positions = vertices
                .iter()
                .map(|id| self.vertex(*id).map(|v| Vec3::from(v.position)))
                .collect::<Result<_>>()?;
            loops.push(Loop {
                vertices,
                positions,
                materials,
            });
        }
        loops.try_into().map_err(|_| {
            EzeeError::InvalidArgument(
                "bridge requires exactly two disjoint closed boundary loops".into(),
            )
        })
    }
}

/// Preserve planar convex quads. Triangulate warped/concave patches only when
/// the chosen diagonal produces two nondegenerate, consistently wound triangles.
fn patch_polygons(
    ids: &[ComponentId],
    positions: &BTreeMap<ComponentId, Vec3>,
) -> Result<Vec<Vec<usize>>> {
    let p: Vec<_> = ids.iter().map(|id| positions[id]).collect();
    let normal: Vec3 = p
        .iter()
        .zip(p.iter().cycle().skip(1))
        .map(|(a, b)| (*a - p[0]).cross(*b - p[0]))
        .sum();
    let normal = normal.try_normalize().ok_or_else(|| {
        EzeeError::InvalidMesh(
            "bridge patch collapsed or crossed; reduce twist/taper or add spans".into(),
        )
    })?;
    let turn = |a: usize, b: usize, c: usize| (p[b] - p[a]).cross(p[c] - p[a]).dot(normal);
    if ids.len() == 3 {
        if turn(0, 1, 2) > 1.0e-10 {
            return Ok(vec![vec![0, 1, 2]]);
        }
    } else {
        let scale = p.iter().map(|q| q.distance(p[0])).fold(1.0_f32, f32::max);
        let planar = p
            .iter()
            .all(|q| (*q - p[0]).dot(normal).abs() <= 1.0e-5 * scale);
        let convex = (0..4).all(|i| turn(i, (i + 1) % 4, (i + 2) % 4) > 1.0e-10);
        if planar && convex {
            return Ok(vec![vec![0, 1, 2, 3]]);
        }
        for pair in [[[0, 1, 2], [0, 2, 3]], [[0, 1, 3], [1, 2, 3]]] {
            if pair.iter().all(|[a, b, c]| turn(*a, *b, *c) > 1.0e-10) {
                return Ok(pair.into_iter().map(Vec::from).collect());
            }
        }
    }
    Err(EzeeError::InvalidMesh(
        "bridge patch is degenerate or folds over; reduce twist/taper or add spans".into(),
    ))
}
