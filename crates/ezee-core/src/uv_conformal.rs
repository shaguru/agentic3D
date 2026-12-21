//! Deterministic least-squares conformal mapping of complete, already cut UV charts.
use crate::{ComponentId, EdgeRef, EzeeError, Face, Mesh, Result};
use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const MAX_CHART_VERTICES: usize = 2048;
const MAX_CHART_TRIANGLES: usize = 4096;
const MAX_TOTAL_TRIANGLES: usize = 8192;
const MAX_CHARTS: usize = 128;
const MAX_ITERATIONS: usize = 2048;
const MAX_SOLVER_WORK: usize = 64_000_000;
const UV_EPSILON: f32 = 1e-6;

fn invalid(message: impl Into<String>) -> EzeeError {
    EzeeError::InvalidArgument(format!("conformal UV unwrap: {}", message.into()))
}

fn seam_advice(message: &str) -> EzeeError {
    invalid(format!(
        "{message}; mark UV seams to make each chart one open disk, then unwrap the whole chart"
    ))
}

#[derive(Clone)]
struct Incident {
    face: ComponentId,
    // Indices of the canonical edge endpoints, not directed face winding.
    corners: [usize; 2],
}

type Inventory = BTreeMap<EdgeRef, Vec<Incident>>;

fn inventory(mesh: &Mesh, faces: &BTreeMap<ComponentId, &Face>) -> Result<Inventory> {
    let mut edges = BTreeMap::<EdgeRef, Vec<Incident>>::new();
    for (id, face) in faces {
        if !mesh.uv0.contains_key(id) {
            continue;
        }
        for i in 0..face.vertices.len() {
            let j = (i + 1) % face.vertices.len();
            let edge = EdgeRef::new(face.vertices[i], face.vertices[j])?;
            let corners = if face.vertices[i] == edge.from {
                [i, j]
            } else {
                [j, i]
            };
            edges
                .entry(edge)
                .or_default()
                .push(Incident { face: *id, corners });
        }
    }
    Ok(edges)
}

fn continuous(mesh: &Mesh, a: &Incident, b: &Incident) -> bool {
    a.corners.iter().zip(b.corners).all(|(i, j)| {
        let x = mesh.uv0[&a.face][*i];
        let y = mesh.uv0[&b.face][j];
        (0..2).all(|k| (x[k] - y[k]).abs() <= UV_EPSILON)
    })
}

impl Mesh {
    /// Flatten complete mapped UV0 charts by least-squares conformal mapping.
    /// Empty scope means all mapped faces. Existing endpoint UV discontinuities
    /// cut the surface; a selected chart must be a connected, orientable open
    /// disk after those cuts. No mesh topology or non-UV attribute is changed.
    /// The operation stages all charts and commits only after solver, foldover,
    /// representability and source-seam checks pass.
    pub fn unwrap_uv0_conformal(&mut self, face_ids: &[ComponentId]) -> Result<()> {
        self.validate()?;
        let faces: BTreeMap<_, _> = self.faces.iter().map(|face| (face.id, face)).collect();
        let selected = if face_ids.is_empty() {
            self.uv0.keys().copied().collect::<BTreeSet<_>>()
        } else {
            let mut selected = BTreeSet::new();
            for id in face_ids {
                if !selected.insert(*id) {
                    return Err(invalid("duplicate face IDs"));
                }
                if !faces.contains_key(id) {
                    return Err(EzeeError::FaceNotFound(id.0));
                }
                if !self.uv0.contains_key(id) {
                    return Err(invalid(format!("face {} is unmapped", id.0)));
                }
            }
            selected
        };
        if selected.is_empty() {
            return Err(invalid("no mapped UV0 faces to unwrap"));
        }
        let edges = inventory(self, &faces)?;
        let mut neighbors = BTreeMap::<ComponentId, Vec<ComponentId>>::new();
        for incident in edges.values() {
            if let [a, b] = incident.as_slice() {
                if continuous(self, a, b) {
                    neighbors.entry(a.face).or_default().push(b.face);
                    neighbors.entry(b.face).or_default().push(a.face);
                }
            }
        }
        let mut charts = Vec::new();
        let mut seen = BTreeSet::new();
        for seed in &selected {
            if !seen.insert(*seed) {
                continue;
            }
            let mut chart = Vec::new();
            let mut queue = VecDeque::from([*seed]);
            while let Some(id) = queue.pop_front() {
                if !selected.contains(&id) {
                    return Err(invalid("whole-chart selection required; include every mapped face in each selected UV chart"));
                }
                chart.push(id);
                for other in neighbors.get(&id).into_iter().flatten() {
                    if seen.insert(*other) {
                        queue.push_back(*other);
                    }
                }
            }
            chart.sort_unstable();
            charts.push(chart);
        }
        if charts.len() > MAX_CHARTS {
            return Err(invalid(
                "at most 128 charts per command; unwrap a smaller scope",
            ));
        }
        let triangle_count: usize = selected.iter().map(|id| faces[id].vertices.len() - 2).sum();
        if triangle_count > MAX_TOTAL_TRIANGLES {
            return Err(invalid(
                "at most 8192 source fan triangles per command; unwrap a smaller scope",
            ));
        }
        let positions: BTreeMap<_, _> = self
            .vertices
            .iter()
            .map(|v| (v.id, DVec3::from_array(v.position.map(f64::from))))
            .collect();
        let mut candidate = self.clone();
        let mut work = MAX_SOLVER_WORK;
        let mut offset = 0.0;
        for chart in charts {
            let cut = CutChart::new(self, &faces, &edges, &positions, &chart)?;
            let mut uv = cut.solve(&mut work)?;
            let min = uv
                .iter()
                .copied()
                .fold(DVec2::splat(f64::INFINITY), DVec2::min);
            let max = uv
                .iter()
                .copied()
                .fold(DVec2::splat(f64::NEG_INFINITY), DVec2::max);
            for value in &mut uv {
                *value = *value - min + DVec2::new(offset, 0.0);
            }
            offset += max.x - min.x + 2.0;
            let stored: Vec<_> = uv.iter().map(|value| value.as_vec2().to_array()).collect();
            if stored
                .iter()
                .flatten()
                .any(|v| !v.is_finite() || v.abs() > 1e6)
            {
                return Err(invalid("flattened chart exceeds finite UV range [-1000000,1000000]; reduce object-local geometry scale"));
            }
            // The f32 result, rather than only the f64 solution, must still be
            // an injective disk with positive triangle area.
            let stored_double: Vec<_> = stored
                .iter()
                .map(|v| DVec2::new(f64::from(v[0]), f64::from(v[1])))
                .collect();
            cut.validate_map(&stored_double)?;
            for (face, nodes) in &cut.face_nodes {
                candidate
                    .uv0
                    .insert(*face, nodes.iter().map(|node| stored[*node]).collect());
            }
        }
        // Do not silently erase an authored seam, including a seam whose faces
        // are connected by an alternate route, or join an unchanged chart.
        for incident in edges.values() {
            if let [a, b] = incident.as_slice() {
                if continuous(self, a, b) != continuous(&candidate, a, b) {
                    return Err(seam_advice("output would change an existing UV seam; extend the cut or use smaller separate charts"));
                }
            }
        }
        candidate.rebuild_uv0_seams()?;
        candidate.prune_named_uv_sets()?;
        candidate.validate()?;
        *self = candidate;
        Ok(())
    }
}

struct Union(Vec<usize>);
impl Union {
    fn root(&mut self, mut x: usize) -> usize {
        while self.0[x] != x {
            self.0[x] = self.0[self.0[x]];
            x = self.0[x];
        }
        x
    }
    fn join(&mut self, a: usize, b: usize) {
        let a = self.root(a);
        let b = self.root(b);
        self.0[a.max(b)] = a.min(b);
    }
}

struct CutChart {
    points: Vec<DVec3>,
    source_ids: Vec<ComponentId>,
    triangles: Vec<[usize; 3]>,
    face_nodes: BTreeMap<ComponentId, Vec<usize>>,
    boundary: Vec<usize>,
}

impl CutChart {
    fn new(
        mesh: &Mesh,
        faces: &BTreeMap<ComponentId, &Face>,
        edges: &Inventory,
        positions: &BTreeMap<ComponentId, DVec3>,
        chart: &[ComponentId],
    ) -> Result<Self> {
        let triangle_count: usize = chart.iter().map(|id| faces[id].vertices.len() - 2).sum();
        if triangle_count > MAX_CHART_TRIANGLES {
            return Err(invalid(
                "a chart exceeds 4096 source fan triangles; add seams to make smaller charts",
            ));
        }
        let mut corners = BTreeMap::new();
        let mut corner_ids = Vec::new();
        for id in chart {
            for (i, vertex) in faces[id].vertices.iter().enumerate() {
                corners.insert((*id, i), corner_ids.len());
                corner_ids.push(*vertex);
            }
        }
        let mut union = Union((0..corner_ids.len()).collect());
        for incident in edges.values() {
            if let [a, b] = incident.as_slice() {
                if corners.contains_key(&(a.face, a.corners[0]))
                    && corners.contains_key(&(b.face, b.corners[0]))
                    && continuous(mesh, a, b)
                {
                    for k in 0..2 {
                        union.join(
                            corners[&(a.face, a.corners[k])],
                            corners[&(b.face, b.corners[k])],
                        );
                    }
                }
            }
        }
        let mut nodes = BTreeMap::new();
        let mut points = Vec::new();
        let mut source_ids = Vec::new();
        let mut corner_nodes = Vec::with_capacity(corner_ids.len());
        for (i, vertex) in corner_ids.iter().enumerate() {
            let representative = union.root(i);
            let node = *nodes.entry(representative).or_insert_with(|| {
                points.push(positions[vertex]);
                source_ids.push(*vertex);
                points.len() - 1
            });
            corner_nodes.push(node);
        }
        if points.len() > MAX_CHART_VERTICES {
            return Err(invalid(
                "a cut chart exceeds 2048 vertices; add seams to make smaller charts",
            ));
        }
        let mut face_nodes = BTreeMap::new();
        let mut triangles = Vec::new();
        for id in chart {
            let face: Vec<_> = (0..faces[id].vertices.len())
                .map(|i| corner_nodes[corners[&(*id, i)]])
                .collect();
            for i in 1..face.len() - 1 {
                triangles.push([face[0], face[i], face[i + 1]]);
            }
            face_nodes.insert(*id, face);
        }
        // A discontinuous edge whose endpoint wedges still coincide cannot be
        // represented as a simple disk boundary: the seam must be extended.
        for incident in edges.values() {
            if let [a, b] = incident.as_slice() {
                if let (Some(x), Some(y)) = (face_nodes.get(&a.face), face_nodes.get(&b.face)) {
                    if !continuous(mesh, a, b) && (0..2).all(|k| x[a.corners[k]] == y[b.corners[k]])
                    {
                        return Err(seam_advice("a seam terminates inside an uncut vertex fan"));
                    }
                }
            }
        }
        let mut edge_triangles = BTreeMap::<(usize, usize), Vec<(usize, usize)>>::new();
        let mut links = vec![Vec::new(); points.len()];
        for [a, b, c] in &triangles {
            if a == b || b == c || a == c {
                return Err(seam_advice("a triangle repeats a cut vertex"));
            }
            for (x, y, z) in [(*a, *b, *c), (*b, *c, *a), (*c, *a, *b)] {
                edge_triangles
                    .entry((x.min(y), x.max(y)))
                    .or_default()
                    .push((x, y));
                links[x].push((y, z));
            }
        }
        let mut boundary_next = BTreeMap::new();
        let mut boundary_previous = BTreeSet::new();
        for incident in edge_triangles.values() {
            match incident.as_slice() {
                [(a, b)] => {
                    if boundary_next.insert(*a, *b).is_some() || !boundary_previous.insert(*b) {
                        return Err(seam_advice("chart has a pinched or branching boundary"));
                    }
                }
                [(a, b), (c, d)] if a == d && b == c => {}
                _ => return Err(seam_advice("chart is not an orientable manifold")),
            }
        }
        if boundary_next.len() < 3 {
            return Err(seam_advice("chart is closed or has no usable boundary"));
        }
        if points.len() as isize - edge_triangles.len() as isize + triangles.len() as isize != 1 {
            return Err(seam_advice("chart contains a hole or handle"));
        }
        let start = *boundary_next.keys().next().expect("nonempty boundary");
        let mut boundary = vec![start];
        let mut visited = BTreeSet::from([start]);
        let mut next = *boundary_next.get(&start).expect("start exists");
        while next != start {
            if !visited.insert(next) {
                return Err(seam_advice("chart boundary repeats a vertex"));
            }
            boundary.push(next);
            next = *boundary_next
                .get(&next)
                .ok_or_else(|| seam_advice("chart boundary is open"))?;
        }
        if boundary.len() != boundary_next.len() {
            return Err(seam_advice("chart has multiple boundary loops"));
        }
        for (node, pairs) in links.iter().enumerate() {
            let mut link = BTreeMap::<usize, Vec<usize>>::new();
            for (a, b) in pairs {
                link.entry(*a).or_default().push(*b);
                link.entry(*b).or_default().push(*a);
            }
            let endpoints = link.values().filter(|v| v.len() == 1).count();
            if link.values().any(|v| v.len() > 2)
                || endpoints != if visited.contains(&node) { 2 } else { 0 }
            {
                return Err(seam_advice("chart has a nonmanifold cut vertex"));
            }
            let mut reached = BTreeSet::new();
            let mut pending = vec![*link
                .keys()
                .next()
                .ok_or_else(|| seam_advice("unused chart vertex"))?];
            while let Some(v) = pending.pop() {
                if reached.insert(v) {
                    pending.extend(&link[&v]);
                }
            }
            if reached.len() != link.len() {
                return Err(seam_advice("chart has a disconnected vertex fan"));
            }
        }
        Ok(Self {
            points,
            source_ids,
            triangles,
            face_nodes,
            boundary,
        })
    }

    fn solve(&self, work: &mut usize) -> Result<Vec<DVec2>> {
        let pin0 = *self
            .boundary
            .iter()
            .min_by_key(|i| (self.source_ids[**i], **i))
            .expect("validated boundary");
        let pin1 = *self
            .boundary
            .iter()
            .filter(|i| **i != pin0)
            .max_by(|a, b| {
                self.points[**a]
                    .distance_squared(self.points[pin0])
                    .total_cmp(&self.points[**b].distance_squared(self.points[pin0]))
                    .then_with(|| b.cmp(a))
            })
            .expect("at least three boundary nodes");
        if self.points[pin0].distance_squared(self.points[pin1]) <= 0.0 {
            return Err(seam_advice("boundary pins coincide geometrically"));
        }
        let mut free = vec![None; self.points.len() * 2];
        let mut variable_count = 0;
        for (i, value) in free.iter_mut().enumerate() {
            if i / 2 != pin0 && i / 2 != pin1 {
                *value = Some(variable_count);
                variable_count += 1;
            }
        }
        let mut rows = Vec::with_capacity(self.triangles.len() * 2);
        let mut surface_area = 0.0;
        for triangle in &self.triangles {
            let [p0, p1, p2] = triangle.map(|i| self.points[i]);
            let e = p1 - p0;
            let length = e.length();
            let twice_area = e.cross(p2 - p0).length();
            let largest_edge = length.max((p2 - p0).length()).max((p2 - p1).length());
            if !twice_area.is_finite() || twice_area <= largest_edge * largest_edge * 1e-10 {
                return Err(invalid("degenerate or ill-conditioned source triangle; repair geometry before unwrapping"));
            }
            surface_area += twice_area * 0.5;
            let q1 = DVec2::new(length, 0.0);
            let q2 = DVec2::new(e.dot(p2 - p0) / length, twice_area / length);
            let coefficients = [q1 - q2, q2, -q1].map(|v| v / twice_area.sqrt());
            for imaginary in [false, true] {
                let mut row = Row {
                    entries: Vec::with_capacity(6),
                    rhs: 0.0,
                };
                for (node, c) in triangle.iter().zip(coefficients) {
                    let weights = if imaginary { [c.y, c.x] } else { [c.x, -c.y] };
                    for (axis, weight) in weights.into_iter().enumerate() {
                        if let Some(index) = free[node * 2 + axis] {
                            row.entries.push((index, weight));
                        } else if *node == pin1 && axis == 0 {
                            row.rhs -= weight;
                        }
                    }
                }
                rows.push(row);
            }
        }
        let solution = least_squares(&rows, variable_count, work)?;
        let mut uv: Vec<_> = (0..self.points.len())
            .map(|node| {
                if node == pin0 {
                    DVec2::ZERO
                } else if node == pin1 {
                    DVec2::X
                } else {
                    DVec2::new(
                        solution[free[node * 2].unwrap()],
                        solution[free[node * 2 + 1].unwrap()],
                    )
                }
            })
            .collect();
        self.validate_map(&uv)?;
        let uv_area: f64 = self
            .triangles
            .iter()
            .map(|t| orient(uv[t[0]], uv[t[1]], uv[t[2]]) * 0.5)
            .sum();
        let scale = (surface_area / uv_area).sqrt();
        if !scale.is_finite() || scale <= 0.0 {
            return Err(invalid("nonfinite chart area normalization"));
        }
        for value in &mut uv {
            *value *= scale;
        }
        Ok(uv)
    }

    fn validate_map(&self, uv: &[DVec2]) -> Result<()> {
        if uv.iter().any(|v| !v.is_finite()) {
            return Err(invalid("solver produced nonfinite coordinates"));
        }
        for t in &self.triangles {
            let [a, b, c] = t.map(|i| uv[i]);
            let longest_squared = (b - a)
                .length_squared()
                .max((c - a).length_squared())
                .max((c - b).length_squared());
            if orient(a, b, c) <= longest_squared * 1e-10 {
                return Err(seam_advice("solution folds, collapses a triangle, or loses UV precision; use smaller charts"));
            }
        }
        for i in 0..self.boundary.len() {
            let i_next = (i + 1) % self.boundary.len();
            for j in i + 1..self.boundary.len() {
                let j_next = (j + 1) % self.boundary.len();
                if i_next == j || j_next == i {
                    continue;
                }
                let [a, b, c, d] = [
                    self.boundary[i],
                    self.boundary[i_next],
                    self.boundary[j],
                    self.boundary[j_next],
                ]
                .map(|v| uv[v]);
                if intersect_segments(a, b, c, d) {
                    return Err(seam_advice(
                        "solution boundary overlaps or touches itself; add seams",
                    ));
                }
            }
        }
        Ok(())
    }
}

fn orient(a: DVec2, b: DVec2, c: DVec2) -> f64 {
    robust::orient2d(
        robust::Coord { x: a.x, y: a.y },
        robust::Coord { x: b.x, y: b.y },
        robust::Coord { x: c.x, y: c.y },
    )
}

fn intersect_segments(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    if a.x.max(b.x) < c.x.min(d.x)
        || c.x.max(d.x) < a.x.min(b.x)
        || a.y.max(b.y) < c.y.min(d.y)
        || c.y.max(d.y) < a.y.min(b.y)
    {
        return false;
    }
    let x = orient(a, b, c);
    let y = orient(a, b, d);
    let z = orient(c, d, a);
    let w = orient(c, d, b);
    (x == 0.0 || y == 0.0 || x.is_sign_positive() != y.is_sign_positive())
        && (z == 0.0 || w == 0.0 || z.is_sign_positive() != w.is_sign_positive())
}

struct Row {
    entries: Vec<(usize, f64)>,
    rhs: f64,
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn normal_product(rows: &[Row], x: &[f64], out: &mut [f64], work: &mut usize) -> Result<()> {
    let cost: usize = rows.iter().map(|row| row.entries.len() * 2).sum();
    *work = work.checked_sub(cost).ok_or_else(|| invalid("solver work budget exhausted (64000000 coefficient visits); add seams or unwrap fewer charts"))?;
    out.fill(0.0);
    for row in rows {
        let value: f64 = row.entries.iter().map(|(i, a)| x[*i] * a).sum();
        for (i, a) in &row.entries {
            out[*i] += a * value;
        }
    }
    Ok(())
}

/// Sparse A^T A products avoid allocating a dense matrix. The normal-equation
/// residual is recomputed before acceptance, rather than trusting only the
/// recurrence residual of preconditioned conjugate gradients.
fn least_squares(rows: &[Row], n: usize, work: &mut usize) -> Result<Vec<f64>> {
    let mut diagonal = vec![0.0; n];
    let mut b = vec![0.0; n];
    for row in rows {
        for (i, a) in &row.entries {
            diagonal[*i] += a * a;
            b[*i] += a * row.rhs;
        }
    }
    if diagonal.iter().any(|v| !v.is_finite() || *v <= 1e-20) {
        return Err(seam_advice("singular or ill-conditioned chart system"));
    }
    let mut x = vec![0.0; n];
    let mut r = b.clone();
    let mut z: Vec<_> = r.iter().zip(&diagonal).map(|(r, d)| r / d).collect();
    let mut p = z.clone();
    let mut rz = dot(&r, &z);
    let norm_b = dot(&b, &b).sqrt();
    if !norm_b.is_finite() || norm_b <= 0.0 {
        return Err(seam_advice("chart pins do not constrain a usable solution"));
    }
    let tolerance = norm_b * 1e-10;
    let mut ap = vec![0.0; n];
    for iteration in 0..MAX_ITERATIONS {
        normal_product(rows, &p, &mut ap, work)?;
        let denominator = dot(&p, &ap);
        if !denominator.is_finite() || denominator <= 0.0 || !rz.is_finite() || rz <= 0.0 {
            return Err(seam_advice(
                "solver lost positive definiteness; repair or split the chart",
            ));
        }
        let alpha = rz / denominator;
        for i in 0..n {
            x[i] += alpha * p[i];
            r[i] -= alpha * ap[i];
        }
        let recurrence_norm = dot(&r, &r).sqrt();
        if recurrence_norm <= tolerance || iteration % 32 == 31 {
            normal_product(rows, &x, &mut ap, work)?;
            for i in 0..n {
                r[i] = b[i] - ap[i];
            }
            if dot(&r, &r).sqrt() <= tolerance {
                if x.iter().any(|v| !v.is_finite()) {
                    return Err(invalid("nonfinite solver result"));
                }
                return Ok(x);
            }
            // A refreshed residual must restart the conjugate direction.
            for i in 0..n {
                z[i] = r[i] / diagonal[i];
            }
            p.clone_from(&z);
            rz = dot(&r, &z);
            continue;
        }
        for i in 0..n {
            z[i] = r[i] / diagonal[i];
        }
        let next_rz = dot(&r, &z);
        let beta = next_rz / rz;
        for i in 0..n {
            p[i] = z[i] + beta * p[i];
        }
        rz = next_rz;
    }
    Err(invalid("solver did not converge to relative normal-equation residual 1e-10 within 2048 iterations; add seams to make smaller charts"))
}
