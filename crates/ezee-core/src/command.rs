use crate::{
    AnimationAction, AnimationClip, AnimationSettings, ComponentId, EdgeRef, EvaluationTarget,
    FaceUv, KnifeCut, Material, MirrorAxis, Modifier, ModifierId, ObjectId, RenderSettings,
    ShapeKey, ShapeKeyId, ShapeKeyVertex, Transform, TransformKeyframe,
};
use serde::{Deserialize, Serialize};

fn default_primitive_segments() -> u32 {
    1
}

fn default_cylinder_segments() -> u32 {
    32
}

fn default_sphere_rings() -> u32 {
    16
}

fn default_true() -> bool {
    true
}

fn default_simple_deform_name() -> String {
    "Simple Deform".into()
}

fn default_simple_deform_angle() -> f32 {
    45.0
}

fn default_simple_deform_length() -> f32 {
    2.0
}

fn is_zero_f32(value: &f32) -> bool {
    *value == 0.0
}

fn default_uv_scale() -> [f32; 2] {
    [1.0; 2]
}

fn default_uv_pack_padding() -> f32 {
    0.04
}

fn rim_radius_schema(gen: &mut schemars::gen::SchemaGenerator) -> schemars::schema::Schema {
    let mut schema = gen.subschema_for::<f32>().into_object();
    schema.number().exclusive_minimum = Some(0.000001);
    schema.into()
}

fn default_connect_segments() -> u32 {
    1
}

/// One explicit final base transform used by the atomic multi-object
/// transform command. Keeping final TRS values on the wire avoids ambiguous
/// matrix decomposition when selected objects have different source scales.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ObjectTransformUpdate {
    pub object_id: ObjectId,
    pub transform: Transform,
}

/// Endpoints for a deterministic shortest path on source topology.
///
/// Vertex paths traverse source mesh edges. Edge paths traverse the derived
/// edge adjacency graph, where two edges are adjacent when they share a
/// source vertex. The command selects the endpoint-inclusive path.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum ShortestPathEndpoints {
    Vertices {
        start: ComponentId,
        end: ComponentId,
    },
    Edges {
        start: EdgeRef,
        end: EdgeRef,
    },
}

// Names, argument types, documentation, and result contracts are defined
// together. Serde, JSON Schema, command labels, and discovery share this source.
macro_rules! define_commands {
    ($(
        $name:literal => $variant:ident $( {
            $( $(#[$field_meta:meta])* $field:ident: $field_type:ty ),* $(,)?
        } )?,
        $category:literal, $summary:literal, $context:literal, $result:literal, $docs:literal;
    )*) => {
        #[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
        #[serde(tag = "command", content = "args", deny_unknown_fields)]
        pub enum Command {
            $(
                #[doc = $summary]
                #[serde(rename = $name)]
                $variant $( { $( $(#[$field_meta])* $field: $field_type ),* } )?,
            )*
        }

        impl Command {
            pub fn name(&self) -> &'static str {
                match self {
                    $( Self::$variant { .. } => $name, )*
                }
            }
        }

        pub const COMMAND_DESCRIPTORS: &[crate::CommandDescriptor] = &[
            $( crate::CommandDescriptor {
                name: $name, version: 1, category: $category, summary: $summary,
                context: $context, mutates_scene: true, result: $result, docs: $docs,
            }, )*
        ];
    };
}

define_commands! {
    "mesh.detach_faces" => DetachFaces {
        object_id: ObjectId,
        #[schemars(length(min = 1))]
        face_ids: Vec<ComponentId>,
        name: String,
        #[serde(default)]
        copy: bool,
    },
    "modeling", "Move or copy selected source faces into a new object, retaining attributes and compatible animation.", "explicit source face IDs; copied modifier stacks must remain valid", "ObjectDetached", "docs/MODELING_OBJECT_COMBINE.md";
    "scene.attach_objects" => AttachObjects {
        target_object_id: ObjectId,
        #[schemars(length(min = 1))]
        object_ids: Vec<ObjectId>,
        #[serde(default)]
        bake_evaluated: bool,
        #[serde(default)]
        evaluation_target: EvaluationTarget,
    },
    "modeling", "Attach explicit source objects into a target, remapping components and preserving current-frame placement.", "source objects are removed; evaluated bake explicitly freezes all inputs", "ObjectsAttached", "docs/MODELING_OBJECT_COMBINE.md";
    "mesh.boolean_union_disjoint" => BooleanUnionDisjoint {
        target_object_id: ObjectId,
        operand_object_id: ObjectId,
    },
    "modeling", "Create a conservative disconnected union of two separated closed solids.", "two distinct identity-transform source objects with matching material assignments; intersecting, touching, animated, modified, or shape-key operands are rejected", "BooleanUnionApplied", "docs/acceptance/BOOLEAN_API_PARITY_PLAN.md";
    "mesh.boolean_boxes" => BooleanBoxes {
        target_object_id: ObjectId,
        operand_object_id: ObjectId,
        operation: crate::BooleanBoxOperation,
    },
    "modeling", "Apply union, intersection, or ordered difference to two axis-aligned box solids.", "exact eight-corner six-quad boxes with identity object transforms and matching materials; target remains, operand is removed; empty and ambiguous contact results reject atomically", "BooleanBoxesApplied", "docs/MODELING_BOOLEAN_BOXES.md";
    "mesh.dissolve_edges" => DissolveEdges {
        object_id: ObjectId,
        #[schemars(length(min = 1))]
        edges: Vec<EdgeRef>,
    },
    "modeling", "Dissolve explicit interior edges into compatible planar face regions.", "source interior edges; simple planar regions with compatible corner attributes", "TopologyChanged", "docs/MODELING_DISSOLVE.md";
    "mesh.dissolve_vertices" => DissolveVertices {
        object_id: ObjectId,
        #[schemars(length(min = 1))]
        vertex_ids: Vec<ComponentId>,
    },
    "modeling", "Dissolve explicit vertices and their complete planar face fans.", "source vertices; simple planar regions with at least three retained boundary corners", "TopologyChanged", "docs/MODELING_DISSOLVE.md";
    "mesh.fill_holes" => FillHoles {
        object_id: ObjectId,
        /// Complete, disjoint source boundary loops; never inferred from empty input.
        #[schemars(length(min = 3, max = 2048))]
        edges: Vec<EdgeRef>,
        /// Convex caps stay ngons unless requested; concave/collinear caps use triangles.
        #[serde(default)]
        triangulate: bool,
        /// Optional zero-based object material slot; None uses the object fallback.
        #[serde(default)]
        material_slot: Option<u32>,
    },
    "mesh", "Cap selected planar boundary loops, triangulating concave caps.", "complete boundary loops in one source mesh", "TopologyChanged", "docs/MODELING_TOPOLOGY.md";
    "mesh.triangulate_faces" => TriangulateFaces {
        object_id: ObjectId,
        #[schemars(length(min = 1))]
        face_ids: Vec<ComponentId>,
    },
    "mesh", "Triangulate explicit source faces while preserving corner attributes.", "source face selection", "TopologyChanged", "docs/MODELING_TOPOLOGY.md";
    "mesh.quadrangulate_faces" => QuadrangulateFaces {
        object_id: ObjectId,
        #[schemars(length(min = 2))]
        face_ids: Vec<ComponentId>,
    },
    "modeling", "Pair compatible selected triangles into convex planar quads deterministically.", "explicit source triangle faces; shape keys must be removed first", "TopologyChanged", "docs/MODELING_QUADRANGULATE.md";
    "mesh.knife" => Knife {
        object_id: ObjectId,
        #[schemars(length(min = 1, max = 2048))]
        cuts: Vec<KnifeCut>,
    },
    "modeling", "Cut explicit source faces between vertices or fractional edge points, sharing intersections and splitting incident neighbors safely.", "convex planar source faces; boundary-to-boundary cuts may intersect; shape keys must be removed first", "TopologyChanged", "docs/MODELING_KNIFE.md";
    "scene.create_cube" => CreateCube { name: String, size: f32 },
    "scene", "Create a cube primitive.", "scene", "ObjectCreated", "docs/AGENT_API.md#python";
    "scene.create_plane" => CreatePlane {
        name: String,
        width: f32,
        length: f32,
        #[serde(default = "default_primitive_segments")]
        #[schemars(range(min = 1, max = 64))]
        segments_x: u32,
        #[serde(default = "default_primitive_segments")]
        #[schemars(range(min = 1, max = 64))]
        segments_y: u32,
    },
    "scene", "Create a centered XY plane primitive.", "scene", "ObjectCreated", "docs/MODELING_PRIMITIVES.md";
    "scene.create_cylinder" => CreateCylinder {
        name: String,
        radius: f32,
        depth: f32,
        #[serde(default = "default_cylinder_segments")]
        #[schemars(range(min = 3, max = 128))]
        segments: u32,
        #[serde(default = "default_primitive_segments")]
        #[schemars(range(min = 1, max = 64))]
        height_segments: u32,
        #[serde(default = "default_true")]
        capped: bool,
    },
    "scene", "Create a centered Z-up cylinder primitive.", "scene", "ObjectCreated", "docs/MODELING_PRIMITIVES.md";
    "scene.create_uv_sphere" => CreateUvSphere {
        name: String,
        radius: f32,
        #[serde(default = "default_cylinder_segments")]
        #[schemars(range(min = 3, max = 128))]
        segments: u32,
        #[serde(default = "default_sphere_rings")]
        #[schemars(range(min = 2, max = 64))]
        rings: u32,
    },
    "scene", "Create a centered UV sphere primitive.", "scene", "ObjectCreated", "docs/MODELING_PRIMITIVES.md";
    "scene.import_data" => ImportSceneData { data: crate::ImportedGltf },
    "scene", "Append resolved interchange scene data in one replayable transaction.", "scene", "SceneImported", "docs/INTERCHANGE.md";
    "scene.select_object" => SelectObject { id: ObjectId },
    "scene", "Select one object by stable ID.", "scene", "Changed", "docs/AGENT_API.md#python";
    "scene.select_objects" => SelectObjects {
        object_ids: Vec<ObjectId>,
        operation: crate::ObjectSelectionOperation,
        #[serde(default)]
        active_object: Option<ObjectId>,
    },
    "scene", "Select multiple objects with deterministic replace, add, or subtract semantics.", "object mode; explicit stable object IDs", "Changed", "docs/MODELING_SELECTION_MULTI_OBJECT.md";
    "scene.clear_selection" => ClearSelection,
    "scene", "Clear the current selection.", "scene", "Changed", "docs/AGENT_API.md#python";
    "selection.modify_components" => ModifyComponentSelection {
        object_id: ObjectId,
        mode: crate::ComponentSelectionMode,
        operation: crate::SelectionOperation,
        #[serde(default)]
        seeds: crate::ComponentTargets,
    },
    "selection", "Select all, none, invert, grow, shrink, linked, boundary loops, edge loops or quad rings from explicit source seeds.", "one source object; boundary/loop/ring require edges", "Changed", "docs/MODELING_SELECTION.md";
    "selection.shortest_path" => ShortestPath {
        object_id: ObjectId,
        endpoints: ShortestPathEndpoints,
    },
    "selection", "Select the deterministic shortest source-topology path between two vertices or two edges.", "one source object; vertex or edge endpoint pair", "Changed", "docs/MODELING_SELECTION_SHORTEST_PATH.md";
    "selection.save_set" => SaveSelectionSet { name: String },
    "selection", "Save the current source component selection under a name.", "vertex, edge, or face component selection", "Changed", "docs/MODELING_SELECTION_SETS.md";
    "selection.apply_set" => ApplySelectionSet { name: String },
    "selection", "Apply a named source component selection.", "selection set with live source IDs", "Changed", "docs/MODELING_SELECTION_SETS.md";
    "selection.delete_set" => DeleteSelectionSet { name: String },
    "selection", "Delete a named source component selection.", "scene", "Changed", "docs/MODELING_SELECTION_SETS.md";
    "mesh.select_vertices" => SelectVertices {
        object_id: ObjectId,
        vertex_ids: Vec<ComponentId>,
    },
    "selection", "Persist a source vertex selection.", "explicit source IDs; native vertex component mode", "Changed", "docs/MODELING_DELETE.md";
    "mesh.select_faces" => SelectFaces {
        object_id: ObjectId,
        face_ids: Vec<ComponentId>,
    },
    "selection", "Persist a source face selection.", "explicit source IDs; native face component mode", "Changed", "docs/MODELING_LOOP_CUT.md";
    "mesh.select_edges" => SelectEdges {
        object_id: ObjectId,
        edges: Vec<EdgeRef>,
    },
    "selection", "Persist canonical source edge references.", "explicit source IDs; native edge component mode", "Changed", "docs/MODELING_LOOP_CUT.md";
    "scene.transform" => Transform {
        object_id: ObjectId,
        transform: Transform,
    },
    "scene", "Set an object's base transform.", "object mode", "Changed", "docs/AGENT_API.md#animation-and-deformation";
    "scene.transform_objects" => TransformObjects {
        #[schemars(length(min = 1))]
        updates: Vec<ObjectTransformUpdate>,
    },
    "scene", "Set multiple selected objects' base transforms atomically.", "object mode; explicit object IDs", "Changed", "docs/MODELING_TRANSFORMS.md";
    "scene.set_origin" => SetOrigin {
        object_id: ObjectId,
        pivot: [f32; 3],
    },
    "scene", "Move an object's local origin to an explicit mesh-local pivot while preserving world-space geometry.", "object mode; object must not have modifiers", "Changed", "docs/MODELING_TRANSFORMS.md";
    "scene.freeze_transforms" => FreezeTransforms {
        object_id: ObjectId,
        /// Explicitly replace transform animation with the sampled current-frame pose.
        #[serde(default)]
        bake_animation: bool,
    },
    "scene", "Freeze the current object pose into a final non-destructive Transform modifier.", "object mode; transform animation requires explicit bake_animation", "TransformsFrozen", "docs/TRANSFORM_FREEZE_RESET.md";
    "scene.reset_transforms" => ResetTransforms {
        object_id: ObjectId,
        /// Explicitly remove transform keys instead of leaving them to override identity.
        #[serde(default)]
        clear_animation: bool,
    },
    "scene", "Reset an object's base transform to identity without changing its source or modifier stack.", "object mode; transform animation requires explicit clear_animation", "TransformsReset", "docs/TRANSFORM_FREEZE_RESET.md";
    "scene.freeze_transform_channels" => FreezeTransformChannels {
        object_id: ObjectId,
        channels: crate::TransformChannels,
        #[serde(default)]
        bake_animation: bool,
    },
    "scene", "Freeze selected translation, rotation or scale channels while preserving the current world pose.", "object mode; nonempty channel mask; transform animation requires explicit bake_animation", "TransformChannelsFrozen", "docs/TRANSFORM_FREEZE_RESET.md";
    "scene.reset_transform_channels" => ResetTransformChannels {
        object_id: ObjectId,
        channels: crate::TransformChannels,
        #[serde(default)]
        clear_animation: bool,
    },
    "scene", "Reset selected translation, rotation or scale channels to identity while retaining other sampled channels.", "object mode; nonempty channel mask; transform animation requires explicit clear_animation", "TransformChannelsReset", "docs/TRANSFORM_FREEZE_RESET.md";
    "mesh.transform_components" => TransformComponents {
        object_id: ObjectId,
        targets: crate::ComponentTargets,
        transform: Transform,
        #[serde(default)]
        space: crate::TransformSpace,
        /// In the chosen space; absent uses the mean of unique source vertices.
        #[serde(default)]
        pivot: Option<[f32; 3]>,
    },
    "modeling", "Move, rotate or scale explicit source components without changing topology.", "vertex, edge or face components; local or world space", "GeometryChanged", "docs/MODELING_TRANSFORMS.md";
    "mesh.slide_edges" => SlideEdges {
        object_id: ObjectId,
        #[schemars(length(min = 1))]
        edges: Vec<EdgeRef>,
        /// Signed fraction of each adjacent rail, measured from the source pose.
        #[schemars(range(min = -0.99, max = 0.99))]
        factor: f32,
    },
    "modeling", "Slide existing edge loops along adjacent quad rails without changing topology.", "complete source edge loops or boundary-ended chains with two quad rails per vertex", "GeometryChanged", "docs/MODELING_EDGE_SLIDE.md";
    "mesh.merge_vertices" => MergeVertices {
        object_id: ObjectId,
        vertex_ids: Vec<ComponentId>,
        #[schemars(range(min = 0.0000001, max = 1000.0))]
        distance: f32,
    },
    "modeling", "Merge selected source vertices within a distance.", "explicit source vertex IDs; native vertex component mode", "TopologyChanged", "docs/MODELING_DELETE.md";
    "scene.delete" => Delete { object_id: ObjectId },
    "scene", "Delete an object.", "scene", "Changed", "docs/AGENT_API.md#python";
    "scene.duplicate" => Duplicate { object_id: ObjectId },
    "scene", "Duplicate an object and its source data.", "scene", "ObjectCreated", "docs/AGENT_API.md#python";
    "scene.hide" => Hide { object_id: ObjectId, hidden: bool },
    "scene", "Set object visibility.", "scene", "Changed", "docs/AGENT_API.md#python";
    "scene.rename" => Rename { object_id: ObjectId, name: String },
    "scene", "Rename an object.", "scene", "Changed", "docs/AGENT_API.md#python";
    "mesh.extrude" => Extrude {
        object_id: ObjectId,
        face_ids: Vec<ComponentId>,
        distance: f32,
    },
    "modeling", "Extrude a selected face region.", "explicit source IDs; native face component mode", "TopologyChanged", "docs/MODELING_LOOP_CUT.md";
    "mesh.extrude_options" => ExtrudeOptions {
        object_id: ObjectId,
        face_ids: Vec<ComponentId>,
        distance: f32,
        /// When true, each face gets its own cap and normal; false uses shared region extrusion.
        #[serde(default)]
        individual: bool,
        /// Optional explicit direction in object-local space. Omit it to use source face normals.
        #[serde(default)]
        direction: Option<[f32; 3]>,
    },
    "modeling", "Extrude selected faces with region, individual, normal, or explicit-direction behavior.", "explicit source face IDs; native face component mode", "TopologyChanged", "docs/MODELING_EXTRUDE_INSET.md";
    "mesh.extrude_to_target" => ExtrudeToTarget {
        object_id: ObjectId,
        face_id: ComponentId,
        /// Object-local point whose signed normal projection determines distance.
        target: [f32; 3],
    },
    "modeling", "Extrude exactly one planar face toward an object-local target point along its normal.", "exactly one planar source face; finite target point; tangential target offset is ignored", "TopologyChanged", "docs/MODELING_EXTRUDE_TO_TARGET.md";
    "mesh.flip_normals" => FlipNormals {
        object_id: ObjectId,
        #[schemars(length(min = 1))]
        face_ids: Vec<ComponentId>,
    },
    "modeling", "Reverse the winding and derived normal direction of selected source faces.", "explicit source face IDs; the selected region must have no unselected shared boundary edges", "GeometryChanged", "docs/MODELING_NORMALS.md";
    "mesh.recalculate_normals" => RecalculateNormals { object_id: ObjectId },
    "modeling", "Recompute authored per-corner normals from the current source topology.", "source mesh object; topology, UVs, selection, and component IDs remain unchanged", "GeometryChanged", "docs/MODELING_NORMALS.md";
    "mesh.align_normals" => AlignNormals {
        object_id: ObjectId,
        #[schemars(length(min = 1))]
        face_ids: Vec<ComponentId>,
        /// Face whose geometric normal supplies the target orientation.
        reference_face_id: ComponentId,
    },
    "modeling", "Align selected source face normals to an explicit reference face.", "explicit source face IDs and a source reference face; winding and UV corner order may change", "GeometryChanged", "docs/MODELING_NORMALS.md";
    "mesh.mirror" => Mirror {
        object_id: ObjectId,
        axis: MirrorAxis,
        #[serde(default)]
        merge: bool,
        #[serde(default)]
        clipping: bool,
        #[serde(default)]
        bisect: bool,
        #[serde(default = "crate::scene::default_mirror_merge_distance")]
        merge_distance: f32,
    },
    "modeling", "Destructively mirror the source mesh across an object-local axis.", "object mode; source modifiers and shape keys must be removed first", "TopologyChanged", "docs/MODELING_MIRROR.md";
    "mesh.inset" => Inset {
        object_id: ObjectId,
        face_ids: Vec<ComponentId>,
        amount: f32,
    },
    "modeling", "Inset selected convex faces by distance.", "explicit source IDs; native face component mode", "TopologyChanged", "docs/AGENT_API.md#python";
    "mesh.inset_options" => InsetOptions {
        object_id: ObjectId,
        face_ids: Vec<ComponentId>,
        /// Absolute scene-unit inset, or a fraction in (0,1) when percentage is true.
        amount: f32,
        #[serde(default)]
        percentage: bool,
        /// The editable kernel treats each selected source face independently when true.
        #[serde(default = "default_true")]
        individual: bool,
    },
    "modeling", "Inset selected convex faces by distance or percentage, optionally as individual faces.", "explicit source convex face IDs; native face component mode", "TopologyChanged", "docs/MODELING_EXTRUDE_INSET.md";
    "mesh.delete_faces" => DeleteFaces {
        object_id: ObjectId,
        face_ids: Vec<ComponentId>,
    },
    "modeling", "Delete selected faces and clean unused topology.", "explicit source IDs; native face component mode", "TopologyChanged", "docs/MODELING_DELETE.md";
    "mesh.delete_edges" => DeleteEdges {
        object_id: ObjectId,
        edges: Vec<EdgeRef>,
    },
    "modeling", "Delete edges and their incident faces.", "explicit source IDs; native edge component mode", "TopologyChanged", "docs/MODELING_DELETE.md";
    "mesh.delete_vertices" => DeleteVertices {
        object_id: ObjectId,
        vertex_ids: Vec<ComponentId>,
    },
    "modeling", "Delete vertices and incident topology.", "explicit source IDs; native vertex component mode", "TopologyChanged", "docs/MODELING_DELETE.md";
    "mesh.loop_cut" => LoopCut {
        object_id: ObjectId,
        edge: EdgeRef,
        /// Position starts at the seed's lower endpoint ID and propagates
        /// across quads, independently of canonical endpoint ordering.
        #[schemars(range(min = 0.00001, max = 0.99999))]
        position: f32,
    },
    "modeling", "Insert one cut through a quad strip or ring.", "explicit source edge; complete quad strip or ring", "TopologyChanged", "docs/MODELING_LOOP_CUT.md";
    "mesh.loop_cut_multiple" => LoopCutMultiple {
        object_id: ObjectId,
        edge: EdgeRef,
        /// Number of evenly spaced cuts to insert.
        #[schemars(range(min = 1, max = 64))]
        count: u32,
        /// Shift in fractions of one cut interval; zero keeps the cuts centered.
        #[schemars(range(min = -0.99, max = 0.99))]
        slide: f32,
    },
    "modeling", "Insert multiple evenly spaced cuts through a quad strip or ring.", "explicit source edge; complete quad strip or ring", "TopologyChanged", "docs/MODELING_LOOP_CUT.md";
    "mesh.loop_cut_offset" => LoopCutOffset {
        object_id: ObjectId,
        edge: EdgeRef,
        /// Number of evenly spaced cuts to insert.
        #[schemars(range(min = 1, max = 64))]
        count: u32,
        /// Signed object-local distance from each centered cut along the source edge.
        offset: f32,
    },
    "modeling", "Insert evenly spaced cuts with a signed absolute distance offset.", "explicit source edge; complete quad strip or ring", "TopologyChanged", "docs/MODELING_LOOP_CUT.md";
    "mesh.bridge_edge_loops" => BridgeEdgeLoops {
        object_id: ObjectId,
        edges: Vec<EdgeRef>,
        #[schemars(range(min = 1, max = 64))]
        spans: u32,
        twist: i32,
        #[schemars(range(min = 0.01, max = 10.0))]
        taper: f32,
    },
    "modeling", "Join two closed boundary loops with twist, spans and middle-ring taper.", "two disjoint source boundary loops; equal or unequal counts", "TopologyChanged", "docs/MODELING_BRIDGE.md";
    "mesh.connect_boundary_edges" => ConnectBoundaryEdges {
        object_id: ObjectId,
        #[schemars(length(min = 2, max = 2))]
        edges: Vec<EdgeRef>,
    },
    "modeling", "Connect exactly two selected boundary edges with one planar quad.", "two distinct open boundary edges from different faces; matching material and complete corner attributes", "TopologyChanged", "docs/MODELING_CONNECT.md";
    "mesh.connect_edges" => ConnectEdges {
        object_id: ObjectId,
        #[schemars(length(min = 2, max = 2048))]
        edges: Vec<EdgeRef>,
        /// Number of evenly spaced connecting cuts on each selected edge.
        #[serde(default = "default_connect_segments")]
        #[schemars(range(min = 1, max = 64))]
        segments: u32,
        /// Offset by a fraction of one cut interval, oriented across the selected set.
        #[serde(default)]
        #[schemars(range(min = -0.99, max = 0.99))]
        slide: f32,
    },
    "modeling", "Split explicitly selected source edges and connect across faces containing two selected edges.", "planar convex source faces; ambiguous faces with more than two selected edges reject; endpoint faces triangulate", "TopologyChanged", "docs/MODELING_CONNECT.md";
    "mesh.bevel" => Bevel {
        object_id: ObjectId,
        width: f32,
        #[schemars(range(min = 1, max = 16))]
        segments: u32,
        /// 0.5 is circular; lower is flatter, higher is fuller. One segment is flat.
        #[schemars(range(min = 0.05, max = 0.95))]
        profile: f32,
    },
    "modeling", "Bevel all source edges.", "closed convex manifold mesh", "TopologyChanged", "docs/MODELING_BEVEL.md";
    "mesh.bevel_edges" => BevelEdges {
        object_id: ObjectId,
        edges: Vec<EdgeRef>,
        /// Perpendicular setback distance in each incident source face.
        width: f32,
        #[schemars(range(min = 1, max = 16))]
        segments: u32,
        /// 0.5 is circular; lower is flatter, higher is fuller. One segment is flat.
        #[schemars(range(min = 0.05, max = 0.95))]
        profile: f32,
    },
    "modeling", "Bevel selected convex source edges.", "closed manifold edge selection", "TopologyChanged", "docs/MODELING_BEVEL.md";
    "mesh.bevel_options" => BevelOptions {
        object_id: ObjectId,
        width: f32,
        #[schemars(range(min = 1, max = 16))]
        segments: u32,
        #[schemars(range(min = 0.05, max = 0.95))]
        profile: f32,
        #[serde(default)]
        miter: crate::MiterMode,
        #[serde(default)]
        clamp_overlap: bool,
        /// Explicit normalized setback coefficients; 2..17 samples including
        /// [1,0] and [0,1], matching segments + 1. None uses scalar profile.
        #[serde(default)]
        #[schemars(length(min = 2, max = 17))]
        profile_curve: Option<Vec<[f32; 2]>>,
    },
    "modeling", "Bevel all source edges with miter, width clamping and optional sampled profile.", "closed manifold mesh; Sharp requires convex non-coplanar edges", "BevelApplied", "docs/MODELING_BEVEL.md";
    "mesh.bevel_edges_options" => BevelEdgesOptions {
        object_id: ObjectId,
        edges: Vec<EdgeRef>,
        width: f32,
        #[schemars(range(min = 1, max = 16))]
        segments: u32,
        #[schemars(range(min = 0.05, max = 0.95))]
        profile: f32,
        #[serde(default)]
        miter: crate::MiterMode,
        #[serde(default)]
        clamp_overlap: bool,
        /// Explicit normalized setback coefficients; 2..17 samples including
        /// [1,0] and [0,1], matching segments + 1. None uses scalar profile.
        #[serde(default)]
        #[schemars(length(min = 2, max = 17))]
        profile_curve: Option<Vec<[f32; 2]>>,
    },
    "modeling", "Bevel selected source edges with miter, width clamping and optional sampled profile.", "closed manifold convex non-coplanar edge selection", "BevelApplied", "docs/MODELING_BEVEL.md";
    "mesh.roll_boundary_edge" => RollBoundaryEdge {
        object_id: ObjectId,
        /// One free edge of a single planar polygon, identified by its endpoints.
        edge: EdgeRef,
        /// Quarter-circle radius in object-local units; must exceed 0.000001.
        #[schemars(schema_with = "rim_radius_schema")]
        radius: f32,
        #[schemars(range(min = 1, max = 16))]
        segments: u32,
        /// Bend toward or away from the face normal determined by its winding.
        side: crate::RolledRimSide,
    },
    "modeling", "Extend a free sheet edge into an open quarter-round rim; select its new outer edge.", "one supporting boundary edge of a single planar polygon; no shape keys", "TopologyChanged", "docs/MODELING_BEVEL_BOUNDARY.md";
    "mesh.bevel_edges_open" => BevelEdgesOpen {
        object_id: ObjectId,
        #[schemars(length(min = 1))]
        edges: Vec<EdgeRef>,
        width: f32,
        #[schemars(range(min = 1, max = 16))]
        segments: u32,
        #[schemars(range(min = 0.05, max = 0.95))]
        profile: f32,
        #[serde(default)]
        miter: crate::MiterMode,
        #[serde(default)]
        clamp_overlap: bool,
        #[serde(default)]
        #[schemars(length(min = 2, max = 17))]
        profile_curve: Option<Vec<[f32; 2]>>,
    },
    "modeling", "Bevel selected two-face convex edges while preserving existing open borders.", "manifold convex non-coplanar interior edges; boundary edges reject", "BevelApplied", "docs/MODELING_BEVEL_BOUNDARY.md";
    "mesh.bevel_boundary_vertices" => BevelBoundaryVertices {
        object_id: ObjectId,
        #[schemars(length(min = 1))]
        vertex_ids: Vec<ComponentId>,
        /// Setback distance along both boundary rays of each planar corner.
        width: f32,
        #[schemars(range(min = 1, max = 16))]
        segments: u32,
        #[schemars(range(min = 0.05, max = 0.95))]
        profile: f32,
        #[serde(default)]
        clamp_overlap: bool,
        #[serde(default)]
        #[schemars(length(min = 2, max = 17))]
        profile_curve: Option<Vec<[f32; 2]>>,
    },
    "modeling", "Chamfer or round selected convex planar boundary corners within the surface.", "connected planar boundary vertex fans with two boundary neighbors", "BevelApplied", "docs/MODELING_BEVEL_BOUNDARY.md";
    "mesh.bevel_vertices" => BevelVertices {
        object_id: ObjectId,
        vertex_ids: Vec<ComponentId>,
        /// Distance along every incident source edge, measured from its vertex.
        width: f32,
        #[schemars(range(min = 1, max = 1))]
        segments: u32,
        #[schemars(range(min = 0.5, max = 0.5))]
        profile: f32,
    },
    "modeling", "Bevel selected convex source vertices.", "closed manifold vertex selection", "TopologyChanged", "docs/MODELING_BEVEL.md";
    "mesh.uv_box_project" => UvBoxProject {
        object_id: ObjectId,
        tiles_per_meter: f32,
    },
    "uv", "Create deterministic box-projected UV0 corners.", "object mode", "Changed", "docs/TEXTURES_UV.md";
    "mesh.uv_set" => UvSet {
        object_id: ObjectId,
        faces: Vec<crate::FaceUv>,
    },
    "uv", "Replace explicit UV0 face corners.", "object mode", "Changed", "docs/TEXTURES_UV.md";
    "mesh.uv_transform" => UvTransform {
        object_id: ObjectId,
        /// Empty means all mapped UV0 faces; explicit unique IDs must be mapped.
        #[serde(default)]
        face_ids: Vec<ComponentId>,
        /// Finite UV offset components in [-1000000,1000000].
        #[serde(default)]
        translation: [f32; 2],
        /// Counterclockwise rotation in bottom-left UV space, after scaling.
        #[serde(default)]
        #[schemars(range(min = -36000, max = 36000))]
        rotation_degrees: f32,
        /// Component magnitudes in [0.000001,10000]; negative values mirror UVs.
        #[serde(default = "default_uv_scale")]
        scale: [f32; 2],
        /// Finite scale/rotation pivot components in [-1000000,1000000].
        #[serde(default)]
        pivot: [f32; 2],
    },
    "uv", "Translate, rotate and scale existing UV0 corners around a pivot.", "mapped source face IDs; empty means all mapped faces", "Changed", "docs/TEXTURES_UV.md";
    "mesh.uv_pack_grid" => UvPackGrid {
        object_id: ObjectId,
        /// Empty means every mapped UV0 face; explicit IDs must be mapped.
        #[serde(default)]
        face_ids: Vec<ComponentId>,
        /// Fraction of each grid cell reserved on every side.
        #[serde(default = "default_uv_pack_padding")]
        #[schemars(range(min = 0.0, max = 0.499999))]
        padding: f32,
    },
    "uv", "Pack existing UV0 faces into a deterministic, aspect-preserving grid.", "mapped source face IDs; empty means all mapped faces", "Changed", "docs/TEXTURES_UV_FULL.md";
    "mesh.uv_pack_islands" => UvPackIslands {
        object_id: ObjectId,
        /// Empty means all mapped islands; explicit unique IDs must include whole islands.
        #[serde(default)]
        face_ids: Vec<ComponentId>,
        /// Fraction of each grid cell reserved on every side. Islands scale uniformly.
        #[serde(default = "default_uv_pack_padding")]
        #[schemars(range(min = 0.0, max = 0.499999))]
        padding: f32,
    },
    "uv", "Pack complete connected UV0 islands as uniformly scaled units in a deterministic grid.", "mapped whole-island source face IDs; empty means all mapped faces; partial islands reject", "Changed", "docs/TEXTURES_UV_FULL.md";
    "mesh.uv_unwrap_conformal" => UvUnwrapConformal {
        object_id: ObjectId,
        /// Empty means all mapped UV0 charts; explicit unique IDs must include whole charts.
        #[serde(default)]
        face_ids: Vec<ComponentId>,
    },
    "uv", "Conformally flatten complete open disk UV0 charts with a deterministic LSCM solver.", "mapped whole-chart source face IDs; empty means all mapped faces; closed, pinched, partial, or folded charts reject", "Changed", "docs/TEXTURES_UV_FULL.md";
    "mesh.uv_clear" => UvClear { object_id: ObjectId },
    "uv", "Clear UV0 data.", "object mode", "Changed", "docs/TEXTURES_UV.md";
    "mesh.named_uv_set" => NamedUvSet {
        object_id: ObjectId,
        name: String,
        faces: Vec<FaceUv>,
    },
    "uv", "Create or replace an additional named UV set.", "object mode; name must not be UV0; each face must match current topology", "UvSetChanged", "docs/TEXTURES_UV_FULL.md";
    "mesh.named_uv_clear" => NamedUvClear {
        object_id: ObjectId,
        name: String,
    },
    "uv", "Remove an additional named UV set.", "object mode; named set must exist", "UvSetChanged", "docs/TEXTURES_UV_FULL.md";
    "mesh.named_uv_transform" => NamedUvTransform {
        object_id: ObjectId,
        name: String,
        /// Empty means every mapped face in the named set.
        #[serde(default)]
        face_ids: Vec<ComponentId>,
        #[serde(default)]
        translation: [f32; 2],
        #[serde(default)]
        #[schemars(range(min = -36000, max = 36000))]
        rotation_degrees: f32,
        #[serde(default = "default_uv_scale" )]
        scale: [f32; 2],
        #[serde(default)]
        pivot: [f32; 2],
    },
    "uv", "Translate, rotate and scale an additional named UV set.", "object mode; named set must exist; selected faces must be mapped", "UvSetChanged", "docs/TEXTURES_UV_FULL.md";
    "modifier.add_bevel" => AddBevel {
        object_id: ObjectId,
        name: String,
        width: f32,
        #[schemars(range(min = 1, max = 16))]
        segments: u32,
        /// 0.5 is circular; lower is flatter, higher is fuller. One segment is flat.
        #[schemars(range(min = 0.05, max = 0.95))]
        profile: f32,
        /// Explicit edges in this modifier's input mesh. Both masks empty means all edges.
        #[serde(default)]
        edge_mask: Vec<EdgeRef>,
        /// Explicit input vertices; requires segments=1 and profile=0.5. Cannot combine with edge_mask.
        #[serde(default)]
        vertex_mask: Vec<ComponentId>,
    },
    "modifier", "Append a non-destructive Bevel modifier.", "object mode", "ModifierChanged", "docs/MODELING_BEVEL.md";
    "modifier.add_bevel_options" => AddBevelOptions {
        object_id: ObjectId,
        name: String,
        width: f32,
        #[schemars(range(min = 1, max = 16))]
        segments: u32,
        #[schemars(range(min = 0.05, max = 0.95))]
        profile: f32,
        #[serde(default)]
        miter: crate::MiterMode,
        #[serde(default)]
        clamp_overlap: bool,
        /// Explicit normalized setback coefficients. Closed vertex masks require None.
        #[serde(default)]
        #[schemars(length(min = 2, max = 17))]
        profile_curve: Option<Vec<[f32; 2]>>,
        #[serde(default)]
        edge_mask: Vec<EdgeRef>,
        /// Closed vertex masks retain their original single-segment settings.
        #[serde(default)]
        vertex_mask: Vec<ComponentId>,
        /// Non-closed modes require their matching explicit mask.
        #[serde(default)]
        boundary_mode: crate::BevelBoundaryMode,
    },
    "modifier", "Append a Bevel modifier with miter, width clamping and optional sampled profile.", "object mode; vertex masks retain legacy settings", "ModifierChanged", "docs/MODELING_BEVEL.md";
    "modifier.add_mirror" => AddMirror {
        object_id: ObjectId,
        name: String,
        axis: MirrorAxis,
        #[serde(default)]
        merge: bool,
        #[serde(default)]
        clipping: bool,
        #[serde(default)]
        bisect: bool,
        #[serde(default = "crate::scene::default_mirror_merge_distance")]
        merge_distance: f32,
    },
    "modifier", "Append a non-destructive Mirror modifier.", "object mode", "ModifierChanged", "docs/MODELING_MODIFIERS.md";
    "modifier.add_array" => AddArray {
        object_id: ObjectId,
        name: String,
        #[schemars(range(min = 1, max = 1000))]
        count: u32,
        /// Constant object-local translation added for each successive copy.
        #[serde(default)]
        offset: [f32; 3],
        /// Object-space transform repeatedly applied for each successive copy.
        #[serde(default)]
        object_offset: Transform,
    },
    "modifier", "Append a non-destructive linear Array modifier.", "object mode", "ModifierChanged", "docs/MODELING_MODIFIERS.md";
    "modifier.add_solidify" => AddSolidify {
        object_id: ObjectId,
        name: String,
        #[schemars(range(min = 0.000001, max = 1000.0))]
        thickness: f32,
        #[schemars(range(min = -1.0, max = 1.0))]
        #[serde(default)]
        offset: f32,
    },
    "modifier", "Append a non-destructive Solidify shell modifier.", "object mode", "ModifierChanged", "docs/MODELING_MODIFIERS.md";
    "modifier.add_subdivision" => AddSubdivision {
        object_id: ObjectId,
        name: String,
        #[schemars(range(min = 0, max = 4))]
        #[serde(default)]
        levels: u32,
        #[schemars(range(min = 0, max = 4))]
        #[serde(default)]
        render_levels: u32,
    },
    "modifier", "Append a non-destructive Catmull-Clark subdivision modifier.", "object mode", "ModifierChanged", "docs/MODELING_MODIFIERS.md";
    "modifier.add_weighted_normal" => AddWeightedNormal {
        object_id: ObjectId,
        name: String,
        #[schemars(range(min = 0.0, max = 1.0))]
        #[serde(default = "crate::scene::default_weighted_normal_strength")]
        strength: f32,
    },
    "modifier", "Append an area-weighted normal modifier.", "object mode", "ModifierChanged", "docs/MODELING_MODIFIERS.md";
    "modifier.add_transform" => AddTransform {
        object_id: ObjectId,
        name: String,
        transform: Transform,
    },
    "modifier", "Append a topology-preserving Transform modifier with inverse-transpose normal handling.", "object mode; finite TRS with positive scale", "ModifierChanged", "docs/TRANSFORM_FREEZE_RESET.md";
    "modifier.add_simple_deform" => AddSimpleDeform {
        object_id: ObjectId,
        #[serde(default = "default_simple_deform_name")]
        name: String,
        #[serde(default)]
        mode: crate::SimpleDeformMode,
        #[serde(default)]
        axis: crate::SimpleDeformAxis,
        #[serde(default = "default_simple_deform_angle")]
        #[schemars(range(min = -3600.0, max = 3600.0))]
        angle_degrees: f32,
        #[serde(default)]
        #[schemars(range(min = -1000.0, max = 1000.0))]
        factor: f32,
        #[serde(default = "default_simple_deform_length")]
        #[schemars(range(min = 0.000001, max = 1000000.0))]
        length: f32,
        #[serde(default)]
        origin: [f32; 3],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limits: Option<[f32; 2]>,
        #[serde(default, skip_serializing_if = "is_zero_f32")]
        #[schemars(range(min = 0.0))]
        falloff: f32,
    },
    "modifier", "Append an explicit object-local Bend, Twist, or Taper modifier.", "object mode; finite authored origin and positive length", "ModifierChanged", "docs/SIMPLE_DEFORM.md";
    "modifier.add_boolean" => AddBoolean {
        object_id: ObjectId,
        name: String,
        operand_object_id: ObjectId,
        operation: crate::GeneralBooleanResultOperation,
        #[serde(default)]
        operand_material_slot: Option<u32>,
    },
    "modifier", "Append a live Boolean union, intersection or ordered difference modifier.", "distinct closed target/operand solids; valid acyclic references; unsupported contacts reject explicitly; cut faces use the chosen target material slot or target fallback", "ModifierChanged", "docs/MODELING_BOOLEAN.md";
    "modifier.set" => SetModifier {
        object_id: ObjectId,
        modifier: Modifier,
    },
    "modifier", "Replace one complete typed modifier.", "object mode", "ModifierChanged", "docs/MODIFIER_CATEGORIES.md#modifier-command-set";
    "modifier.remove" => RemoveModifier {
        object_id: ObjectId,
        modifier_id: ModifierId,
    },
    "modifier", "Remove one modifier by stable ID.", "object mode", "ModifierChanged", "docs/MODIFIER_CATEGORIES.md#modifier-command-remove";
    "modifier.move" => MoveModifier {
        object_id: ObjectId,
        modifier_id: ModifierId,
        index: usize,
    },
    "modifier", "Move a modifier to a stack index.", "object mode", "ModifierChanged", "docs/MODIFIER_CATEGORIES.md#modifier-command-move";
    "modifier.apply" => ApplyModifier {
        object_id: ObjectId,
        modifier_id: ModifierId,
        target: EvaluationTarget,
    },
    "modifier", "Apply a modifier stack prefix.", "object mode", "ModifierApplied", "docs/MODIFIER_CATEGORIES.md#modifier-command-apply";
    "material.create" => CreateMaterial { material: Material },
    "material", "Create a shared scene-linear PBR material.", "material inspector", "MaterialCreated", "docs/AGENT_API.md#shared-pbr-materials";
    "material.set" => SetMaterial { name: String, material: Material },
    "material", "Replace complete PBR material values.", "material inspector", "MaterialChanged", "docs/AGENT_API.md#shared-pbr-materials";
    "material.remove" => RemoveMaterial {
        name: String,
        #[serde(default)]
        unassign: bool,
    },
    "material", "Remove a material with explicit unassignment when needed.", "material inspector", "MaterialChanged", "docs/AGENT_API.md#shared-pbr-materials";
    "material.unassign" => UnassignMaterial { object_id: ObjectId },
    "material", "Return one object to viewport clay.", "object properties", "Changed", "docs/AGENT_API.md#shared-pbr-materials";
    "material.assign" => AssignMaterial {
        object_id: ObjectId,
        material: String,
    },
    "material", "Assign an existing material to an object.", "object properties", "Changed", "docs/AGENT_API.md#shared-pbr-materials";
    "material.add_slot" => AddMaterialSlot {
        object_id: ObjectId,
        material: String,
    },
    "material", "Append an existing material to an object's ordered face-slot list.", "object or face material workflow", "Changed", "docs/AGENT_API.md#shared-pbr-materials";
    "material.remove_slot" => RemoveMaterialSlot {
        object_id: ObjectId,
        slot: u32,
    },
    "material", "Remove one object material slot and clear or remap its face users.", "object or face material workflow", "Changed", "docs/AGENT_API.md#shared-pbr-materials";
    "material.assign_faces" => AssignFaceMaterial {
        object_id: ObjectId,
        face_ids: Vec<ComponentId>,
        slot: u32,
    },
    "material", "Assign one material slot to explicit source faces.", "face component mode", "Changed", "docs/AGENT_API.md#shared-pbr-materials";
    "material.clear_faces" => ClearFaceMaterial {
        object_id: ObjectId,
        face_ids: Vec<ComponentId>,
    },
    "material", "Clear explicit face slots and restore object fallback material.", "face component mode", "Changed", "docs/AGENT_API.md#shared-pbr-materials";
    "render.settings" => SetRenderSettings { settings: RenderSettings },
    "render", "Replace persisted camera, lights, and output settings.", "render panel", "Changed", "docs/RENDERING.md";
    "render.apply_light_preset" => ApplyLightPreset { preset: crate::LightPreset },
    "render", "Replace environment and point lights with a deterministic lighting preset.", "render panel; world-space lighting around the scene origin", "Changed", "docs/RENDERING.md";
    "animation.set_frame" => SetFrame { frame: f32 },
    "animation", "Set the current scene frame.", "timeline", "Changed", "docs/AGENT_API.md#animation-and-deformation";
    "animation.set_settings" => SetAnimationSettings { settings: AnimationSettings },
    "animation", "Set playback range and frame rate.", "timeline", "Changed", "docs/AGENT_API.md#animation-and-deformation";
    "animation.insert_transform_keyframe" => InsertTransformKeyframe { object_id: ObjectId, frame: f32 },
    "animation", "Insert or replace a transform key.", "timeline", "AnimationChanged", "docs/AGENT_API.md#animation-and-deformation";
    "animation.set_transform_keyframe" => SetTransformKeyframe {
        object_id: ObjectId,
        keyframe: TransformKeyframe,
    },
    "animation", "Set one complete transform keyframe.", "timeline", "AnimationChanged", "docs/AGENT_API.md#animation-and-deformation";
    "animation.remove_transform_keyframe" => RemoveTransformKeyframe { object_id: ObjectId, frame: f32 },
    "animation", "Remove a transform keyframe.", "timeline", "AnimationChanged", "docs/AGENT_API.md#animation-and-deformation";
    "animation.set_property_keyframe" => SetPropertyKeyframe { target: crate::PropertyTarget, keyframe: crate::PropertyKeyframe },
    "animation", "Set one typed modifier or shared-material property keyframe.", "property animation", "PropertyAnimationChanged", "docs/PROPERTY_ANIMATION.md";
    "animation.insert_property_keyframe" => InsertPropertyKeyframe { target: crate::PropertyTarget, frame: f32 },
    "animation", "Insert the sampled property value at a frame, preserving existing interpolation.", "property animation", "PropertyAnimationChanged", "docs/PROPERTY_ANIMATION.md";
    "animation.remove_property_keyframe" => RemovePropertyKeyframe { target: crate::PropertyTarget, frame: f32 },
    "animation", "Remove one property keyframe and retire an empty track.", "property animation", "PropertyAnimationChanged", "docs/PROPERTY_ANIMATION.md";
    "animation.clear_property_track" => ClearPropertyTrack { target: crate::PropertyTarget },
    "animation", "Remove a property track and restore its editable base value.", "property animation", "PropertyAnimationChanged", "docs/PROPERTY_ANIMATION.md";
    "animation.add_shape_key" => AddShapeKey { object_id: ObjectId, name: String },
    "animation", "Add a named object-local shape key.", "animation editor", "AnimationChanged", "docs/AGENT_API.md#animation-and-deformation";
    "animation.set_shape_key" => SetShapeKey {
        object_id: ObjectId,
        shape_key: ShapeKey,
    },
    "animation", "Replace one complete shape key.", "animation editor", "AnimationChanged", "docs/AGENT_API.md#animation-and-deformation";
    "animation.remove_shape_key" => RemoveShapeKey {
        object_id: ObjectId,
        shape_key_id: ShapeKeyId,
    },
    "animation", "Remove a shape key.", "animation editor", "AnimationChanged", "docs/AGENT_API.md#animation-and-deformation";
    "animation.set_shape_key_vertices" => SetShapeKeyVertices {
        object_id: ObjectId,
        shape_key_id: ShapeKeyId,
        vertices: Vec<ShapeKeyVertex>,
    },
    "animation", "Replace shape-key vertex targets.", "animation editor", "AnimationChanged", "docs/AGENT_API.md#animation-and-deformation";
    "animation.transform_shape_key" => TransformShapeKey {
        object_id: ObjectId,
        shape_key_id: ShapeKeyId,
        targets: crate::ComponentTargets,
        transform: Transform,
        #[serde(default)]
        space: crate::TransformSpace,
        /// In the chosen space; absent uses the mean of selected target vertices.
        #[serde(default)]
        pivot: Option<[f32; 3]>,
    },
    "animation", "Move, rotate or scale one shape-key target without changing the basis.", "shape-key component editor", "AnimationChanged", "docs/AGENT_API.md#animation-and-deformation";
    "animation.set_shape_key_keyframe" => SetShapeKeyKeyframe {
        object_id: ObjectId,
        shape_key_id: ShapeKeyId,
        frame: f32,
        weight: f32,
        #[serde(default)]
        interpolation: crate::Interpolation,
    },
    "animation", "Set one animated shape-key weight.", "timeline", "AnimationChanged", "docs/AGENT_API.md#animation-and-deformation";
    "animation.remove_shape_key_keyframe" => RemoveShapeKeyKeyframe {
        object_id: ObjectId,
        shape_key_id: ShapeKeyId,
        frame: f32,
    },
    "animation", "Remove a shape-key weight key.", "timeline", "AnimationChanged", "docs/AGENT_API.md#animation-and-deformation";
    "animation.add_action" => AddAnimationAction { action: AnimationAction },
    "animation", "Add a named reusable transform and shape-key action.", "animation library; referenced objects and shape keys must exist", "AnimationLibraryChanged", "docs/ANIMATION_KEYFRAMES.md";
    "animation.duplicate_action" => DuplicateAnimationAction {
        source: String,
        name: String,
    },
    "animation", "Duplicate a named animation action under a new name.", "animation library; source must exist and destination must be unique", "AnimationLibraryChanged", "docs/ANIMATION_KEYFRAMES.md";
    "animation.assign_action" => AssignAnimationAction {
        object_id: ObjectId,
        action: String,
    },
    "animation", "Assign a named action to an object, replacing its transform and shape-key tracks.", "animation library; action tracks must describe one source object and target shape keys must match", "AnimationLibraryChanged", "docs/ANIMATION_KEYFRAMES.md";
    "animation.add_clip" => AddAnimationClip { clip: AnimationClip },
    "animation", "Add a named timeline clip referencing an animation action.", "animation library; referenced action must exist", "AnimationLibraryChanged", "docs/ANIMATION_KEYFRAMES.md";
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
#[serde(tag = "result", content = "data")]
pub enum CommandResult {
    AnimationLibraryChanged {
        #[serde(skip_serializing_if = "Option::is_none")]
        action: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        clip: Option<String>,
    },
    UvSetChanged {
        object_id: ObjectId,
        name: String,
        removed: bool,
    },
    PropertyAnimationChanged {
        target: crate::PropertyTarget,
        keyframe_count: usize,
    },
    TransformsFrozen {
        object_id: ObjectId,
        modifier_id: Option<ModifierId>,
        animation_baked: bool,
    },
    TransformsReset {
        object_id: ObjectId,
        animation_cleared: bool,
    },
    TransformChannelsFrozen {
        object_id: ObjectId,
        channels: crate::TransformChannels,
        modifier_ids: Vec<ModifierId>,
        animation_baked: bool,
    },
    TransformChannelsReset {
        object_id: ObjectId,
        channels: crate::TransformChannels,
        animation_cleared: bool,
    },
    ObjectDetached {
        source_object_id: ObjectId,
        object_id: ObjectId,
        copied: bool,
        source_removed: bool,
        face_ids: Vec<ComponentId>,
        vertex_ids: Vec<ComponentId>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        source_vertex_splits: Vec<ComponentRemap>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        detached_vertex_splits: Vec<ComponentRemap>,
        source_change: Option<crate::TopologyChange>,
    },
    ObjectsAttached {
        object_id: ObjectId,
        removed_object_ids: Vec<ObjectId>,
        remaps: Vec<ObjectComponentRemap>,
        baked: bool,
    },
    BooleanUnionApplied {
        target_object_id: ObjectId,
        removed_object_id: ObjectId,
    },
    BooleanBoxesApplied {
        target_object_id: ObjectId,
        removed_object_id: ObjectId,
        operation: crate::BooleanBoxOperation,
        mesh: crate::BooleanMeshSummary,
        tolerance: f64,
        face_sources: std::collections::BTreeMap<ComponentId, crate::BooleanBoxFaceSource>,
        corner_normals_cleared: bool,
    },
    GeometryChanged {
        object_id: ObjectId,
        vertex_ids: Vec<ComponentId>,
        face_ids: Vec<ComponentId>,
        pivot: [f32; 3],
    },
    SceneImported {
        object_ids: Vec<ObjectId>,
    },
    ObjectCreated {
        id: ObjectId,
    },
    TopologyChanged {
        object_id: ObjectId,
        change: crate::TopologyChange,
    },
    BevelApplied {
        object_id: ObjectId,
        change: crate::TopologyChange,
        requested_width: f32,
        effective_width: f32,
        clamped: bool,
    },
    MaterialCreated {
        name: String,
    },
    MaterialChanged {
        name: String,
        object_ids: Vec<ObjectId>,
    },
    ModifierChanged {
        object_id: ObjectId,
        modifier_id: ModifierId,
    },
    ModifierApplied {
        object_id: ObjectId,
        applied_ids: Vec<ModifierId>,
        mesh: crate::MeshStats,
    },
    AnimationChanged {
        object_id: ObjectId,
        #[serde(skip_serializing_if = "Option::is_none")]
        shape_key_id: Option<ShapeKeyId>,
    },
    Changed {
        ids: Vec<ObjectId>,
    },
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct ComponentRemap {
    pub source_id: ComponentId,
    pub target_id: ComponentId,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct ObjectComponentRemap {
    pub source_object_id: ObjectId,
    pub vertices: Vec<ComponentRemap>,
    pub faces: Vec<ComponentRemap>,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct Execution {
    /// Stable correlation ID for this transaction. It is derived from the
    /// project, expected revision, command batch, dry-run flag, and origin;
    /// it does not become part of the saved scene digest.
    pub transaction_id: String,
    #[schemars(with = "String")]
    pub project_id: uuid::Uuid,
    pub revision: u64,
    pub dry_run: bool,
    pub results: Vec<CommandResult>,
    pub digest: String,
    /// Object IDs touched by the typed command results, deduplicated in order.
    pub changed_ids: Vec<ObjectId>,
    /// Reserved for non-fatal validation/import/render notices. Command
    /// failures remain structured errors and never commit a partial batch.
    pub warnings: Vec<String>,
}
