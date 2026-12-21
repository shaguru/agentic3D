use crate::{ComponentId, EdgeRef, EzeeError, Face, Mesh, NamedUvSet, Result};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::atomic::AtomicBool;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FaceUv {
    pub face_id: ComponentId,
    /// One value for every face corner, in scene.object mesh.faces vertex order.
    pub corners: Vec<[f32; 2]>,
}

type UvEdgeIncidences = BTreeMap<EdgeRef, Vec<(ComponentId, [([f32; 2], ComponentId); 2])>>;
type UvContinuity = BTreeSet<(EdgeRef, ComponentId, ComponentId)>;

const AUTHORED_SEAM_OFFSET: [f32; 2] = [0.0001, 0.0];

fn validate_named_uv_set_name(name: &str) -> Result<()> {
    if name.is_empty() || name.len() > 64 || name.trim() != name {
        return Err(EzeeError::InvalidArgument(
            "named UV set names must be 1-64 characters without surrounding whitespace".into(),
        ));
    }
    if name.eq_ignore_ascii_case("uv0") {
        return Err(EzeeError::InvalidArgument(
            "the reserved UV0 set uses mesh.uv0; choose another name".into(),
        ));
    }
    if name.chars().any(char::is_control) {
        return Err(EzeeError::InvalidArgument(
            "named UV set names cannot contain control characters".into(),
        ));
    }
    Ok(())
}

fn validate_uv_face_map(
    _mesh: &Mesh,
    label: &str,
    values: &BTreeMap<ComponentId, Vec<[f32; 2]>>,
    face_indices: &BTreeMap<ComponentId, usize>,
    token: Option<&AtomicBool>,
) -> Result<()> {
    for (id, corners) in values {
        crate::boolean_cancellation::checkpoint(token, "mesh.validate.uv")?;
        let face_index = face_indices.get(id).ok_or(EzeeError::FaceNotFound(id.0))?;
        let face = &_mesh.faces[*face_index];
        let mut invalid_corners = corners.len() != face.vertices.len();
        if !invalid_corners {
            for (index, value) in corners.iter().flatten().enumerate() {
                if index % 64 == 0 {
                    crate::boolean_cancellation::checkpoint(token, "mesh.validate.uv")?;
                }
                if !value.is_finite() || value.abs() > 1.0e6 {
                    invalid_corners = true;
                    break;
                }
            }
        }
        if invalid_corners {
            return Err(EzeeError::InvalidArgument(format!(
                "{label} face {} needs one finite UV per corner, each in [-1000000,1000000]",
                id.0
            )));
        }
    }
    Ok(())
}

fn derive_uv_seams(
    mesh: &Mesh,
    values: &BTreeMap<ComponentId, Vec<[f32; 2]>>,
) -> Result<BTreeSet<EdgeRef>> {
    let mut seams = BTreeSet::new();
    if values.is_empty() {
        return Ok(seams);
    }
    for entry in mesh.edges()? {
        if entry.faces.len() != 2 {
            continue;
        }
        let edge = entry.edge;
        let left = mesh.face(entry.faces[0])?;
        let right = mesh.face(entry.faces[1])?;
        let Some(left_uv) = values.get(&left.id) else {
            continue;
        };
        let Some(right_uv) = values.get(&right.id) else {
            continue;
        };
        if left_uv.len() != left.vertices.len() || right_uv.len() != right.vertices.len() {
            continue;
        }
        let Some(left_a) = left.vertices.iter().position(|id| *id == edge.from) else {
            continue;
        };
        let Some(left_b) = left.vertices.iter().position(|id| *id == edge.to) else {
            continue;
        };
        let Some(right_a) = right.vertices.iter().position(|id| *id == edge.from) else {
            continue;
        };
        let Some(right_b) = right.vertices.iter().position(|id| *id == edge.to) else {
            continue;
        };
        if !(uv_corner_matches(left_uv[left_a], right_uv[right_a])
            && uv_corner_matches(left_uv[left_b], right_uv[right_b]))
        {
            seams.insert(edge);
        }
    }
    Ok(seams)
}

impl Mesh {
    pub(crate) fn validate_uv0(
        &self,
        face_indices: &BTreeMap<ComponentId, usize>,
        token: Option<&AtomicBool>,
    ) -> Result<()> {
        validate_uv_face_map(self, "UV0", &self.uv0, face_indices, token)
    }

    pub(crate) fn validate_named_uv_sets(
        &self,
        face_indices: &BTreeMap<ComponentId, usize>,
        token: Option<&AtomicBool>,
    ) -> Result<()> {
        let edges = if self.uv_sets.values().any(|set| !set.seams.is_empty()) {
            Some(self.edges()?)
        } else {
            None
        };
        for (name, set) in &self.uv_sets {
            validate_named_uv_set_name(name)?;
            validate_uv_face_map(self, name, &set.faces, face_indices, token)?;
            if let Some(edges) = &edges {
                for seam in &set.seams {
                    let Some(entry) = edges.iter().find(|entry| entry.edge == *seam) else {
                        return Err(EzeeError::InvalidArgument(format!(
                            "UV set {name} seam {}-{} does not reference a mesh edge",
                            seam.from.0, seam.to.0
                        )));
                    };
                    if entry.faces.len() != 2
                        || !set.faces.contains_key(&entry.faces[0])
                        || !set.faces.contains_key(&entry.faces[1])
                    {
                        return Err(EzeeError::InvalidArgument(format!(
                            "UV set {name} seam {}-{} must be an interior edge between mapped faces",
                            seam.from.0, seam.to.0
                        )));
                    }
                }
            }
        }
        Ok(())
    }

    /// Return the names of persisted additional UV sets in deterministic
    /// lexical order. UV0 is intentionally omitted because it has a dedicated
    /// compatibility field and is available through the existing UV0 APIs.
    pub fn named_uv_set_names(&self) -> Vec<String> {
        self.uv_sets.keys().cloned().collect()
    }

    /// Read one additional UV set by its exact persisted name.
    pub fn named_uv_set(&self, name: &str) -> Option<&NamedUvSet> {
        self.uv_sets.get(name)
    }

    /// Atomically create or update a named UV set. Values are validated against
    /// the current topology and the set's seam table is rebuilt from its corner
    /// discontinuities before publication.
    pub fn set_named_uv_set(&mut self, name: &str, faces: &[FaceUv]) -> Result<()> {
        validate_named_uv_set_name(name)?;
        if faces.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "supply at least one UV face".into(),
            ));
        }
        let mut candidate = self.clone();
        let set = candidate
            .uv_sets
            .entry(name.to_owned())
            .or_insert_with(|| NamedUvSet {
                faces: BTreeMap::new(),
                seams: BTreeSet::new(),
            });
        let mut seen = BTreeSet::new();
        for face in faces {
            if !seen.insert(face.face_id) {
                return Err(EzeeError::InvalidArgument(
                    "duplicate UV face IDs are not allowed".into(),
                ));
            }
            set.faces.insert(face.face_id, face.corners.clone());
        }
        candidate.rebuild_named_uv_set_seams(name)?;
        candidate.validate()?;
        *self = candidate;
        Ok(())
    }

    /// Remove one additional UV set atomically. Removing an absent set is an
    /// error so agent callers cannot silently lose track of a typo in a name.
    pub fn clear_named_uv_set(&mut self, name: &str) -> Result<()> {
        validate_named_uv_set_name(name)?;
        let mut candidate = self.clone();
        if candidate.uv_sets.remove(name).is_none() {
            return Err(EzeeError::InvalidArgument(format!(
                "named UV set {name} does not exist"
            )));
        }
        candidate.validate()?;
        *self = candidate;
        Ok(())
    }

    /// Rebuild one named set's persisted seam table from its per-corner values.
    pub fn rebuild_named_uv_set_seams(&mut self, name: &str) -> Result<()> {
        validate_named_uv_set_name(name)?;
        let values = self
            .uv_sets
            .get(name)
            .ok_or_else(|| {
                EzeeError::InvalidArgument(format!("named UV set {name} does not exist"))
            })?
            .faces
            .clone();
        let seams = derive_uv_seams(self, &values)?;
        self.uv_sets
            .get_mut(name)
            .expect("named UV set checked above")
            .seams = seams;
        Ok(())
    }

    /// Prune face and seam references retired by topology edits. This helper
    /// is intentionally explicit so callers that perform a topology rewrite
    /// can keep named attributes without guessing how to remap newly created
    /// faces; unknown face values are discarded atomically by the caller.
    pub fn prune_named_uv_sets(&mut self) -> Result<()> {
        let face_ids: BTreeSet<_> = self.faces.iter().map(|face| face.id).collect();
        let edges = self.edges()?;
        for set in self.uv_sets.values_mut() {
            set.faces.retain(|id, _| face_ids.contains(id));
            set.seams.retain(|seam| {
                edges.iter().any(|entry| {
                    entry.edge == *seam
                        && entry.faces.len() == 2
                        && set.faces.contains_key(&entry.faces[0])
                        && set.faces.contains_key(&entry.faces[1])
                })
            });
        }
        self.uv_sets.retain(|_, set| !set.faces.is_empty());
        // Component deformation may intentionally leave editable quads
        // non-planar while remaining valid renderable polygons. This cleanup
        // only prunes UV references; defer the stricter planar-tool contract
        // to operations that actually require it.
        self.validate_renderable()?;
        Ok(())
    }

    pub fn set_uv0(&mut self, faces: &[FaceUv]) -> Result<()> {
        if faces.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "supply at least one UV face".into(),
            ));
        }
        let mut candidate = self.clone();
        let mut seen = BTreeSet::new();
        for face in faces {
            if !seen.insert(face.face_id) {
                return Err(EzeeError::InvalidArgument("duplicate UV face IDs".into()));
            }
            candidate.uv0.insert(face.face_id, face.corners.clone());
        }
        candidate.rebuild_uv0_seams()?;
        candidate.validate()?;
        *self = candidate;
        Ok(())
    }

    /// Rebuild the persisted UV0 seam table from independent per-corner UVs.
    ///
    /// A seam is an interior source edge whose endpoint UVs do not match on
    /// both incident faces. Boundary edges are not stored because they are
    /// already chart boundaries. This remains deterministic and bounded by
    /// the derived edge inventory, and gives older schema-22 files a stable
    /// seam table the first time they are opened or edited.
    pub fn rebuild_uv0_seams(&mut self) -> Result<()> {
        let mut seams = BTreeSet::new();
        if self.uv0.is_empty() {
            self.uv0_seams.clear();
            return Ok(());
        }
        for entry in self.edges()? {
            if entry.faces.len() != 2 {
                continue;
            }
            let edge = entry.edge;
            let left = self.face(entry.faces[0])?;
            let right = self.face(entry.faces[1])?;
            let Some(left_uv) = self.uv0.get(&left.id) else {
                continue;
            };
            let Some(right_uv) = self.uv0.get(&right.id) else {
                continue;
            };
            // A malformed candidate is rejected by `validate` after this
            // derivation. Skip short corner arrays here so validation returns
            // its structured error instead of indexing past the input.
            if left_uv.len() != left.vertices.len() || right_uv.len() != right.vertices.len() {
                continue;
            }
            let Some(left_a) = left.vertices.iter().position(|id| *id == edge.from) else {
                continue;
            };
            let Some(left_b) = left.vertices.iter().position(|id| *id == edge.to) else {
                continue;
            };
            let Some(right_a) = right.vertices.iter().position(|id| *id == edge.from) else {
                continue;
            };
            let Some(right_b) = right.vertices.iter().position(|id| *id == edge.to) else {
                continue;
            };
            if !(uv_corner_matches(left_uv[left_a], right_uv[right_a])
                && uv_corner_matches(left_uv[left_b], right_uv[right_b]))
            {
                seams.insert(edge);
            }
        }
        self.uv0_seams = seams;
        Ok(())
    }

    /// Return the persisted, canonical UV0 seam table in stable edge order.
    pub fn uv0_seam_edges(&self) -> Vec<EdgeRef> {
        self.uv0_seams.iter().copied().collect()
    }

    /// Retain only seam references that still describe a mapped interior edge
    /// after a topology edit. New discontinuities are discovered by the next
    /// UV edit; this pass prevents retired component IDs from leaking into a
    /// saved scene or an agent inspection response.
    pub fn prune_uv0_seams(&mut self) -> Result<()> {
        if self.uv0_seams.is_empty() {
            return Ok(());
        }
        let mapped_faces: BTreeSet<_> = self.uv0.keys().copied().collect();
        let valid: BTreeSet<_> = self
            .edges()?
            .into_iter()
            .filter(|entry| {
                entry.faces.len() == 2
                    && mapped_faces.contains(&entry.faces[0])
                    && mapped_faces.contains(&entry.faces[1])
            })
            .map(|entry| entry.edge)
            .collect();
        self.uv0_seams.retain(|edge| valid.contains(edge));
        Ok(())
    }

    /// Object-local dominant-axis projection. UV origin is bottom-left, with
    /// one tile per meter at scale 1. Islands overlap; this is not atlas packing.
    pub fn project_uv0_box(&mut self, tiles_per_meter: f32) -> Result<()> {
        self.validate()?;
        if !tiles_per_meter.is_finite() || !(1.0e-6..=1000.0).contains(&tiles_per_meter) {
            return Err(EzeeError::InvalidArgument(
                "tiles_per_meter must be in [0.000001,1000]".into(),
            ));
        }
        let mut candidate = self.clone();
        for face in &self.faces {
            candidate
                .uv0
                .insert(face.id, self.box_uvs(face, tiles_per_meter)?);
        }
        candidate.rebuild_uv0_seams()?;
        candidate.validate()?;
        *self = candidate;
        Ok(())
    }

    /// Compute a bounded planar projection for explicit, already-mapped UV0
    /// faces. The returned corner values are suitable for `mesh.uv_set` and
    /// leave every unselected face untouched when applied through that
    /// command. This is intentionally a projection primitive rather than a
    /// topology-aware unwrap: it does not infer seams or stitch islands.
    pub fn planar_unwrap_uv0(&self, face_ids: &[ComponentId]) -> Result<Vec<FaceUv>> {
        self.validate_renderable()?;
        if face_ids.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "planar UV unwrap needs at least one selected mapped face".into(),
            ));
        }
        let mut seen = BTreeSet::new();
        let mut result = Vec::with_capacity(face_ids.len());
        for id in face_ids {
            if !seen.insert(*id) {
                return Err(EzeeError::InvalidArgument(
                    "duplicate UV face IDs are not allowed".into(),
                ));
            }
            let face = self.face(*id)?;
            if !self.uv0.contains_key(id) {
                return Err(EzeeError::InvalidArgument(format!(
                    "UV0 face {} is unmapped",
                    id.0
                )));
            }
            let corners = self.box_uvs(face, 1.0)?;
            if corners
                .iter()
                .flatten()
                .any(|value| !value.is_finite() || value.abs() > 1.0e6)
            {
                return Err(EzeeError::InvalidArgument(format!(
                    "planar UV output on face {} exceeds [-1000000,1000000]",
                    id.0
                )));
            }
            result.push(FaceUv {
                face_id: *id,
                corners,
            });
        }
        Ok(result)
    }

    /// Stage a deterministic seam cut on explicit interior source edges.
    ///
    /// UV0 has independent per-face corners, so a seam can be authored without
    /// changing topology by nudging both endpoint corners on the higher-ID
    /// incident face by a bounded, fixed offset. Existing mismatches are left
    /// unchanged, making the operation idempotent. The returned `FaceUv`
    /// values are intended for an atomic `mesh.uv_set` command; this helper
    /// never mutates the source mesh.
    pub fn author_uv0_seams(&self, edges: &[EdgeRef]) -> Result<Vec<FaceUv>> {
        self.validate_renderable()?;
        if edges.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "UV seam authoring needs at least one selected interior edge".into(),
            ));
        }
        let mut selected = BTreeSet::new();
        for edge in edges {
            let canonical = EdgeRef::new(edge.from, edge.to)?;
            if !selected.insert(canonical) {
                return Err(EzeeError::InvalidArgument(
                    "duplicate UV seam edge references are not allowed".into(),
                ));
            }
        }

        let inventory = self
            .edges()?
            .into_iter()
            .map(|entry| (entry.edge, entry.faces))
            .collect::<BTreeMap<_, _>>();
        let mut candidates = BTreeMap::<ComponentId, Vec<[f32; 2]>>::new();
        for edge in selected {
            let faces = inventory.get(&edge).ok_or(EzeeError::EdgeNotFound {
                from: edge.from.0,
                to: edge.to.0,
            })?;
            if faces.len() != 2 {
                return Err(EzeeError::InvalidArgument(format!(
                    "UV seams require an interior edge; edge {}-{} has {} incident faces",
                    edge.from.0,
                    edge.to.0,
                    faces.len()
                )));
            }
            let left = faces[0];
            let right = faces[1];
            let left_face = self.face(left)?;
            let right_face = self.face(right)?;
            let left_uv = self.uv0.get(&left).ok_or_else(|| {
                EzeeError::InvalidArgument(format!("UV0 face {} is unmapped", left.0))
            })?;
            let right_uv = self.uv0.get(&right).ok_or_else(|| {
                EzeeError::InvalidArgument(format!("UV0 face {} is unmapped", right.0))
            })?;
            let left_a = left_face
                .vertices
                .iter()
                .position(|id| *id == edge.from)
                .ok_or(EzeeError::EdgeNotFound {
                    from: edge.from.0,
                    to: edge.to.0,
                })?;
            let left_b = left_face
                .vertices
                .iter()
                .position(|id| *id == edge.to)
                .ok_or(EzeeError::EdgeNotFound {
                    from: edge.from.0,
                    to: edge.to.0,
                })?;
            let right_a = right_face
                .vertices
                .iter()
                .position(|id| *id == edge.from)
                .ok_or(EzeeError::EdgeNotFound {
                    from: edge.from.0,
                    to: edge.to.0,
                })?;
            let right_b = right_face
                .vertices
                .iter()
                .position(|id| *id == edge.to)
                .ok_or(EzeeError::EdgeNotFound {
                    from: edge.from.0,
                    to: edge.to.0,
                })?;
            if uv_corner_matches(left_uv[left_a], right_uv[right_a])
                && uv_corner_matches(left_uv[left_b], right_uv[right_b])
            {
                let target = candidates.entry(right).or_insert_with(|| right_uv.clone());
                for index in [right_a, right_b] {
                    target[index][0] += AUTHORED_SEAM_OFFSET[0];
                    target[index][1] += AUTHORED_SEAM_OFFSET[1];
                    if target[index]
                        .iter()
                        .any(|value| !value.is_finite() || value.abs() > 1.0e6)
                    {
                        return Err(EzeeError::InvalidArgument(format!(
                            "authored UV seam on face {} exceeds [-1000000,1000000]",
                            right.0
                        )));
                    }
                }
            }
        }
        if candidates.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "all selected UV edges are already seams".into(),
            ));
        }
        Ok(candidates
            .into_iter()
            .map(|(face_id, corners)| FaceUv { face_id, corners })
            .collect())
    }

    /// Stage clearing of seams previously authored by [`Self::author_uv0_seams`].
    /// Only the exact fixed offset is reversible; arbitrary UV mismatches are
    /// rejected so a user-authored chart cannot be overwritten accidentally.
    /// The returned payload is suitable for an atomic `mesh.uv_set` command.
    pub fn clear_uv0_seams(&self, edges: &[EdgeRef]) -> Result<Vec<FaceUv>> {
        self.validate_renderable()?;
        if edges.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "UV seam clearing needs at least one selected interior edge".into(),
            ));
        }
        let mut selected = BTreeSet::new();
        for edge in edges {
            let canonical = EdgeRef::new(edge.from, edge.to)?;
            if !selected.insert(canonical) {
                return Err(EzeeError::InvalidArgument(
                    "duplicate UV seam edge references are not allowed".into(),
                ));
            }
        }
        let inventory = self
            .edges()?
            .into_iter()
            .map(|entry| (entry.edge, entry.faces))
            .collect::<BTreeMap<_, _>>();
        let mut candidates = BTreeMap::<ComponentId, Vec<[f32; 2]>>::new();
        for edge in selected {
            let faces = inventory.get(&edge).ok_or(EzeeError::EdgeNotFound {
                from: edge.from.0,
                to: edge.to.0,
            })?;
            if faces.len() != 2 {
                return Err(EzeeError::InvalidArgument(format!(
                    "UV seams require an interior edge; edge {}-{} has {} incident faces",
                    edge.from.0,
                    edge.to.0,
                    faces.len()
                )));
            }
            let left = faces[0];
            let right = faces[1];
            let left_face = self.face(left)?;
            let right_face = self.face(right)?;
            let left_uv = self.uv0.get(&left).ok_or_else(|| {
                EzeeError::InvalidArgument(format!("UV0 face {} is unmapped", left.0))
            })?;
            let right_uv = self.uv0.get(&right).ok_or_else(|| {
                EzeeError::InvalidArgument(format!("UV0 face {} is unmapped", right.0))
            })?;
            let left_a = left_face
                .vertices
                .iter()
                .position(|id| *id == edge.from)
                .ok_or(EzeeError::EdgeNotFound {
                    from: edge.from.0,
                    to: edge.to.0,
                })?;
            let left_b = left_face
                .vertices
                .iter()
                .position(|id| *id == edge.to)
                .ok_or(EzeeError::EdgeNotFound {
                    from: edge.from.0,
                    to: edge.to.0,
                })?;
            let right_a = right_face
                .vertices
                .iter()
                .position(|id| *id == edge.from)
                .ok_or(EzeeError::EdgeNotFound {
                    from: edge.from.0,
                    to: edge.to.0,
                })?;
            let right_b = right_face
                .vertices
                .iter()
                .position(|id| *id == edge.to)
                .ok_or(EzeeError::EdgeNotFound {
                    from: edge.from.0,
                    to: edge.to.0,
                })?;
            let target = candidates.entry(right).or_insert_with(|| right_uv.clone());
            for (left_index, right_index) in [(left_a, right_a), (left_b, right_b)] {
                let difference = [
                    right_uv[right_index][0] - left_uv[left_index][0],
                    right_uv[right_index][1] - left_uv[left_index][1],
                ];
                if (difference[0] - AUTHORED_SEAM_OFFSET[0]).abs() > 1.0e-6
                    || (difference[1] - AUTHORED_SEAM_OFFSET[1]).abs() > 1.0e-6
                {
                    return Err(EzeeError::InvalidArgument(format!(
                        "edge {}-{} is not a seam authored by EZEE's bounded UV contract",
                        edge.from.0, edge.to.0
                    )));
                }
                target[right_index][0] -= AUTHORED_SEAM_OFFSET[0];
                target[right_index][1] -= AUTHORED_SEAM_OFFSET[1];
            }
        }
        Ok(candidates
            .into_iter()
            .map(|(face_id, corners)| FaceUv { face_id, corners })
            .collect())
    }

    /// Apply [`Self::clear_uv0_seams`] atomically to this mesh. Persisted
    /// scenes should prefer the returned `FaceUv` payload through
    /// `mesh.uv_set` so the change remains one undoable command.
    pub fn clear_uv0_seams_in_place(&mut self, edges: &[EdgeRef]) -> Result<()> {
        let updates = self.clear_uv0_seams(edges)?;
        self.set_uv0(&updates)
    }

    /// Compute a deterministic, bounded unwrap for selected mapped UV0 faces.
    ///
    /// Faces are grouped into connected charts through source edges whose two
    /// endpoint UVs currently match; authored UV seams therefore remain chart
    /// boundaries. Each chart uses one dominant object-local projection so
    /// shared source vertices receive identical UVs. Charts are ordered by
    /// their lowest face ID and receive a stable two-tile U offset, keeping
    /// independent charts visibly separate without requiring a packing pass.
    /// Empty `face_ids` addresses every mapped face. This helper is non-mutating
    /// and returns an explicit `FaceUv` payload for `mesh.uv_set`.
    pub fn unwrap_uv0_islands(&self, face_ids: &[ComponentId]) -> Result<Vec<FaceUv>> {
        self.validate_renderable()?;
        let selected = if face_ids.is_empty() {
            self.uv0.keys().copied().collect::<Vec<_>>()
        } else {
            let mut selected = face_ids.to_vec();
            selected.sort_unstable();
            selected.dedup();
            if selected.len() != face_ids.len() {
                return Err(EzeeError::InvalidArgument(
                    "duplicate UV face IDs are not allowed".into(),
                ));
            }
            for id in &selected {
                self.face(*id)?;
                if !self.uv0.contains_key(id) {
                    return Err(EzeeError::InvalidArgument(format!(
                        "UV0 face {} is unmapped",
                        id.0
                    )));
                }
            }
            selected
        };
        if selected.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "mesh has no mapped UV0 faces to unwrap".into(),
            ));
        }
        let selected_set = selected.iter().copied().collect::<BTreeSet<_>>();
        let mut edge_faces = UvEdgeIncidences::new();
        for id in &selected {
            let face = self.face(*id)?;
            let uv = self.uv0.get(id).expect("validated mapped face");
            for index in 0..face.vertices.len() {
                let next = (index + 1) % face.vertices.len();
                let edge = EdgeRef::new(face.vertices[index], face.vertices[next])?;
                edge_faces.entry(edge).or_default().push((
                    *id,
                    [
                        (uv[index], face.vertices[index]),
                        (uv[next], face.vertices[next]),
                    ],
                ));
            }
        }
        let mut neighbors: BTreeMap<ComponentId, BTreeSet<ComponentId>> = BTreeMap::new();
        for incidents in edge_faces.values() {
            for (left_index, (left_face, left_corners)) in incidents.iter().enumerate() {
                for (right_face, right_corners) in incidents.iter().skip(left_index + 1) {
                    if left_face == right_face {
                        continue;
                    }
                    let matching = left_corners.iter().all(|(left_uv, left_vertex)| {
                        right_corners.iter().any(|(right_uv, right_vertex)| {
                            left_vertex == right_vertex && uv_corner_matches(*left_uv, *right_uv)
                        })
                    });
                    if matching {
                        neighbors.entry(*left_face).or_default().insert(*right_face);
                        neighbors.entry(*right_face).or_default().insert(*left_face);
                    }
                }
            }
        }

        let mut islands = Vec::<Vec<ComponentId>>::new();
        let mut visited = BTreeSet::new();
        for seed in &selected {
            if !visited.insert(*seed) {
                continue;
            }
            let mut island = vec![*seed];
            let mut pending = VecDeque::from([*seed]);
            while let Some(face_id) = pending.pop_front() {
                for neighbor in neighbors.get(&face_id).into_iter().flatten() {
                    if selected_set.contains(neighbor) && visited.insert(*neighbor) {
                        island.push(*neighbor);
                        pending.push_back(*neighbor);
                    }
                }
            }
            island.sort_unstable();
            islands.push(island);
        }

        let mut result = Vec::with_capacity(selected.len());
        for (island_index, island) in islands.into_iter().enumerate() {
            let mut normal = Vec3::ZERO;
            for face_id in &island {
                normal += self.normal(self.face(*face_id)?)?;
            }
            if normal.length_squared() <= f32::EPSILON {
                normal = self.normal(self.face(island[0])?)?;
            }
            let (u_axis, v_axis) = projection_axes(normal);
            let chart_offset = island_index as f32 * 2.0;
            for face_id in island {
                let face = self.face(face_id)?;
                let corners = self
                    .positions(face)?
                    .into_iter()
                    .map(|position| [position.dot(u_axis) + chart_offset, position.dot(v_axis)])
                    .collect::<Vec<_>>();
                if corners
                    .iter()
                    .flatten()
                    .any(|value| !value.is_finite() || value.abs() > 1.0e6)
                {
                    return Err(EzeeError::InvalidArgument(format!(
                        "UV unwrap output on face {} exceeds [-1000000,1000000]",
                        face_id.0
                    )));
                }
                result.push(FaceUv { face_id, corners });
            }
        }
        Ok(result)
    }

    /// Transform selected UV0 face corners, preserving independent seam values.
    /// Empty face IDs address every mapped face; explicit IDs must all be mapped.
    /// Scale around the pivot, rotate counterclockwise, then translate.
    pub fn transform_uv0(
        &mut self,
        face_ids: &[ComponentId],
        translation: [f32; 2],
        rotation_degrees: f32,
        scale: [f32; 2],
        pivot: [f32; 2],
    ) -> Result<()> {
        self.validate_renderable()?;
        for (name, values) in [("translation", translation), ("pivot", pivot)] {
            if values.iter().any(|v| !v.is_finite() || v.abs() > 1.0e6) {
                return Err(EzeeError::InvalidArgument(format!(
                    "UV {name} components must be finite and in [-1000000,1000000]"
                )));
            }
        }
        if !rotation_degrees.is_finite() || !(-36000.0..=36000.0).contains(&rotation_degrees) {
            return Err(EzeeError::InvalidArgument(
                "UV rotation_degrees must be finite and in [-36000,36000]".into(),
            ));
        }
        if scale
            .iter()
            .any(|v| !v.is_finite() || !(1.0e-6..=1.0e4).contains(&v.abs()))
        {
            return Err(EzeeError::InvalidArgument(
                "UV scale component magnitudes must be in [0.000001,10000]; negative scales are allowed"
                    .into(),
            ));
        }
        if self.uv0.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "mesh has no mapped UV0 faces; project or set UV0 before transforming".into(),
            ));
        }
        let selected = if face_ids.is_empty() {
            self.uv0.keys().copied().collect::<BTreeSet<_>>()
        } else {
            let mut selected = BTreeSet::new();
            for id in face_ids {
                if !selected.insert(*id) {
                    return Err(EzeeError::InvalidArgument("duplicate UV face IDs".into()));
                }
                self.face(*id)?;
                if !self.uv0.contains_key(id) {
                    return Err(EzeeError::InvalidArgument(format!(
                        "UV0 face {} is unmapped",
                        id.0
                    )));
                }
            }
            selected
        };

        // Double precision avoids cancellation around distant pivots. Exact
        // quarter turns also avoid spurious output-bound errors at UV limits.
        let degrees = f64::from(rotation_degrees).rem_euclid(360.0);
        let (sin, cos) = match degrees {
            0.0 => (0.0, 1.0),
            90.0 => (1.0, 0.0),
            180.0 => (0.0, -1.0),
            270.0 => (-1.0, 0.0),
            _ => degrees.to_radians().sin_cos(),
        };
        let mut candidate = self.clone();
        for id in selected {
            for uv in candidate.uv0.get_mut(&id).expect("validated UV face") {
                let u = (f64::from(uv[0]) - f64::from(pivot[0])) * f64::from(scale[0]);
                let v = (f64::from(uv[1]) - f64::from(pivot[1])) * f64::from(scale[1]);
                let output = [
                    f64::from(pivot[0]) + cos * u - sin * v + f64::from(translation[0]),
                    f64::from(pivot[1]) + sin * u + cos * v + f64::from(translation[1]),
                ];
                if output.iter().any(|v| !v.is_finite() || v.abs() > 1.0e6) {
                    return Err(EzeeError::InvalidArgument(format!(
                        "UV transform output on face {} exceeds [-1000000,1000000]",
                        id.0
                    )));
                }
                *uv = [output[0] as f32, output[1] as f32];
            }
        }
        candidate.rebuild_uv0_seams()?;
        candidate.validate_renderable()?;
        *self = candidate;
        Ok(())
    }

    /// Transform selected faces in one additional named UV set.
    /// Empty face IDs address every mapped face in the named set.
    pub fn transform_named_uv(
        &mut self,
        name: &str,
        face_ids: &[ComponentId],
        translation: [f32; 2],
        rotation_degrees: f32,
        scale: [f32; 2],
        pivot: [f32; 2],
    ) -> Result<()> {
        self.validate_renderable()?;
        validate_named_uv_set_name(name)?;
        for (label, values) in [("translation", translation), ("pivot", pivot)] {
            if values
                .iter()
                .any(|value| !value.is_finite() || value.abs() > 1.0e6)
            {
                return Err(EzeeError::InvalidArgument(format!(
                    "UV {label} components must be finite and in [-1000000,1000000]"
                )));
            }
        }
        if !rotation_degrees.is_finite() || !(-36000.0..=36000.0).contains(&rotation_degrees) {
            return Err(EzeeError::InvalidArgument(
                "UV rotation_degrees must be finite and in [-36000,36000]".into(),
            ));
        }
        if scale
            .iter()
            .any(|value| !value.is_finite() || !(1.0e-6..=1.0e4).contains(&value.abs()))
        {
            return Err(EzeeError::InvalidArgument(
                "UV scale component magnitudes must be in [0.000001,10000]; negative scales are allowed".into(),
            ));
        }
        let source_faces = self
            .uv_sets
            .get(name)
            .ok_or_else(|| {
                EzeeError::InvalidArgument(format!("named UV set {name} does not exist"))
            })?
            .faces
            .clone();
        if source_faces.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "named UV set has no mapped faces".into(),
            ));
        }
        let selected = if face_ids.is_empty() {
            source_faces.keys().copied().collect::<BTreeSet<_>>()
        } else {
            let mut selected = BTreeSet::new();
            for id in face_ids {
                if !selected.insert(*id) {
                    return Err(EzeeError::InvalidArgument("duplicate UV face IDs".into()));
                }
                self.face(*id)?;
                if !source_faces.contains_key(id) {
                    return Err(EzeeError::InvalidArgument(format!(
                        "named UV set {name} face {} is unmapped",
                        id.0
                    )));
                }
            }
            selected
        };
        let degrees = f64::from(rotation_degrees).rem_euclid(360.0);
        let (sin, cos) = match degrees {
            0.0 => (0.0, 1.0),
            90.0 => (1.0, 0.0),
            180.0 => (0.0, -1.0),
            270.0 => (-1.0, 0.0),
            _ => degrees.to_radians().sin_cos(),
        };
        let mut candidate = self.clone();
        let set = candidate
            .uv_sets
            .get_mut(name)
            .expect("validated named UV set");
        for id in selected {
            for uv in set.faces.get_mut(&id).expect("validated named UV face") {
                let u = (f64::from(uv[0]) - f64::from(pivot[0])) * f64::from(scale[0]);
                let v = (f64::from(uv[1]) - f64::from(pivot[1])) * f64::from(scale[1]);
                let output = [
                    f64::from(pivot[0]) + cos * u - sin * v + f64::from(translation[0]),
                    f64::from(pivot[1]) + sin * u + cos * v + f64::from(translation[1]),
                ];
                if output
                    .iter()
                    .any(|value| !value.is_finite() || value.abs() > 1.0e6)
                {
                    return Err(EzeeError::InvalidArgument(format!(
                        "UV transform output on face {} exceeds [-1000000,1000000]",
                        id.0
                    )));
                }
                *uv = [output[0] as f32, output[1] as f32];
            }
        }
        candidate.rebuild_named_uv_set_seams(name)?;
        candidate.validate_renderable()?;
        *self = candidate;
        Ok(())
    }
    /// Pack selected UV0 faces into a deterministic unit-square grid.
    ///
    /// Each face keeps its UV aspect ratio and independent corner seams. Faces
    /// are ordered by stable source face ID, then placed row-major in a square
    /// grid. `padding` is the fraction of each cell reserved on every side.
    /// An empty face list packs every mapped face; unmapped faces and
    /// unselected mapped faces are left untouched. This is deliberately a
    /// layout primitive rather than an unwrap: it never changes topology or
    /// infers seams.
    pub fn pack_uv0_grid(&mut self, face_ids: &[ComponentId], padding: f32) -> Result<()> {
        self.validate_renderable()?;
        if !padding.is_finite() || !(0.0..0.5).contains(&padding) {
            return Err(EzeeError::InvalidArgument(
                "UV pack padding must be finite and in [0,0.5)".into(),
            ));
        }
        let selected = if face_ids.is_empty() {
            self.uv0.keys().copied().collect::<Vec<_>>()
        } else {
            let mut selected = face_ids.to_vec();
            selected.sort_unstable();
            selected.dedup();
            if selected.len() != face_ids.len() {
                return Err(EzeeError::InvalidArgument(
                    "duplicate UV face IDs are not allowed".into(),
                ));
            }
            for id in &selected {
                self.face(*id)?;
                if !self.uv0.contains_key(id) {
                    return Err(EzeeError::InvalidArgument(format!(
                        "UV0 face {} is unmapped",
                        id.0
                    )));
                }
            }
            selected
        };
        if selected.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "mesh has no mapped UV0 faces to pack".into(),
            ));
        }

        let columns = (selected.len() as f32).sqrt().ceil() as usize;
        let rows = selected.len().div_ceil(columns);
        let cell_width = 1.0 / columns as f32;
        let cell_height = 1.0 / rows as f32;
        let usable_width = cell_width * (1.0 - 2.0 * padding);
        let usable_height = cell_height * (1.0 - 2.0 * padding);
        let mut candidate = self.clone();
        for (index, id) in selected.into_iter().enumerate() {
            let corners = self.uv0.get(&id).expect("validated mapped face");
            let mut min = [f32::INFINITY; 2];
            let mut max = [f32::NEG_INFINITY; 2];
            for uv in corners {
                for axis in 0..2 {
                    min[axis] = min[axis].min(uv[axis]);
                    max[axis] = max[axis].max(uv[axis]);
                }
            }
            let width = max[0] - min[0];
            let height = max[1] - min[1];
            if !width.is_finite()
                || !height.is_finite()
                || width <= f32::EPSILON
                || height <= f32::EPSILON
            {
                return Err(EzeeError::InvalidArgument(format!(
                    "UV0 face {} has a degenerate layout and cannot be packed",
                    id.0
                )));
            }
            let scale = (usable_width / width).min(usable_height / height);
            let column = index % columns;
            let row = index / columns;
            let center = [
                (column as f32 + 0.5) * cell_width,
                1.0 - (row as f32 + 0.5) * cell_height,
            ];
            let source_center = [(min[0] + max[0]) * 0.5, (min[1] + max[1]) * 0.5];
            for uv in candidate.uv0.get_mut(&id).expect("validated mapped face") {
                let output = [
                    center[0] + (uv[0] - source_center[0]) * scale,
                    center[1] + (uv[1] - source_center[1]) * scale,
                ];
                if output
                    .iter()
                    .any(|value| !value.is_finite() || !(0.0..=1.0).contains(value))
                {
                    return Err(EzeeError::InvalidArgument(format!(
                        "UV pack output on face {} is outside [0,1]",
                        id.0
                    )));
                }
                *uv = output;
            }
        }
        candidate.rebuild_uv0_seams()?;
        candidate.validate_renderable()?;
        *self = candidate;
        Ok(())
    }

    /// Pack complete UV islands as units without rotating or welding corners.
    ///
    /// Connectivity uses source edges with both endpoint UVs matching within
    /// 1e-6, as in native island selection. Explicit scopes must include every
    /// mapped face of each touched island. Empty scopes address all mapped faces.
    /// Stable island order is by minimum face ID. A top-left row-major grid has
    /// ceil(sqrt(n)) columns and ceil(n/columns) rows. Each island receives one
    /// positive uniform scale and translation, centered in its cell, preserving
    /// its internal aspect ratio; scales can differ between islands. Padding is
    /// the fraction of each cell side reserved on both ends, in [0, 0.5).
    ///
    /// f64 arithmetic handles the full valid UV range. If f32 output collapses
    /// distinct coordinates or changes inferred island connectivity, reject the
    /// candidate instead of silently welding, splitting, or clamping it.
    pub fn pack_uv0_islands(&mut self, face_ids: &[ComponentId], padding: f32) -> Result<()> {
        self.validate_renderable()?;
        if !padding.is_finite() || !(0.0..0.5).contains(&padding) {
            return Err(EzeeError::InvalidArgument(
                "UV island pack padding must be finite and in [0,0.5)".into(),
            ));
        }
        let (source_islands, source_continuity) = uv0_island_topology(self)?;
        if source_islands.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "mesh has no mapped UV0 islands to pack".into(),
            ));
        }
        let mut selected = BTreeSet::new();
        for id in face_ids {
            if !selected.insert(*id) {
                return Err(EzeeError::InvalidArgument(
                    "duplicate UV face IDs are not allowed".into(),
                ));
            }
            self.face(*id)?;
            if !self.uv0.contains_key(id) {
                return Err(EzeeError::InvalidArgument(format!(
                    "UV0 face {} is unmapped",
                    id.0
                )));
            }
        }
        let mut islands = Vec::new();
        for island in &source_islands {
            let count = island.iter().filter(|id| selected.contains(id)).count();
            if !selected.is_empty() && count == 0 {
                continue;
            }
            if !selected.is_empty() && count != island.len() {
                return Err(EzeeError::InvalidArgument(format!("UV island containing face {} is only partly selected; select the complete island", island[0].0)));
            }
            islands.push(island);
        }
        let columns = (islands.len() as f64).sqrt().ceil() as usize;
        let rows = islands.len().div_ceil(columns);
        let cell = [1.0 / columns as f64, 1.0 / rows as f64];
        let usable = [
            cell[0] * (1.0 - 2.0 * f64::from(padding)),
            cell[1] * (1.0 - 2.0 * f64::from(padding)),
        ];
        let mut candidate = self.clone();
        for (index, island) in islands.into_iter().enumerate() {
            let mut min = [f64::INFINITY; 2];
            let mut max = [f64::NEG_INFINITY; 2];
            for id in island {
                for uv in &self.uv0[id] {
                    for axis in 0..2 {
                        min[axis] = min[axis].min(f64::from(uv[axis]));
                        max[axis] = max[axis].max(f64::from(uv[axis]));
                    }
                }
            }
            let span = [max[0] - min[0], max[1] - min[1]];
            if span.iter().any(|value| !value.is_finite() || *value <= 0.0) {
                return Err(EzeeError::InvalidArgument(format!(
                    "UV island containing face {} has zero width or height and cannot be packed",
                    island[0].0
                )));
            }
            let scale = (usable[0] / span[0]).min(usable[1] / span[1]);
            let origin = [min[0] + span[0] * 0.5, min[1] + span[1] * 0.5];
            let center = [
                ((index % columns) as f64 + 0.5) * cell[0],
                1.0 - ((index / columns) as f64 + 0.5) * cell[1],
            ];
            let mut coordinates: [Vec<(f32, f32)>; 2] = [Vec::new(), Vec::new()];
            for id in island {
                let corners = candidate.uv0.get_mut(id).expect("validated mapped island");
                for uv in corners {
                    for axis in 0..2 {
                        let source = uv[axis];
                        let value =
                            (center[axis] + (f64::from(source) - origin[axis]) * scale) as f32;
                        if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                            return Err(EzeeError::InvalidArgument(
                                "UV island pack output is outside [0,1]".into(),
                            ));
                        }
                        coordinates[axis].push((source, value));
                        uv[axis] = value;
                    }
                }
            }
            for values in &mut coordinates {
                values.sort_by(|left, right| left.0.total_cmp(&right.0));
                values.dedup_by(|left, right| left.0 == right.0);
                if values.windows(2).any(|pair| pair[0].1 >= pair[1].1) {
                    return Err(EzeeError::InvalidArgument("UV island packing would collapse distinct corner coordinates at f32 precision; reduce the UV range or padding".into()));
                }
            }
        }
        candidate.rebuild_uv0_seams()?;
        candidate.validate_renderable()?;
        let (candidate_islands, candidate_continuity) = uv0_island_topology(&candidate)?;
        if candidate_islands != source_islands || candidate_continuity != source_continuity {
            return Err(EzeeError::InvalidArgument("UV island packing would change chart connectivity at the 0.000001 continuity tolerance; adjust the layout or padding first".into()));
        }
        *self = candidate;
        Ok(())
    }

    pub(crate) fn box_uvs(&self, face: &Face, scale: f32) -> Result<Vec<[f32; 2]>> {
        let n = self.normal(face)?;
        let a = n.abs();
        let (u, v) = if a.z >= a.x && a.z >= a.y {
            (Vec3::X * n.z.signum(), Vec3::Y)
        } else if a.y >= a.x {
            (Vec3::X * -n.y.signum(), Vec3::Z)
        } else {
            (Vec3::Y * n.x.signum(), Vec3::Z)
        };
        Ok(self
            .positions(face)?
            .iter()
            .map(|p| [p.dot(u) * scale, p.dot(v) * scale])
            .collect())
    }

    /// Interpolate inside the same fan used by triangle extraction. Corners
    /// from adjacent faces are never merged, even at a shared mesh vertex.
    pub(crate) fn uv_at(&self, face: &Face, point: Vec3) -> Result<Option<[f32; 2]>> {
        let Some(uv) = self.uv0.get(&face.id) else {
            return Ok(None);
        };
        self.uv_at_values(face, point, uv)
    }

    fn uv_at_values(&self, face: &Face, point: Vec3, uv: &[[f32; 2]]) -> Result<Option<[f32; 2]>> {
        let p = self.positions(face)?;
        for i in 1..p.len() - 1 {
            // Successive bevel cuts can leave very thin triangles. Computing
            // their barycentric denominator in f32 loses the UV seam even
            // when the geometric point is still inside the source polygon.
            let a = p[i].as_dvec3() - p[0].as_dvec3();
            let b = p[i + 1].as_dvec3() - p[0].as_dvec3();
            let d = point.as_dvec3() - p[0].as_dvec3();
            let denom = a.dot(a) * b.dot(b) - a.dot(b).powi(2);
            if denom <= 0.0 {
                continue;
            }
            let y = (b.dot(b) * d.dot(a) - a.dot(b) * d.dot(b)) / denom;
            let z = (a.dot(a) * d.dot(b) - a.dot(b) * d.dot(a)) / denom;
            let x = 1.0 - y - z;
            if x >= -1.0e-4 && y >= -1.0e-4 && z >= -1.0e-4 {
                return Ok(Some(
                    (Vec2::from(uv[0]) * x as f32
                        + Vec2::from(uv[i]) * y as f32
                        + Vec2::from(uv[i + 1]) * z as f32)
                        .to_array(),
                ));
            }
        }
        Err(EzeeError::InvalidArgument(format!(
            "UV interpolation left face {}",
            face.id.0
        )))
    }

    pub(crate) fn inherit_face_uv(
        &mut self,
        source: &Mesh,
        old: &Face,
        new_id: ComponentId,
    ) -> Result<()> {
        let points = self.positions(self.face(new_id)?)?;
        if source.uv0.contains_key(&old.id) {
            let corners = points
                .iter()
                .copied()
                .map(|p| source.uv_at(old, p).map(|uv| uv.expect("source UV exists")))
                .collect::<Result<Vec<_>>>()?;
            self.uv0.insert(new_id, corners);
        }

        for (name, set) in &source.uv_sets {
            let Some(source_uv) = set.faces.get(&old.id) else {
                continue;
            };
            let corners = points
                .iter()
                .copied()
                .map(|point| {
                    source
                        .uv_at_values(old, point, source_uv)
                        .map(|uv| uv.expect("source named UV exists"))
                })
                .collect::<Result<Vec<_>>>()?;
            self.uv_sets
                .entry(name.clone())
                .or_insert_with(|| NamedUvSet {
                    faces: BTreeMap::new(),
                    seams: BTreeSet::new(),
                })
                .faces
                .insert(new_id, corners);
        }
        Ok(())
    }

    pub(crate) fn project_new_face_uv(&mut self, id: ComponentId) -> Result<()> {
        let uv = self.box_uvs(self.face(id)?, 1.0)?;
        self.uv0.insert(id, uv);
        Ok(())
    }
}

fn uv0_island_topology(mesh: &Mesh) -> Result<(Vec<Vec<ComponentId>>, UvContinuity)> {
    let mut edges = UvEdgeIncidences::new();
    for face in &mesh.faces {
        let Some(uv) = mesh.uv0.get(&face.id) else {
            continue;
        };
        for index in 0..face.vertices.len() {
            let next = (index + 1) % face.vertices.len();
            let edge = EdgeRef::new(face.vertices[index], face.vertices[next])?;
            edges.entry(edge).or_default().push((
                face.id,
                [
                    (uv[index], face.vertices[index]),
                    (uv[next], face.vertices[next]),
                ],
            ));
        }
    }
    let mut neighbors: BTreeMap<ComponentId, BTreeSet<ComponentId>> = BTreeMap::new();
    let mut continuity = BTreeSet::new();
    for (edge, incidents) in &edges {
        for (index, (left, left_uv)) in incidents.iter().enumerate() {
            for (right, right_uv) in incidents.iter().skip(index + 1) {
                if left != right
                    && !mesh.uv0_seams.contains(edge)
                    && left_uv.iter().all(|(uv, vertex)| {
                        right_uv.iter().any(|(other_uv, other_vertex)| {
                            vertex == other_vertex && uv_corner_matches(*uv, *other_uv)
                        })
                    })
                {
                    continuity.insert((*edge, (*left).min(*right), (*left).max(*right)));
                    neighbors.entry(*left).or_default().insert(*right);
                    neighbors.entry(*right).or_default().insert(*left);
                }
            }
        }
    }
    let mut islands = Vec::new();
    let mut visited = BTreeSet::new();
    for seed in mesh.uv0.keys() {
        if !visited.insert(*seed) {
            continue;
        }
        let mut island = vec![*seed];
        let mut pending = VecDeque::from([*seed]);
        while let Some(face) = pending.pop_front() {
            for neighbor in neighbors.get(&face).into_iter().flatten() {
                if visited.insert(*neighbor) {
                    island.push(*neighbor);
                    pending.push_back(*neighbor);
                }
            }
        }
        island.sort_unstable();
        islands.push(island);
    }
    Ok((islands, continuity))
}

fn uv_corner_matches(left: [f32; 2], right: [f32; 2]) -> bool {
    left[0].is_finite()
        && left[1].is_finite()
        && right[0].is_finite()
        && right[1].is_finite()
        && (left[0] - right[0]).abs() <= 1.0e-6
        && (left[1] - right[1]).abs() <= 1.0e-6
}

fn projection_axes(normal: Vec3) -> (Vec3, Vec3) {
    let absolute = normal.abs();
    if absolute.z >= absolute.x && absolute.z >= absolute.y {
        (Vec3::X * normal.z.signum(), Vec3::Y)
    } else if absolute.y >= absolute.x {
        (Vec3::X * -normal.y.signum(), Vec3::Z)
    } else {
        (Vec3::Y * normal.x.signum(), Vec3::Z)
    }
}

#[cfg(test)]
mod cancellation_tests {
    use super::*;
    use crate::boolean_cancellation::{set_test_cancel_after, set_test_cancel_in_stage};
    use crate::Vertex;
    use std::sync::atomic::Ordering;

    fn mapped_polygon() -> Mesh {
        let corners = 192;
        let face_id = ComponentId(corners + 1);
        Mesh {
            name: "UV cancellation 192-gon".into(),
            vertices: (0..corners)
                .map(|index| {
                    let x = index as i32 - corners as i32 / 2;
                    Vertex {
                        id: ComponentId(index + 1),
                        position: [x as f32, (x * x) as f32, 0.0],
                    }
                })
                .collect(),
            faces: vec![Face {
                id: face_id,
                vertices: (0..corners).map(|index| ComponentId(index + 1)).collect(),
                material_slot: None,
            }],
            uv0: BTreeMap::from([(
                face_id,
                (0..corners)
                    .map(|index| [index as f32 * 0.5, index as f32 * -0.25])
                    .collect(),
            )]),
            uv0_seams: BTreeSet::new(),
            uv_sets: BTreeMap::new(),
            corner_normals: BTreeMap::new(),
            next_component_id: corners + 2,
        }
    }

    fn face_indices(mesh: &Mesh) -> BTreeMap<ComponentId, usize> {
        let mut indices = BTreeMap::new();
        for (index, face) in mesh.faces.iter().enumerate() {
            indices.entry(face.id).or_insert(index);
        }
        indices
    }

    #[test]
    fn cancellation_observes_uv_scalar_chunks_and_retry_keeps_source_and_stats() {
        let mesh = mapped_polygon();
        let indices = face_indices(&mesh);
        let before = serde_json::to_vec(&mesh).unwrap();
        let stats = serde_json::to_vec(&mesh.validate().unwrap()).unwrap();
        mesh.validate_uv0(&indices, None).unwrap();
        for count in [0, 2, 6] {
            let token = AtomicBool::new(false);
            set_test_cancel_in_stage("mesh.validate.uv", count);
            let result = mesh.validate_uv0(&indices, Some(&token));
            set_test_cancel_after(None);
            let error = result.unwrap_err();
            assert!(error.to_string().contains("during mesh.validate.uv"));
            assert!(token.load(Ordering::Acquire));
            assert_eq!(serde_json::to_vec(&mesh).unwrap(), before);
            token.store(false, Ordering::Release);
            mesh.validate_uv0(&indices, Some(&token)).unwrap();
            assert_eq!(
                serde_json::to_vec(&mesh.validate_with_cancellation(Some(&token)).unwrap())
                    .unwrap(),
                stats,
            );
            assert_eq!(serde_json::to_vec(&mesh).unwrap(), before);
        }
    }

    #[test]
    fn false_token_preserves_uv_errors_for_lengths_bounds_and_unknown_faces() {
        let valid = mapped_polygon();
        let face_id = valid.faces[0].id;
        let mut short = valid.clone();
        short.uv0.get_mut(&face_id).unwrap().pop();
        let mut bound = valid.clone();
        bound.uv0.get_mut(&face_id).unwrap()[140][1] = 1_000_001.0;
        let mut unknown = valid.clone();
        unknown.uv0.insert(ComponentId(999), vec![[0.0, 0.0]; 192]);
        for invalid in [short, bound, unknown] {
            let before = serde_json::to_vec(&invalid).unwrap();
            let indices = face_indices(&invalid);
            let ordinary = invalid.validate_uv0(&indices, None).unwrap_err();
            let validation_error = invalid.validate().unwrap_err();
            assert_eq!(validation_error.to_string(), ordinary.to_string());
            let token = AtomicBool::new(false);
            let cooperative = invalid.validate_uv0(&indices, Some(&token)).unwrap_err();
            assert_eq!(
                std::mem::discriminant(&cooperative),
                std::mem::discriminant(&ordinary)
            );
            assert_eq!(cooperative.to_string(), ordinary.to_string());
            assert!(!token.load(Ordering::Acquire));
            token.store(true, Ordering::Release);
            let cancelled = invalid.validate_uv0(&indices, Some(&token)).unwrap_err();
            assert!(cancelled.to_string().contains("during mesh.validate.uv"));
            token.store(false, Ordering::Release);
            assert_eq!(
                invalid
                    .validate_uv0(&indices, Some(&token))
                    .unwrap_err()
                    .to_string(),
                ordinary.to_string()
            );
            assert_eq!(serde_json::to_vec(&invalid).unwrap(), before);
        }
    }

    #[test]
    fn authored_uv_seam_is_persisted_and_round_trips() {
        // A two-cell plane starts with matching UVs across its shared edge;
        // the test therefore exercises authoring a new persisted seam rather
        // than selecting one that projection already created.
        let mut mesh = Mesh::plane("seam table", 2.0, 1.0, 2, 1).unwrap();
        let edge = mesh
            .edges()
            .unwrap()
            .into_iter()
            .find(|entry| entry.faces.len() == 2)
            .unwrap()
            .edge;
        let updates = mesh.author_uv0_seams(&[edge]).unwrap();
        mesh.set_uv0(&updates).unwrap();
        assert_eq!(mesh.uv0_seam_edges(), vec![edge]);

        let value = serde_json::to_value(&mesh).unwrap();
        let reopened: Mesh = serde_json::from_value(value).unwrap();
        assert_eq!(reopened.uv0_seam_edges(), vec![edge]);
        reopened.validate().unwrap();
    }

    #[test]
    fn persisted_seam_table_splits_uv_island_even_when_corners_match() {
        let mut mesh = Mesh::plane("seam island", 2.0, 1.0, 2, 1).unwrap();
        let edge = mesh
            .edges()
            .unwrap()
            .into_iter()
            .find(|entry| entry.faces.len() == 2)
            .unwrap()
            .edge;
        mesh.uv0_seams.insert(edge);
        let (islands, continuity) = uv0_island_topology(&mesh).unwrap();
        assert_eq!(islands.len(), 2);
        assert!(!continuity
            .iter()
            .any(|(candidate, _, _)| *candidate == edge));
    }
}
