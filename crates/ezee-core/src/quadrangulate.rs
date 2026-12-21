//! Conservative, deterministic triangle pairing on the editable source cage.
use crate::{ComponentId, EdgeRef, EzeeError, Face, Mesh, Result, TopologyChange};
use glam::Vec3;
use std::collections::{BTreeMap, BTreeSet};

struct Pair {
    faces: [ComponentId; 2],
    edge: EdgeRef,
    boundary: Vec<ComponentId>,
    uv: Option<Vec<[f32; 2]>>,
    normals: Option<Vec<[f32; 3]>>,
    material: Option<u32>,
    worst_cosine: f64,
    diagonal_ratio: f64,
}

fn invalid(message: &str) -> EzeeError {
    EzeeError::InvalidArgument(message.into())
}

impl Mesh {
    /// Greedily join selected, compatible neighboring triangles into quads.
    ///
    /// Candidates must be convex, planar, consistently wound and share exact
    /// endpoint corner attributes and material slots. Best right-angle quality
    /// wins, then diagonal balance, canonical edge and face IDs. This is a
    /// deterministic greedy matching, not a globally optimal retopology solver.
    /// Unmatched selected triangles survive and stay selected. No eligible pair
    /// is an error; the source and allocator are unchanged on every error.
    pub fn quadrangulate_faces(&mut self, ids: &[ComponentId]) -> Result<TopologyChange> {
        self.validate_renderable()?;
        let selected: BTreeSet<_> = ids.iter().copied().collect();
        if selected.len() < 2 || selected.len() != ids.len() {
            return Err(invalid(
                "quadrangulate requires at least two unique, explicitly selected triangle faces",
            ));
        }
        let faces: BTreeMap<_, _> = self.faces.iter().map(|face| (face.id, face)).collect();
        for id in &selected {
            let face = faces.get(id).ok_or(EzeeError::FaceNotFound(id.0))?;
            if face.vertices.len() != 3 {
                return Err(invalid(
                    "quadrangulate accepts source triangles only; exclude quads and ngons",
                ));
            }
        }
        let positions: BTreeMap<_, _> = self
            .vertices
            .iter()
            .map(|vertex| (vertex.id, Vec3::from(vertex.position)))
            .collect();
        let mut pairs = Vec::new();
        for edge in self.edges()? {
            if edge.faces.len() != 2 || !edge.faces.iter().all(|id| selected.contains(id)) {
                continue;
            }
            let mut parents = [edge.faces[0], edge.faces[1]];
            parents.sort_unstable();
            if let Some(pair) = compatible_pair(
                self,
                [faces[&parents[0]], faces[&parents[1]]],
                edge.edge,
                &positions,
            ) {
                pairs.push(pair);
            }
        }
        pairs.sort_by(|left, right| {
            left.worst_cosine
                .total_cmp(&right.worst_cosine)
                .then_with(|| left.diagonal_ratio.total_cmp(&right.diagonal_ratio))
                .then_with(|| left.edge.cmp(&right.edge))
                .then_with(|| left.faces.cmp(&right.faces))
        });
        let mut used = BTreeSet::new();
        let mut chosen = Vec::new();
        for pair in pairs {
            if pair.faces.iter().all(|id| !used.contains(id)) {
                used.extend(pair.faces);
                chosen.push(pair);
            }
        }
        if chosen.is_empty() {
            return Err(invalid("quadrangulate found no compatible triangle pairs; select adjacent triangles forming convex planar quads without material, UV, or corner-normal discontinuities"));
        }
        // Allocate in stable source-face order, independently of quality order.
        chosen.sort_by_key(|pair| pair.faces);
        let mut candidate = self.clone();
        candidate.faces.retain(|face| !used.contains(&face.id));
        let mut change = TopologyChange {
            removed_faces: used.iter().copied().collect(),
            selected_faces: selected.difference(&used).copied().collect(),
            ..Default::default()
        };
        for id in &used {
            candidate.uv0.remove(id);
            candidate.corner_normals.remove(id);
        }
        for pair in chosen {
            let id = candidate.allocate()?;
            candidate.faces.push(Face {
                id,
                vertices: pair.boundary,
                material_slot: pair.material,
            });
            if let Some(uv) = pair.uv {
                candidate.uv0.insert(id, uv);
            }
            if let Some(normals) = pair.normals {
                candidate.corner_normals.insert(id, normals);
            }
            for parent in pair.faces {
                change.face_remap.insert(parent, vec![id]);
            }
            change.created_faces.push(id);
            change.selected_faces.push(id);
            change.removed_edges.push(pair.edge);
        }
        change.selected_faces.sort_unstable();
        change.removed_edges.sort_unstable();
        candidate.validate_renderable()?;
        *self = candidate;
        Ok(change)
    }
}

fn compatible_pair(
    mesh: &Mesh,
    faces: [&Face; 2],
    edge: EdgeRef,
    positions: &BTreeMap<ComponentId, Vec3>,
) -> Option<Pair> {
    if faces[0].material_slot != faces[1].material_slot {
        return None;
    }
    let mut outgoing = BTreeMap::new();
    for face in faces {
        for index in 0..3 {
            let (from, to) = (face.vertices[index], face.vertices[(index + 1) % 3]);
            if EdgeRef::new(from, to).ok()? != edge && outgoing.insert(from, to).is_some() {
                return None;
            }
        }
    }
    // The old diagonal becomes corner 0 -> 2, retaining the renderer's fan and
    // the original triangles' interpolation rather than silently flipping it.
    let mut boundary = Vec::with_capacity(4);
    let mut vertex = edge.from;
    for _ in 0..4 {
        boundary.push(vertex);
        vertex = outgoing.remove(&vertex)?;
    }
    if vertex != edge.from
        || !outgoing.is_empty()
        || boundary[2] != edge.to
        || boundary.iter().copied().collect::<BTreeSet<_>>().len() != 4
    {
        return None;
    }
    let points: Vec<_> = boundary.iter().map(|id| positions[id]).collect();
    Mesh::validate_face_geometry(faces[0].id, &points, true, false).ok()?;
    let points_d: Vec<_> = points.iter().map(|p| p.as_dvec3()).collect();
    let triangle_normal = |face: &Face| {
        let p = face
            .vertices
            .iter()
            .map(|id| positions[id].as_dvec3())
            .collect::<Vec<_>>();
        (p[1] - p[0]).cross(p[2] - p[0]).normalize()
    };
    if triangle_normal(faces[0]).dot(triangle_normal(faces[1])) < 1.0 - 1.0e-8 {
        return None;
    }
    let uv = compatible_corners(faces, &boundary, &mesh.uv0)?;
    let normals = compatible_corners(faces, &boundary, &mesh.corner_normals)?;
    let worst_cosine = (0..4)
        .map(|index| {
            let a = (points_d[(index + 3) % 4] - points_d[index]).normalize();
            let b = (points_d[(index + 1) % 4] - points_d[index]).normalize();
            a.dot(b).abs()
        })
        .fold(0.0, f64::max);
    let diagonals = [
        points_d[0].distance(points_d[2]),
        points_d[1].distance(points_d[3]),
    ];
    let diagonal_ratio = diagonals[0].max(diagonals[1]) / diagonals[0].min(diagonals[1]);
    if !worst_cosine.is_finite() || !diagonal_ratio.is_finite() {
        return None;
    }
    Some(Pair {
        faces: [faces[0].id, faces[1].id],
        edge,
        boundary,
        uv,
        normals,
        material: faces[0].material_slot,
        worst_cosine,
        diagonal_ratio,
    })
}

// Outer None rejects a seam or partially mapped channel. Inner None preserves
// an entirely absent channel. Bit equality avoids welding authored differences.
fn compatible_corners<const N: usize>(
    faces: [&Face; 2],
    boundary: &[ComponentId],
    data: &BTreeMap<ComponentId, Vec<[f32; N]>>,
) -> Option<Option<Vec<[f32; N]>>> {
    if faces.iter().all(|face| !data.contains_key(&face.id)) {
        return Some(None);
    }
    let mut values: BTreeMap<ComponentId, [f32; N]> = BTreeMap::new();
    for face in faces {
        for (vertex, value) in face.vertices.iter().zip(data.get(&face.id)?) {
            if let Some(previous) = values.insert(*vertex, *value) {
                if previous
                    .iter()
                    .zip(value)
                    .any(|(a, b)| a.to_bits() != b.to_bits())
                {
                    return None;
                }
            }
        }
    }
    Some(Some(boundary.iter().map(|id| values[id]).collect()))
}
