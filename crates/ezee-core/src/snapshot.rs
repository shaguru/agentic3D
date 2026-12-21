//! Bounded, deterministic scene inspection for agent clients. Bounds and
//! counts describe the complete filtered scene, independently of payload caps.
use crate::{ComponentId, EvaluationTarget, EzeeError, Mesh, MeshStats, ObjectId, Result, Scene};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
};
use uuid::Uuid;

/// The source cage is unmodified basis geometry. Viewport/render include
/// shape animation and the modifiers enabled for that evaluation branch.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SceneSnapshotTarget {
    Source,
    #[default]
    Viewport,
    Render,
}

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct SceneSummaryParams {
    /// Empty means all objects. Otherwise IDs must be unique and exist.
    #[schemars(schema_with = "object_ids_schema")]
    pub object_ids: Vec<ObjectId>,
    /// Restrict the result to the active object, including component selections.
    pub selected_only: bool,
    pub include_hidden: bool,
    pub target: SceneSnapshotTarget,
    /// Defaults to the document's current frame; never changes the document.
    #[schemars(range(min = 0.0, max = 1000000.0))]
    pub frame: Option<f32>,
    /// Object metadata cap, from 1 through 1024. Bounds/totals remain complete.
    #[schemars(range(min = 1, max = 1024))]
    pub max_objects: usize,
}

impl Default for SceneSummaryParams {
    fn default() -> Self {
        Self {
            object_ids: Vec::new(),
            selected_only: false,
            include_hidden: false,
            target: SceneSnapshotTarget::Viewport,
            frame: None,
            max_objects: 64,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct SceneSnapshotParams {
    #[schemars(schema_with = "object_ids_schema")]
    pub object_ids: Vec<ObjectId>,
    pub selected_only: bool,
    pub include_hidden: bool,
    pub target: SceneSnapshotTarget,
    #[schemars(range(min = 0.0, max = 1000000.0))]
    pub frame: Option<f32>,
    #[schemars(range(min = 1, max = 1024))]
    pub max_objects: usize,
    /// Global vertex cap, from 0 through 32768. Zero returns no geometry.
    #[schemars(range(min = 0, max = 32768))]
    pub max_vertices: usize,
    /// Global polygon-edge cap, from 0 through 65536.
    #[schemars(range(min = 0, max = 65536))]
    pub max_edges: usize,
}

fn object_ids_schema(generator: &mut schemars::gen::SchemaGenerator) -> schemars::schema::Schema {
    let mut schema = <Vec<ObjectId> as schemars::JsonSchema>::json_schema(generator).into_object();
    let array = schema.array();
    array.max_items = Some(1024);
    array.unique_items = Some(true);
    schema.into()
}

impl Default for SceneSnapshotParams {
    fn default() -> Self {
        Self {
            object_ids: Vec::new(),
            selected_only: false,
            include_hidden: false,
            target: SceneSnapshotTarget::Viewport,
            frame: None,
            max_objects: 64,
            max_vertices: 4096,
            max_edges: 8192,
        }
    }
}

impl SceneSnapshotParams {
    pub fn summary_params(&self) -> SceneSummaryParams {
        SceneSummaryParams {
            object_ids: self.object_ids.clone(),
            selected_only: self.selected_only,
            include_hidden: self.include_hidden,
            target: self.target,
            frame: self.frame,
            max_objects: self.max_objects,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct SceneBounds {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl SceneBounds {
    fn include(bounds: &mut Option<Self>, position: [f32; 3]) {
        if let Some(bounds) = bounds {
            for (axis, value) in position.into_iter().enumerate() {
                bounds.min[axis] = bounds.min[axis].min(value);
                bounds.max[axis] = bounds.max[axis].max(value);
            }
        } else {
            *bounds = Some(Self {
                min: position,
                max: position,
            });
        }
    }
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct CompactSelection {
    pub active_object: Option<ObjectId>,
    pub vertices: usize,
    pub edges: usize,
    pub faces: usize,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct CompactSceneObject {
    pub id: ObjectId,
    pub name: String,
    pub hidden: bool,
    pub selected: bool,
    pub material: Option<String>,
    pub material_slot_count: usize,
    pub modifier_count: usize,
    pub shape_key_count: usize,
    pub transform_keyframe_count: usize,
    pub property_track_count: usize,
    pub source_mesh: MeshStats,
    pub mesh: MeshStats,
    pub bounds: Option<SceneBounds>,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct SceneCompactSummary {
    #[schemars(with = "String")]
    pub project_id: Uuid,
    pub schema_version: u32,
    pub revision: u64,
    pub digest: String,
    pub frame: f32,
    pub target: SceneSnapshotTarget,
    pub object_count: usize,
    pub matching_object_count: usize,
    pub returned_object_count: usize,
    pub omitted_object_count: usize,
    pub material_count: usize,
    pub selection: CompactSelection,
    /// Exact world bounds of every matching vertex, including omitted objects.
    pub bounds: Option<SceneBounds>,
    /// Exact aggregate statistics of all matching objects.
    pub mesh: MeshStats,
    pub objects: Vec<CompactSceneObject>,
    pub truncated: bool,
    /// Optional native-editor context; headless responses omit it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub editor: Option<serde_json::Value>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotIdSpace {
    /// IDs can be used by source component editing commands.
    Source,
    /// IDs belong to this evaluated result and are not source editing IDs.
    Evaluated,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct ObjectWireframe {
    pub object_id: ObjectId,
    pub id_space: SnapshotIdSpace,
    /// Compact tuples of component ID and world-space XYZ position.
    pub vertices: Vec<(ComponentId, [f32; 3])>,
    /// Canonical endpoint IDs. Every endpoint occurs in this object's vertices.
    pub edges: Vec<[ComponentId; 2]>,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct SceneWireframeSnapshot {
    pub summary: SceneCompactSummary,
    pub wireframes: Vec<ObjectWireframe>,
    pub max_vertices: usize,
    pub max_edges: usize,
    pub returned_vertices: usize,
    pub returned_edges: usize,
    /// Includes geometry excluded by the object metadata cap.
    pub omitted_vertices: usize,
    pub omitted_edges: usize,
    pub truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub editor: Option<serde_json::Value>,
}

impl Scene {
    pub fn compact_summary(&self, params: &SceneSummaryParams) -> Result<SceneCompactSummary> {
        Ok(self.collect_snapshot(params, None)?.0)
    }

    pub fn wireframe_snapshot(
        &self,
        params: &SceneSnapshotParams,
    ) -> Result<SceneWireframeSnapshot> {
        if params.max_vertices > 32768 || params.max_edges > 65536 {
            return Err(EzeeError::InvalidArgument(
                "snapshot max_vertices must be in [0,32768] and max_edges in [0,65536]".into(),
            ));
        }
        let (summary, wireframes) = self.collect_snapshot(
            &params.summary_params(),
            Some((params.max_vertices, params.max_edges)),
        )?;
        let returned_vertices = wireframes.iter().map(|object| object.vertices.len()).sum();
        let returned_edges = wireframes.iter().map(|object| object.edges.len()).sum();
        let omitted_vertices = summary.mesh.vertices - returned_vertices;
        let omitted_edges = summary.mesh.edges - returned_edges;
        let truncated = summary.truncated || omitted_vertices > 0 || omitted_edges > 0;
        Ok(SceneWireframeSnapshot {
            summary,
            wireframes,
            max_vertices: params.max_vertices,
            max_edges: params.max_edges,
            returned_vertices,
            returned_edges,
            omitted_vertices,
            omitted_edges,
            truncated,
            editor: None,
        })
    }

    fn collect_snapshot(
        &self,
        params: &SceneSummaryParams,
        geometry_limits: Option<(usize, usize)>,
    ) -> Result<(SceneCompactSummary, Vec<ObjectWireframe>)> {
        if !(1..=1024).contains(&params.max_objects) {
            return Err(EzeeError::InvalidArgument(
                "summary max_objects must be in [1,1024]".into(),
            ));
        }
        let frame = params.frame.unwrap_or(self.current_frame);
        if !frame.is_finite() || !(0.0..=1_000_000.0).contains(&frame) {
            return Err(EzeeError::InvalidArgument(
                "snapshot frame must be finite and in [0,1000000]".into(),
            ));
        }
        let ids: BTreeSet<_> = params.object_ids.iter().copied().collect();
        if ids.len() != params.object_ids.len() || ids.len() > 1024 {
            return Err(EzeeError::InvalidArgument(
                "snapshot object_ids must contain at most 1024 unique IDs".into(),
            ));
        }
        for id in &ids {
            self.object(*id)?;
        }
        let mut objects = Vec::new();
        let mut geometry = Vec::new();
        let (mut remaining_vertices, mut remaining_edges) = geometry_limits.unwrap_or_default();
        let mut bounds = None;
        let mut mesh = MeshStats {
            vertices: 0,
            edges: 0,
            faces: 0,
            triangles: 0,
            boundary_edges: 0,
        };
        let mut matching_object_count = 0;
        for object in self.objects().values() {
            let selected = self.selection().active_object == Some(object.id);
            if (!ids.is_empty() && !ids.contains(&object.id))
                || (!params.include_hidden && object.hidden)
                || (params.selected_only && !selected)
            {
                continue;
            }
            let source_mesh = object.mesh.validate_renderable()?;
            let evaluated = match params.target {
                // Source inspection reads the exact persisted cage. Borrow
                // it instead of cloning and validating identical topology.
                SceneSnapshotTarget::Source => Cow::Borrowed(&object.mesh),
                SceneSnapshotTarget::Viewport => Cow::Owned(self.evaluate_object_at(
                    object.id,
                    EvaluationTarget::Viewport,
                    frame,
                )?),
                SceneSnapshotTarget::Render => Cow::Owned(self.evaluate_object_at(
                    object.id,
                    EvaluationTarget::Render,
                    frame,
                )?),
            };
            let stats = if params.target == SceneSnapshotTarget::Source {
                source_mesh.clone()
            } else {
                evaluated.validate_renderable()?
            };
            mesh.vertices += stats.vertices;
            mesh.edges += stats.edges;
            mesh.faces += stats.faces;
            mesh.triangles += stats.triangles;
            mesh.boundary_edges += stats.boundary_edges;
            matching_object_count += 1;
            let retained = objects.len() < params.max_objects;
            let matrix = object.transform_at(frame)?.matrix();
            let mut object_bounds = None;
            let mut positions = BTreeMap::new();
            for vertex in &evaluated.vertices {
                let position = matrix.transform_point3(Vec3::from(vertex.position));
                if !position.is_finite() {
                    return Err(EzeeError::InvalidArgument(format!(
                        "object {} has non-finite world-space snapshot coordinates",
                        object.id.0
                    )));
                }
                let position = position.to_array();
                SceneBounds::include(&mut bounds, position);
                SceneBounds::include(&mut object_bounds, position);
                if retained && remaining_vertices > 0 {
                    positions.insert(vertex.id, position);
                }
            }
            if retained {
                objects.push(CompactSceneObject {
                    id: object.id,
                    name: object.name.clone(),
                    hidden: object.hidden,
                    selected,
                    material: object.material.clone(),
                    material_slot_count: object.material_slots.len(),
                    modifier_count: object.modifiers.len(),
                    shape_key_count: object.shape_keys.len(),
                    transform_keyframe_count: object.transform_keyframes.len(),
                    property_track_count: object.modifier_property_tracks.len(),
                    source_mesh,
                    mesh: stats,
                    bounds: object_bounds,
                });
                if geometry_limits.is_some() {
                    // Reduce each evaluated object immediately so a low output
                    // budget cannot retain dense meshes across many objects.
                    let wireframe = bounded_wireframe(
                        object.id,
                        evaluated.as_ref(),
                        positions,
                        params.target,
                        remaining_vertices,
                        remaining_edges,
                    )?;
                    remaining_vertices -= wireframe.vertices.len();
                    remaining_edges -= wireframe.edges.len();
                    geometry.push(wireframe);
                }
            }
        }
        let returned_object_count = objects.len();
        let omitted_object_count = matching_object_count - returned_object_count;
        let selection = self.selection();
        Ok((
            SceneCompactSummary {
                project_id: self.project_id,
                schema_version: self.schema_version,
                revision: self.revision,
                digest: self.digest()?,
                frame,
                target: params.target,
                object_count: self.objects().len(),
                matching_object_count,
                returned_object_count,
                omitted_object_count,
                material_count: self.materials().len(),
                selection: CompactSelection {
                    active_object: selection.active_object,
                    vertices: selection.vertices.len(),
                    edges: selection.edges.len(),
                    faces: selection.faces.len(),
                },
                bounds,
                mesh,
                objects,
                truncated: omitted_object_count > 0,
                editor: None,
            },
            geometry,
        ))
    }
}

fn bounded_wireframe(
    object_id: ObjectId,
    mesh: &Mesh,
    positions: BTreeMap<ComponentId, [f32; 3]>,
    target: SceneSnapshotTarget,
    max_vertices: usize,
    max_edges: usize,
) -> Result<ObjectWireframe> {
    let mut vertices = BTreeMap::new();
    let mut edges = Vec::new();
    if max_vertices >= 2 && max_edges > 0 {
        for edge in mesh.edges()? {
            if edges.len() == max_edges {
                break;
            }
            let endpoints = [edge.edge.from, edge.edge.to];
            let needed = endpoints
                .iter()
                .filter(|id| !vertices.contains_key(*id))
                .count();
            if vertices.len() + needed > max_vertices {
                continue;
            }
            for id in endpoints {
                vertices.entry(id).or_insert(positions[&id]);
            }
            edges.push(endpoints);
        }
    }
    // Retain deterministic vertex-only/loose-vertex inspection when edge
    // output is capped or disabled.
    for (id, position) in positions {
        if vertices.len() == max_vertices {
            break;
        }
        vertices.entry(id).or_insert(position);
    }
    Ok(ObjectWireframe {
        object_id,
        id_space: if target == SceneSnapshotTarget::Source {
            SnapshotIdSpace::Source
        } else {
            SnapshotIdSpace::Evaluated
        },
        vertices: vertices.into_iter().collect(),
        edges,
    })
}
