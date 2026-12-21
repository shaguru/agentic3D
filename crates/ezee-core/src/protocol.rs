//! Line-delimited JSON-RPC 2.0. No network listener or interpreter is involved.
use crate::{Command, Execution, EzeeError, Result, Scene};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub jsonrpc: String,
    pub id: Value,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Serialize)]
pub struct Response {
    pub jsonrpc: &'static str,
    pub id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

#[derive(Debug, Serialize)]
pub struct RpcError {
    pub code: i32,
    pub message: String,
    pub data: crate::ErrorInfo,
}

/// JSON-RPC notification used by long-lived transports after
/// `render.job.subscribe` succeeds. It has no request ID by design, so
/// clients can distinguish it from ordinary responses.
pub fn render_job_progress_notification(event: &crate::RenderJobEvent) -> Value {
    json!({
        "jsonrpc": "2.0",
        "method": "render.job.progress",
        "params": {"status": &event.status},
    })
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct ExecuteParams {
    #[schemars(with = "String")]
    project_id: Uuid,
    expected_revision: u64,
    commands: Vec<Command>,
    #[serde(default)]
    dry_run: bool,
    #[serde(default)]
    origin: Option<crate::CommandOrigin>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct PathParams {
    #[schemars(with = "String")]
    project_id: Uuid,
    expected_revision: u64,
    path: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct ObjImportParams {
    #[schemars(with = "String")]
    project_id: Uuid,
    expected_revision: u64,
    path: String,
    #[serde(default)]
    options: crate::ObjImportOptions,
}

#[derive(Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RegistryParams {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    include_schemas: bool,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct CommandLogSaveParams {
    #[schemars(with = "String")]
    project_id: Uuid,
    expected_revision: u64,
    path: String,
    #[serde(default)]
    overwrite: bool,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct CommandLogReplayParams {
    #[schemars(with = "String")]
    project_id: Uuid,
    expected_revision: u64,
    log: crate::CommandLogFile,
    #[serde(default)]
    dry_run: bool,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct HistoryParams {
    #[schemars(with = "String")]
    project_id: Uuid,
    expected_revision: u64,
    #[serde(default)]
    origin: Option<crate::CommandOrigin>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RenderParams {
    path: String,
    #[serde(default)]
    settings: Option<crate::RenderSettings>,
    #[serde(default)]
    overwrite: bool,
    #[serde(default)]
    frame: Option<f32>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RenderRangeParams {
    output_dir: String,
    #[serde(default)]
    settings: Option<crate::RenderSettings>,
    #[serde(default)]
    start: Option<f32>,
    #[serde(default)]
    end: Option<f32>,
    #[serde(default)]
    step: Option<f32>,
    #[serde(default)]
    overwrite: bool,
    #[serde(default)]
    format: crate::RenderOutputFormat,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RenderJobParams {
    #[schemars(with = "String")]
    job_id: Uuid,
}

#[derive(Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RenderJobSubscriptionParams {}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct EvaluateParams {
    object_id: crate::ObjectId,
    #[serde(default)]
    target: crate::EvaluationTarget,
    #[serde(default)]
    frame: Option<f32>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct ObjectParams {
    object_id: crate::ObjectId,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct MaterialParams {
    name: String,
    #[serde(default)]
    frame: Option<f32>,
}

#[derive(Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct EmptyParams {}

#[derive(Serialize, schemars::JsonSchema)]
struct FaceMaterialSlotSummary {
    face_id: crate::ComponentId,
    slot: u32,
}

#[derive(Serialize, schemars::JsonSchema)]
struct SceneObjectSummary {
    id: crate::ObjectId,
    name: String,
    mesh: crate::MeshStats,
    evaluation: crate::EvaluationInfo,
    modifiers: Vec<crate::Modifier>,
    evaluated_modifiers: Vec<crate::Modifier>,
    modifier_property_tracks: Vec<crate::ModifierPropertyTrack>,
    hidden: bool,
    material: Option<String>,
    material_slots: Vec<String>,
    face_material_slots: Vec<FaceMaterialSlotSummary>,
    transform: crate::Transform,
    transform_keyframes: Vec<crate::TransformKeyframe>,
    shape_keys: Vec<crate::ShapeKey>,
}

#[derive(Serialize, schemars::JsonSchema)]
struct SceneSummary {
    #[schemars(with = "String")]
    project_id: Uuid,
    schema_version: u32,
    revision: u64,
    current_frame: f32,
    animation_settings: crate::AnimationSettings,
    object_count: usize,
    objects: Vec<SceneObjectSummary>,
    selection: crate::Selection,
    selection_sets: BTreeMap<String, crate::SelectionSet>,
    materials: BTreeMap<String, crate::Material>,
    evaluated_materials: BTreeMap<String, crate::Material>,
    property_tracks: Vec<crate::PropertyTrack>,
    render_settings: crate::RenderSettings,
    digest: String,
}

#[derive(Serialize, schemars::JsonSchema)]
struct SelectionSetsResponse {
    sets: BTreeMap<String, crate::SelectionSet>,
}

#[derive(Serialize, schemars::JsonSchema)]
struct MaterialResponse {
    material: crate::Material,
    evaluated_material: crate::Material,
    property_tracks: Vec<crate::MaterialPropertyTrack>,
    frame: f32,
    object_ids: Vec<crate::ObjectId>,
}

#[derive(Serialize, schemars::JsonSchema)]
struct ObjectResponse {
    #[serde(flatten)]
    object: crate::Object,
    evaluated_modifiers: Vec<crate::Modifier>,
    frame: f32,
}

#[derive(Serialize, schemars::JsonSchema)]
struct EdgesResponse {
    object_id: crate::ObjectId,
    edges: Vec<crate::MeshEdge>,
}

#[derive(Serialize, schemars::JsonSchema)]
struct EvaluateResponse {
    object_id: crate::ObjectId,
    target: crate::EvaluationTarget,
    frame: f32,
    dependency_key: String,
    stats: crate::MeshStats,
    mesh: crate::Mesh,
}

#[derive(Serialize, schemars::JsonSchema)]
struct AssetsResponse {
    project_path: Option<String>,
    assets: Vec<crate::AssetDiagnostic>,
}

#[derive(Serialize, schemars::JsonSchema)]
struct RenderRangeResponse {
    output_dir: String,
    start: f32,
    end: f32,
    step: f32,
    frames: Vec<crate::RenderOutputMetadata>,
}

#[derive(Serialize, schemars::JsonSchema)]
struct CommandLogSaveResponse {
    path: String,
    #[schemars(with = "String")]
    project_id: Uuid,
    revision: u64,
    digest: String,
    entries: usize,
    version: u32,
}

#[derive(Serialize, schemars::JsonSchema)]
struct GltfImportResponse {
    #[schemars(with = "String")]
    project_id: Uuid,
    revision: u64,
    digest: String,
    report: crate::GltfImportReport,
}

#[derive(Serialize, schemars::JsonSchema)]
struct ObjImportResponse {
    #[schemars(with = "String")]
    project_id: Uuid,
    revision: u64,
    digest: String,
    report: crate::ObjImportReport,
}

fn render_output_metadata_schema() -> schemars::schema::RootSchema {
    let mut schema = schemars::schema_for!(crate::RenderOutputMetadata);
    // MCP structured output is an object; variants retain all format fields.
    schema.schema.instance_type = Some(schemars::schema::InstanceType::Object.into());
    schema
}

pub fn handle_line(scene: &mut Scene, line: &str) -> Response {
    handle_line_with_jobs(scene, line, &crate::RenderJobManager::default())
}

/// Return the explicit compatibility contract shared by CLI, Python, MCP,
/// and the native bridge. Consumers can use this before sending writes or
/// deciding whether a command journal can be replayed.
pub fn compatibility_document() -> Value {
    json!({
        "application_version": env!("CARGO_PKG_VERSION"),
        "wire_protocol": {
            "jsonrpc": "2.0",
            "stdio_method": "protocol.compatibility",
            "native_bridge_protocol": "ezee-local-1",
            "native_bridge_descriptor_schema": 1
        },
        "project": {
            "current_schema_version": crate::CURRENT_SCHEMA_VERSION,
            "readable_schema_min": 1,
            "readable_schema_max": crate::CURRENT_SCHEMA_VERSION,
            "writable_schema_version": crate::CURRENT_SCHEMA_VERSION,
            "migration_policy": "older readable schemas migrate in memory and write the current schema"
        },
        "command_registry": {
            "version": crate::COMMAND_REGISTRY_VERSION,
            "supported_command_version_min": 1,
            "supported_command_version_max": 1,
            "schema_source": "rust command declarations",
            "writes_require": ["project_id", "expected_revision"]
        },
        "public_registry": {
            "version": crate::PUBLIC_REGISTRY_VERSION,
            "entry_kinds": ["scene_command", "native_action"],
            "discovery_method": "registry.discover"
        },
        "action_registry": {
            "version": crate::ACTION_REGISTRY_VERSION,
            "schema_source": "Rust native action declarations",
            "execution_method": "native.action"
        },
        "command_log": {
            "version": crate::COMMAND_LOG_VERSION,
            "replay_policy": "exact application, project-schema, registry, revision, digest, and allocation-state match",
            "cross_version_replay": false
        },
        "general_boolean": {
            "contract_version": 2,
            "scope": "diagnostic proof pipeline; production commands are described by boolean_modifier",
            "status": "diagnostic_only",
            "read_only": true,
            "operations": ["union", "intersection", "difference"],
            "dependency_identity": {
                "kind": "canonical_transitive_closure",
                "cache_key_fields": ["dependency_edges", "evaluation_keys", "transforms", "operation", "frame", "limits"],
                "read_only": true
            },
            "modifier": {
                "version": 1,
                "available": false,
                "request_fields": ["target_object_id", "operand_object_id", "operation", "limits", "target", "frame"],
                "required_gates": ["propagated_error_certified", "output_geometry_qualified", "scene_dependency_graph_qualified", "transactional_apply"]
            },
            "apply_plan": {
                "version": 1,
                "available": false,
                "guard_fields": ["source_digests", "candidate_mesh_digest", "result_digest", "output_audit_digest", "represented_solid_digest", "allocator_range", "geometry_budget"],
                "required_gates": ["propagated_error_certified", "output_geometry_qualified", "scene_dependency_graph_qualified", "transactional_apply"]
            },
            "effects": {
                "constructs_geometry": false,
                "allocates_ids": false,
                "adds_modifier": false,
                "changes_history": false
            }
        },
        "boolean_modifier": {
            "contract_version": 1,
            "available": true,
            "add_command": "modifier.add_boolean",
            "modifier_type": "boolean",
            "operations": ["union", "intersection", "difference"],
            "scene_context_required": true,
            "preserves_source_meshes": true,
            "operand_visibility_affects_result": false,
            "material_policy": "explicit target slot or target fallback",
            "evaluation_methods": ["scene.evaluate", "scene.snapshot", "project.render", "project.export_gltf"],
            "geometry_policy": "runtime checked represented geometry; recognized axis-aligned boxes use the legacy box kernel",
            "formal_error_certificate": false,
            "dependency_limits": {"authored_references": 4096, "depth": 64},
            "unsupported_contacts": "general coplanar overlap, tangency, unresolved precision and empty results reject atomically"
        },
        "stability": {
            "project_file": "versioned JSON with migrations",
            "command_names": "stable within the command-registry version",
            "result_fields": "stable within each command version",
            "unknown_fields": "rejected by typed command envelopes"
        }
    })
}

/// Handle a request against a caller-owned render-job registry. The legacy
/// `handle_line` entry point remains stateless for tests and small callers;
/// long-lived services should retain one manager across requests.
pub fn handle_line_with_jobs(
    scene: &mut Scene,
    line: &str,
    jobs: &crate::RenderJobManager,
) -> Response {
    match serde_json::from_str::<Request>(line) {
        Ok(request) => {
            let id = request.id.clone();
            if request.jsonrpc != "2.0" || !(id.is_string() || id.is_number()) {
                return error(
                    id,
                    -32600,
                    EzeeError::InvalidArgument(
                        "expected JSON-RPC 2.0 and string/number request ID".into(),
                    ),
                );
            }
            let known = matches!(
                request.method.as_str(),
                "protocol.describe"
                    | "protocol.compatibility"
                    | "command.registry"
                    | "action.registry"
                    | "registry.discover"
                    | "command.log"
                    | "command.log.save"
                    | "command.log.replay"
                    | "scene.inspect"
                    | "scene.summary"
                    | "scene.snapshot"
                    | "selection.sets"
                    | "scene.object"
                    | "mesh.edges"
                    | "mesh.diagnostics"
                    | "scene.evaluate"
                    | "scene.material"
                    | "project.assets"
                    | "project.render"
                    | "project.render_range"
                    | "render.job.start"
                    | "render.job.status"
                    | "render.job.cancel"
                    | "render.job.subscribe"
                    | "render.job.unsubscribe"
                    | "project.export_gltf"
                    | "project.import_gltf"
                    | "project.import_obj"
                    | "command.execute"
                    | "history.undo"
                    | "history.redo"
                    | "project.save"
                    | "project.open"
            );
            if !known {
                return error(
                    id,
                    -32601,
                    EzeeError::InvalidArgument(format!("unknown method {}", request.method)),
                );
            }
            match dispatch(scene, request, jobs) {
                Ok(result) => Response {
                    jsonrpc: "2.0",
                    id,
                    result: Some(result),
                    error: None,
                },
                Err(e) => error(id, -32000, e),
            }
        }
        Err(e) => error(Value::Null, -32700, EzeeError::Json(e)),
    }
}

fn guard(scene: &Scene, project_id: Uuid, revision: u64) -> Result<()> {
    if project_id != scene.project_id {
        return Err(EzeeError::ProjectConflict);
    }
    if revision != scene.revision {
        return Err(EzeeError::RevisionConflict {
            expected: revision,
            actual: scene.revision,
        });
    }
    Ok(())
}

fn dispatch(scene: &mut Scene, request: Request, jobs: &crate::RenderJobManager) -> Result<Value> {
    match request.method.as_str() {
        "protocol.compatibility" => Ok(compatibility_document()),
        "protocol.describe" => Ok(json!({
            "name":"EZEE 3D", "version":env!("CARGO_PKG_VERSION"), "transport":"json-rpc-2.0-stdio",
            "units":"meters", "up_axis":"+Z", "handedness":"right",
            "methods":["protocol.compatibility","scene.inspect","scene.summary","scene.snapshot","selection.sets","scene.object","scene.material","mesh.edges","mesh.diagnostics","scene.evaluate","command.execute","history.undo","history.redo","project.save","project.open","project.assets","project.render","project.render_range","render.job.start","render.job.status","render.job.cancel","render.job.subscribe","render.job.unsubscribe","project.export_gltf","project.import_gltf","project.import_obj","command.registry","action.registry","registry.discover","command.log","command.log.save","command.log.replay"],
            "bridge_methods":["native.action"],
            "project_schema_version":crate::CURRENT_SCHEMA_VERSION,
            "command_registry_version":crate::COMMAND_REGISTRY_VERSION,
            "compatibility":compatibility_document(),
            "command_registry":crate::discover_commands(None, false)?,
            "public_registry":crate::discover_registry(None, false)?,
            "result_schema":schemars::schema_for!(crate::CommandResult),
            "execution_schema":schemars::schema_for!(crate::Execution),
            "render_job_status_schema":schemars::schema_for!(crate::RenderJobStatus),
            "render_job_event_schema":schemars::schema_for!(crate::RenderJobEvent),
            "scene_inspect_schema":schemars::schema_for!(SceneSummary),
            "scene_summary_input_schema":schemars::schema_for!(crate::SceneSummaryParams),
            "scene_summary_schema":schemars::schema_for!(crate::SceneCompactSummary),
            "scene_snapshot_input_schema":schemars::schema_for!(crate::SceneSnapshotParams),
            "scene_snapshot_schema":schemars::schema_for!(crate::SceneWireframeSnapshot),
            "scene_object_schema":schemars::schema_for!(ObjectResponse),
            "selection_sets_schema":schemars::schema_for!(SelectionSetsResponse),
            "scene_material_schema":schemars::schema_for!(MaterialResponse),
            "mesh_edges_schema":schemars::schema_for!(EdgesResponse),
            "scene_evaluate_schema":schemars::schema_for!(EvaluateResponse),
            "project_assets_schema":schemars::schema_for!(AssetsResponse),
            "render_metadata_schema":render_output_metadata_schema(),
            "render_range_schema":schemars::schema_for!(RenderRangeResponse),
            "command_log_save_result_schema":schemars::schema_for!(CommandLogSaveResponse),
            "command_log_replay_result_schema":schemars::schema_for!(crate::CommandLogReplay),
            "gltf_export_schema":schemars::schema_for!(crate::GltfExportReport),
            "gltf_import_schema":schemars::schema_for!(GltfImportResponse),
            "obj_import_schema":schemars::schema_for!(ObjImportResponse),
            "obj_import_input_schema":schemars::schema_for!(ObjImportParams),
            "obj_import_options_schema":schemars::schema_for!(crate::ObjImportOptions),
            "mesh_diagnostics_input_schema":crate::mesh_diagnostics_input_schema(),
            "mesh_diagnostics_output_schema":schemars::schema_for!(crate::MeshDiagnosticsResponse),
            "command_log_version":crate::COMMAND_LOG_VERSION,
            "command_log_schema":schemars::schema_for!(crate::CommandLogFile),
            "command_log_save_schema":schemars::schema_for!(CommandLogSaveParams),
            "command_log_replay_schema":schemars::schema_for!(CommandLogReplayParams),
            "materials":"Scene-linear RGB, metallic/roughness, emission color/strength, and AO. Base-color PNG/JPEG textures multiply the factor, default sRGB; explicit linear is supported. Repeat/bilinear UV0 sampling, bottom-left UV origin. Project-relative '/' paths; save before resolving assets. material.set replaces complete values and updates users on rename. Opaque viewport; other texture slots, transparency and transmission remain pending.",
            "uv0":"Per-face corner arrays follow mesh.faces vertex order. mesh.uv_box_project uses object-local meters with overlapping islands. mesh.uv_transform applies pivot + R((uv-pivot)*scale) + translation counterclockwise in bottom-left UV space; empty face_ids means all mapped faces, explicit IDs must be unique and mapped. Translation/pivot and output components are bounded to +/-1000000, rotation to +/-36000 degrees, scale magnitudes to [0.000001,10000] with negatives allowed. Unmapped faces and seams are preserved. loop cut/inset interpolate within source faces; extrusion preserves caps and unfolds walls; bevel inherits inset faces and projects new bridge/cap islands. No automatic seam stitching/packing.",
            "loop_cut":"One cut through a complete quad strip or ring. position is in [0.00001,0.99999], measured from the seed edge's smaller endpoint ID and propagated across quads. Returns split edge mappings, face lineage, and selected connecting edges.",
            "loop_cut_multiple":"mesh.loop_cut_multiple inserts 1-64 evenly spaced cuts with normalized group slide. mesh.loop_cut_offset instead adds a signed object-local distance to each centered cut, using each crossed edge's own length. Zero offset matches centered cuts exactly. Crossing any strip boundary rejects the whole edit. The native editor supports hover seed placement and pre-commit pointer sliding.",
            "edge_slide":"mesh.slide_edges moves explicit complete existing quad loops or open chains ending at mesh boundaries by factor [-0.99,0.99]. Sign follows deterministic source-ID path orientation. Neighboring selected loops use reciprocal shared rails with consistent directions. IDs, UVs, face materials and selection remain stable; shape targets receive the same rail interpolation. Branches, partial interior chains, same-loop rail intersections, twisted rails and invalid resulting geometry reject atomically.",
            "topology_edit":"mesh.fill_holes caps explicit complete disjoint planar boundary loops (3-2048 selected edges). Convex caps stay ngons unless triangulate=true; concave/collinear caps are ear-clipped. Rejects incomplete, self-intersecting, coplanar-overlapping or nested loops. No grid fill or global surface intersection repair. Optional material_slot uses an existing zero-based object slot; absent uses fallback. mesh.triangulate_faces uses explicit unique face_ids, preserves UV/material/corner normals, and reports face_remap. Both are atomic, select resulting faces, and require removing shape keys first.",
            "command_schema":schemars::schema_for!(Command),
            "light_presets":"render.apply_light_preset requires studio, three_point, product or overcast. It atomically replaces only environment and named point lights, preserving camera, dimensions, samples, bounces and seed. Presets use fixed world-space positions around the scene origin and existing point-light/constant-environment rendering; they add no objects or new light types.",
            "writes":"Use project_id and expected_revision from scene.inspect. Commands are atomic as one undo step.",
            "bevel":"mesh.bevel edits source geometry; modifier.add_bevel adds a non-destructive bevel with optional edge_mask or vertex_mask. Both masks empty means all edges; never populate both. Masks use unique IDs in the mesh entering that stack position, independent of current selection. Commands canonicalize/sort references. Edge bevel requires closed manifold geometry, segments in [1,16], profile in [0.05,0.95] (.5 circular); rounded all-edge input requires convex non-coplanar edges. Vertex bevel/masks require segments=1/profile=.5. Reduce width on overlap errors. modifier.apply collapses the stack prefix through the given ID for an explicit viewport/render target.",
            "bevel_options":"mesh.bevel_options and mesh.bevel_edges_options add miter (auto/patch/sharp), clamp_overlap (default false), and optional profile_curve, returning BevelApplied with change, requested_width, effective_width and clamped. Auto/Patch retain the existing corner patch; Sharp uses the selected-plane corner intersection where valid. Clamp reduces width for supported local overlap conditions; invalid settings, unsupported geometry, missing IDs and exhausted allocators still fail atomically. modifier.add_bevel_options persists these settings and boundary_mode in schema 18. Closed-only vertex-mask bevel requires auto, clamp_overlap=false and no curve. Concave/saddle miters and global intersection guarantees remain unsupported.",
            "rolled_sheet_rim":"mesh.roll_boundary_edge extends one supporting edge of a single planar polygon into an open quarter-round lip; radius > 0.000001, 1–16 segments, side along_normal or against_normal. Returns TopologyChanged with the new lip selected.",
            "bevel_open_surfaces":"mesh.bevel_boundary_vertices trims selected convex planar connected boundary fans inside the existing surface with scalar/custom profiles and optional local overlap clamping. mesh.bevel_edges_open bevels selected convex non-coplanar two-face edges while preserving existing open borders; one-face boundary edges reject. Both return BevelApplied width metadata. Bevel modifier boundary_mode defaults to closed_only; boundary_vertices requires an explicit vertex mask, open_interior_edges requires an explicit edge mask. Schemas 1-17 migrate to closed_only in memory. See docs/MODELING_BEVEL_BOUNDARY.md.",
            "bevel_profile_curve":"profile_curve is null or 2-17 normalized [a,b] setback coefficient samples from [1,0] to [0,1], with segments equal to sample count minus one. Factors must be finite in [0,1], a strictly decreasing and b strictly increasing; consecutive turns must be strictly clockwise. Collinear interior samples and nonconvex profiles reject before allocation. An absent curve preserves the exact scalar profile solver. Coefficients use the source half-edge in canonical lower-to-higher endpoint direction, so reversed input endpoints do not flip an asymmetric profile. See docs/MODELING_BEVEL.md.",
            "mirror":"modifier.add_mirror duplicates evaluated object-local geometry across X, Y, or Z. bisect keeps the positive half before reflection; merge reuses vertices within merge_distance on the plane; clipping snaps plane vertices and rejects negative-side source geometry unless bisect is enabled. The modifier has independent viewport/render visibility and remains non-destructive.",
            "array":"modifier.add_array duplicates evaluated object-local geometry count times. offset is a constant per-copy translation; object_offset is a repeated local Transform step for translation, rotation, and scale. The modifier has independent viewport/render visibility and remains non-destructive.",
            "solidify":"modifier.add_solidify builds a validated shell with thickness and offset. Boundary half-edges receive connecting triangles; closed inputs produce inner and outer shells. The modifier has independent viewport/render visibility and remains non-destructive.",
            "subdivision":"modifier.add_subdivision evaluates bounded Catmull-Clark levels with separate viewport/render settings. It preserves boundary creases, emits fresh evaluated component IDs, keeps per-face UV corners, and remains non-destructive. Generated quads may be non-planar and are triangulated deterministically for rendering.",
            "components":"mesh.select_vertices, mesh.select_edges, and mesh.select_faces persist explicit source IDs. selection.save_set/apply_set/delete_set persist one named non-empty vertex, edge, or face selection; selection.sets reads them. Topology edits retire sets containing removed IDs. mesh.delete_vertices removes incident faces and unused vertices; mesh.delete_edges removes incident faces; mesh.delete_faces removes exactly those faces. Results report removed faces, edges, and vertices. Re-query IDs after topology edits; shape keys reject deletion.",
            "diagnostics":"mesh.diagnostics accepts exactly one object_id or raw mesh. Reports distinguish editable planar-tool validity from renderable validity, with deterministic findings, affected component IDs, and repair suggestions. Boundaries, isolated vertices, and renderable non-planar faces are warnings. Distant surface intersections are not checked.",
            "animation":"animation.set_frame selects a deterministic scene frame. animation.set_settings persists playback range and frame rate. Transform and shape-key tracks support linear and stepped interpolation. Shape keys store object-local vertex positions and independently keyed weights; evaluated shape keys run before modifiers. Use scene.evaluate or project.render/project.render_range with an optional frame.",
            "property_animation":"Schema 20 persists typed modifier and shared-material property tracks. animation.set_property_keyframe, insert_property_keyframe, remove_property_keyframe and clear_property_track share PropertyTarget. Finite scalar and scene-linear RGB values support linear/step interpolation; integer and boolean modifier properties require step. Keys clamp to endpoints outside their range; clearing the last key restores the base property. scene.inspect, scene.object and scene.material expose tracks and evaluated values; scene.material accepts an optional frame. Modifier target deletion removes its tracks; material rename retargets tracks and material deletion removes them. Animated modifier prefix Apply rejects until tracks are explicitly cleared; evaluated Attach bake clears baked object tracks. Geometry is validated at frame 0/current frame and each explicit evaluation, without a continuous-validity guarantee. glTF samples properties at the current frame and reports that property tracks are omitted.",
            "simple_deform":"Schema 21 adds modifier.add_simple_deform with bend/twist/taper modes and x/y/z axes. angle_degrees is finite [-3600,3600], factor finite [-1000,1000], length [0.000001,1000000], origin components finite with absolute value <=100000000. Cyclic right-handed frames are X=(y,z,x), Y=(z,x,y), Z=(x,y,z), after subtracting origin. Axial w/length is never clamped or bbox-normalized. Taper radial scale <=1e-6 and Bend determinant <=1e-6 reject atomically; zero active amount is an exact identity. Authored normals use inverse-transpose Jacobians and survive muted/hidden evaluation. Existing mesh validation is unchanged; dense/triangulated sources may be required. Angle/factor scalar tracks use linear or step interpolation. Future invalid geometry reports modifier diagnostics; glTF samples current-frame geometry with explicit property-track/morph fallback warnings.",
            "render_jobs":"render.job.start starts a still or frame-range render against an immutable project snapshot and returns a UUID job_id immediately. Poll render.job.status for progress/result/error, or call render.job.cancel. Opt into push notifications with render.job.subscribe; the long-lived stdio service then emits render.job.progress notifications until render.job.unsubscribe or disconnect. Job output uses the same PNG/linear OpenEXR and reproducibility metadata as synchronous rendering; jobs are retained for a bounded period.",
            "limits":{"geometry":"planar convex editable polygons; manifold or boundary meshes; quad loop cut and rail-constrained edge slide","loop_cut":"quad strips and rings only; 1-64 cuts; distance is object-local; boundary crossings reject without clamping; no falloff or non-quad traversal","modifiers":"bevel, mirror, array, solidify, Catmull-Clark subdivision, weighted normal, XForm, and Simple Deform stacks with visibility, reorder, edit, remove and prefix apply; Bevel masks resolve IDs at their stack position; Mirror uses an object-local axis and positive-half bisect; Array uses local linear/object transform steps; Solidify triangulates shell surfaces and closes boundary edges; Subdivision supports levels 0-4 with separate viewport/render levels; Weighted Normal blends authored corner normals; XForm transforms them; Simple Deform applies explicit object-local Bend/Twist/Taper with authored axis/origin/length and inverse-transpose normals; coarse faces may require densification or triangulation; no bbox normalization or topology generation; session-only evaluated geometry cache reuses unchanged modifier prefixes; no GPU or cross-object cache yet","selection_sets":"named source component sets support one object and one component kind; stale IDs invalidate the whole set; evaluated IDs and multi-object sets are not supported yet","renderer":"deterministic CPU direct-light path tracer; triangles, opaque PBR, point lights, environment, thin-lens depth of field, bounded display PNG or scene-linear RGB float32 OpenEXR output; no denoiser","animation":"linear transform/shape-key/property interpolation; no constraints, graph editor, rigs, or NLA clips yet"}
        })),
        "command.registry" => {
            let p: RegistryParams = if request.params.is_null() {
                RegistryParams::default()
            } else {
                serde_json::from_value(request.params)?
            };
            crate::discover_commands(p.name.as_deref(), p.include_schemas)
        }
        "action.registry" => {
            let p: RegistryParams = if request.params.is_null() {
                RegistryParams::default()
            } else {
                serde_json::from_value(request.params)?
            };
            crate::discover_actions(p.name.as_deref())
        }
        "registry.discover" => {
            let p: RegistryParams = if request.params.is_null() {
                RegistryParams::default()
            } else {
                serde_json::from_value(request.params)?
            };
            crate::discover_registry(p.name.as_deref(), p.include_schemas)
        }
        "command.log" => {
            if !request.params.is_null() && request.params != json!({}) {
                return Err(EzeeError::InvalidArgument(
                    "command.log accepts no parameters; use command.log.save or command.log.replay"
                        .into(),
                ));
            }
            Ok(serde_json::to_value(scene.command_log_file()?)?)
        }
        "command.log.save" => {
            let p: CommandLogSaveParams = serde_json::from_value(request.params)?;
            guard(scene, p.project_id, p.expected_revision)?;
            let log = scene.save_command_log(&p.path, p.overwrite)?;
            Ok(
                json!({"path":p.path,"project_id":scene.project_id,"revision":scene.revision,
                "digest":scene.digest()?,"entries":log.entries.len(),"version":log.version}),
            )
        }
        "command.log.replay" => {
            let p: CommandLogReplayParams = serde_json::from_value(request.params)?;
            guard(scene, p.project_id, p.expected_revision)?;
            Ok(serde_json::to_value(
                scene.replay_command_log(&p.log, p.dry_run)?,
            )?)
        }
        "scene.inspect" => scene.summary(),
        "scene.summary" => {
            let params = if request.params.is_null() {
                json!({})
            } else {
                request.params
            };
            let p: crate::SceneSummaryParams = serde_json::from_value(params)?;
            Ok(serde_json::to_value(scene.compact_summary(&p)?)?)
        }
        "scene.snapshot" => {
            let params = if request.params.is_null() {
                json!({})
            } else {
                request.params
            };
            let p: crate::SceneSnapshotParams = serde_json::from_value(params)?;
            Ok(serde_json::to_value(scene.wireframe_snapshot(&p)?)?)
        }
        "selection.sets" => {
            if !request.params.is_null() && request.params != json!({}) {
                return Err(EzeeError::InvalidArgument(
                    "selection.sets accepts no parameters".into(),
                ));
            }
            Ok(json!({"sets": scene.selection_sets()}))
        }
        "project.assets" => Ok(
            json!({"project_path":scene.project_path(),"assets":scene.load_assets().diagnostics}),
        ),
        "project.render" => {
            let p: RenderParams = serde_json::from_value(request.params)?;
            let settings = p.settings.unwrap_or_else(|| scene.render_settings.clone());
            let frame = p.frame.unwrap_or(scene.current_frame);
            Ok(serde_json::to_value(crate::render_to_path_at(
                scene,
                &settings,
                frame,
                std::path::Path::new(&p.path),
                p.overwrite,
                &crate::RenderControl::default(),
            )?)?)
        }
        "project.render_range" => {
            let p: RenderRangeParams = serde_json::from_value(request.params)?;
            let settings = p.settings.unwrap_or_else(|| scene.render_settings.clone());
            let start = p.start.unwrap_or(scene.animation_settings.frame_start);
            let end = p.end.unwrap_or(scene.animation_settings.frame_end);
            let step = p.step.unwrap_or(1.0);
            std::fs::create_dir_all(&p.output_dir)?;
            let control = crate::RenderControl::default();
            let frames = crate::render_range_to_directory(
                scene,
                &settings,
                start,
                end,
                step,
                std::path::Path::new(&p.output_dir),
                p.format,
                p.overwrite,
                &control,
            )?;
            Ok(
                json!({"output_dir":p.output_dir,"start":start,"end":end,"step":step,"frames":frames}),
            )
        }
        "render.job.start" => {
            let value = request.params;
            let is_range = value.get("output_dir").is_some();
            if is_range {
                let p: RenderRangeParams = serde_json::from_value(value)?;
                let settings = p.settings.unwrap_or_else(|| scene.render_settings.clone());
                let start = p.start.unwrap_or(scene.animation_settings.frame_start);
                let end = p.end.unwrap_or(scene.animation_settings.frame_end);
                let step = p.step.unwrap_or(1.0);
                let receipt = jobs.start_range_with_format_receipt(
                    scene.clone(),
                    settings,
                    p.output_dir,
                    start,
                    end,
                    step,
                    p.overwrite,
                    p.format,
                )?;
                Ok(serde_json::to_value(receipt)?)
            } else {
                let p: RenderParams = serde_json::from_value(value)?;
                let settings = p.settings.unwrap_or_else(|| scene.render_settings.clone());
                let frame = p.frame.unwrap_or(scene.current_frame);
                let receipt =
                    jobs.start_still_receipt(scene.clone(), settings, frame, p.path, p.overwrite)?;
                Ok(serde_json::to_value(receipt)?)
            }
        }
        "render.job.status" => {
            let p: RenderJobParams = serde_json::from_value(request.params)?;
            Ok(serde_json::to_value(jobs.status(p.job_id)?)?)
        }
        "render.job.cancel" => {
            let p: RenderJobParams = serde_json::from_value(request.params)?;
            Ok(serde_json::to_value(jobs.cancel(p.job_id)?)?)
        }
        "render.job.subscribe" => {
            let _: RenderJobSubscriptionParams = serde_json::from_value(request.params)?;
            Ok(json!({
                "subscribed": true,
                "notification": "render.job.progress",
                "event_schema": schemars::schema_for!(crate::RenderJobEvent),
            }))
        }
        "render.job.unsubscribe" => {
            let _: RenderJobSubscriptionParams = serde_json::from_value(request.params)?;
            Ok(json!({"subscribed": false}))
        }
        "project.export_gltf" => {
            #[derive(Deserialize, schemars::JsonSchema)]
            #[serde(deny_unknown_fields)]
            struct ExportParams {
                path: String,
            }
            let p: ExportParams = serde_json::from_value(request.params)?;
            let report = scene.export_gltf(&p.path)?;
            Ok(serde_json::to_value(report)?)
        }
        "project.import_gltf" => {
            #[derive(Deserialize, schemars::JsonSchema)]
            #[serde(deny_unknown_fields)]
            struct ImportParams {
                #[schemars(with = "String")]
                project_id: Uuid,
                expected_revision: u64,
                path: String,
            }
            let p: ImportParams = serde_json::from_value(request.params)?;
            guard(scene, p.project_id, p.expected_revision)?;
            let report = scene.import_gltf(&p.path)?;
            Ok(json!({
                "project_id": scene.project_id,
                "revision": scene.revision,
                "digest": scene.digest()?,
                "report": report,
            }))
        }
        "project.import_obj" => {
            let p: ObjImportParams = serde_json::from_value(request.params)?;
            guard(scene, p.project_id, p.expected_revision)?;
            let report = scene.import_obj_with_options(&p.path, &p.options)?;
            Ok(json!({
                "project_id": scene.project_id,
                "revision": scene.revision,
                "digest": scene.digest()?,
                "report": report,
            }))
        }
        "scene.material" => {
            let p: MaterialParams = serde_json::from_value(request.params)?;
            let material = scene
                .materials()
                .get(&p.name)
                .ok_or_else(|| EzeeError::MaterialNotFound(p.name.clone()))?;
            let object_ids: Vec<_> = scene
                .objects()
                .values()
                .filter(|o| {
                    o.material.as_deref() == Some(&p.name)
                        || o.material_slots.iter().any(|slot| slot == &p.name)
                })
                .map(|o| o.id)
                .collect();
            let frame = p.frame.unwrap_or(scene.current_frame);
            let tracks: Vec<_> = scene
                .material_property_tracks()
                .iter()
                .filter(|track| track.material == p.name)
                .collect();
            Ok(
                json!({"material":material,"evaluated_material":scene.material_at(&p.name, frame)?,"property_tracks":tracks,"frame":frame,"object_ids":object_ids}),
            )
        }
        "scene.evaluate" => {
            let p: EvaluateParams = serde_json::from_value(request.params)?;
            let frame = p.frame.unwrap_or(scene.current_frame);
            let mesh = scene.evaluate_object_at(p.object_id, p.target, frame)?;
            Ok(
                json!({"object_id":p.object_id,"target":p.target,"frame":frame,"dependency_key":scene.evaluation_key_at(p.object_id, p.target, frame)?,"stats":mesh.validate_renderable()?,"mesh":mesh}),
            )
        }
        "mesh.diagnostics" => {
            let p: crate::MeshDiagnosticsParams = serde_json::from_value(request.params)?;
            Ok(serde_json::to_value(p.inspect(scene)?)?)
        }
        "scene.object" | "mesh.edges" => {
            let p: ObjectParams = serde_json::from_value(request.params)?;
            let object = scene.object(p.object_id)?;
            if request.method == "mesh.edges" {
                Ok(json!({"object_id":p.object_id,"edges":object.mesh.edges()?}))
            } else {
                let mut result = serde_json::to_value(object)?;
                result["modifier_property_tracks"] = json!(object.modifier_property_tracks);
                result["evaluated_modifiers"] = json!(object
                    .modifiers
                    .iter()
                    .map(|modifier| object.modifier_at(modifier.id(), scene.current_frame))
                    .collect::<Result<Vec<_>>>()?);
                result["frame"] = json!(scene.current_frame);
                Ok(result)
            }
        }
        "command.execute" => {
            let p: ExecuteParams = serde_json::from_value(request.params)?;
            let result: Execution = scene.execute_batch_from(
                p.project_id,
                p.expected_revision,
                p.commands,
                p.dry_run,
                p.origin
                    .unwrap_or_else(|| crate::CommandOrigin::new("json-rpc", "command.execute")),
            )?;
            Ok(serde_json::to_value(result)?)
        }
        "history.undo" | "history.redo" => {
            let p: HistoryParams = serde_json::from_value(request.params)?;
            guard(scene, p.project_id, p.expected_revision)?;
            let origin = p
                .origin
                .unwrap_or_else(|| crate::CommandOrigin::new("json-rpc", &request.method));
            let label = if request.method == "history.undo" {
                scene.undo_from(origin)?
            } else {
                scene.redo_from(origin)?
            };
            Ok(json!({"label":label,"revision":scene.revision,"digest":scene.digest()?}))
        }
        "project.save" | "project.open" => {
            let p: PathParams = serde_json::from_value(request.params)?;
            guard(scene, p.project_id, p.expected_revision)?;
            if request.method == "project.save" {
                scene.save_as(&p.path)?;
            } else {
                *scene = Scene::open(&p.path)?;
            }
            Ok(
                json!({"project_id":scene.project_id,"revision":scene.revision,"path":p.path,"digest":scene.digest()?}),
            )
        }
        _ => unreachable!("method already checked"),
    }
}

fn error(id: Value, code: i32, error: EzeeError) -> Response {
    Response {
        jsonrpc: "2.0",
        id,
        result: None,
        error: Some(RpcError {
            code,
            message: error.to_string(),
            data: error.info(),
        }),
    }
}
