use crate::boolean_cancellation::checkpoint;
use crate::{EzeeError, MirrorAxis, Result, Transform};
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::atomic::AtomicBool;

/// Monotonic ID scoped to an object's mesh, never an array index.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(transparent)]
pub struct ComponentId(pub u64);

/// A stable, object-local edge reference. Editable topology stores polygon
/// loops rather than a second persisted edge table, so an edge is identified
/// by its two endpoint component IDs. `from` and `to` are canonicalized for
/// comparisons; winding is recovered from the owning face when evaluating an
/// operation.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct EdgeRef {
    pub from: ComponentId,
    pub to: ComponentId,
}

impl EdgeRef {
    pub fn new(a: ComponentId, b: ComponentId) -> Result<Self> {
        if a == b {
            return Err(EzeeError::InvalidArgument(
                "edge endpoints must be distinct".into(),
            ));
        }
        Ok(if a < b {
            Self { from: a, to: b }
        } else {
            Self { from: b, to: a }
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Vertex {
    pub id: ComponentId,
    pub position: [f32; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Face {
    pub id: ComponentId,
    pub vertices: Vec<ComponentId>,
    /// Index into the owning object's material slot list. `None` falls back
    /// to the object's legacy material assignment (or viewport clay).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material_slot: Option<u32>,
}

/// A persisted, named UV attribute set.
///
/// UV0 remains the compact legacy field on [`Mesh`] because it is part of the
/// original on-disk contract. Additional sets use this wrapper so each set can
/// retain its own per-corner values and explicit chart boundaries without
/// coupling their seams to UV0.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NamedUvSet {
    /// One UV value for every corner of each mapped face.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "deserialize_component_map"
    )]
    pub faces: BTreeMap<ComponentId, Vec<[f32; 2]>>,
    /// Explicit chart boundaries for this set, independent from UV0 seams.
    #[serde(default)]
    pub seams: BTreeSet<EdgeRef>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Mesh {
    pub name: String,
    pub vertices: Vec<Vertex>,
    pub faces: Vec<Face>,
    /// UV0 values follow each face's vertex order; independent corners retain seams.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "deserialize_component_map"
    )]
    pub uv0: BTreeMap<ComponentId, Vec<[f32; 2]>>,
    /// Persisted UV0 chart boundaries. The table is derived from explicit
    /// per-corner UV discontinuities whenever UV0 is edited, but is retained
    /// independently so agents and the UV editor can inspect authored seams
    /// without reconstructing them from floating-point comparisons.
    // Serialize the empty table as well. This distinguishes a new document
    // with no seams from a legacy schema-22 document that predates the field;
    // `Scene::open` can then reconstruct only the latter without changing a
    // save/reopen digest.
    #[serde(default)]
    pub uv0_seams: BTreeSet<EdgeRef>,
    /// Additional named UV sets. The reserved name `uv0` is represented by
    /// the legacy `uv0`/`uv0_seams` fields above and is rejected here.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub uv_sets: BTreeMap<String, NamedUvSet>,
    /// Optional evaluated/baked per-face-corner normals. An absent entry uses
    /// the face normal, preserving the original flat-shaded behavior.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "deserialize_component_map"
    )]
    pub corner_normals: BTreeMap<ComponentId, Vec<[f32; 3]>>,
    pub(crate) next_component_id: u64,
}

// Adjacently tagged commands buffer their content before deserializing it.
// Parse JSON object keys explicitly so mesh maps work through that buffer as
// well as when reading a project directly from the JSON deserializer.
fn deserialize_component_map<'de, D, V>(
    deserializer: D,
) -> std::result::Result<BTreeMap<ComponentId, V>, D::Error>
where
    D: serde::Deserializer<'de>,
    V: Deserialize<'de>,
{
    BTreeMap::<String, V>::deserialize(deserializer)?
        .into_iter()
        .map(|(key, value)| {
            key.parse::<u64>()
                .map(|id| (ComponentId(id), value))
                .map_err(serde::de::Error::custom)
        })
        .collect()
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct MeshStats {
    pub vertices: usize,
    pub edges: usize,
    pub faces: usize,
    pub triangles: usize,
    pub boundary_edges: usize,
}

/// Adjacency is derived from persisted polygon loops. Non-manifold editing
/// and face holes require a future kernel revision and are rejected for now.
#[derive(Clone, Debug)]
pub struct HalfEdge {
    pub from: ComponentId,
    pub to: ComponentId,
    pub face: ComponentId,
    pub next: usize,
    pub previous: usize,
    pub twin: Option<usize>,
}

#[derive(Clone, Debug, Default, Serialize, schemars::JsonSchema)]
pub struct TopologyChange {
    pub created_vertices: Vec<ComponentId>,
    pub removed_vertices: Vec<ComponentId>,
    pub removed_edges: Vec<EdgeRef>,
    pub created_faces: Vec<ComponentId>,
    pub removed_faces: Vec<ComponentId>,
    /// New caps are the useful selection for the next modeling operation.
    pub selected_faces: Vec<ComponentId>,
    /// Each retired edge maps to its inserted vertex and two replacement edges.
    pub split_edges: Vec<EdgeSplit>,
    /// Multiple-cut source edges map directly to all final inserted vertices
    /// and replacement segments, ordered from the lower source endpoint ID.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edge_chains: Vec<EdgeChainSplit>,
    /// The newly inserted connecting edges become the loop-cut selection.
    pub selected_edges: Vec<EdgeRef>,
    /// Vertices retained as deterministic representatives of a merge.
    #[serde(default)]
    pub selected_vertices: Vec<ComponentId>,
    /// Face lineage: loop cut maps to both children; inset to its ring and cap;
    /// extrusion maps to the replacement cap (walls are region boundaries).
    #[serde(default)]
    pub face_remap: BTreeMap<ComponentId, Vec<ComponentId>>,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct MeshEdge {
    pub edge: EdgeRef,
    pub faces: Vec<ComponentId>,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct EdgeSplit {
    pub original: EdgeRef,
    pub vertex: ComponentId,
    pub replacements: [EdgeRef; 2],
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct EdgeChainSplit {
    pub original: EdgeRef,
    pub vertices: Vec<ComponentId>,
    pub replacements: Vec<EdgeRef>,
}

#[derive(Clone, Debug)]
pub struct Triangle {
    pub positions: [[f32; 3]; 3],
    pub normal: [f32; 3],
    /// Interpolated per-corner normals; flat geometry repeats `normal`.
    pub normals: [[f32; 3]; 3],
    pub face: ComponentId,
    /// Source face material-slot index, resolved by the owning object.
    pub material_slot: Option<u32>,
    pub uv0: Option<[[f32; 2]; 3]>,
}

fn shortest_path<T, F>(start: T, end: T, kind: &str, mut neighbors: F) -> Result<Vec<T>>
where
    T: Copy + Ord,
    F: FnMut(T) -> Vec<T>,
{
    if start == end {
        return Ok(vec![start]);
    }
    let reversed = start > end;
    let (source, target) = if reversed { (end, start) } else { (start, end) };
    let mut parent = BTreeMap::<T, Option<T>>::new();
    let mut pending = VecDeque::new();
    parent.insert(source, None);
    pending.push_back(source);
    while let Some(current) = pending.pop_front() {
        if current == target {
            break;
        }
        let mut next = neighbors(current);
        next.sort();
        next.dedup();
        for candidate in next {
            if parent.contains_key(&candidate) {
                continue;
            }
            parent.insert(candidate, Some(current));
            pending.push_back(candidate);
        }
    }
    if !parent.contains_key(&target) {
        return Err(EzeeError::InvalidArgument(format!(
            "no connected {kind} path exists between the requested endpoints"
        )));
    }
    let mut path = Vec::new();
    let mut current = target;
    path.push(current);
    while let Some(previous) = parent[&current] {
        path.push(previous);
        current = previous;
    }
    path.reverse();
    if reversed {
        path.reverse();
    }
    Ok(path)
}

impl Mesh {
    pub fn cube(name: impl Into<String>, size: f32) -> Result<Self> {
        if !size.is_finite() || size <= 1.0e-6 {
            return Err(EzeeError::InvalidArgument(
                "cube size must be finite and positive".into(),
            ));
        }
        let h = size * 0.5;
        let positions = [
            [-h, -h, -h],
            [h, -h, -h],
            [h, h, -h],
            [-h, h, -h],
            [-h, -h, h],
            [h, -h, h],
            [h, h, h],
            [-h, h, h],
        ];
        let vertices = positions
            .into_iter()
            .enumerate()
            .map(|(i, position)| Vertex {
                id: ComponentId(i as u64 + 1),
                position,
            })
            .collect();
        let faces = [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [3, 7, 6, 2],
            [0, 4, 7, 3],
            [1, 2, 6, 5],
        ]
        .into_iter()
        .enumerate()
        .map(|(i, corners)| Face {
            id: ComponentId(i as u64 + 9),
            vertices: corners.into_iter().map(|v| ComponentId(v + 1)).collect(),
            material_slot: None,
        })
        .collect();
        let mesh = Self {
            name: name.into(),
            vertices,
            faces,
            uv0: BTreeMap::new(),
            uv0_seams: BTreeSet::new(),
            uv_sets: BTreeMap::new(),
            corner_normals: BTreeMap::new(),
            next_component_id: 15,
        };
        mesh.validate()?;
        Ok(mesh)
    }

    pub fn vertex(&self, id: ComponentId) -> Result<&Vertex> {
        self.vertices
            .iter()
            .find(|v| v.id == id)
            .ok_or_else(|| EzeeError::InvalidMesh(format!("missing vertex {}", id.0)))
    }

    pub fn face(&self, id: ComponentId) -> Result<&Face> {
        self.faces
            .iter()
            .find(|f| f.id == id)
            .ok_or(EzeeError::FaceNotFound(id.0))
    }

    /// Build the pass-local face lookup used by validation. `Mesh::face`
    /// intentionally returns the first matching record, even for malformed
    /// duplicate IDs; `or_insert` preserves that behavior here.
    fn first_face_indices(
        &self,
        token: Option<&AtomicBool>,
    ) -> Result<BTreeMap<ComponentId, usize>> {
        let mut indices = BTreeMap::new();
        for (index, face) in self.faces.iter().enumerate() {
            if index % 64 == 0 {
                checkpoint(token, "mesh.validate.face_index")?;
            }
            indices.entry(face.id).or_insert(index);
        }
        Ok(indices)
    }

    pub fn positions(&self, face: &Face) -> Result<Vec<Vec3>> {
        face.vertices
            .iter()
            .map(|id| Ok(Vec3::from(self.vertex(*id)?.position)))
            .collect()
    }

    pub fn normal(&self, face: &Face) -> Result<Vec3> {
        let p = self.positions(face)?;
        Self::normal_from_positions(face.id, &p)
    }

    fn normal_from_positions(face_id: ComponentId, p: &[Vec3]) -> Result<Vec3> {
        Self::normal_from_positions_with_cancellation(face_id, p, None)
    }

    fn normal_from_positions_with_cancellation(
        face_id: ComponentId,
        p: &[Vec3],
        token: Option<&AtomicBool>,
    ) -> Result<Vec3> {
        // Translate before summing and accumulate in double precision. Thin
        // bevel strips near a large coordinate otherwise lose their normal
        // to cancellation between absolute-position cross products.
        let mut n = glam::DVec3::ZERO;
        let origin = p.first().map_or(glam::DVec3::ZERO, |p| p.as_dvec3());
        for i in 0..p.len() {
            if i % 64 == 0 {
                checkpoint(token, "mesh.validate.normal")?;
            }
            n += (p[i].as_dvec3() - origin).cross(p[(i + 1) % p.len()].as_dvec3() - origin);
        }
        if !n.is_finite() || n.length_squared() < 1.0e-16 {
            return Err(EzeeError::InvalidMesh(format!(
                "face {} has zero area",
                face_id.0
            )));
        }
        Ok(n.normalize().as_vec3())
    }

    /// Build area-weighted vertex normals and store them per face corner for
    /// smooth render-mesh extraction. The editable polygon topology remains
    /// unchanged; callers can clear the derived data when topology changes.
    pub fn weighted_normals(&mut self) -> Result<()> {
        self.validate_renderable()?;
        let mut weighted = BTreeMap::<ComponentId, Vec3>::new();
        for face in &self.faces {
            let points = self.positions(face)?;
            let area = (1..points.len() - 1)
                .map(|i| {
                    (points[i] - points[0])
                        .cross(points[i + 1] - points[0])
                        .length()
                        * 0.5
                })
                .sum::<f32>();
            if !area.is_finite() || area <= 1.0e-10 {
                return Err(EzeeError::InvalidMesh(format!(
                    "face {} has zero area for weighted normals",
                    face.id.0
                )));
            }
            let normal = self.normal(face)?;
            for vertex in &face.vertices {
                *weighted.entry(*vertex).or_default() += normal * area;
            }
        }
        let mut vertex_normals = BTreeMap::new();
        for vertex in &self.vertices {
            let normal = weighted
                .get(&vertex.id)
                .copied()
                .unwrap_or(Vec3::ZERO)
                .normalize_or_zero();
            if normal.length_squared() < 1.0e-10 || !normal.is_finite() {
                return Err(EzeeError::InvalidMesh(format!(
                    "vertex {} has an unstable weighted normal",
                    vertex.id.0
                )));
            }
            vertex_normals.insert(vertex.id, normal.to_array());
        }
        self.corner_normals = self
            .faces
            .iter()
            .map(|face| {
                (
                    face.id,
                    face.vertices.iter().map(|id| vertex_normals[id]).collect(),
                )
            })
            .collect();
        Ok(())
    }

    pub(crate) fn clear_corner_normals(&mut self) {
        self.corner_normals.clear();
    }

    pub fn validate(&self) -> Result<MeshStats> {
        self.validate_with_planarity(true, false)
    }

    pub(crate) fn validate_with_cancellation(
        &self,
        token: Option<&AtomicBool>,
    ) -> Result<MeshStats> {
        self.validate_with_planarity_and_cancellation(true, false, token)
    }

    /// Validate topology and finite geometry for evaluated deformation output.
    /// Editable source meshes remain restricted to planar convex polygons, but
    /// a shape key may intentionally make a polygon non-planar before the
    /// renderer triangulates it as a fan.
    pub fn validate_renderable(&self) -> Result<MeshStats> {
        self.validate_with_planarity(false, false)
    }

    /// Validate only geometry affected by a source-position edit. The caller
    /// must own a mesh that has already passed full validation; topology, IDs,
    /// UVs, and corner attributes are unchanged by component transforms. This
    /// keeps the committed transform path from rebuilding half-edge/fan
    /// indexes for a mesh whose topology did not change.
    pub(crate) fn validate_renderable_after_positions(
        &self,
        changed_vertices: &[ComponentId],
    ) -> Result<()> {
        let changed_vertices: HashSet<_> = changed_vertices.iter().copied().collect();
        if changed_vertices.is_empty() {
            return Ok(());
        }
        let mut affected_faces = Vec::new();
        let mut needed_vertices = changed_vertices.clone();
        for face in &self.faces {
            if face.vertices.iter().any(|id| changed_vertices.contains(id)) {
                needed_vertices.extend(&face.vertices);
                affected_faces.push(face);
            }
        }
        let mut positions = HashMap::with_capacity(needed_vertices.len());
        for vertex in &self.vertices {
            if needed_vertices.contains(&vertex.id) {
                let position = Vec3::from(vertex.position);
                if changed_vertices.contains(&vertex.id) && !position.is_finite() {
                    return Err(EzeeError::InvalidMesh(format!(
                        "vertex {} is not finite",
                        vertex.id.0
                    )));
                }
                positions.insert(vertex.id, position);
            }
        }
        if !changed_vertices.iter().all(|id| positions.contains_key(id)) {
            return Err(EzeeError::InvalidMesh(
                "component transform changed an unknown vertex".into(),
            ));
        }
        for face in affected_faces {
            let points: Vec<Vec3> = face
                .vertices
                .iter()
                .map(|id| {
                    positions.get(id).copied().ok_or_else(|| {
                        EzeeError::InvalidMesh(format!(
                            "face {} references a missing vertex",
                            face.id.0
                        ))
                    })
                })
                .collect::<Result<_>>()?;
            Self::validate_face_geometry(face.id, &points, false, false)?;
        }
        Ok(())
    }

    // Clipping must keep collinear boundary vertices shared with neighboring
    // faces. Bevel triangulates these construction polygons before commit.
    pub(crate) fn validate_bevel_intermediate(&self) -> Result<MeshStats> {
        self.validate_with_planarity(true, true)
    }

    fn validate_with_planarity(
        &self,
        require_planarity: bool,
        allow_collinear: bool,
    ) -> Result<MeshStats> {
        self.validate_with_planarity_and_cancellation(require_planarity, allow_collinear, None)
    }

    fn validate_with_planarity_and_cancellation(
        &self,
        require_planarity: bool,
        allow_collinear: bool,
        token: Option<&AtomicBool>,
    ) -> Result<MeshStats> {
        checkpoint(token, "mesh.validate.entry")?;
        let face_indices =
            if self.uv0.is_empty() && self.uv_sets.is_empty() && self.corner_normals.is_empty() {
                BTreeMap::new()
            } else {
                self.first_face_indices(token)?
            };
        self.validate_uv0(&face_indices, token)?;
        self.validate_named_uv_sets(&face_indices, token)?;
        // These pass-local indexes provide membership and value lookup only.
        // Validation still visits the source records in their stored order;
        // hash iteration cannot choose a different first diagnostic.
        let mut ids = HashSet::with_capacity(self.vertices.len() + self.faces.len());
        let mut corner_ids = HashSet::new();
        // Resolve corners through a pass-local index, including sparse and
        // reordered IDs, instead of scanning the vertex array for each one.
        // No cache survives the immutable validation call.
        let mut positions_by_id = HashMap::with_capacity(self.vertices.len());
        let mut max_component_id = 0_u64;
        for (index, v) in self.vertices.iter().enumerate() {
            if index % 64 == 0 {
                checkpoint(token, "mesh.validate.vertices")?;
            }
            if v.id.0 == 0 || !ids.insert(v.id) {
                return Err(EzeeError::InvalidMesh(
                    "duplicate or zero component ID".into(),
                ));
            }
            if !Vec3::from(v.position).is_finite() {
                return Err(EzeeError::InvalidMesh(format!(
                    "vertex {} is not finite",
                    v.id.0
                )));
            }
            positions_by_id.insert(v.id, Vec3::from(v.position));
            max_component_id = max_component_id.max(v.id.0);
        }
        for face in &self.faces {
            checkpoint(token, "mesh.validate.faces")?;
            if face.id.0 == 0 || !ids.insert(face.id) {
                return Err(EzeeError::InvalidMesh(
                    "duplicate or zero component ID".into(),
                ));
            }
            max_component_id = max_component_id.max(face.id.0);
            corner_ids.clear();
            let mut has_duplicate_corner = false;
            for (index, id) in face.vertices.iter().enumerate() {
                if index % 64 == 0 {
                    checkpoint(token, "mesh.validate.corner_ids")?;
                }
                if !corner_ids.insert(*id) {
                    has_duplicate_corner = true;
                    break;
                }
            }
            if face.vertices.len() < 3 || has_duplicate_corner {
                return Err(EzeeError::InvalidMesh(format!(
                    "face {} needs at least three distinct vertices",
                    face.id.0
                )));
            }
            let p: Vec<Vec3> = face
                .vertices
                .iter()
                .enumerate()
                .map(|(index, id)| {
                    if index % 64 == 0 {
                        checkpoint(token, "mesh.validate.positions")?;
                    }
                    positions_by_id.get(id).copied().ok_or_else(|| {
                        EzeeError::InvalidMesh(format!(
                            "face {} references a missing vertex",
                            face.id.0
                        ))
                    })
                })
                .collect::<Result<_>>()?;
            Self::validate_face_geometry_with_cancellation(
                face.id,
                &p,
                require_planarity,
                allow_collinear,
                token,
            )?;
        }
        for (face_id, normals) in &self.corner_normals {
            checkpoint(token, "mesh.validate.corner_normals")?;
            let face = face_indices
                .get(face_id)
                .map(|index| &self.faces[*index])
                .ok_or(EzeeError::FaceNotFound(face_id.0))?;
            let mut invalid_normals = normals.len() != face.vertices.len();
            if !invalid_normals {
                for (index, normal) in normals.iter().enumerate() {
                    if index % 64 == 0 {
                        checkpoint(token, "mesh.validate.corner_normals")?;
                    }
                    let normal = Vec3::from(*normal);
                    if !normal.is_finite() || normal.length_squared() < 1.0e-10 {
                        invalid_normals = true;
                        break;
                    }
                }
            }
            if invalid_normals {
                return Err(EzeeError::InvalidMesh(format!(
                    "corner normals for face {} are invalid",
                    face_id.0
                )));
            }
        }
        if max_component_id != 0 && self.next_component_id <= max_component_id {
            return Err(EzeeError::InvalidMesh(
                "component allocator would reuse an ID".into(),
            ));
        }
        let half_edges = self.half_edges_with_cancellation(token)?;
        // Edge-manifold alone is insufficient: two surface fans can meet at
        // one vertex without sharing an edge (a bow-tie vertex).
        // Only the first outgoing edge and incident count are needed to check
        // each fan. Avoid one allocated incident Vec and one visited set per
        // vertex. Every half edge belongs to exactly one source vertex, and
        // the two fan links below retain that source vertex, so one global
        // visited array can be shared across all fans without clearing it.
        let mut outgoing =
            HashMap::<ComponentId, (usize, usize)>::with_capacity(self.vertices.len());
        for (index, edge) in half_edges.iter().enumerate() {
            if index % 64 == 0 {
                checkpoint(token, "mesh.validate.outgoing")?;
            }
            let incident = outgoing.entry(edge.from).or_insert((index, 0));
            incident.1 += 1;
        }
        let mut visited = vec![false; half_edges.len()];
        let mut pending = Vec::new();
        let mut first_non_manifold = None;
        for (vertex, (first, incident_count)) in outgoing {
            checkpoint(token, "mesh.validate.fan")?;
            let mut visited_count = 0;
            pending.push(first);
            while let Some(index) = pending.pop() {
                checkpoint(token, "mesh.validate.fan")?;
                if std::mem::replace(&mut visited[index], true) {
                    continue;
                }
                visited_count += 1;
                let edge = &half_edges[index];
                if let Some(twin) = edge.twin {
                    pending.push(half_edges[twin].next);
                }
                if let Some(twin) = half_edges[edge.previous].twin {
                    pending.push(twin);
                }
            }
            if visited_count != incident_count {
                // The old ordered map reported the lowest invalid vertex ID.
                // Preserve that diagnostic independently of hash iteration.
                first_non_manifold =
                    Some(first_non_manifold.map_or(vertex, |first: ComponentId| first.min(vertex)));
            }
        }
        if let Some(vertex) = first_non_manifold {
            return Err(EzeeError::InvalidMesh(format!(
                "non-manifold vertex {}",
                vertex.0
            )));
        }
        let mut boundary_edges = 0;
        for (index, edge) in half_edges.iter().enumerate() {
            if index % 64 == 0 {
                checkpoint(token, "mesh.validate.stats")?;
            }
            boundary_edges += usize::from(edge.twin.is_none());
        }
        let mut triangle_count = 0;
        for (index, face) in self.faces.iter().enumerate() {
            if index % 64 == 0 {
                checkpoint(token, "mesh.validate.stats")?;
            }
            triangle_count += face.vertices.len() - 2;
        }
        checkpoint(token, "mesh.validate.publish")?;
        Ok(MeshStats {
            vertices: self.vertices.len(),
            edges: (half_edges.len() + boundary_edges) / 2,
            faces: self.faces.len(),
            triangles: triangle_count,
            boundary_edges,
        })
    }

    pub(crate) fn validate_face_geometry(
        face_id: ComponentId,
        p: &[Vec3],
        require_planarity: bool,
        allow_collinear: bool,
    ) -> Result<()> {
        Self::validate_face_geometry_with_cancellation(
            face_id,
            p,
            require_planarity,
            allow_collinear,
            None,
        )
    }

    fn validate_face_geometry_with_cancellation(
        face_id: ComponentId,
        p: &[Vec3],
        require_planarity: bool,
        allow_collinear: bool,
        token: Option<&AtomicBool>,
    ) -> Result<()> {
        let normal = Self::normal_from_positions_with_cancellation(face_id, p, token)?;
        // Restrict the initial editable kernel to planar convex polygons.
        // Unsupported polygons must never be fan-triangulated silently.
        let mut scale = 0.0_f32;
        for (index, point) in p.iter().enumerate() {
            if index % 64 == 0 {
                checkpoint(token, "mesh.validate.face_scale")?;
            }
            scale = scale.max(point.distance(p[0]));
        }
        let scale = scale.max(1.0);
        for i in 0..p.len() {
            checkpoint(token, "mesh.validate.face_geometry")?;
            if require_planarity && (p[i] - p[0]).dot(normal).abs() > 1.0e-5 * scale {
                return Err(EzeeError::InvalidMesh(format!(
                    "face {} is not planar",
                    face_id.0
                )));
            }
            let turn = (p[(i + 1) % p.len()] - p[i])
                .cross(p[(i + 2) % p.len()] - p[(i + 1) % p.len()])
                .dot(normal);
            if if allow_collinear {
                turn < -1.0e-10
            } else {
                turn <= 1.0e-10
            } {
                return Err(EzeeError::InvalidMesh(format!(
                    "face {} must be convex without collinear corners",
                    face_id.0
                )));
            }
            let edge = p[(i + 1) % p.len()] - p[i];
            let inward = normal.cross(edge);
            for (index, q) in p.iter().enumerate() {
                if index % 64 == 0 {
                    checkpoint(token, "mesh.validate.face_halfspace")?;
                }
                if (*q - p[i]).dot(inward) < -1.0e-7 * scale * edge.length() {
                    return Err(EzeeError::InvalidMesh(format!(
                        "face {} is concave or self-intersecting",
                        face_id.0
                    )));
                }
            }
        }
        Ok(())
    }

    pub fn half_edges(&self) -> Result<Vec<HalfEdge>> {
        self.half_edges_with_cancellation(None)
    }

    pub(crate) fn half_edges_with_cancellation(
        &self,
        token: Option<&AtomicBool>,
    ) -> Result<Vec<HalfEdge>> {
        checkpoint(token, "mesh.half_edges.entry")?;
        let mut edges: Vec<HalfEdge> = Vec::new();
        // Entries are looked up by directed endpoint pair, never iterated.
        // Source face/corner order still determines errors and edge ordering.
        let mut directed = HashMap::with_capacity(self.faces.len().saturating_mul(4));
        for face in &self.faces {
            checkpoint(token, "mesh.half_edges.faces")?;
            let start = edges.len();
            for i in 0..face.vertices.len() {
                if i % 64 == 0 {
                    checkpoint(token, "mesh.half_edges.corners")?;
                }
                let from = face.vertices[i];
                let to = face.vertices[(i + 1) % face.vertices.len()];
                if directed.insert((from, to), edges.len()).is_some() {
                    return Err(EzeeError::InvalidMesh(format!(
                        "non-manifold or inconsistently oriented edge {} -> {}",
                        from.0, to.0
                    )));
                }
                edges.push(HalfEdge {
                    from,
                    to,
                    face: face.id,
                    next: start + (i + 1) % face.vertices.len(),
                    previous: start + (i + face.vertices.len() - 1) % face.vertices.len(),
                    twin: None,
                });
            }
        }
        for (index, edge) in edges.iter_mut().enumerate() {
            if index % 64 == 0 {
                checkpoint(token, "mesh.half_edges.twins")?;
            }
            edge.twin = directed.get(&(edge.to, edge.from)).copied();
        }
        checkpoint(token, "mesh.half_edges.publish")?;
        Ok(edges)
    }

    /// Canonical, deterministic edge inventory derived from polygon loops.
    pub fn edges(&self) -> Result<Vec<MeshEdge>> {
        let mut inventory = BTreeMap::<EdgeRef, Vec<ComponentId>>::new();
        for half in self.half_edges()? {
            inventory
                .entry(EdgeRef::new(half.from, half.to)?)
                .or_default()
                .push(half.face);
        }
        Ok(inventory
            .into_iter()
            .map(|(edge, mut faces)| {
                faces.sort();
                MeshEdge { edge, faces }
            })
            .collect())
    }

    /// Resolve an undirected endpoint reference. Reversed input is accepted.
    pub fn edge_half_edge(&self, edge: EdgeRef) -> Result<usize> {
        let canonical = EdgeRef::new(edge.from, edge.to)?;
        self.half_edges()?
            .iter()
            .position(|half| {
                (half.from == canonical.from && half.to == canonical.to)
                    || (half.to == canonical.from && half.from == canonical.to)
            })
            .ok_or(EzeeError::EdgeNotFound {
                from: canonical.from.0,
                to: canonical.to.0,
            })
    }

    /// Return the endpoint-inclusive deterministic shortest path through the
    /// source vertex graph. Ties are resolved by ascending component ID.
    pub fn shortest_vertex_path(
        &self,
        start: ComponentId,
        end: ComponentId,
    ) -> Result<Vec<ComponentId>> {
        self.validate_renderable()?;
        self.vertex(start)?;
        self.vertex(end)?;
        let mut graph = BTreeMap::<ComponentId, BTreeSet<ComponentId>>::new();
        for vertex in &self.vertices {
            graph.entry(vertex.id).or_default();
        }
        for entry in self.edges()? {
            graph
                .entry(entry.edge.from)
                .or_default()
                .insert(entry.edge.to);
            graph
                .entry(entry.edge.to)
                .or_default()
                .insert(entry.edge.from);
        }
        shortest_path(start, end, "vertex", |current| {
            graph[&current].iter().copied().collect()
        })
    }

    /// Return the endpoint-inclusive deterministic shortest path through the
    /// derived edge adjacency graph. Two edges are adjacent when they share a
    /// source vertex; ties are resolved by canonical edge ordering.
    pub fn shortest_edge_path(&self, start: EdgeRef, end: EdgeRef) -> Result<Vec<EdgeRef>> {
        self.validate_renderable()?;
        let start = EdgeRef::new(start.from, start.to)?;
        let end = EdgeRef::new(end.from, end.to)?;
        let edges = self.edges()?;
        let universe: BTreeSet<_> = edges.iter().map(|entry| entry.edge).collect();
        if !universe.contains(&start) {
            return Err(EzeeError::EdgeNotFound {
                from: start.from.0,
                to: start.to.0,
            });
        }
        if !universe.contains(&end) {
            return Err(EzeeError::EdgeNotFound {
                from: end.from.0,
                to: end.to.0,
            });
        }
        let mut at_vertex = BTreeMap::<ComponentId, Vec<EdgeRef>>::new();
        for edge in &universe {
            at_vertex.entry(edge.from).or_default().push(*edge);
            at_vertex.entry(edge.to).or_default().push(*edge);
        }
        let mut expanded_vertices = BTreeSet::new();
        shortest_path(start, end, "edge", |current| {
            // The first edge expanded at a vertex discovers every incident
            // edge at minimum BFS distance. Visit that incidence list once,
            // avoiding the quadratic clique at a high-valence source pole.
            let mut neighbors = BTreeSet::new();
            for vertex in [current.from, current.to] {
                if expanded_vertices.insert(vertex) {
                    neighbors.extend(at_vertex[&vertex].iter().copied());
                }
            }
            neighbors.into_iter().collect()
        })
    }

    /// Cut the complete opposite-edge ring in both directions through quads.
    /// A boundary ends the strip; non-quads, crossing/twisted paths and invalid
    /// results reject the entire edit. No T junctions are introduced.
    ///
    /// Position starts at the seed edge's smaller endpoint ID, irrespective
    /// of input order. That side is propagated across each quad, so an offset
    /// stays continuous even when canonical endpoint orders change.
    /// Adjacency/traversal is O((V+E+F) log(V+E+F)), plus mesh validation.
    pub fn loop_cut(&mut self, edge: EdgeRef, position: f32) -> Result<TopologyChange> {
        if !position.is_finite() || !(1.0e-5..=1.0 - 1.0e-5).contains(&position) {
            return Err(EzeeError::InvalidArgument(
                "loop cut position must be finite and in [0.00001, 0.99999]".into(),
            ));
        }
        self.loop_cut_positions(edge, &[position])
    }

    /// Insert 1..=64 evenly spaced cuts through one quad strip or ring.
    /// `slide` shifts the cuts by a fraction of one interval, preserving their
    /// spacing and source-side orientation. Positive values move toward the
    /// seed's higher-ID endpoint. All rings are constructed and validated in
    /// one candidate, with no temporary component IDs in the final lineage.
    pub fn loop_cut_multiple(
        &mut self,
        edge: EdgeRef,
        count: u32,
        slide: f32,
    ) -> Result<TopologyChange> {
        if !(1..=64).contains(&count) {
            return Err(EzeeError::InvalidArgument(
                "multiple loop-cut count must be in [1, 64]".into(),
            ));
        }
        if !slide.is_finite() || !(-0.99..=0.99).contains(&slide) {
            return Err(EzeeError::InvalidArgument(
                "multiple loop-cut slide must be finite and in [-0.99, 0.99]".into(),
            ));
        }
        let denominator = count as f32 + 1.0;
        let positions: Vec<f32> = (0..count)
            .map(|index| (index as f32 + 1.0) / denominator + slide / denominator)
            .collect();
        if positions
            .iter()
            .any(|position| !position.is_finite() || !(1.0e-5..=1.0 - 1.0e-5).contains(position))
        {
            return Err(EzeeError::InvalidArgument(
                "multiple loop-cut slide places a cut outside [0.00001, 0.99999]".into(),
            ));
        }
        self.loop_cut_positions(edge, &positions)
    }

    /// Insert evenly spaced cuts with a signed absolute offset in object-local
    /// distance units. The offset is converted to a fraction independently on
    /// every crossed source edge, while traversal preserves the seed-side
    /// orientation. This is useful on strips whose edge lengths differ.
    pub fn loop_cut_offset(
        &mut self,
        edge: EdgeRef,
        count: u32,
        offset: f32,
    ) -> Result<TopologyChange> {
        if !(1..=64).contains(&count) {
            return Err(EzeeError::InvalidArgument(
                "absolute loop-cut count must be in [1, 64]".into(),
            ));
        }
        if !offset.is_finite() {
            return Err(EzeeError::InvalidArgument(
                "absolute loop-cut offset must be finite".into(),
            ));
        }
        let vertex_positions: BTreeMap<_, _> = self
            .vertices
            .iter()
            .map(|vertex| (vertex.id, Vec3::from(vertex.position)))
            .collect();
        let denominator = count as f32 + 1.0;
        self.loop_cut_positions_by_edge(edge, |crossed| {
            let length = vertex_positions
                .get(&crossed.from)
                .zip(vertex_positions.get(&crossed.to))
                .map(|(a, b)| a.as_dvec3().distance(b.as_dvec3()))
                .unwrap_or(f64::NAN);
            let shift = (f64::from(offset) / length) as f32;
            (0..count)
                .map(|index| (index as f32 + 1.0) / denominator + shift)
                .collect()
        })
    }

    fn loop_cut_positions(&mut self, edge: EdgeRef, positions: &[f32]) -> Result<TopologyChange> {
        self.loop_cut_positions_by_edge(edge, |_| positions.to_vec())
    }

    fn loop_cut_positions_by_edge<F>(
        &mut self,
        edge: EdgeRef,
        positions_for_edge: F,
    ) -> Result<TopologyChange>
    where
        F: Fn(EdgeRef) -> Vec<f32>,
    {
        self.validate()?;
        let seed = EdgeRef::new(edge.from, edge.to)?;
        let adjacency: BTreeMap<_, _> = self
            .edges()?
            .into_iter()
            .map(|entry| (entry.edge, entry.faces))
            .collect();
        if !adjacency.contains_key(&seed) {
            return Err(EzeeError::EdgeNotFound {
                from: seed.from.0,
                to: seed.to.0,
            });
        }
        let faces: BTreeMap<_, _> = self.faces.iter().map(|f| (f.id, f)).collect();
        let vertices: BTreeMap<_, _> = self.vertices.iter().map(|v| (v.id, v)).collect();
        let mut starts = BTreeMap::from([(seed, seed.from)]);
        let mut pending = VecDeque::from([seed]);
        let mut cuts = BTreeMap::<ComponentId, usize>::new();
        while let Some(crossed) = pending.pop_front() {
            for face_id in &adjacency[&crossed] {
                let face = faces[face_id];
                if face.vertices.len() != 4 {
                    return Err(EzeeError::InvalidArgument(format!(
                        "loop cut requires a boundary-to-boundary or closed quad strip; face {} is not a quad",
                        face.id.0
                    )));
                }
                let v = &face.vertices;
                let i = (0..4)
                    .find(|i| EdgeRef::new(v[*i], v[(*i + 1) % 4]).ok() == Some(crossed))
                    .ok_or_else(|| {
                        EzeeError::InvalidMesh("edge adjacency disagrees with face".into())
                    })?;
                if let Some(previous) = cuts.get(face_id) {
                    if previous % 2 != i % 2 {
                        return Err(EzeeError::InvalidArgument(
                            "loop cut path crosses itself in a face".into(),
                        ));
                    }
                    continue;
                }
                let opposite = EdgeRef::new(v[(i + 2) % 4], v[(i + 3) % 4])?;
                let opposite_start = if starts[&crossed] == v[i] {
                    v[(i + 3) % 4]
                } else {
                    v[(i + 2) % 4]
                };
                if let Some(existing) = starts.get(&opposite) {
                    if *existing != opposite_start {
                        return Err(EzeeError::InvalidArgument(
                            "loop cut path has a twisted side orientation".into(),
                        ));
                    }
                } else {
                    starts.insert(opposite, opposite_start);
                    pending.push_back(opposite);
                }
                cuts.insert(*face_id, i);
            }
        }

        let mut edge_positions = BTreeMap::new();
        let mut cut_count = None;
        for crossed in starts.keys().copied() {
            let positions = positions_for_edge(crossed);
            if positions.is_empty() {
                return Err(EzeeError::InvalidArgument(
                    "loop cut requires at least one position".into(),
                ));
            }
            if let Some(expected) = cut_count {
                if expected != positions.len() {
                    return Err(EzeeError::InvalidArgument(
                        "loop cut positions must have one value per cut on every crossed edge"
                            .into(),
                    ));
                }
            } else {
                cut_count = Some(positions.len());
            }
            if positions.iter().any(|position| {
                !position.is_finite() || !(1.0e-5..=1.0 - 1.0e-5).contains(position)
            }) {
                return Err(EzeeError::InvalidArgument(format!(
                    "loop cut on edge {}â€“{} places a cut outside [0.00001, 0.99999]; reduce the offset or slide to stay inside the strip boundary",
                    crossed.from.0, crossed.to.0
                )));
            }
            edge_positions.insert(crossed, positions);
        }
        let cut_count = cut_count.expect("seed traversal always includes one edge");
        let mut candidate = self.clone();
        candidate.clear_corner_normals();
        let mut change = TopologyChange {
            removed_faces: cuts.keys().copied().collect(),
            ..TopologyChange::default()
        };
        let mut inserted = BTreeMap::<EdgeRef, Vec<ComponentId>>::new();
        for (crossed, start) in &starts {
            let end = if *start == crossed.from {
                crossed.to
            } else {
                crossed.from
            };
            let a = Vec3::from(vertices[start].position);
            let b = Vec3::from(vertices[&end].position);
            let positions = &edge_positions[crossed];
            let mut ids = Vec::with_capacity(positions.len());
            for position in positions {
                let id = candidate.allocate()?;
                candidate.vertices.push(Vertex {
                    id,
                    position: a.lerp(b, *position).to_array(),
                });
                ids.push(id);
                change.created_vertices.push(id);
            }
            if ids.len() == 1 {
                change.split_edges.push(EdgeSplit {
                    original: *crossed,
                    vertex: ids[0],
                    replacements: [
                        EdgeRef::new(crossed.from, ids[0])?,
                        EdgeRef::new(ids[0], crossed.to)?,
                    ],
                });
            } else {
                let mut ordered = ids.clone();
                if *start != crossed.from {
                    ordered.reverse();
                }
                let mut chain = vec![crossed.from];
                chain.extend(ordered.iter().copied());
                chain.push(crossed.to);
                change.edge_chains.push(EdgeChainSplit {
                    original: *crossed,
                    vertices: ordered,
                    replacements: chain
                        .windows(2)
                        .map(|pair| EdgeRef::new(pair[0], pair[1]))
                        .collect::<Result<_>>()?,
                });
            }
            inserted.insert(*crossed, ids);
        }
        candidate.faces.retain(|face| !cuts.contains_key(&face.id));
        for (face_id, i) in cuts {
            let face = faces[&face_id];
            let v = &face.vertices;
            let [a, b, c, d] = [v[i], v[(i + 1) % 4], v[(i + 2) % 4], v[(i + 3) % 4]];
            let first_edge = EdgeRef::new(a, b)?;
            let second_edge = EdgeRef::new(c, d)?;
            let mut first_points = inserted[&first_edge].clone();
            let mut second_points = inserted[&second_edge].clone();
            if starts[&first_edge] != a {
                first_points.reverse();
            }
            if starts[&second_edge] != d {
                second_points.reverse();
            }
            for (first, second) in first_points.iter().zip(&second_points) {
                change.selected_edges.push(EdgeRef::new(*first, *second)?);
            }
            let mut first_side = vec![a];
            first_side.extend(first_points);
            first_side.push(b);
            let mut second_side = vec![d];
            second_side.extend(second_points);
            second_side.push(c);
            let mut children = Vec::with_capacity(cut_count + 1);
            for index in 0..first_side.len() - 1 {
                let id = candidate.allocate()?;
                candidate.faces.push(Face {
                    id,
                    vertices: vec![
                        first_side[index],
                        first_side[index + 1],
                        second_side[index + 1],
                        second_side[index],
                    ],
                    material_slot: face.material_slot,
                });
                candidate.inherit_face_uv(self, face, id)?;
                children.push(id);
                change.created_faces.push(id);
            }
            change.face_remap.insert(face_id, children);
        }
        change.selected_edges.sort();
        candidate.remove_unused_vertices();
        candidate.prune_named_uv_sets()?;
        candidate.validate()?;
        *self = candidate;
        Ok(change)
    }

    pub fn triangles(&self) -> Result<Vec<Triangle>> {
        self.triangles_with_validation(true)
    }

    pub fn triangles_renderable(&self) -> Result<Vec<Triangle>> {
        self.triangles_with_validation(false)
    }

    fn triangles_with_validation(&self, require_planarity: bool) -> Result<Vec<Triangle>> {
        if require_planarity {
            self.validate()?;
        } else {
            self.validate_renderable()?;
        }
        // Validation already proved every face reference and finite position.
        // Build one direct lookup for the extraction pass instead of calling
        // `positions`/`vertex` for every corner.  The public `positions` and
        // `vertex` queries retain their first-match/error behavior; this local
        // map is safe because valid meshes reject duplicate component IDs.
        let positions_by_id: HashMap<_, _> = self
            .vertices
            .iter()
            .map(|vertex| (vertex.id, Vec3::from(vertex.position)))
            .collect();
        let mut triangles = Vec::with_capacity(
            self.faces
                .iter()
                .map(|face| face.vertices.len().saturating_sub(2))
                .sum(),
        );
        for face in &self.faces {
            let p: Vec<Vec3> =
                face.vertices
                    .iter()
                    .map(|id| {
                        positions_by_id.get(id).copied().ok_or_else(|| {
                            EzeeError::InvalidMesh(format!("missing vertex {}", id.0))
                        })
                    })
                    .collect::<Result<_>>()?;
            let normal = Self::normal_from_positions(face.id, &p)?.to_array();
            let normals = self.corner_normals.get(&face.id);
            let uv0 = self.uv0.get(&face.id);
            for i in 1..p.len() - 1 {
                triangles.push(Triangle {
                    positions: [p[0].to_array(), p[i].to_array(), p[i + 1].to_array()],
                    normal,
                    normals: [
                        normals.map_or(normal, |values| values[0]),
                        normals.map_or(normal, |values| values[i]),
                        normals.map_or(normal, |values| values[i + 1]),
                    ],
                    face: face.id,
                    material_slot: face.material_slot,
                    uv0: uv0.map(|uv| [uv[0], uv[i], uv[i + 1]]),
                });
            }
        }
        Ok(triangles)
    }

    /// Evaluate a bevel on every edge of a validated mesh.
    ///
    /// The editable source remains untouched. Each source face receives an
    /// inset face, each interior source edge receives a bridge quad, and each
    /// source vertex receives a cap. Multi-segment evaluation uses convex
    /// source-edge profile cuts and planar corner miters. The original
    /// one-segment evaluator also supports coplanar source edges.
    pub fn bevel_all_edges(&self, width: f32, segments: u32, profile: f32) -> Result<Self> {
        self.bevel_all_edges_miter(width, segments, profile, crate::MiterMode::Auto)
            .map_err(crate::bevel::legacy_failure)
    }

    /// Evaluate the same all-edge source solver with an explicit corner miter
    /// and uniform width clamp. The source mesh and allocator remain untouched.
    pub fn bevel_all_edges_with_options(
        &self,
        width: f32,
        segments: u32,
        profile: f32,
        miter: crate::MiterMode,
        clamp_overlap: bool,
    ) -> Result<(Self, f32)> {
        self.bevel_all_edges_with_profile_curve(
            width,
            segments,
            profile,
            miter,
            clamp_overlap,
            None,
        )
    }

    /// Evaluate all-edge bevel with an optional explicit normalized profile
    /// sample sequence. The source remains untouched while clamp retries run.
    pub fn bevel_all_edges_with_profile_curve(
        &self,
        width: f32,
        segments: u32,
        profile: f32,
        miter: crate::MiterMode,
        clamp_overlap: bool,
        profile_curve: Option<&[[f32; 2]]>,
    ) -> Result<(Self, f32)> {
        crate::bevel::validate_edge_bevel(width, segments, profile)?;
        crate::bevel::validate_profile_curve(segments, profile_curve)?;
        self.validate()?;
        if segments != 1 || miter == crate::MiterMode::Sharp {
            // Validate every target before any width failure can trigger a
            // retry. A later concave/coplanar edge must not be hidden by an
            // oversized earlier edge.
            let edges: Vec<_> = self.edges()?.into_iter().map(|entry| entry.edge).collect();
            let mut probe = self.clone();
            return probe
                .bevel_edges_with_profile_curve(
                    &edges,
                    width,
                    segments,
                    profile,
                    miter,
                    clamp_overlap,
                    profile_curve,
                )
                .and_then(|(change, effective)| {
                    let mut ordered = Vec::new();
                    let mut children = BTreeSet::new();
                    for original in &self.faces {
                        let ids = change
                            .face_remap
                            .get(&original.id)
                            .cloned()
                            .unwrap_or_else(|| vec![original.id]);
                        if ids.len() != 1 {
                            return Err(EzeeError::InvalidArgument(
                                "rounded bevel split an inset source face".into(),
                            ));
                        }
                        children.insert(ids[0]);
                        ordered.push(probe.face(ids[0])?.clone());
                    }
                    ordered.extend(
                        probe
                            .faces
                            .iter()
                            .filter(|face| !children.contains(&face.id))
                            .cloned(),
                    );
                    probe.faces = ordered;
                    Ok((probe, effective))
                });
        }
        crate::bevel::clamp_bevel(width, clamp_overlap, |value| {
            self.bevel_all_edges_miter_with_curve(value, segments, profile, miter, profile_curve)
        })
    }

    fn bevel_all_edges_miter(
        &self,
        width: f32,
        segments: u32,
        profile: f32,
        miter: crate::MiterMode,
    ) -> Result<Self> {
        self.bevel_all_edges_miter_with_curve(width, segments, profile, miter, None)
    }

    fn bevel_all_edges_miter_with_curve(
        &self,
        width: f32,
        segments: u32,
        profile: f32,
        miter: crate::MiterMode,
        profile_curve: Option<&[[f32; 2]]>,
    ) -> Result<Self> {
        crate::bevel::validate_edge_bevel(width, segments, profile)?;
        crate::bevel::validate_profile_curve(segments, profile_curve)?;
        if self.validate()?.boundary_edges != 0 || self.faces.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "bevel currently requires a nonempty closed manifold mesh".into(),
            ));
        }
        if segments != 1 || miter == crate::MiterMode::Sharp {
            let mut result = self.clone();
            result.clear_corner_normals();
            let edges: Vec<_> = self.edges()?.into_iter().map(|item| item.edge).collect();
            let changes = result.bevel_edges_miter_with_curve(
                &edges,
                width,
                segments,
                profile,
                miter,
                profile_curve,
            )?;
            let mut ordered = Vec::new();
            let mut source_children = BTreeSet::new();
            for original in &self.faces {
                let children = changes
                    .face_remap
                    .get(&original.id)
                    .cloned()
                    .unwrap_or_else(|| vec![original.id]);
                if children.len() != 1 {
                    return Err(EzeeError::InvalidArgument(
                        "rounded bevel split an inset source face".into(),
                    ));
                }
                source_children.insert(children[0]);
                ordered.push(result.face(children[0])?.clone());
            }
            ordered.extend(
                result
                    .faces
                    .iter()
                    .filter(|face| !source_children.contains(&face.id))
                    .cloned(),
            );
            result.faces = ordered;
            // The bevel result has new topology. Rebuild seams from its
            // resulting corner coordinates instead of retaining source edge
            // references that may no longer exist.
            result.rebuild_uv0_seams()?;
            return Ok(result);
        }

        let mut evaluated = self.clone();
        evaluated.vertices.clear();
        evaluated.faces.clear();
        evaluated.uv0.clear();
        evaluated.uv0_seams.clear();
        evaluated.uv_sets.clear();
        let source_edges = self.half_edges()?;
        let mut face_corners = BTreeMap::<(ComponentId, ComponentId), ComponentId>::new();

        // Create one inset corner for every (face, vertex) pair. The same
        // source vertex intentionally has distinct face-corner vertices; the
        // bridge and cap faces below reconnect them into a closed chamfer.
        for face in &self.faces {
            let positions = self.positions(face)?;
            let normal = self.normal(face)?;
            let count = positions.len();
            let mut corners = Vec::with_capacity(count);
            for i in 0..count {
                let before =
                    normal.cross((positions[i] - positions[(i + count - 1) % count]).normalize());
                let after = normal.cross((positions[(i + 1) % count] - positions[i]).normalize());
                let denominator = 1.0 + before.dot(after);
                if denominator <= 1.0e-6 {
                    return Err(EzeeError::InvalidArgument(
                        "bevel would collapse a face corner; reduce width".into(),
                    ));
                }
                let point = positions[i] + (before + after) * (width / denominator);
                let id = evaluated.allocate()?;
                evaluated.vertices.push(Vertex {
                    id,
                    position: point.to_array(),
                });
                face_corners.insert((face.id, face.vertices[i]), id);
                corners.push(id);
            }
            let id = evaluated.allocate()?;
            let inset: Vec<_> = corners
                .iter()
                .map(|id| Ok(Vec3::from(evaluated.vertex(*id)?.position)))
                .collect::<Result<_>>()?;
            for i in 0..count {
                let edge = positions[(i + 1) % count] - positions[i];
                let inward = normal.cross(edge.normalize());
                if (inset[(i + 1) % count] - inset[i]).dot(edge) <= 1e-10
                    || inset
                        .iter()
                        .any(|p| (*p - positions[i]).dot(inward) < width - 1e-6 * width.max(1.))
                {
                    return Err(EzeeError::BevelOverlap(
                        "bevel width collapses or overlaps a face; reduce width".into(),
                    ));
                }
            }
            evaluated.faces.push(Face {
                id,
                vertices: corners,
                material_slot: face.material_slot,
            });
            evaluated.inherit_face_uv(self, face, id)?;
        }

        // Every interior source edge gets a quad between its two face corners.
        let mut processed_edges = BTreeSet::new();
        for half in &source_edges {
            let edge = EdgeRef::new(half.from, half.to)?;
            if !processed_edges.insert(edge) {
                continue;
            }
            let Some(twin_index) = half.twin else {
                continue;
            };
            let twin = &source_edges[twin_index];
            let a = face_corners[&(half.face, half.from)];
            let b = face_corners[&(half.face, half.to)];
            let twin_b = face_corners[&(twin.face, twin.from)];
            let twin_a = face_corners[&(twin.face, twin.to)];
            let id = evaluated.allocate()?;
            evaluated.faces.push(Face {
                id,
                vertices: vec![b, a, twin_a, twin_b],
                material_slot: self.face(half.face)?.material_slot,
            });
            if !self.uv0.is_empty() {
                evaluated.project_new_face_uv(id)?;
            }
        }

        // Close each truncated source vertex. Walk outgoing half-edges around
        // the vertex so the cap polygon follows the surface winding.
        let mut outgoing = BTreeMap::<ComponentId, Vec<usize>>::new();
        for (index, half) in source_edges.iter().enumerate() {
            outgoing.entry(half.from).or_default().push(index);
        }
        for (vertex, incident) in outgoing {
            if incident.len() < 3 {
                continue; // an open boundary remains open
            }
            let first = incident[0];
            let mut ordered = Vec::new();
            let mut current = first;
            let mut seen = BTreeSet::new();
            loop {
                if !seen.insert(current) {
                    break;
                }
                ordered.push(current);
                let Some(next) = source_edges[source_edges[current].previous].twin else {
                    break;
                };
                if next == first {
                    break;
                }
                current = next;
            }
            if ordered.len() != incident.len() {
                return Err(EzeeError::InvalidArgument(format!(
                    "bevel requires a complete manifold fan at vertex {}",
                    vertex.0
                )));
            }
            let cap = ordered
                .iter()
                .map(|index| face_corners[&(source_edges[*index].face, vertex)])
                .collect::<Vec<_>>();
            if cap.len() < 3 {
                continue;
            }
            let cap_positions: Vec<Vec3> = cap
                .iter()
                .map(|id| Vec3::from(evaluated.vertex(*id).expect("created corner").position))
                .collect();
            let centroid = cap_positions.iter().copied().sum::<Vec3>() / cap_positions.len() as f32;
            if cap.len() == 3 {
                let id = evaluated.allocate()?;
                evaluated.faces.push(Face {
                    id,
                    vertices: cap,
                    material_slot: self.face(source_edges[first].face)?.material_slot,
                });
                if !self.uv0.is_empty() {
                    evaluated.project_new_face_uv(id)?;
                }
            } else {
                // Corner fans need not be planar at valence >3. Triangles
                // keep the editable kernel's planar-polygon invariant.
                let center = evaluated.allocate()?;
                evaluated.vertices.push(Vertex {
                    id: center,
                    position: centroid.to_array(),
                });
                for i in 0..cap.len() {
                    let id = evaluated.allocate()?;
                    evaluated.faces.push(Face {
                        id,
                        vertices: vec![center, cap[i], cap[(i + 1) % cap.len()]],
                        material_slot: self.face(source_edges[first].face)?.material_slot,
                    });
                    if !self.uv0.is_empty() {
                        evaluated.project_new_face_uv(id)?;
                    }
                }
            }
        }
        evaluated.rebuild_uv0_seams()?;
        evaluated.validate().map_err(crate::bevel::width_failure)?;
        Ok(evaluated)
    }

    pub(crate) fn allocate(&mut self) -> Result<ComponentId> {
        let id = ComponentId(self.next_component_id);
        self.next_component_id = self
            .next_component_id
            .checked_add(1)
            .ok_or_else(|| EzeeError::InvalidMesh("component ID space exhausted".into()))?;
        Ok(id)
    }

    fn targets(&self, ids: &[ComponentId]) -> Result<Vec<Face>> {
        if ids.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "select at least one face".into(),
            ));
        }
        let unique: BTreeSet<_> = ids.iter().copied().collect();
        if unique.len() != ids.len() {
            return Err(EzeeError::InvalidArgument("duplicate face IDs".into()));
        }
        unique.iter().map(|id| self.face(*id).cloned()).collect()
    }

    /// Remove selected faces and any vertices that no longer belong to a face.
    /// Boundary edges are valid in the editable kernel, so deleting one side
    /// of a closed surface leaves a usable open mesh. The source mesh is only
    /// replaced after the candidate validates successfully.
    pub fn delete_faces(&mut self, ids: &[ComponentId]) -> Result<TopologyChange> {
        self.validate()?;
        self.targets(ids)?;
        let retired: BTreeSet<_> = ids.iter().copied().collect();
        let old_edges: BTreeSet<_> = self.edges()?.into_iter().map(|entry| entry.edge).collect();
        let mut candidate = self.clone();
        candidate.clear_corner_normals();
        candidate.faces.retain(|face| !retired.contains(&face.id));
        candidate.remove_unused_vertices();
        candidate.prune_named_uv_sets()?;
        candidate.validate()?;
        let surviving_vertices: BTreeSet<_> = candidate.vertices.iter().map(|v| v.id).collect();
        let surviving_edges: BTreeSet<_> = candidate
            .edges()?
            .into_iter()
            .map(|entry| entry.edge)
            .collect();
        let change = TopologyChange {
            removed_faces: retired.into_iter().collect(),
            removed_vertices: self
                .vertices
                .iter()
                .map(|v| v.id)
                .filter(|id| !surviving_vertices.contains(id))
                .collect(),
            removed_edges: old_edges.difference(&surviving_edges).copied().collect(),
            ..TopologyChange::default()
        };
        *self = candidate;
        Ok(change)
    }

    /// Delete edges by removing their incident faces. This is deletion, not
    /// dissolve: no replacement face is synthesized across the removed edge.
    pub fn delete_edges(&mut self, edges: &[EdgeRef]) -> Result<TopologyChange> {
        self.validate()?;
        if edges.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "select at least one edge".into(),
            ));
        }
        let inventory: BTreeMap<_, _> = self
            .edges()?
            .into_iter()
            .map(|entry| (entry.edge, entry.faces))
            .collect();
        let mut unique = BTreeSet::new();
        let mut faces = BTreeSet::new();
        for edge in edges {
            let edge = EdgeRef::new(edge.from, edge.to)?;
            if !unique.insert(edge) {
                return Err(EzeeError::InvalidArgument("duplicate edges".into()));
            }
            let incident = inventory.get(&edge).ok_or(EzeeError::EdgeNotFound {
                from: edge.from.0,
                to: edge.to.0,
            })?;
            faces.extend(incident.iter().copied());
        }
        self.delete_faces(&faces.into_iter().collect::<Vec<_>>())
    }

    /// Delete vertices and their incident faces, then remove all newly unused
    /// vertices. The mesh owns no standalone edge records to leave behind.
    pub fn delete_vertices(&mut self, ids: &[ComponentId]) -> Result<TopologyChange> {
        self.validate()?;
        if ids.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "select at least one vertex".into(),
            ));
        }
        let unique: BTreeSet<_> = ids.iter().copied().collect();
        if unique.len() != ids.len() {
            return Err(EzeeError::InvalidArgument("duplicate vertex IDs".into()));
        }
        for id in &unique {
            self.vertex(*id)?;
        }
        let faces: Vec<_> = self
            .faces
            .iter()
            .filter(|face| face.vertices.iter().any(|id| unique.contains(id)))
            .map(|face| face.id)
            .collect();
        // This also handles selected isolated vertices in imported/fixture meshes.
        if faces.is_empty() {
            let removed_vertices = self
                .vertices
                .iter()
                .map(|v| v.id)
                .filter(|id| unique.contains(id))
                .collect();
            self.vertices.retain(|v| !unique.contains(&v.id));
            return Ok(TopologyChange {
                removed_vertices,
                ..TopologyChange::default()
            });
        }
        self.delete_faces(&faces)
    }

    /// Merge selected source vertices whose connected distance graph is within
    /// `distance`. Each connected group keeps its lowest component ID and
    /// position, matching the deterministic "merge to active" behavior used
    /// by common modeling tools. Face loops and UV
    /// corners are remapped transactionally; collapsed faces are removed,
    /// while invalid results reject the whole edit.
    pub fn merge_vertices(&mut self, ids: &[ComponentId], distance: f32) -> Result<TopologyChange> {
        self.validate()?;
        if !distance.is_finite() || !(1.0e-7..=1000.0).contains(&distance) {
            return Err(EzeeError::InvalidArgument(
                "merge distance must be finite and in [0.0000001,1000]".into(),
            ));
        }
        if ids.len() < 2 {
            return Err(EzeeError::InvalidArgument(
                "merge requires at least two selected vertices".into(),
            ));
        }
        let selected: BTreeSet<_> = ids.iter().copied().collect();
        if selected.len() != ids.len() {
            return Err(EzeeError::InvalidArgument(
                "merge vertex IDs must be unique".into(),
            ));
        }
        let positions: BTreeMap<_, _> = selected
            .iter()
            .map(|id| {
                self.vertex(*id)
                    .map(|vertex| (*id, Vec3::from(vertex.position)))
            })
            .collect::<Result<_>>()?;

        // Union-find gives deterministic connected groups for transitive
        // chains (A close to B, B close to C) independent of input order.
        let ordered: Vec<_> = selected.iter().copied().collect();
        let mut parent: BTreeMap<ComponentId, ComponentId> =
            ordered.iter().map(|id| (*id, *id)).collect();
        fn find(parent: &mut BTreeMap<ComponentId, ComponentId>, id: ComponentId) -> ComponentId {
            let root = parent[&id];
            if root == id {
                id
            } else {
                let root = find(parent, root);
                parent.insert(id, root);
                root
            }
        }
        for (index, left) in ordered.iter().enumerate() {
            for right in ordered.iter().skip(index + 1) {
                if positions[left].distance(positions[right]) <= distance {
                    let a = find(&mut parent, *left);
                    let b = find(&mut parent, *right);
                    if a != b {
                        let (low, high) = if a < b { (a, b) } else { (b, a) };
                        parent.insert(high, low);
                    }
                }
            }
        }
        let mut groups = BTreeMap::<ComponentId, Vec<ComponentId>>::new();
        for id in ordered {
            let root = find(&mut parent, id);
            groups.entry(root).or_default().push(id);
        }
        groups.retain(|_, members| members.len() > 1);
        if groups.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "no selected vertices are within the merge distance".into(),
            ));
        }

        let mut remap = BTreeMap::<ComponentId, ComponentId>::new();
        let mut representatives = Vec::new();
        let mut removed_vertices = Vec::new();
        let mut candidate = self.clone();
        candidate.clear_corner_normals();
        for (representative, members) in &groups {
            representatives.push(*representative);
            for id in members {
                remap.insert(*id, *representative);
                if id != representative {
                    removed_vertices.push(*id);
                }
            }
        }

        let old_edges: BTreeSet<_> = self.edges()?.into_iter().map(|entry| entry.edge).collect();
        let mut removed_faces = Vec::new();
        let old_faces = self.faces.clone();
        candidate.faces.clear();
        candidate.uv0.clear();
        for face in &old_faces {
            let mut vertices = Vec::with_capacity(face.vertices.len());
            let mut kept_indices = Vec::with_capacity(face.vertices.len());
            for (index, id) in face.vertices.iter().enumerate() {
                let mapped = remap.get(id).copied().unwrap_or(*id);
                if vertices.last().copied() == Some(mapped) {
                    continue;
                }
                vertices.push(mapped);
                kept_indices.push(index);
            }
            if vertices.len() > 1 && vertices.first() == vertices.last() {
                vertices.pop();
                kept_indices.pop();
            }
            let unique: BTreeSet<_> = vertices.iter().copied().collect();
            if unique.len() < 3 {
                removed_faces.push(face.id);
                continue;
            }
            if unique.len() != vertices.len() {
                return Err(EzeeError::InvalidArgument(format!(
                    "merge would create a self-overlapping face {}; select a smaller region or distance",
                    face.id.0
                )));
            }
            candidate.faces.push(Face {
                id: face.id,
                vertices,
                material_slot: face.material_slot,
            });
            if let Some(uv) = self.uv0.get(&face.id) {
                candidate.uv0.insert(
                    face.id,
                    kept_indices.iter().map(|index| uv[*index]).collect(),
                );
            }
        }
        candidate
            .vertices
            .retain(|vertex| !removed_vertices.contains(&vertex.id));
        // A weld can turn a source quad into a non-planar face (for example,
        // collapsing one corner of a cube). Triangulate those faces so the
        // editable kernel remains planar without silently accepting a bad
        // polygon. Preserve corner UVs and report the face lineage.
        let mut rebuilt_faces = Vec::with_capacity(candidate.faces.len());
        let mut created_faces = Vec::new();
        let mut face_remap = BTreeMap::new();
        for face in candidate.faces.clone() {
            let positions = candidate.positions(&face)?;
            let normal = candidate.normal(&face)?;
            let scale = positions
                .iter()
                .map(|position| position.distance(positions[0]))
                .fold(0.0_f32, f32::max)
                .max(1.0);
            let planar = positions
                .iter()
                .all(|position| (*position - positions[0]).dot(normal).abs() <= 1.0e-5 * scale);
            if planar || face.vertices.len() <= 3 {
                rebuilt_faces.push(face);
                continue;
            }
            let source_uv = candidate.uv0.remove(&face.id);
            let mut children = Vec::with_capacity(face.vertices.len() - 2);
            for index in 1..face.vertices.len() - 1 {
                let id = candidate.allocate()?;
                rebuilt_faces.push(Face {
                    id,
                    vertices: vec![
                        face.vertices[0],
                        face.vertices[index],
                        face.vertices[index + 1],
                    ],
                    material_slot: face.material_slot,
                });
                if let Some(uv) = &source_uv {
                    candidate
                        .uv0
                        .insert(id, vec![uv[0], uv[index], uv[index + 1]]);
                }
                created_faces.push(id);
                children.push(id);
            }
            removed_faces.push(face.id);
            face_remap.insert(face.id, children);
        }
        candidate.faces = rebuilt_faces;
        candidate.prune_named_uv_sets()?;
        candidate.validate()?;
        let new_edges: BTreeSet<_> = candidate
            .edges()?
            .into_iter()
            .map(|entry| entry.edge)
            .collect();
        representatives.sort();
        removed_vertices.sort();
        removed_faces.sort();
        let change = TopologyChange {
            created_faces,
            removed_vertices,
            removed_faces,
            removed_edges: old_edges.difference(&new_edges).copied().collect(),
            selected_vertices: representatives,
            face_remap,
            ..TopologyChange::default()
        };
        *self = candidate;
        Ok(change)
    }

    /// Region extrusion: shared selected edges get no internal walls. Normals
    /// are averaged at shared selected vertices. Source caps are retired.
    pub fn extrude_faces(&mut self, ids: &[ComponentId], distance: f32) -> Result<TopologyChange> {
        self.extrude_region_faces(ids, distance, None)
    }

    /// Reverse the winding of a complete source surface region.
    ///
    /// Reversing a face changes the direction of its geometric normal while
    /// preserving component IDs, corner attributes, and UV-to-corner
    /// associations. The candidate is validated before it replaces the live
    /// mesh, so a partial selection that would make a shared edge point in the
    /// same direction on both incident faces is rejected atomically. This
    /// keeps the editable half-edge representation consistently oriented.
    pub fn flip_normals(&mut self, ids: &[ComponentId]) -> Result<Vec<ComponentId>> {
        self.validate()?;
        let targets = self.targets(ids)?;
        let selected: BTreeSet<_> = targets.iter().map(|face| face.id).collect();
        let mut candidate = self.clone();
        for face in &mut candidate.faces {
            if !selected.contains(&face.id) {
                continue;
            }
            face.vertices.reverse();
            if let Some(uv) = candidate.uv0.get_mut(&face.id) {
                uv.reverse();
            }
        }
        // Authored corner normals belong to the old winding and corner order.
        // Clearing them lets render/evaluation derive the new outward direction
        // deterministically from the flipped polygons.
        candidate.clear_corner_normals();
        candidate.prune_named_uv_sets()?;
        candidate.validate()?;
        *self = candidate;
        Ok(ids.to_vec())
    }

    /// Recompute authored per-corner normals from the current source topology.
    ///
    /// The operation is deliberately attribute-only: it never changes face or
    /// vertex order, positions, UV0, component IDs, or the allocator watermark.
    /// A candidate receives the same deterministic area-weighted normal data
    /// used by the Weighted Normal modifier and replaces the live mesh only
    /// after the candidate has validated successfully.
    pub fn recalculate_normals(&mut self) -> Result<Vec<ComponentId>> {
        self.validate()?;
        let mut candidate = self.clone();
        candidate.weighted_normals()?;
        candidate.prune_named_uv_sets()?;
        candidate.validate()?;
        let face_ids = candidate.faces.iter().map(|face| face.id).collect();
        *self = candidate;
        Ok(face_ids)
    }

    /// Align the winding of explicit source faces to a reference face.
    ///
    /// The reference face supplies the desired geometric direction. Each
    /// target face whose normal points the other way is reversed together
    /// with its UV corner order. Component IDs, topology, and allocator state
    /// remain stable; authored corner normals are cleared only when a winding
    /// actually changes. The candidate is validated before it replaces the
    /// live mesh so malformed input remains atomic.
    pub fn align_normals(
        &mut self,
        ids: &[ComponentId],
        reference_face_id: ComponentId,
    ) -> Result<Vec<ComponentId>> {
        self.validate()?;
        let targets = self.targets(ids)?;
        let reference = self.face(reference_face_id)?;
        let reference_normal = self.normal(reference)?;
        let mut candidate = self.clone();
        let mut changed = false;
        let selected: BTreeSet<_> = targets.iter().map(|face| face.id).collect();
        for face in &mut candidate.faces {
            if !selected.contains(&face.id) {
                continue;
            }
            let normal = self.normal(face)?;
            if normal.dot(reference_normal) < 0.0 {
                face.vertices.reverse();
                if let Some(uv) = candidate.uv0.get_mut(&face.id) {
                    uv.reverse();
                }
                changed = true;
            }
        }
        if changed {
            candidate.clear_corner_normals();
        }
        candidate.prune_named_uv_sets()?;
        candidate.validate()?;
        *self = candidate;
        Ok(ids.to_vec())
    }

    /// Extrude exactly one planar face by the signed distance from its centroid
    /// to an object-local target point along the face normal.
    ///
    /// The target's tangential component is intentionally ignored: this keeps
    /// the operation a normal extrusion and makes the result deterministic for
    /// a picked point that is slightly off the face's normal line. The target
    /// must still provide a finite, nonzero projected distance, and non-planar
    /// polygons are rejected rather than silently using an averaged normal.
    pub fn extrude_face_to_target(
        &mut self,
        face_id: ComponentId,
        target: [f32; 3],
    ) -> Result<TopologyChange> {
        self.validate()?;
        if target.iter().any(|value| !value.is_finite()) {
            return Err(EzeeError::InvalidArgument(
                "extrude target must contain finite object-local coordinates".into(),
            ));
        }
        let face = self.face(face_id)?.clone();
        let positions = self.positions(&face)?;
        if positions.len() < 3 {
            return Err(EzeeError::InvalidArgument(
                "extrude-to-target requires a face with at least three corners".into(),
            ));
        }
        let normal = self.normal(&face)?;
        let origin = positions[0].as_dvec3();
        let scale = positions
            .iter()
            .map(|position| position.distance(positions[0]))
            .fold(0.0_f32, f32::max)
            .max(1.0);
        let planarity_tolerance = f64::from(scale) * 1.0e-5;
        let normal_d = normal.as_dvec3();
        if positions.iter().any(|position| {
            (position.as_dvec3() - origin).dot(normal_d).abs() > planarity_tolerance
        }) {
            return Err(EzeeError::InvalidArgument(
                "extrude-to-target requires a planar source face".into(),
            ));
        }
        let centroid = positions
            .iter()
            .fold(glam::DVec3::ZERO, |sum, position| sum + position.as_dvec3())
            / positions.len() as f64;
        let projected_distance =
            (glam::DVec3::from_array(target.map(f64::from)) - centroid).dot(normal_d);
        if !projected_distance.is_finite() || projected_distance.abs() <= 1.0e-6 {
            return Err(EzeeError::InvalidArgument(
                "extrude target must have a finite nonzero distance along the face normal".into(),
            ));
        }
        let distance = projected_distance as f32;
        if !distance.is_finite() || distance.abs() <= 1.0e-6 {
            return Err(EzeeError::InvalidArgument(
                "extrude target distance is outside the supported range".into(),
            ));
        }
        self.extrude_faces_with_options(&[face_id], distance, false, Some(normal.to_array()))
    }

    /// Shared command implementation for explicit extrusion modes. Direction
    /// is object-local and normalized before applying the signed distance.
    pub fn extrude_faces_with_options(
        &mut self,
        ids: &[ComponentId],
        distance: f32,
        individual: bool,
        direction: Option<[f32; 3]>,
    ) -> Result<TopologyChange> {
        let direction = direction
            .map(|direction| {
                let direction = Vec3::from(direction);
                if !direction.is_finite() || direction.length_squared() <= 1.0e-12 {
                    return Err(EzeeError::InvalidArgument(
                        "extrude direction must be finite and nonzero".into(),
                    ));
                }
                let direction = direction.normalize();
                if !direction.is_finite() || direction.length_squared() < 0.99 {
                    return Err(EzeeError::InvalidArgument(
                        "extrude direction is too large to normalize".into(),
                    ));
                }
                Ok(direction)
            })
            .transpose()?;
        if individual {
            self.extrude_individual_faces(ids, distance, direction)
        } else {
            self.extrude_region_faces(ids, distance, direction)
        }
    }

    fn extrude_region_faces(
        &mut self,
        ids: &[ComponentId],
        distance: f32,
        direction: Option<Vec3>,
    ) -> Result<TopologyChange> {
        self.validate()?;
        if !distance.is_finite() || distance.abs() <= 1.0e-6 {
            return Err(EzeeError::InvalidArgument(
                "extrude distance must be finite and nonzero".into(),
            ));
        }
        let targets = self.targets(ids)?;
        let mut candidate = self.clone();
        candidate.clear_corner_normals();
        let selected: BTreeSet<_> = ids.iter().copied().collect();
        let mut normals: BTreeMap<ComponentId, Vec3> = BTreeMap::new();
        for face in &targets {
            let normal = direction.unwrap_or(self.normal(face)?);
            for id in &face.vertices {
                *normals.entry(*id).or_default() += normal;
            }
        }
        let mut change = TopologyChange {
            created_vertices: Vec::new(),
            removed_vertices: Vec::new(),
            removed_edges: Vec::new(),
            created_faces: Vec::new(),
            removed_faces: ids.to_vec(),
            selected_faces: Vec::new(),
            split_edges: Vec::new(),
            edge_chains: Vec::new(),
            selected_edges: Vec::new(),
            selected_vertices: Vec::new(),
            face_remap: BTreeMap::new(),
        };
        let mut remap = BTreeMap::new();
        for (old, normal) in normals {
            if normal.length_squared() < 1.0e-10 {
                return Err(EzeeError::InvalidArgument(
                    "selected normals cancel out; extrude smaller regions".into(),
                ));
            }
            let id = candidate.allocate()?;
            candidate.vertices.push(Vertex {
                id,
                position: (Vec3::from(self.vertex(old)?.position) + normal.normalize() * distance)
                    .to_array(),
            });
            change.created_vertices.push(id);
            remap.insert(old, id);
        }
        let edges = self.half_edges()?;
        for edge in &edges {
            if !selected.contains(&edge.face)
                || edge.twin.is_some_and(|t| selected.contains(&edges[t].face))
            {
                continue;
            }
            let id = candidate.allocate()?;
            candidate.faces.push(Face {
                id,
                vertices: vec![edge.from, edge.to, remap[&edge.to], remap[&edge.from]],
                material_slot: self.face(edge.face)?.material_slot,
            });
            if let Some(uv) = self.uv0.get(&edge.face) {
                let face = self.face(edge.face)?;
                let i = face
                    .vertices
                    .iter()
                    .position(|v| *v == edge.from)
                    .expect("face corner");
                let j = (i + 1) % uv.len();
                let width = glam::Vec2::from(uv[i]).distance(glam::Vec2::from(uv[j]));
                let length = Vec3::from(self.vertex(edge.from)?.position)
                    .distance(Vec3::from(self.vertex(edge.to)?.position));
                let height = distance.abs() * if width > 1.0e-6 { width / length } else { 1.0 };
                candidate.uv0.insert(
                    id,
                    vec![[0.0, 0.0], [width, 0.0], [width, height], [0.0, height]],
                );
            }
            change.created_faces.push(id);
        }
        for face in targets {
            let id = candidate.allocate()?;
            candidate.faces.push(Face {
                id,
                vertices: face.vertices.iter().map(|v| remap[v]).collect(),
                material_slot: face.material_slot,
            });
            if let Some(uv) = self.uv0.get(&face.id) {
                candidate.uv0.insert(id, uv.clone());
            }
            change.created_faces.push(id);
            change.selected_faces.push(id);
            change.face_remap.insert(face.id, vec![id]);
        }
        candidate.faces.retain(|f| !selected.contains(&f.id));
        candidate.remove_unused_vertices();
        candidate.prune_named_uv_sets()?;
        candidate.validate()?;
        *self = candidate;
        Ok(change)
    }

    /// Every selected face receives independent cap vertices and side walls,
    /// including walls between adjacent selected faces. Coplanar neighbors
    /// consequently produce coincident internal walls, as an explicit choice.
    fn extrude_individual_faces(
        &mut self,
        ids: &[ComponentId],
        distance: f32,
        direction: Option<Vec3>,
    ) -> Result<TopologyChange> {
        self.validate()?;
        if !distance.is_finite() || distance.abs() <= 1.0e-6 {
            return Err(EzeeError::InvalidArgument(
                "extrude distance must be finite and nonzero".into(),
            ));
        }
        let targets = self.targets(ids)?;
        let selected: BTreeSet<_> = ids.iter().copied().collect();
        let mut candidate = self.clone();
        candidate.clear_corner_normals();
        let mut change = TopologyChange {
            created_vertices: Vec::new(),
            removed_vertices: Vec::new(),
            removed_edges: Vec::new(),
            created_faces: Vec::new(),
            removed_faces: ids.to_vec(),
            selected_faces: Vec::new(),
            split_edges: Vec::new(),
            edge_chains: Vec::new(),
            selected_edges: Vec::new(),
            selected_vertices: Vec::new(),
            face_remap: BTreeMap::new(),
        };

        for face in targets {
            let normal = direction.unwrap_or(self.normal(&face)?);
            let source_positions = self.positions(&face)?;
            let mut remap = Vec::with_capacity(face.vertices.len());
            for position in &source_positions {
                let id = candidate.allocate()?;
                candidate.vertices.push(Vertex {
                    id,
                    position: (*position + normal * distance).to_array(),
                });
                change.created_vertices.push(id);
                remap.push(id);
            }

            let source_uv = self.uv0.get(&face.id);
            for i in 0..face.vertices.len() {
                let next = (i + 1) % face.vertices.len();
                let id = candidate.allocate()?;
                candidate.faces.push(Face {
                    id,
                    vertices: vec![face.vertices[i], face.vertices[next], remap[next], remap[i]],
                    material_slot: face.material_slot,
                });
                if let Some(uv) = source_uv {
                    let width = glam::Vec2::from(uv[i]).distance(glam::Vec2::from(uv[next]));
                    let length = source_positions[i].distance(source_positions[next]);
                    let height = distance.abs()
                        * if width > 1.0e-6 && length > 1.0e-6 {
                            width / length
                        } else {
                            1.0
                        };
                    candidate.uv0.insert(
                        id,
                        vec![[0.0, 0.0], [width, 0.0], [width, height], [0.0, height]],
                    );
                }
                change.created_faces.push(id);
            }

            let cap_id = candidate.allocate()?;
            candidate.faces.push(Face {
                id: cap_id,
                vertices: remap,
                material_slot: face.material_slot,
            });
            if let Some(uv) = source_uv {
                candidate.uv0.insert(cap_id, uv.clone());
            }
            change.created_faces.push(cap_id);
            change.selected_faces.push(cap_id);
            change.face_remap.insert(face.id, vec![cap_id]);
        }

        candidate.faces.retain(|face| !selected.contains(&face.id));
        candidate.remove_unused_vertices();
        candidate.prune_named_uv_sets()?;
        candidate.validate()?;
        *self = candidate;
        Ok(change)
    }

    /// Individual convex-face inset measured in scene units. Adjacent boundary
    /// lines are offset by a true distance, rather than centroid percentage.
    pub fn inset_faces(&mut self, ids: &[ComponentId], amount: f32) -> Result<TopologyChange> {
        self.validate()?;
        if !amount.is_finite() || amount <= 1.0e-6 {
            return Err(EzeeError::InvalidArgument(
                "inset amount must be finite and positive".into(),
            ));
        }
        let targets = self.targets(ids)?;
        let mut candidate = self.clone();
        candidate.clear_corner_normals();
        let mut change = TopologyChange {
            created_vertices: Vec::new(),
            removed_vertices: Vec::new(),
            removed_edges: Vec::new(),
            created_faces: Vec::new(),
            removed_faces: ids.to_vec(),
            selected_faces: Vec::new(),
            split_edges: Vec::new(),
            edge_chains: Vec::new(),
            selected_edges: Vec::new(),
            selected_vertices: Vec::new(),
            face_remap: BTreeMap::new(),
        };
        for face in targets {
            let region_start = change.created_faces.len();
            let p = self.positions(&face)?;
            let normal = self.normal(&face)?;
            let n = p.len();
            let mut inner_positions = Vec::new();
            for i in 0..n {
                let before = normal.cross((p[i] - p[(i + n - 1) % n]).normalize());
                let after = normal.cross((p[(i + 1) % n] - p[i]).normalize());
                let denom = 1.0 + before.dot(after);
                if denom <= 1.0e-6 {
                    return Err(EzeeError::InvalidArgument(
                        "inset has an unstable corner".into(),
                    ));
                }
                inner_positions.push(p[i] + (before + after) * (amount / denom));
            }
            for i in 0..n {
                let edge = p[(i + 1) % n] - p[i];
                let inward = normal.cross(edge.normalize());
                if (inner_positions[(i + 1) % n] - inner_positions[i]).dot(edge) <= 1.0e-8
                    || inner_positions
                        .iter()
                        .any(|q| (*q - p[i]).dot(inward) < amount - 1.0e-5)
                {
                    return Err(EzeeError::InvalidArgument(
                        "inset would collapse or overlap the face; reduce amount".into(),
                    ));
                }
            }
            let mut inner = Vec::new();
            for position in inner_positions {
                let id = candidate.allocate()?;
                candidate.vertices.push(Vertex {
                    id,
                    position: position.to_array(),
                });
                inner.push(id);
                change.created_vertices.push(id);
            }
            for i in 0..n {
                let next = (i + 1) % n;
                let id = candidate.allocate()?;
                candidate.faces.push(Face {
                    id,
                    vertices: vec![face.vertices[i], face.vertices[next], inner[next], inner[i]],
                    material_slot: face.material_slot,
                });
                candidate.inherit_face_uv(self, &face, id)?;
                change.created_faces.push(id);
            }
            let id = candidate.allocate()?;
            candidate.faces.push(Face {
                id,
                vertices: inner,
                material_slot: face.material_slot,
            });
            candidate.inherit_face_uv(self, &face, id)?;
            change.created_faces.push(id);
            change.selected_faces.push(id);
            change
                .face_remap
                .insert(face.id, change.created_faces[region_start..].to_vec());
        }
        let retired: BTreeSet<_> = ids.iter().copied().collect();
        candidate.faces.retain(|f| !retired.contains(&f.id));
        candidate.remove_unused_vertices();
        candidate.prune_named_uv_sets()?;
        candidate.validate()?;
        *self = candidate;
        Ok(change)
    }

    pub(crate) fn remove_unused_vertices(&mut self) {
        let faces: BTreeSet<_> = self.faces.iter().map(|f| f.id).collect();
        self.uv0.retain(|id, _| faces.contains(id));
        let used: BTreeSet<_> = self
            .faces
            .iter()
            .flat_map(|f| f.vertices.iter().copied())
            .collect();
        self.vertices.retain(|v| used.contains(&v.id));
    }

    /// Duplicate the source mesh into a non-destructive local-space array.
    ///
    /// `offset` is a constant translation per copy. `object_offset` is a
    /// transform step applied repeatedly around the object's origin. Source
    /// component IDs are never reused; every generated vertex and face gets a
    /// fresh ID, while each copied face retains its source UV corner values.
    pub(crate) fn array(
        &self,
        count: u32,
        offset: [f32; 3],
        object_offset: &Transform,
    ) -> Result<Self> {
        self.validate_renderable()?;
        if !(1..=1000).contains(&count) {
            return Err(EzeeError::InvalidArgument(
                "array count must be in [1,1000]".into(),
            ));
        }
        if offset.iter().any(|value| !value.is_finite()) {
            return Err(EzeeError::InvalidArgument(
                "array offset must contain finite values".into(),
            ));
        }
        object_offset.validate()?;

        let mut result = self.clone();
        result.clear_corner_normals();
        let step = object_offset.matrix();
        let mut object_matrix = Mat4::IDENTITY;
        let source_vertices = self.vertices.clone();
        let source_faces = self.faces.clone();
        let source_uv0 = self.uv0.clone();
        for copy in 1..count {
            object_matrix *= step;
            let matrix = Mat4::from_translation(Vec3::from(offset) * copy as f32) * object_matrix;
            let mut vertex_map = BTreeMap::new();
            for vertex in &source_vertices {
                let id = result.allocate()?;
                result.vertices.push(Vertex {
                    id,
                    position: matrix
                        .transform_point3(Vec3::from(vertex.position))
                        .to_array(),
                });
                vertex_map.insert(vertex.id, id);
            }
            for face in &source_faces {
                let id = result.allocate()?;
                result.faces.push(Face {
                    id,
                    vertices: face
                        .vertices
                        .iter()
                        .map(|vertex| vertex_map[vertex])
                        .collect(),
                    material_slot: face.material_slot,
                });
                if let Some(uv) = source_uv0.get(&face.id) {
                    result.uv0.insert(id, uv.clone());
                }
            }
        }
        result.validate_renderable()?;
        Ok(result)
    }

    /// Build a constant-thickness shell around the evaluated source mesh.
    ///
    /// The source vertices become the outer layer after a normal displacement;
    /// a fresh inner layer is added with reversed winding. Boundary half-edges
    /// receive connecting quads, while closed inputs produce two closed shells.
    /// `offset=0` centers the source, `-1` keeps it on the outer surface, and
    /// `1` keeps it on the inner surface.
    pub(crate) fn solidify(&self, thickness: f32, offset: f32) -> Result<Self> {
        self.validate_renderable()?;
        if self.faces.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "solidify requires at least one source face".into(),
            ));
        }
        if !thickness.is_finite() || !(1.0e-6..=1000.0).contains(&thickness) {
            return Err(EzeeError::InvalidArgument(
                "solidify thickness must be finite and in (0,1000]".into(),
            ));
        }
        if !offset.is_finite() || !(-1.0..=1.0).contains(&offset) {
            return Err(EzeeError::InvalidArgument(
                "solidify offset must be finite and in [-1,1]".into(),
            ));
        }

        let mut normals = BTreeMap::<ComponentId, Vec3>::new();
        for face in &self.faces {
            let normal = self.normal(face)?;
            for vertex in &face.vertices {
                *normals.entry(*vertex).or_insert(Vec3::ZERO) += normal;
            }
        }
        let normals: BTreeMap<_, _> = normals
            .into_iter()
            .map(|(id, normal)| {
                let length = normal.length();
                if !length.is_finite() || length <= 1.0e-6 {
                    Err(EzeeError::InvalidMesh(format!(
                        "solidify vertex {} has an unstable normal",
                        id.0
                    )))
                } else {
                    Ok((id, normal / length))
                }
            })
            .collect::<Result<_>>()?;
        let half = thickness * 0.5;
        let outer_distance = half * (offset + 1.0);
        let inner_distance = half * (1.0 - offset);
        let source_vertices = self.vertices.clone();
        let source_faces = self.faces.clone();
        let source_uv0 = self.uv0.clone();
        let half_edges = self.half_edges()?;
        let mut result = self.clone();
        result.clear_corner_normals();
        result.faces.clear();
        result.uv0.clear();
        for vertex in &mut result.vertices {
            vertex.position =
                (Vec3::from(vertex.position) + normals[&vertex.id] * outer_distance).to_array();
        }
        let mut inner = BTreeMap::new();
        for vertex in &source_vertices {
            let id = result.allocate()?;
            result.vertices.push(Vertex {
                id,
                position: (Vec3::from(vertex.position) - normals[&vertex.id] * inner_distance)
                    .to_array(),
            });
            inner.insert(vertex.id, id);
        }
        for face in &source_faces {
            let uv = source_uv0.get(&face.id);
            for index in 1..face.vertices.len() - 1 {
                let id = result.allocate()?;
                result.faces.push(Face {
                    id,
                    vertices: vec![
                        face.vertices[0],
                        face.vertices[index],
                        face.vertices[index + 1],
                    ],
                    material_slot: face.material_slot,
                });
                if let Some(values) = uv {
                    result
                        .uv0
                        .insert(id, vec![values[0], values[index], values[index + 1]]);
                }
            }
            let reversed: Vec<_> = face
                .vertices
                .iter()
                .rev()
                .map(|vertex| inner[vertex])
                .collect();
            let reversed_uv: Option<Vec<_>> =
                uv.map(|values| values.iter().rev().copied().collect());
            for index in 1..reversed.len() - 1 {
                let id = result.allocate()?;
                result.faces.push(Face {
                    id,
                    vertices: vec![reversed[0], reversed[index], reversed[index + 1]],
                    material_slot: face.material_slot,
                });
                if let Some(values) = &reversed_uv {
                    result
                        .uv0
                        .insert(id, vec![values[0], values[index], values[index + 1]]);
                }
            }
        }
        for edge in half_edges.iter().filter(|edge| edge.twin.is_none()) {
            for vertices in [
                vec![edge.from, inner[&edge.from], inner[&edge.to]],
                vec![edge.from, inner[&edge.to], edge.to],
            ] {
                let id = result.allocate()?;
                result.faces.push(Face {
                    id,
                    vertices,
                    material_slot: self.face(edge.face)?.material_slot,
                });
            }
        }
        result.validate_renderable()?;
        Ok(result)
    }

    /// Evaluate one or more Catmull-Clark subdivision levels without changing
    /// the editable source mesh.  The kernel accepts the same convex polygon
    /// source faces as the rest of the modeling stack, preserves boundary
    /// creases with the standard cubic boundary rule, and keeps UV seams as
    /// per-face corners.  Generated component IDs are fresh for every level.
    pub(crate) fn subdivide(&self, levels: u32) -> Result<Self> {
        if levels > 4 {
            return Err(EzeeError::InvalidArgument(
                "subdivision levels must be in [0,4]".into(),
            ));
        }
        self.validate_renderable()?;
        let mut result = self.clone();
        result.clear_corner_normals();
        for _ in 0..levels {
            result = result.subdivide_once()?;
        }
        Ok(result)
    }

    fn subdivide_once(&self) -> Result<Self> {
        self.validate_renderable()?;
        if self.faces.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "subdivision requires at least one source face".into(),
            ));
        }
        if self.faces.iter().all(|face| face.vertices.len() == 3) {
            return self.subdivide_triangles_once();
        }

        let vertices: BTreeMap<_, _> = self.vertices.iter().map(|v| (v.id, v)).collect();
        let faces: BTreeMap<_, _> = self.faces.iter().map(|f| (f.id, f)).collect();
        let half_edges = self.half_edges()?;
        let mut edge_faces: BTreeMap<EdgeRef, Vec<ComponentId>> = BTreeMap::new();
        let mut neighbors: BTreeMap<ComponentId, BTreeSet<ComponentId>> = BTreeMap::new();
        let mut boundary_neighbors: BTreeMap<ComponentId, BTreeSet<ComponentId>> = BTreeMap::new();
        for half in &half_edges {
            let edge = EdgeRef::new(half.from, half.to)?;
            edge_faces.entry(edge).or_default().push(half.face);
            neighbors.entry(half.from).or_default().insert(half.to);
            neighbors.entry(half.to).or_default().insert(half.from);
            if half.twin.is_none() {
                boundary_neighbors
                    .entry(half.from)
                    .or_default()
                    .insert(half.to);
                boundary_neighbors
                    .entry(half.to)
                    .or_default()
                    .insert(half.from);
            }
        }

        let mut face_points = BTreeMap::<ComponentId, Vec3>::new();
        for face in &self.faces {
            let point = face
                .vertices
                .iter()
                .map(|id| Vec3::from(vertices[id].position))
                .fold(Vec3::ZERO, |sum, value| sum + value)
                / face.vertices.len() as f32;
            face_points.insert(face.id, point);
        }

        let mut edge_points = BTreeMap::<EdgeRef, Vec3>::new();
        for (edge, incident) in &edge_faces {
            if incident.len() > 2 {
                return Err(EzeeError::InvalidMesh(format!(
                    "subdivision requires manifold edges; edge {}-{} has {} faces",
                    edge.from.0,
                    edge.to.0,
                    incident.len()
                )));
            }
            let a = Vec3::from(vertices[&edge.from].position);
            let b = Vec3::from(vertices[&edge.to].position);
            let point = match incident.as_slice() {
                [] => unreachable!("edge inventory cannot be empty"),
                [_face] => (a + b) * 0.5,
                [left, right] => (a + b + face_points[left] + face_points[right]) * 0.25,
                _ => unreachable!("edge incident count checked above"),
            };
            edge_points.insert(*edge, point);
        }

        let mut new_vertex_points = BTreeMap::<ComponentId, Vec3>::new();
        for vertex in &self.vertices {
            let position = Vec3::from(vertex.position);
            let boundary = boundary_neighbors.get(&vertex.id);
            let point = if let Some(boundary) = boundary {
                if boundary.len() != 2 {
                    return Err(EzeeError::InvalidMesh(format!(
                        "subdivision boundary vertex {} needs exactly two boundary neighbors",
                        vertex.id.0
                    )));
                }
                let a = Vec3::from(vertices[boundary.iter().next().unwrap()].position);
                let b = Vec3::from(vertices[boundary.iter().next_back().unwrap()].position);
                (position * 6.0 + a + b) / 8.0
            } else {
                let incident_faces: Vec<_> = faces
                    .values()
                    .filter(|face| face.vertices.contains(&vertex.id))
                    .map(|face| face.id)
                    .collect();
                let incident_edges = neighbors.get(&vertex.id).ok_or_else(|| {
                    EzeeError::InvalidMesh(format!(
                        "subdivision vertex {} has no incident edges",
                        vertex.id.0
                    ))
                })?;
                let n = incident_edges.len();
                if n == 0 || incident_faces.len() != n {
                    return Err(EzeeError::InvalidMesh(format!(
                        "subdivision vertex {} has inconsistent valence",
                        vertex.id.0
                    )));
                }
                let face_average = incident_faces
                    .iter()
                    .map(|id| face_points[id])
                    .fold(Vec3::ZERO, |sum, value| sum + value)
                    / n as f32;
                let edge_average = incident_edges
                    .iter()
                    .map(|neighbor| (position + Vec3::from(vertices[neighbor].position)) * 0.5)
                    .fold(Vec3::ZERO, |sum, value| sum + value)
                    / n as f32;
                (face_average + edge_average * 2.0 + position * (n as f32 - 3.0)) / n as f32
            };
            if !point.is_finite() {
                return Err(EzeeError::InvalidMesh(format!(
                    "subdivision produced a non-finite vertex {}",
                    vertex.id.0
                )));
            }
            new_vertex_points.insert(vertex.id, point);
        }

        let mut result = self.clone();
        result.clear_corner_normals();
        result.vertices.clear();
        result.faces.clear();
        result.uv0.clear();
        let mut vertex_ids = BTreeMap::<ComponentId, ComponentId>::new();
        for source in &self.vertices {
            let id = result.allocate()?;
            result.vertices.push(Vertex {
                id,
                position: new_vertex_points[&source.id].to_array(),
            });
            vertex_ids.insert(source.id, id);
        }
        let mut edge_ids = BTreeMap::<EdgeRef, ComponentId>::new();
        for (edge, point) in &edge_points {
            let id = result.allocate()?;
            result.vertices.push(Vertex {
                id,
                position: point.to_array(),
            });
            edge_ids.insert(*edge, id);
        }
        let mut face_ids = BTreeMap::<ComponentId, ComponentId>::new();
        for face in &self.faces {
            let id = result.allocate()?;
            result.vertices.push(Vertex {
                id,
                position: face_points[&face.id].to_array(),
            });
            face_ids.insert(face.id, id);
        }

        for face in &self.faces {
            let n = face.vertices.len();
            let source_uv = self.uv0.get(&face.id);
            let face_uv = source_uv.map(|uv| {
                uv.iter().copied().fold([0.0; 2], |sum, value| {
                    [sum[0] + value[0] / n as f32, sum[1] + value[1] / n as f32]
                })
            });
            for i in 0..n {
                let previous = (i + n - 1) % n;
                let current = face.vertices[i];
                let next = face.vertices[(i + 1) % n];
                let previous_edge = EdgeRef::new(current, face.vertices[previous])?;
                let next_edge = EdgeRef::new(current, next)?;
                let patch_vertices = [
                    vertex_ids[&current],
                    edge_ids[&next_edge],
                    face_ids[&face.id],
                    edge_ids[&previous_edge],
                ];
                let id = result.allocate()?;
                result.faces.push(Face {
                    id,
                    vertices: patch_vertices.to_vec(),
                    material_slot: face.material_slot,
                });
                if let (Some(uv), Some(face_uv)) = (source_uv, face_uv) {
                    let midpoint =
                        |a: [f32; 2], b: [f32; 2]| [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
                    result.uv0.insert(
                        id,
                        vec![
                            uv[i],
                            midpoint(uv[i], uv[(i + 1) % n]),
                            face_uv,
                            midpoint(uv[previous], uv[i]),
                        ],
                    );
                }
            }
        }
        result.validate_renderable()?;
        Ok(result)
    }

    /// Loop-style triangle refinement keeps an all-triangle stack (for
    /// example Solidify followed by Subdivision) free of degenerate CC patch
    /// quads while retaining the same smooth/boundary intent.
    fn subdivide_triangles_once(&self) -> Result<Self> {
        let vertices: BTreeMap<_, _> = self.vertices.iter().map(|v| (v.id, v)).collect();
        let faces: BTreeMap<_, _> = self.faces.iter().map(|f| (f.id, f)).collect();
        let half_edges = self.half_edges()?;
        let mut edge_faces: BTreeMap<EdgeRef, Vec<ComponentId>> = BTreeMap::new();
        let mut neighbors: BTreeMap<ComponentId, BTreeSet<ComponentId>> = BTreeMap::new();
        let mut boundary_neighbors: BTreeMap<ComponentId, BTreeSet<ComponentId>> = BTreeMap::new();
        for half in &half_edges {
            let edge = EdgeRef::new(half.from, half.to)?;
            edge_faces.entry(edge).or_default().push(half.face);
            neighbors.entry(half.from).or_default().insert(half.to);
            neighbors.entry(half.to).or_default().insert(half.from);
            if half.twin.is_none() {
                boundary_neighbors
                    .entry(half.from)
                    .or_default()
                    .insert(half.to);
                boundary_neighbors
                    .entry(half.to)
                    .or_default()
                    .insert(half.from);
            }
        }

        let mut edge_points = BTreeMap::<EdgeRef, Vec3>::new();
        for (edge, incident) in &edge_faces {
            if incident.len() > 2 {
                return Err(EzeeError::InvalidMesh(format!(
                    "subdivision requires manifold edges; edge {}-{} has {} faces",
                    edge.from.0,
                    edge.to.0,
                    incident.len()
                )));
            }
            let a = Vec3::from(vertices[&edge.from].position);
            let b = Vec3::from(vertices[&edge.to].position);
            let point = if let [left, right] = incident.as_slice() {
                let opposite = |face_id: &ComponentId| {
                    faces[face_id]
                        .vertices
                        .iter()
                        .copied()
                        .find(|id| *id != edge.from && *id != edge.to)
                        .expect("triangle edge has an opposite vertex")
                };
                let c = Vec3::from(vertices[&opposite(left)].position);
                let d = Vec3::from(vertices[&opposite(right)].position);
                (a + b) * 0.375 + (c + d) * 0.125
            } else {
                (a + b) * 0.5
            };
            edge_points.insert(*edge, point);
        }

        let mut new_vertex_points = BTreeMap::<ComponentId, Vec3>::new();
        for vertex in &self.vertices {
            let position = Vec3::from(vertex.position);
            let boundary = boundary_neighbors.get(&vertex.id);
            let point = if let Some(boundary) = boundary {
                if boundary.len() != 2 {
                    return Err(EzeeError::InvalidMesh(format!(
                        "subdivision boundary vertex {} needs exactly two boundary neighbors",
                        vertex.id.0
                    )));
                }
                let a = Vec3::from(vertices[boundary.iter().next().unwrap()].position);
                let b = Vec3::from(vertices[boundary.iter().next_back().unwrap()].position);
                (position * 6.0 + a + b) / 8.0
            } else {
                let incident = neighbors.get(&vertex.id).ok_or_else(|| {
                    EzeeError::InvalidMesh(format!(
                        "subdivision vertex {} has no incident edges",
                        vertex.id.0
                    ))
                })?;
                let n = incident.len() as f32;
                let beta = if n == 3.0 {
                    3.0 / 16.0
                } else {
                    3.0 / (8.0 * n)
                };
                position * (1.0 - n * beta)
                    + incident
                        .iter()
                        .map(|id| Vec3::from(vertices[id].position) * beta)
                        .fold(Vec3::ZERO, |sum, value| sum + value)
            };
            new_vertex_points.insert(vertex.id, point);
        }

        let mut result = self.clone();
        result.clear_corner_normals();
        result.vertices.clear();
        result.faces.clear();
        result.uv0.clear();
        let mut vertex_ids = BTreeMap::<ComponentId, ComponentId>::new();
        for source in &self.vertices {
            let id = result.allocate()?;
            result.vertices.push(Vertex {
                id,
                position: new_vertex_points[&source.id].to_array(),
            });
            vertex_ids.insert(source.id, id);
        }
        let mut edge_ids = BTreeMap::<EdgeRef, ComponentId>::new();
        for (edge, point) in &edge_points {
            let id = result.allocate()?;
            result.vertices.push(Vertex {
                id,
                position: point.to_array(),
            });
            edge_ids.insert(*edge, id);
        }
        for face in &self.faces {
            let [a, b, c] = [face.vertices[0], face.vertices[1], face.vertices[2]];
            let ab = edge_ids[&EdgeRef::new(a, b)?];
            let bc = edge_ids[&EdgeRef::new(b, c)?];
            let ca = edge_ids[&EdgeRef::new(c, a)?];
            let patches = [
                vec![vertex_ids[&a], ab, ca],
                vec![vertex_ids[&b], bc, ab],
                vec![vertex_ids[&c], ca, bc],
                vec![ab, bc, ca],
            ];
            let source_uv = self.uv0.get(&face.id);
            let patch_uv = source_uv.map(|uv| {
                let ab_uv = [(uv[0][0] + uv[1][0]) * 0.5, (uv[0][1] + uv[1][1]) * 0.5];
                let bc_uv = [(uv[1][0] + uv[2][0]) * 0.5, (uv[1][1] + uv[2][1]) * 0.5];
                let ca_uv = [(uv[2][0] + uv[0][0]) * 0.5, (uv[2][1] + uv[0][1]) * 0.5];
                [
                    vec![uv[0], ab_uv, ca_uv],
                    vec![uv[1], bc_uv, ab_uv],
                    vec![uv[2], ca_uv, bc_uv],
                    vec![ab_uv, bc_uv, ca_uv],
                ]
            });
            for (index, patch) in patches.into_iter().enumerate() {
                let id = result.allocate()?;
                result.faces.push(Face {
                    id,
                    vertices: patch,
                    material_slot: face.material_slot,
                });
                if let Some(uvs) = &patch_uv {
                    result.uv0.insert(id, uvs[index].clone());
                }
            }
        }
        result.validate_renderable()?;
        Ok(result)
    }

    /// Mirror a render/evaluation mesh across one object-local axis.
    ///
    /// The source is retained and the reflected faces are wound in reverse so
    /// their normals continue to point outwards after the handedness-changing
    /// reflection. `bisect` clips the source to the positive half-space before
    /// reflection. `merge` reuses source vertices on the mirror plane, while
    /// `clipping` is an authoring guard: without bisect, source vertices may not
    /// cross to the negative side of the selected plane.
    pub(crate) fn mirror(
        &self,
        axis: MirrorAxis,
        merge: bool,
        clipping: bool,
        bisect: bool,
        merge_distance: f32,
    ) -> Result<Self> {
        self.validate_renderable()?;
        if !merge_distance.is_finite() || !(0.0..=1000.0).contains(&merge_distance) {
            return Err(EzeeError::InvalidArgument(
                "mirror merge_distance must be finite and in [0,1000]".into(),
            ));
        }
        let epsilon = merge_distance.max(1.0e-6);
        let mut source = if bisect {
            self.clip_positive(axis, epsilon)?
        } else {
            self.clone()
        };
        if source.faces.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "mirror bisect removed every face".into(),
            ));
        }
        if clipping
            && !bisect
            && source
                .vertices
                .iter()
                .any(|vertex| axis_value(vertex.position, axis) < -epsilon)
        {
            return Err(EzeeError::InvalidArgument(
                "mirror clipping requires source vertices on or above the mirror plane; use bisect for a full mesh".into(),
            ));
        }
        if clipping {
            for vertex in &mut source.vertices {
                if axis_value(vertex.position, axis).abs() <= epsilon {
                    set_axis_value(&mut vertex.position, axis, 0.0);
                }
            }
            source.validate_renderable()?;
        }

        let mut result = source.clone();
        result.clear_corner_normals();
        let mut mirrored = BTreeMap::<ComponentId, ComponentId>::new();
        for vertex in &source.vertices {
            let coordinate = axis_value(vertex.position, axis);
            if merge && coordinate.abs() <= epsilon {
                mirrored.insert(vertex.id, vertex.id);
                continue;
            }
            let id = result.allocate()?;
            let mut position = vertex.position;
            set_axis_value(&mut position, axis, -coordinate);
            result.vertices.push(Vertex { id, position });
            mirrored.insert(vertex.id, id);
        }

        for face in &source.faces {
            let all_on_plane = face.vertices.iter().all(|id| {
                axis_value(
                    source
                        .vertex(*id)
                        .expect("validated mirror source vertex")
                        .position,
                    axis,
                )
                .abs()
                    <= epsilon
            });
            // A face entirely on the plane is already its own mirror when
            // merging is enabled. Duplicating it would create coincident faces.
            if merge && all_on_plane {
                continue;
            }
            let id = result.allocate()?;
            let vertices: Vec<_> = face
                .vertices
                .iter()
                .rev()
                .map(|vertex| mirrored[vertex])
                .collect();
            result.faces.push(Face {
                id,
                vertices,
                material_slot: face.material_slot,
            });
            if let Some(uv) = source.uv0.get(&face.id) {
                let mut mirrored_uv = uv.clone();
                mirrored_uv.reverse();
                result.uv0.insert(id, mirrored_uv);
            }
        }
        result.remove_unused_vertices();
        result.validate_renderable()?;
        Ok(result)
    }

    fn clip_positive(&self, axis: MirrorAxis, epsilon: f32) -> Result<Self> {
        let mut candidate = self.clone();
        candidate.clear_corner_normals();
        candidate.faces.clear();
        candidate.uv0.clear();
        let mut intersections = BTreeMap::<EdgeRef, ComponentId>::new();

        for face in &self.faces {
            let uv = self.uv0.get(&face.id);
            let mut corners = Vec::<(ComponentId, [f32; 3], Option<[f32; 2]>)>::new();
            for index in 0..face.vertices.len() {
                let next = (index + 1) % face.vertices.len();
                let from = face.vertices[index];
                let to = face.vertices[next];
                let from_position = self.vertex(from)?.position;
                let to_position = self.vertex(to)?.position;
                let from_coordinate = axis_value(from_position, axis);
                let to_coordinate = axis_value(to_position, axis);
                let from_inside = from_coordinate >= -epsilon;
                let to_inside = to_coordinate >= -epsilon;
                if from_inside {
                    let mut position = from_position;
                    if from_coordinate.abs() <= epsilon {
                        set_axis_value(&mut position, axis, 0.0);
                    }
                    corners.push((
                        from,
                        position,
                        uv.and_then(|values| values.get(index).copied()),
                    ));
                }
                if from_inside != to_inside {
                    let edge = EdgeRef::new(from, to)?;
                    let id = if let Some(id) = intersections.get(&edge).copied() {
                        id
                    } else {
                        let denominator = from_coordinate - to_coordinate;
                        let t = if denominator.abs() <= f32::EPSILON {
                            0.0
                        } else {
                            (from_coordinate / denominator).clamp(0.0, 1.0)
                        };
                        let mut position = Vec3::from(from_position)
                            .lerp(Vec3::from(to_position), t)
                            .to_array();
                        set_axis_value(&mut position, axis, 0.0);
                        let id = candidate.allocate()?;
                        candidate.vertices.push(Vertex { id, position });
                        intersections.insert(edge, id);
                        id
                    };
                    let denominator = from_coordinate - to_coordinate;
                    let t = if denominator.abs() <= f32::EPSILON {
                        0.0
                    } else {
                        (from_coordinate / denominator).clamp(0.0, 1.0)
                    };
                    let corner_uv = uv.and_then(|values| {
                        let first = values.get(index).copied()?;
                        let second = values.get(next).copied()?;
                        Some((glam::Vec2::from(first).lerp(glam::Vec2::from(second), t)).to_array())
                    });
                    corners.push((id, [0.0; 3], corner_uv));
                }
            }
            corners.dedup_by(|left, right| left.0 == right.0);
            if corners.len() > 1
                && corners.first().map(|corner| corner.0) == corners.last().map(|corner| corner.0)
            {
                corners.pop();
            }
            if corners.len() < 3 {
                continue;
            }
            let points: Vec<_> = corners
                .iter()
                .map(|corner| {
                    candidate
                        .vertex(corner.0)
                        .map(|vertex| Vec3::from(vertex.position))
                })
                .collect::<Result<_>>()?;
            let origin = points[0];
            let area = (1..corners.len() - 1)
                .map(|index| {
                    (points[index] - origin)
                        .cross(points[index + 1] - origin)
                        .length()
                })
                .sum::<f32>();
            if !area.is_finite() || area <= 1.0e-7 {
                // A planar subdivision patch can be clipped exactly onto the
                // mirror plane. It has no renderable area and must not become
                // a zero-area face in the reflected result.
                continue;
            }
            let vertices: Vec<_> = corners.iter().map(|corner| corner.0).collect();
            let unchanged = vertices == face.vertices;
            let id = if unchanged {
                face.id
            } else {
                candidate.allocate()?
            };
            candidate.faces.push(Face {
                id,
                vertices,
                material_slot: face.material_slot,
            });
            if corners.iter().all(|corner| corner.2.is_some()) {
                candidate.uv0.insert(
                    id,
                    corners
                        .iter()
                        .map(|corner| corner.2.expect("checked UV corner"))
                        .collect(),
                );
            }
        }
        candidate.remove_unused_vertices();
        candidate.validate_renderable()?;
        Ok(candidate)
    }
}

fn axis_value(position: [f32; 3], axis: MirrorAxis) -> f32 {
    match axis {
        MirrorAxis::X => position[0],
        MirrorAxis::Y => position[1],
        MirrorAxis::Z => position[2],
    }
}

fn set_axis_value(position: &mut [f32; 3], axis: MirrorAxis, value: f32) {
    match axis {
        MirrorAxis::X => position[0] = value,
        MirrorAxis::Y => position[1] = value,
        MirrorAxis::Z => position[2] = value,
    }
}

#[cfg(test)]
mod validation_mode_tests {
    use super::*;
    use crate::boolean_cancellation::{set_test_cancel_after, set_test_cancel_in_stage};
    use std::sync::atomic::Ordering;

    fn reference_triangles(mesh: &Mesh, require_planarity: bool) -> Result<Vec<Triangle>> {
        if require_planarity {
            mesh.validate()?;
        } else {
            mesh.validate_renderable()?;
        }
        let mut triangles = Vec::new();
        for face in &mesh.faces {
            let p = mesh.positions(face)?;
            let normal = mesh.normal(face)?.to_array();
            let normals = mesh
                .corner_normals
                .get(&face.id)
                .cloned()
                .unwrap_or_else(|| vec![normal; face.vertices.len()]);
            for i in 1..p.len() - 1 {
                triangles.push(Triangle {
                    positions: [p[0].to_array(), p[i].to_array(), p[i + 1].to_array()],
                    normal,
                    normals: [normals[0], normals[i], normals[i + 1]],
                    face: face.id,
                    material_slot: face.material_slot,
                    uv0: mesh.uv0.get(&face.id).map(|uv| [uv[0], uv[i], uv[i + 1]]),
                });
            }
        }
        Ok(triangles)
    }

    fn assert_triangle_parity(actual: &[Triangle], expected: &[Triangle]) {
        assert_eq!(actual.len(), expected.len());
        for (actual, expected) in actual.iter().zip(expected) {
            assert_eq!(
                actual.positions.map(|point| point.map(f32::to_bits)),
                expected.positions.map(|point| point.map(f32::to_bits))
            );
            assert_eq!(
                actual.normal.map(f32::to_bits),
                expected.normal.map(f32::to_bits)
            );
            assert_eq!(
                actual.normals.map(|normal| normal.map(f32::to_bits)),
                expected.normals.map(|normal| normal.map(f32::to_bits))
            );
            assert_eq!(actual.face, expected.face);
            assert_eq!(actual.material_slot, expected.material_slot);
            assert_eq!(
                actual.uv0.map(|uv| uv.map(|point| point.map(f32::to_bits))),
                expected
                    .uv0
                    .map(|uv| uv.map(|point| point.map(f32::to_bits)))
            );
        }
    }

    fn sparse_reordered_mesh() -> Mesh {
        let mut mesh = Mesh::plane("Sparse reordered attributed grid", 4.0, 3.0, 3, 2).unwrap();
        let remap = |id: ComponentId| ComponentId(10_000_000_000 + id.0 * 137);
        mesh.vertices[0].position[2] = -0.0;
        for (index, face) in mesh.faces.iter_mut().enumerate() {
            face.material_slot = Some((index % 3) as u32);
            mesh.uv0.get_mut(&face.id).unwrap()[0][0] = -0.0;
            if index % 2 == 0 {
                mesh.corner_normals.insert(
                    face.id,
                    vec![
                        [-0.0, 0.0, 1.0],
                        [0.125, 0.0, 1.0],
                        [0.0, 0.25, 1.0],
                        [-0.125, -0.25, 1.0],
                    ],
                );
            }
        }
        for vertex in &mut mesh.vertices {
            vertex.id = remap(vertex.id);
        }
        for face in &mut mesh.faces {
            face.id = remap(face.id);
            for vertex in &mut face.vertices {
                *vertex = remap(*vertex);
            }
        }
        mesh.uv0 = mesh
            .uv0
            .into_iter()
            .map(|(id, uv)| (remap(id), uv))
            .collect();
        mesh.corner_normals = mesh
            .corner_normals
            .into_iter()
            .map(|(id, normals)| (remap(id), normals))
            .collect();
        mesh.next_component_id = remap(ComponentId(mesh.next_component_id)).0;
        mesh.vertices.rotate_left(3);
        mesh.vertices.reverse();
        mesh.faces.rotate_left(2);
        mesh.faces.reverse();
        mesh
    }

    fn assert_triangle_error_parity(mesh: &Mesh, require_planarity: bool, expected_message: &str) {
        let expected = reference_triangles(mesh, require_planarity).unwrap_err();
        let actual = if require_planarity {
            mesh.triangles()
        } else {
            mesh.triangles_renderable()
        }
        .unwrap_err();
        assert_eq!(expected.to_string(), expected_message);
        assert_eq!(actual.to_string(), expected.to_string());
        assert_eq!(actual.info(), expected.info());
    }

    #[test]
    fn indexed_triangle_extraction_preserves_reference_order_and_values() {
        let mut meshes = vec![
            Mesh::cube("cube", 2.0).unwrap(),
            Mesh::plane("grid", 4.0, 3.0, 7, 5).unwrap(),
            Mesh::cylinder("cylinder", 1.0, 2.0, 12, 3, true).unwrap(),
            sparse_reordered_mesh(),
        ];
        meshes[1].weighted_normals().unwrap();
        for mesh in &meshes {
            let expected = reference_triangles(mesh, true).unwrap();
            let actual = mesh.triangles().unwrap();
            assert_triangle_parity(&actual, &expected);
        }
        let mut warped = Mesh::plane("warped", 2.0, 2.0, 2, 2).unwrap();
        warped.vertices[4].position[2] = 0.25;
        let expected = reference_triangles(&warped, false).unwrap();
        let actual = warped.triangles_renderable().unwrap();
        assert_triangle_parity(&actual, &expected);
    }

    #[test]
    fn indexed_triangle_extraction_keeps_exact_validation_errors() {
        let source = sparse_reordered_mesh();
        let mut duplicate_vertex = source.clone();
        duplicate_vertex
            .vertices
            .push(duplicate_vertex.vertices[0].clone());
        let mut duplicate_face = source.clone();
        duplicate_face.faces.push(duplicate_face.faces[0].clone());
        let mut missing = source.clone();
        missing.faces[0].vertices[0] = ComponentId(777);
        let missing_message = format!(
            "invalid mesh: face {} references a missing vertex",
            missing.faces[0].id.0
        );
        let mut degenerate = Mesh::plane("degenerate", 2.0, 2.0, 1, 1).unwrap();
        for vertex in &mut degenerate.vertices {
            vertex.position[1] = 0.0;
        }
        let degenerate_message = format!(
            "invalid mesh: face {} has zero area",
            degenerate.faces[0].id.0
        );
        for strict in [true, false] {
            assert_triangle_error_parity(
                &duplicate_vertex,
                strict,
                "invalid mesh: duplicate or zero component ID",
            );
            assert_triangle_error_parity(
                &duplicate_face,
                strict,
                "invalid mesh: duplicate or zero component ID",
            );
            assert_triangle_error_parity(&missing, strict, &missing_message);
            assert_triangle_error_parity(&degenerate, strict, &degenerate_message);
        }
        let mut warped = Mesh::plane("nonplanar", 2.0, 2.0, 1, 1).unwrap();
        warped.vertices[0].position[2] = 0.2;
        let warped_message = format!("invalid mesh: face {} is not planar", warped.faces[0].id.0);
        assert_triangle_error_parity(&warped, true, &warped_message);
        assert_triangle_parity(
            &warped.triangles_renderable().unwrap(),
            &reference_triangles(&warped, false).unwrap(),
        );
    }

    #[test]
    fn bevel_intermediate_keeps_collinear_corners_but_still_requires_planarity_and_area() {
        let points = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [2.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ];
        let mut mesh = Mesh {
            name: "Clipped construction polygon".into(),
            vertices: points
                .into_iter()
                .enumerate()
                .map(|(index, position)| Vertex {
                    id: ComponentId(101 + index as u64 * 137),
                    position,
                })
                .rev()
                .collect(),
            faces: vec![Face {
                id: ComponentId(10001),
                vertices: (0..5).map(|index| ComponentId(101 + index * 137)).collect(),
                material_slot: None,
            }],
            uv0: BTreeMap::new(),
            uv0_seams: BTreeSet::new(),
            uv_sets: BTreeMap::new(),
            corner_normals: BTreeMap::new(),
            next_component_id: 10002,
        };
        for result in [mesh.validate(), mesh.validate_renderable()] {
            assert_eq!(
                result.unwrap_err().to_string(),
                "invalid mesh: face 10001 must be convex without collinear corners"
            );
        }
        let stats = mesh.validate_bevel_intermediate().unwrap();
        assert_eq!(stats.triangles, 3);
        assert_eq!(stats.boundary_edges, 5);

        // Warping the middle of the straight boundary also makes its local
        // turn convex; the construction mode must reject it for planarity.
        mesh.vertices
            .iter_mut()
            .find(|vertex| vertex.id == ComponentId(238))
            .unwrap()
            .position[2] = 0.2;
        assert_eq!(
            mesh.validate_bevel_intermediate().unwrap_err().to_string(),
            "invalid mesh: face 10001 is not planar"
        );
        for vertex in &mut mesh.vertices {
            vertex.position[1] = 0.0;
            vertex.position[2] = 0.0;
        }
        assert_eq!(
            mesh.validate_bevel_intermediate().unwrap_err().to_string(),
            "invalid mesh: face 10001 has zero area"
        );
    }

    fn convex_polygon_mesh(corners: usize) -> Mesh {
        let positions = (0..corners)
            .map(|index| {
                // Integer parabola points and their closing chord form a
                // convex n-gon with exact represented coordinates.
                let x = index as i32 - corners as i32 / 2;
                Vertex {
                    id: ComponentId(index as u64 + 1),
                    position: [x as f32, (x * x) as f32, 0.0],
                }
            })
            .collect::<Vec<_>>();
        Mesh {
            name: format!("convex {corners}-gon"),
            vertices: positions,
            faces: vec![Face {
                id: ComponentId(corners as u64 + 1),
                vertices: (0..corners)
                    .map(|index| ComponentId(index as u64 + 1))
                    .collect(),
                material_slot: None,
            }],
            uv0: BTreeMap::new(),
            uv0_seams: BTreeSet::new(),
            uv_sets: BTreeMap::new(),
            corner_normals: BTreeMap::new(),
            next_component_id: corners as u64 + 2,
        }
    }

    #[test]
    fn cancellable_mesh_validation_covers_halfspace_fan_and_twin_work() {
        let mut mesh = convex_polygon_mesh(192);
        mesh.corner_normals
            .insert(mesh.faces[0].id, vec![[0.0, 0.0, 1.0]; 192]);
        let before = serde_json::to_vec(&mesh).unwrap();
        let expected = mesh.validate().unwrap();
        assert_eq!(expected.vertices, 192);
        assert_eq!(expected.edges, 192);
        assert_eq!(expected.faces, 1);
        assert_eq!(expected.triangles, 190);
        assert_eq!(expected.boundary_edges, 192);
        let token = AtomicBool::new(false);
        let retry = mesh.validate_with_cancellation(Some(&token)).unwrap();
        assert_eq!(
            serde_json::to_vec(&retry).unwrap(),
            serde_json::to_vec(&expected).unwrap()
        );
        assert!(!token.load(Ordering::Acquire));
        assert_eq!(serde_json::to_vec(&mesh).unwrap(), before);

        for (stage, checkpoints) in [
            ("mesh.validate.face_index", 0),
            ("mesh.validate.vertices", 1),
            ("mesh.validate.faces", 0),
            ("mesh.validate.corner_ids", 1),
            ("mesh.validate.positions", 1),
            ("mesh.validate.normal", 1),
            ("mesh.validate.face_scale", 1),
            ("mesh.validate.face_geometry", 1),
            ("mesh.validate.face_halfspace", 1),
            ("mesh.validate.corner_normals", 2),
            ("mesh.half_edges.corners", 1),
            ("mesh.half_edges.twins", 1),
            ("mesh.validate.outgoing", 1),
            ("mesh.validate.fan", 1),
            ("mesh.validate.stats", 1),
            ("mesh.validate.publish", 0),
        ] {
            let token = AtomicBool::new(false);
            set_test_cancel_in_stage(stage, checkpoints);
            let result = mesh.validate_with_cancellation(Some(&token));
            set_test_cancel_after(None);
            let error = result.unwrap_err();
            assert!(error.to_string().contains(stage), "{stage}: {error}");
            assert!(token.load(Ordering::Acquire));
            assert_eq!(serde_json::to_vec(&mesh).unwrap(), before);
            token.store(false, Ordering::Release);
            assert_eq!(
                serde_json::to_vec(&mesh.validate_with_cancellation(Some(&token)).unwrap())
                    .unwrap(),
                serde_json::to_vec(&expected).unwrap(),
            );
            assert_eq!(serde_json::to_vec(&mesh).unwrap(), before);
        }
    }

    #[test]
    fn cancellable_half_edges_keep_links_and_abort_during_build_and_twins() {
        let mesh = Mesh::plane("half-edge cancellation grid", 4.0, 4.0, 8, 8).unwrap();
        let before = serde_json::to_vec(&mesh).unwrap();
        let links = |edges: Vec<HalfEdge>| {
            edges
                .into_iter()
                .map(|edge| {
                    (
                        edge.from,
                        edge.to,
                        edge.face,
                        edge.next,
                        edge.previous,
                        edge.twin,
                    )
                })
                .collect::<Vec<_>>()
        };
        let expected = links(mesh.half_edges().unwrap());
        assert!(expected.iter().any(|edge| edge.5.is_some()));
        for (stage, count) in [
            ("mesh.half_edges.entry", 0),
            ("mesh.half_edges.faces", 2),
            ("mesh.half_edges.corners", 2),
            ("mesh.half_edges.twins", 2),
            ("mesh.half_edges.publish", 0),
        ] {
            let token = AtomicBool::new(false);
            set_test_cancel_in_stage(stage, count);
            let result = mesh.half_edges_with_cancellation(Some(&token));
            set_test_cancel_after(None);
            let error = result.unwrap_err();
            assert!(error.to_string().contains(stage), "{stage}: {error}");
            assert!(token.load(Ordering::Acquire));
            assert_eq!(serde_json::to_vec(&mesh).unwrap(), before);
            token.store(false, Ordering::Release);
            assert_eq!(
                links(mesh.half_edges_with_cancellation(Some(&token)).unwrap()),
                expected
            );
            assert_eq!(serde_json::to_vec(&mesh).unwrap(), before);
        }
        let cube = Mesh::cube("closed twin/fan fixture", 2.0).unwrap();
        let cube_before = serde_json::to_vec(&cube).unwrap();
        let expected = links(cube.half_edges().unwrap());
        assert!(expected.iter().all(|edge| edge.5.is_some()));
        let token = AtomicBool::new(false);
        set_test_cancel_in_stage("mesh.validate.fan", 1);
        // The first checkpoint is the outer vertex. The second is its first
        // pending half-edge, independently of HashMap vertex traversal order.
        let result = cube.validate_with_cancellation(Some(&token));
        set_test_cancel_after(None);
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("mesh.validate.fan"));
        assert_eq!(serde_json::to_vec(&cube).unwrap(), cube_before);
        token.store(false, Ordering::Release);
        assert_eq!(
            serde_json::to_vec(&cube.validate_with_cancellation(Some(&token)).unwrap()).unwrap(),
            serde_json::to_vec(&cube.validate().unwrap()).unwrap(),
        );
        assert_eq!(serde_json::to_vec(&cube).unwrap(), cube_before);
    }

    fn bow_tie_vertex_mesh() -> Mesh {
        let points = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [-1.0, 0.0, 0.0],
            [0.0, -1.0, 0.0],
        ];
        Mesh {
            name: "two disconnected fans at vertex one".into(),
            vertices: points
                .into_iter()
                .enumerate()
                .map(|(index, position)| Vertex {
                    id: ComponentId(index as u64 + 1),
                    position,
                })
                .collect(),
            faces: vec![
                Face {
                    id: ComponentId(6),
                    vertices: vec![ComponentId(1), ComponentId(2), ComponentId(3)],
                    material_slot: None,
                },
                Face {
                    id: ComponentId(7),
                    vertices: vec![ComponentId(1), ComponentId(4), ComponentId(5)],
                    material_slot: None,
                },
            ],
            uv0: BTreeMap::new(),
            uv0_seams: BTreeSet::new(),
            uv_sets: BTreeMap::new(),
            corner_normals: BTreeMap::new(),
            next_component_id: 8,
        }
    }

    #[test]
    fn cancellable_mesh_validation_preserves_invalid_diagnostics_and_retry() {
        let source = convex_polygon_mesh(192);
        let mut duplicate_corner = source.clone();
        duplicate_corner.faces[0].vertices[17] = duplicate_corner.faces[0].vertices[16];
        let mut invalid_normals = source.clone();
        let mut normals = vec![[0.0, 0.0, 1.0]; 192];
        normals[140] = [0.0, 0.0, 0.0];
        invalid_normals
            .corner_normals
            .insert(source.faces[0].id, normals);
        let mut missing_normal_face = source.clone();
        missing_normal_face
            .corner_normals
            .insert(ComponentId(999), vec![[0.0, 0.0, 1.0]; 192]);
        let mut bad_normal_length = source.clone();
        bad_normal_length
            .corner_normals
            .insert(source.faces[0].id, vec![[0.0, 0.0, 1.0]; 191]);
        let mut allocator = source.clone();
        allocator.next_component_id = source.faces[0].id.0;
        let mut duplicate_edge = Mesh::cube("duplicate directed edge", 2.0).unwrap();
        let mut duplicate_face = duplicate_edge.faces[0].clone();
        duplicate_face.id = ComponentId(duplicate_edge.next_component_id);
        duplicate_edge.next_component_id += 1;
        duplicate_edge.faces.push(duplicate_face);
        let bow_tie = bow_tie_vertex_mesh();
        assert_eq!(
            bow_tie.validate().unwrap_err().to_string(),
            "invalid mesh: non-manifold vertex 1"
        );
        for invalid in [
            duplicate_corner,
            invalid_normals,
            missing_normal_face,
            bad_normal_length,
            allocator,
            duplicate_edge,
            bow_tie,
        ] {
            let before = serde_json::to_vec(&invalid).unwrap();
            let ordinary = invalid.validate().unwrap_err();
            let token = AtomicBool::new(false);
            let cooperative = invalid
                .validate_with_cancellation(Some(&token))
                .unwrap_err();
            assert_eq!(
                std::mem::discriminant(&cooperative),
                std::mem::discriminant(&ordinary)
            );
            assert_eq!(cooperative.to_string(), ordinary.to_string());
            assert!(!token.load(Ordering::Acquire));
            token.store(true, Ordering::Release);
            let cancelled = invalid
                .validate_with_cancellation(Some(&token))
                .unwrap_err();
            assert!(cancelled.to_string().contains("during mesh.validate.entry"));
            token.store(false, Ordering::Release);
            assert_eq!(
                invalid
                    .validate_with_cancellation(Some(&token))
                    .unwrap_err()
                    .to_string(),
                ordinary.to_string()
            );
            assert_eq!(serde_json::to_vec(&invalid).unwrap(), before);
        }
    }
}
