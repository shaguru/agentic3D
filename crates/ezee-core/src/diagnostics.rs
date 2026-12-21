//! Read-only mesh diagnostics, including malformed raw mesh payloads.
use crate::{
    ComponentId, EdgeRef, EvaluationTarget, EzeeError, Mesh, MeshStats, ObjectId, Result, Scene,
};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

type EdgeIncidence = (Vec<ComponentId>, Vec<(ComponentId, ComponentId)>);

pub fn mesh_diagnostics_input_schema() -> serde_json::Value {
    let mut schema = serde_json::to_value(schemars::schema_for!(MeshDiagnosticsParams))
        .expect("serializable schema");
    schema["oneOf"] = serde_json::json!([
        {"required":["object_id"],"properties":{"object_id":{"type":"integer","minimum":1},"mesh":{"type":"null"}}},
        {"required":["mesh"],"properties":{"mesh":{"type":"object"},"object_id":{"type":"null"},"target":{"enum":["source"]},"frame":{"type":"null"}}}
    ]);
    schema["allOf"] = serde_json::json!([{
        "if":{"properties":{"target":{"const":"source"}}},
        "then":{"properties":{"frame":{"type":"null"}}}
    }]);
    schema
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticsTarget {
    #[default]
    Source,
    Viewport,
    Render,
}

/// Exactly one source is required: a live object or a raw mesh to preflight.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MeshDiagnosticsParams {
    #[serde(default)]
    pub object_id: Option<ObjectId>,
    #[serde(default)]
    pub mesh: Option<Mesh>,
    #[serde(default)]
    pub target: DiagnosticsTarget,
    #[serde(default)]
    pub frame: Option<f32>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct MeshDiagnosticsResponse {
    #[schemars(with = "Option<String>")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_id: Option<uuid::Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub object_id: Option<ObjectId>,
    pub target: DiagnosticsTarget,
    pub frame: Option<f32>,
    pub diagnostics: MeshDiagnostics,
}

impl MeshDiagnosticsParams {
    pub fn inspect(self, scene: &Scene) -> Result<MeshDiagnosticsResponse> {
        match (self.object_id, self.mesh) {
            (Some(object_id), None) => scene.mesh_diagnostics(object_id, self.target, self.frame),
            (None, Some(mesh)) if self.target == DiagnosticsTarget::Source && self.frame.is_none() => {
                Ok(MeshDiagnosticsResponse {
                    project_id: None,
                    revision: None,
                    object_id: None,
                    target: DiagnosticsTarget::Source,
                    frame: None,
                    diagnostics: mesh.diagnostics(),
                })
            }
            _ => Err(EzeeError::InvalidArgument(
                "supply exactly one of object_id or mesh; raw mesh diagnostics require source target and no frame".into(),
            )),
        }
    }
}

impl Scene {
    pub fn mesh_diagnostics(
        &self,
        object_id: ObjectId,
        target: DiagnosticsTarget,
        frame: Option<f32>,
    ) -> Result<MeshDiagnosticsResponse> {
        if target == DiagnosticsTarget::Source && frame.is_some() {
            return Err(EzeeError::InvalidArgument(
                "source diagnostics inspect the basis cage and do not accept a frame".into(),
            ));
        }
        let object = self.object(object_id)?;
        let frame =
            (target != DiagnosticsTarget::Source).then_some(frame.unwrap_or(self.current_frame));
        let diagnostics = match target {
            DiagnosticsTarget::Source => object.mesh.diagnostics(),
            DiagnosticsTarget::Viewport | DiagnosticsTarget::Render => self
                .evaluate_object_at(
                    object_id,
                    if target == DiagnosticsTarget::Viewport {
                        EvaluationTarget::Viewport
                    } else {
                        EvaluationTarget::Render
                    },
                    frame.unwrap(),
                )?
                .diagnostics(),
        };
        Ok(MeshDiagnosticsResponse {
            project_id: Some(self.project_id),
            revision: Some(self.revision),
            object_id: Some(object_id),
            target,
            frame,
            diagnostics,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticSeverity {
    Warning,
    Error,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct MeshDiagnostic {
    pub severity: DiagnosticSeverity,
    pub code: String,
    pub message: String,
    pub suggestion: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vertex_ids: Vec<ComponentId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<EdgeRef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub face_ids: Vec<ComponentId>,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct MeshDiagnostics {
    pub report_version: u32,
    /// True when the mesh satisfies the editable planar-convex contract.
    pub valid_editable: bool,
    /// True when the mesh can be triangulated for rendering.
    pub valid_renderable: bool,
    /// Distant surface intersections are outside the current kernel's checks.
    pub global_intersections_checked: bool,
    pub stats: MeshStats,
    pub issues: Vec<MeshDiagnostic>,
}

impl MeshDiagnostics {
    pub fn error_count(&self) -> usize {
        self.issues
            .iter()
            .filter(|issue| issue.severity == DiagnosticSeverity::Error)
            .count()
    }

    pub fn warning_count(&self) -> usize {
        self.issues
            .iter()
            .filter(|issue| issue.severity == DiagnosticSeverity::Warning)
            .count()
    }
}

fn diagnostic(
    severity: DiagnosticSeverity,
    code: &str,
    message: impl Into<String>,
    vertex_ids: Vec<ComponentId>,
    edges: Vec<EdgeRef>,
    face_ids: Vec<ComponentId>,
) -> MeshDiagnostic {
    MeshDiagnostic {
        severity,
        code: code.into(),
        message: message.into(),
        suggestion: match code {
            "boundary_edge" => "Close the boundary before tools that require a closed mesh; boundary meshes can render.",
            "isolated_vertex" => "Delete the loose vertex or connect it to a face.",
            "non_planar_face" => "Flatten this face before planar tools such as inset, extrude, loop cut, or bevel.",
            "non_manifold_edge" | "non_manifold_vertex" => "Separate overlapping surface fans or remove extra incident faces.",
            "inconsistent_winding" => "Correct adjacent face winding so shared edges run in opposite directions.",
            "degenerate_face" | "collinear_corner" | "concave_face" => "Rebuild the polygon with distinct, non-collinear corners in convex order.",
            "missing_vertex" | "duplicate_face_corner" | "face_too_small" => "Repair the face's vertex loop before importing or editing it.",
            "allocator_reuse" => "Set next_component_id above every existing vertex and face ID.",
            "stale_uv_face" | "uv_corner_count" | "invalid_uv" => "Repair or remove this face's UV0 record; provide one finite UV per corner.",
            "stale_corner_normals" | "corner_normal_count" | "invalid_corner_normals" => "Repair or remove stored corner normals; use one finite nonzero vector per corner.",
            "empty_mesh" => "Create geometry before rendering or running mesh tools.",
            "non_finite_vertex" => "Replace the non-finite position with finite mesh coordinates.",
            "zero_component_id" | "duplicate_vertex_id" | "duplicate_face_id" | "duplicate_component_id" => "Assign unique positive component IDs and update references consistently.",
            _ => "Correct the reported validation failure before editing the mesh.",
        }.into(),
        vertex_ids,
        edges,
        face_ids,
    }
}

impl Mesh {
    /// Collect deterministic, machine-readable topology findings without
    /// stopping at the first invalid face. This is intentionally diagnostic:
    /// it never mutates the mesh and remains useful for boundary meshes that
    /// are valid render targets but are unsuitable for some modeling tools.
    pub fn diagnostics(&self) -> MeshDiagnostics {
        let mut issues = Vec::new();
        let mut all_ids = BTreeMap::<ComponentId, &'static str>::new();
        let mut vertex_ids = BTreeSet::new();
        for vertex in &self.vertices {
            if vertex.id.0 == 0 {
                issues.push(diagnostic(
                    DiagnosticSeverity::Error,
                    "zero_component_id",
                    "vertex has component ID 0",
                    vec![vertex.id],
                    Vec::new(),
                    Vec::new(),
                ));
            }
            if !vertex_ids.insert(vertex.id) {
                issues.push(diagnostic(
                    DiagnosticSeverity::Error,
                    "duplicate_vertex_id",
                    format!("vertex ID {} is repeated", vertex.id.0),
                    vec![vertex.id],
                    Vec::new(),
                    Vec::new(),
                ));
            }
            if all_ids.insert(vertex.id, "vertex").is_some() {
                issues.push(diagnostic(
                    DiagnosticSeverity::Error,
                    "duplicate_component_id",
                    format!("component ID {} is shared by multiple records", vertex.id.0),
                    vec![vertex.id],
                    Vec::new(),
                    Vec::new(),
                ));
            }
            if !Vec3::from(vertex.position).is_finite() {
                issues.push(diagnostic(
                    DiagnosticSeverity::Error,
                    "non_finite_vertex",
                    format!("vertex {} has a non-finite position", vertex.id.0),
                    vec![vertex.id],
                    Vec::new(),
                    Vec::new(),
                ));
            }
        }

        let mut face_ids = BTreeSet::new();
        let mut edge_uses: BTreeMap<EdgeRef, EdgeIncidence> = BTreeMap::new();
        let mut vertex_faces: BTreeMap<ComponentId, BTreeSet<ComponentId>> = BTreeMap::new();
        let mut triangle_count = 0;
        for face in &self.faces {
            if face.id.0 == 0 {
                issues.push(diagnostic(
                    DiagnosticSeverity::Error,
                    "zero_component_id",
                    "face has component ID 0",
                    Vec::new(),
                    Vec::new(),
                    vec![face.id],
                ));
            }
            if !face_ids.insert(face.id) {
                issues.push(diagnostic(
                    DiagnosticSeverity::Error,
                    "duplicate_face_id",
                    format!("face ID {} is repeated", face.id.0),
                    Vec::new(),
                    Vec::new(),
                    vec![face.id],
                ));
            }
            if all_ids.insert(face.id, "face").is_some() {
                issues.push(diagnostic(
                    DiagnosticSeverity::Error,
                    "duplicate_component_id",
                    format!("component ID {} is shared by multiple records", face.id.0),
                    Vec::new(),
                    Vec::new(),
                    vec![face.id],
                ));
            }
            triangle_count += face.vertices.len().saturating_sub(2);
            if face.vertices.len() < 3 {
                issues.push(diagnostic(
                    DiagnosticSeverity::Error,
                    "face_too_small",
                    format!("face {} needs at least three vertices", face.id.0),
                    face.vertices.clone(),
                    Vec::new(),
                    vec![face.id],
                ));
                continue;
            }
            let mut unique = BTreeSet::new();
            for id in &face.vertices {
                vertex_faces.entry(*id).or_default().insert(face.id);
                if !unique.insert(*id) {
                    issues.push(diagnostic(
                        DiagnosticSeverity::Error,
                        "duplicate_face_corner",
                        format!("face {} repeats vertex {}", face.id.0, id.0),
                        vec![*id],
                        Vec::new(),
                        vec![face.id],
                    ));
                }
                if !vertex_ids.contains(id) {
                    issues.push(diagnostic(
                        DiagnosticSeverity::Error,
                        "missing_vertex",
                        format!("face {} references missing vertex {}", face.id.0, id.0),
                        vec![*id],
                        Vec::new(),
                        vec![face.id],
                    ));
                }
            }
            for index in 0..face.vertices.len() {
                let from = face.vertices[index];
                let to = face.vertices[(index + 1) % face.vertices.len()];
                if from != to {
                    if let Ok(edge) = EdgeRef::new(from, to) {
                        let entry = edge_uses.entry(edge).or_default();
                        entry.0.push(face.id);
                        entry.1.push((from, to));
                    }
                }
            }
            let positions = face
                .vertices
                .iter()
                .map(|id| self.vertex(*id).ok().map(|v| Vec3::from(v.position)))
                .collect::<Option<Vec<_>>>();
            let Some(positions) = positions else {
                continue;
            };
            let origin = positions[0].as_dvec3();
            let mut normal = glam::DVec3::ZERO;
            for index in 0..positions.len() {
                normal += (positions[index].as_dvec3() - origin)
                    .cross(positions[(index + 1) % positions.len()].as_dvec3() - origin);
            }
            let scale = positions
                .iter()
                .map(|position| position.distance(positions[0]))
                .fold(0.0_f32, f32::max)
                .max(1.0);
            if !normal.is_finite() || normal.length_squared() < 1.0e-16 {
                issues.push(diagnostic(
                    DiagnosticSeverity::Error,
                    "degenerate_face",
                    format!("face {} has zero area", face.id.0),
                    face.vertices.clone(),
                    Vec::new(),
                    vec![face.id],
                ));
                continue;
            }
            let normal = normal.normalize().as_vec3();
            if positions
                .iter()
                .any(|position| (*position - positions[0]).dot(normal).abs() > 1.0e-5 * scale)
            {
                issues.push(diagnostic(
                    DiagnosticSeverity::Warning,
                    "non_planar_face",
                    format!("face {} is not planar for editable operations", face.id.0),
                    face.vertices.clone(),
                    Vec::new(),
                    vec![face.id],
                ));
            }
            let mut concave = false;
            let mut collinear = false;
            for index in 0..positions.len() {
                let turn = (positions[(index + 1) % positions.len()] - positions[index])
                    .cross(
                        positions[(index + 2) % positions.len()]
                            - positions[(index + 1) % positions.len()],
                    )
                    .dot(normal);
                if turn < -1.0e-10 {
                    concave = true;
                } else if turn.abs() <= 1.0e-10 {
                    collinear = true;
                }
                let edge = positions[(index + 1) % positions.len()] - positions[index];
                let inward = normal.cross(edge);
                if positions.iter().any(|point| {
                    (*point - positions[index]).dot(inward) < -1.0e-7 * scale * edge.length()
                }) {
                    concave = true;
                }
            }
            if concave {
                issues.push(diagnostic(
                    DiagnosticSeverity::Error,
                    "concave_face",
                    format!("face {} is concave or self-intersecting", face.id.0),
                    face.vertices.clone(),
                    Vec::new(),
                    vec![face.id],
                ));
            } else if collinear {
                issues.push(diagnostic(
                    DiagnosticSeverity::Error,
                    "collinear_corner",
                    format!("face {} contains a collinear corner", face.id.0),
                    face.vertices.clone(),
                    Vec::new(),
                    vec![face.id],
                ));
            }
        }

        let boundary_edges = edge_uses
            .iter()
            .filter(|(_, (faces, _))| faces.len() == 1)
            .count();
        for (edge, (faces, directed)) in &edge_uses {
            if faces.len() == 1 {
                issues.push(diagnostic(
                    DiagnosticSeverity::Warning,
                    "boundary_edge",
                    format!(
                        "edge {} -> {} has one incident face",
                        edge.from.0, edge.to.0
                    ),
                    vec![edge.from, edge.to],
                    vec![*edge],
                    faces.clone(),
                ));
            } else if faces.len() > 2 {
                issues.push(diagnostic(
                    DiagnosticSeverity::Error,
                    "non_manifold_edge",
                    format!(
                        "edge {} -> {} has {} incident faces",
                        edge.from.0,
                        edge.to.0,
                        faces.len()
                    ),
                    vec![edge.from, edge.to],
                    vec![*edge],
                    faces.clone(),
                ));
            } else if directed.len() == 2 && directed[0] == directed[1] {
                issues.push(diagnostic(
                    DiagnosticSeverity::Error,
                    "inconsistent_winding",
                    format!(
                        "edge {} -> {} has the same winding in both faces",
                        edge.from.0, edge.to.0
                    ),
                    vec![edge.from, edge.to],
                    vec![*edge],
                    faces.clone(),
                ));
            }
        }

        let mut edge_adjacency: BTreeMap<
            ComponentId,
            BTreeMap<ComponentId, BTreeSet<ComponentId>>,
        > = BTreeMap::new();
        for (edge, (faces, _)) in &edge_uses {
            if faces.len() < 2 {
                continue;
            }
            for vertex in [edge.from, edge.to] {
                for second in faces.iter().skip(1) {
                    let adjacency = edge_adjacency.entry(vertex).or_default();
                    adjacency.entry(faces[0]).or_default().insert(*second);
                    adjacency.entry(*second).or_default().insert(faces[0]);
                }
            }
        }
        for vertex in &vertex_ids {
            let incident = vertex_faces.get(vertex).cloned().unwrap_or_default();
            if incident.is_empty() {
                issues.push(diagnostic(
                    DiagnosticSeverity::Warning,
                    "isolated_vertex",
                    format!("vertex {} is not used by any face", vertex.0),
                    vec![*vertex],
                    Vec::new(),
                    Vec::new(),
                ));
                continue;
            }
            let mut remaining = incident.clone();
            let mut components = 0;
            while let Some(start) = remaining.pop_first() {
                components += 1;
                let mut stack = vec![start];
                while let Some(face) = stack.pop() {
                    if let Some(neighbors) = edge_adjacency
                        .get(vertex)
                        .and_then(|adjacency| adjacency.get(&face))
                    {
                        for neighbor in neighbors {
                            if remaining.remove(neighbor) {
                                stack.push(*neighbor);
                            }
                        }
                    }
                }
            }
            if components > 1 {
                issues.push(diagnostic(
                    DiagnosticSeverity::Error,
                    "non_manifold_vertex",
                    format!(
                        "vertex {} has {} disconnected face fans",
                        vertex.0, components
                    ),
                    vec![*vertex],
                    Vec::new(),
                    incident.into_iter().collect(),
                ));
            }
        }

        for (id, corners) in &self.uv0 {
            match self.face(*id) {
                Err(_) => issues.push(diagnostic(
                    DiagnosticSeverity::Error,
                    "stale_uv_face",
                    format!("UV data references missing face {}", id.0),
                    Vec::new(),
                    Vec::new(),
                    vec![*id],
                )),
                Ok(face) if corners.len() != face.vertices.len() => issues.push(diagnostic(
                    DiagnosticSeverity::Error,
                    "uv_corner_count",
                    format!(
                        "UV data for face {} has {} corners; expected {}",
                        id.0,
                        corners.len(),
                        face.vertices.len()
                    ),
                    face.vertices.clone(),
                    Vec::new(),
                    vec![*id],
                )),
                Ok(_)
                    if corners
                        .iter()
                        .flatten()
                        .any(|value| !value.is_finite() || value.abs() > 1.0e6) =>
                {
                    issues.push(diagnostic(
                        DiagnosticSeverity::Error,
                        "invalid_uv",
                        format!(
                            "UV data for face {} is outside the finite supported range",
                            id.0
                        ),
                        Vec::new(),
                        Vec::new(),
                        vec![*id],
                    ))
                }
                Ok(_) => {}
            }
        }
        for (id, normals) in &self.corner_normals {
            match self.face(*id) {
                Err(_) => issues.push(diagnostic(
                    DiagnosticSeverity::Error,
                    "stale_corner_normals",
                    format!("corner normals reference missing face {}", id.0),
                    Vec::new(),
                    Vec::new(),
                    vec![*id],
                )),
                Ok(face) if normals.len() != face.vertices.len() => issues.push(diagnostic(
                    DiagnosticSeverity::Error,
                    "corner_normal_count",
                    format!(
                        "corner normals for face {} have {} entries; expected {}",
                        id.0,
                        normals.len(),
                        face.vertices.len()
                    ),
                    face.vertices.clone(),
                    Vec::new(),
                    vec![*id],
                )),
                Ok(_)
                    if normals.iter().any(|normal| {
                        let normal = Vec3::from(*normal);
                        !normal.is_finite() || normal.length_squared() < 1.0e-10
                    }) =>
                {
                    issues.push(diagnostic(
                        DiagnosticSeverity::Error,
                        "invalid_corner_normals",
                        format!(
                            "corner normals for face {} contain a non-finite or zero vector",
                            id.0
                        ),
                        Vec::new(),
                        Vec::new(),
                        vec![*id],
                    ))
                }
                Ok(_) => {}
            }
        }
        if all_ids
            .keys()
            .next_back()
            .is_some_and(|id| self.next_component_id <= id.0)
        {
            issues.push(diagnostic(
                DiagnosticSeverity::Error,
                "allocator_reuse",
                "next component ID would reuse an existing component",
                Vec::new(),
                Vec::new(),
                Vec::new(),
            ));
        }
        if self.vertices.is_empty() && self.faces.is_empty() {
            issues.push(diagnostic(
                DiagnosticSeverity::Warning,
                "empty_mesh",
                "mesh contains no vertices or faces",
                Vec::new(),
                Vec::new(),
                Vec::new(),
            ));
        }
        for issue in &mut issues {
            issue.vertex_ids.sort_unstable();
            issue.vertex_ids.dedup();
            issue.edges.sort_unstable();
            issue.edges.dedup();
            issue.face_ids.sort_unstable();
            issue.face_ids.dedup();
        }
        let render_validation = self.validate_renderable();
        if let Err(error) = &render_validation {
            if !issues
                .iter()
                .any(|issue| issue.severity == DiagnosticSeverity::Error)
            {
                issues.push(diagnostic(
                    DiagnosticSeverity::Error,
                    "validation_failed",
                    error.to_string(),
                    vec![],
                    vec![],
                    vec![],
                ));
            }
        }
        issues.sort_by(|a, b| {
            (&a.code, &a.vertex_ids, &a.edges, &a.face_ids, &a.message).cmp(&(
                &b.code,
                &b.vertex_ids,
                &b.edges,
                &b.face_ids,
                &b.message,
            ))
        });
        let stats = MeshStats {
            vertices: self.vertices.len(),
            edges: edge_uses.len(),
            faces: self.faces.len(),
            triangles: triangle_count,
            boundary_edges,
        };
        MeshDiagnostics {
            report_version: 1,
            valid_editable: self.validate().is_ok(),
            valid_renderable: render_validation.is_ok(),
            global_intersections_checked: false,
            stats,
            issues,
        }
    }
}
