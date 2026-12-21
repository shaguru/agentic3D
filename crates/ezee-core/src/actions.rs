//! Shared metadata for native, human-facing actions.
//!
//! Scene-edit commands and native UI actions have different execution paths,
//! but their discoverability contract is the same: stable name, version,
//! context, side-effect classification, result label, and documentation path.
//! Keeping this table in the core lets the native palette and agent/CLI
//! discovery consume one source without pretending that a viewport-only action
//! is a scene command.

use serde::Serialize;
use serde_json::{json, Value};

pub const ACTION_REGISTRY_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct ActionDescriptor {
    pub name: &'static str,
    pub version: u32,
    pub label: &'static str,
    pub description: &'static str,
    pub context: &'static str,
    pub mutates_scene: bool,
    pub result: &'static str,
    pub docs: &'static str,
}

macro_rules! define_actions {
    ($( $name:literal => $label:literal, $description:literal, $context:literal,
        $mutates:literal, $result:literal, $docs:literal; )*) => {
        pub const ACTION_DESCRIPTORS: &[ActionDescriptor] = &[
            $(ActionDescriptor {
                name: $name,
                version: 1,
                label: $label,
                description: $description,
                context: $context,
                mutates_scene: $mutates,
                result: $result,
                docs: $docs,
            },)*
        ];
    };
}

define_actions! {
    "ui.add_boolean" => "Add Boolean modifier", "Choose a live operand and union, intersection or difference", "object mode", true, "OperationOpened", "docs/MODELING_BOOLEAN.md";
    "ui.repeat_last" => "Repeat last operation", "Repeat the last successful repeatable modeling operation using the current selection", "native session; resolve pending edits and document dialogs first", true, "OperationRepeated", "docs/REPEAT_LAST_OPERATION.md";
    "ui.freeze_transforms" => "Freeze transforms", "Preview moving the current object pose into a final non-destructive Transform modifier", "object mode", true, "OperationOpened", "docs/TRANSFORM_FREEZE_RESET.md";
    "ui.reset_transforms" => "Reset transforms", "Preview resetting the object transform to identity without changing the source or modifier stack", "object mode", true, "OperationOpened", "docs/TRANSFORM_FREEZE_RESET.md";
    "ui.detach_faces" => "Detach selected faces", "Preview moving or copying selected source faces into a new object", "face component mode", true, "OperationOpened", "docs/MODELING_OBJECT_COMBINE.md";
    "ui.attach_objects" => "Attach objects", "Preview combining explicit source objects into the active target", "object mode", true, "OperationOpened", "docs/MODELING_OBJECT_COMBINE.md";
    "ui.create_primitive" => "Create primitive", "Open dimensions and segment controls for a cube, plane, cylinder or UV sphere", "document", false, "OperationOpened", "docs/MODELING_PRIMITIVES.md";
    "ui.fill_holes" => "Fill boundary holes", "Preview caps on complete selected planar boundary loops", "edge component mode", true, "OperationOpened", "docs/MODELING_TOPOLOGY.md";
    "ui.triangulate_faces" => "Triangulate selected faces", "Preview source face triangulation while preserving corner attributes", "face component mode", true, "OperationOpened", "docs/MODELING_TOPOLOGY.md";
    "ui.quadrangulate_faces" => "Quadrangulate selected triangles", "Preview pairing compatible source triangles into planar quads while preserving seams", "face component mode", true, "OperationOpened", "docs/MODELING_QUADRANGULATE.md";
    "ui.knife" => "Knife / Cut", "Draw source-boundary cuts with a disposable preview before applying", "face component mode", true, "OperationOpened", "docs/MODELING_KNIFE.md";
    "ui.dissolve" => "Dissolve selected vertices / edges", "Preview merging compatible planar source face regions while preserving their surface", "vertex or edge component mode", true, "OperationOpened", "docs/MODELING_DISSOLVE.md";
    "ui.box_select" => "Box select", "Select components enclosed by a viewport rectangle", "viewport", true, "SelectionChanged", "docs/VIEWPORT_INTERACTION.md";
    "ui.lasso_select" => "Lasso select", "Select source components enclosed by a freehand viewport polygon", "mesh component mode", true, "SelectionChanged", "docs/VIEWPORT_INTERACTION.md";
    "ui.circle_select" => "Circle select", "Select source components with a circular viewport region", "mesh component mode", true, "SelectionChanged", "docs/MODELING_SELECTION_CIRCLE.md";
    "ui.paint_select" => "Paint select", "Continuously brush-select source components in the viewport", "mesh component mode", true, "SelectionChanged", "docs/MODELING_SELECTION_PAINT.md";
    "ui.selection_through" => "Selection through", "Include occluded source components in box or lasso selection", "mesh component mode", true, "SelectionModeChanged", "docs/VIEWPORT_INTERACTION.md";
    "ui.crossing_selection" => "Crossing selection", "Toggle rectangle selection between enclosed and touched components", "mesh component mode", true, "SelectionModeChanged", "docs/MODELING_SELECTION_CROSSING.md";
    "ui.shortest_path" => "Select shortest path", "Select the fewest-hop path between exactly two selected vertices or edges", "vertex or edge component mode", true, "SelectionChanged", "docs/MODELING_SELECTION_SHORTEST_PATH.md";
    "ui.select_all_components" => "Select all components", "Select every source component in the active mode", "mesh component mode", true, "SelectionChanged", "docs/MODELING_SELECTION.md";
    "ui.select_no_components" => "Select none", "Clear the active component selection", "mesh component mode", true, "SelectionChanged", "docs/MODELING_SELECTION.md";
    "ui.invert_components" => "Invert component selection", "Invert the active source component selection", "mesh component mode", true, "SelectionChanged", "docs/MODELING_SELECTION.md";
    "ui.grow_components" => "Grow component selection", "Add adjacent source components", "mesh component mode", true, "SelectionChanged", "docs/MODELING_SELECTION.md";
    "ui.shrink_components" => "Shrink component selection", "Keep only source components surrounded by the selection", "mesh component mode", true, "SelectionChanged", "docs/MODELING_SELECTION.md";
    "ui.linked_components" => "Select linked components", "Select the connected source component region", "mesh component mode", true, "SelectionChanged", "docs/MODELING_SELECTION.md";
    "ui.boundary_components" => "Select boundary loop", "Select connected open boundary edges", "edge component mode", true, "SelectionChanged", "docs/MODELING_SELECTION.md";
    "ui.loop_components" => "Select edge loop", "Select a quad edge loop from the current edge seeds", "edge component mode", true, "SelectionChanged", "docs/MODELING_SELECTION.md";
    "ui.ring_components" => "Select edge ring", "Select opposite edges across quad faces", "edge component mode", true, "SelectionChanged", "docs/MODELING_SELECTION.md";
    "ui.diagnostics" => "Mesh diagnostics", "Inspect topology findings and select affected source components", "viewport", false, "DiagnosticsOpened", "docs/MESH_DIAGNOSTICS.md";
    "ui.select" => "Select tool", "Select objects or components", "viewport", true, "SelectionChanged", "docs/VIEWPORT_INTERACTION.md";
    "ui.move" => "Move tool", "Move the active object or selected components", "viewport", true, "TransformChanged", "docs/MODELING_TRANSFORMS.md";
    "ui.rotate" => "Rotate tool", "Rotate the active object or selected components", "viewport", true, "TransformChanged", "docs/MODELING_TRANSFORMS.md";
    "ui.scale" => "Scale tool", "Scale the active object or selected components", "viewport", true, "TransformChanged", "docs/MODELING_TRANSFORMS.md";
    "ui.toggle_mode" => "Toggle object / component mode", "Switch object and component editing", "viewport", true, "SelectionModeChanged", "docs/VIEWPORT_INTERACTION.md";
    "ui.vertex_mode" => "Vertex selection mode", "Select vertices", "mesh component mode", true, "SelectionModeChanged", "docs/VIEWPORT_INTERACTION.md";
    "ui.edge_mode" => "Edge selection mode", "Select edges", "mesh component mode", true, "SelectionModeChanged", "docs/VIEWPORT_INTERACTION.md";
    "ui.face_mode" => "Face selection mode", "Select faces", "mesh component mode", true, "SelectionModeChanged", "docs/VIEWPORT_INTERACTION.md";
    "ui.frame_selected" => "Frame selected", "Frame the active selection", "viewport", false, "ViewportChanged", "docs/VIEWPORT_INTERACTION.md";
    "ui.frame_all" => "Frame all visible objects", "Frame every visible object", "viewport", false, "ViewportChanged", "docs/VIEWPORT_INTERACTION.md";
    "ui.toggle_projection" => "Toggle perspective / orthographic view", "Switch viewport projection", "viewport", false, "ViewportChanged", "docs/VIEWPORT_INTERACTION.md";
    "ui.view_top" => "Top view", "Show the top orthographic view", "viewport", false, "ViewportChanged", "docs/VIEWPORT_INTERACTION.md";
    "ui.view_bottom" => "Bottom view", "Show the bottom orthographic view", "viewport", false, "ViewportChanged", "docs/VIEWPORT_INTERACTION.md";
    "ui.view_front" => "Front view", "Show the front orthographic view", "viewport", false, "ViewportChanged", "docs/VIEWPORT_INTERACTION.md";
    "ui.view_back" => "Back view", "Show the back orthographic view", "viewport", false, "ViewportChanged", "docs/VIEWPORT_INTERACTION.md";
    "ui.view_left" => "Left view", "Show the left orthographic view", "viewport", false, "ViewportChanged", "docs/VIEWPORT_INTERACTION.md";
    "ui.view_right" => "Right view", "Show the right orthographic view", "viewport", false, "ViewportChanged", "docs/VIEWPORT_INTERACTION.md";
    "ui.view_camera" => "Camera view", "Match the saved render camera", "viewport", false, "ViewportChanged", "docs/VIEWPORT_INTERACTION.md";
    "ui.view_user" => "User view", "Restore the previous orbit view", "viewport", false, "ViewportChanged", "docs/VIEWPORT_INTERACTION.md";
    "ui.delete" => "Delete selection", "Delete the selected object or components", "viewport", true, "TopologyChanged", "docs/MODELING_DELETE.md";
    "ui.undo" => "Undo", "Undo the last committed edit", "document", true, "HistoryChanged", "docs/COMMAND_LOG.md";
    "ui.redo" => "Redo", "Redo the last undone edit", "document", true, "HistoryChanged", "docs/COMMAND_LOG.md";
    "ui.save" => "Save project", "Save the current project", "document", true, "ProjectSaved", "docs/AGENT_API.md";
    "ui.extrude" => "Extrude selected faces", "Extrude the active face selection", "face component mode", true, "TopologyChanged", "docs/MODELING_LOOP_CUT.md";
    "ui.inset" => "Inset selected faces", "Inset the active face selection", "face component mode", true, "TopologyChanged", "docs/AGENT_API.md";
    "ui.loop_cut" => "Insert loop through selected edge", "Cut a quad strip from one seed edge", "edge component mode", true, "TopologyChanged", "docs/MODELING_LOOP_CUT.md";
    "ui.edge_slide" => "Slide selected edges", "Preview moving existing edge loops or boundary-ended chains along adjacent quad rails", "edge component mode", true, "OperationOpened", "docs/MODELING_EDGE_SLIDE.md";
    "ui.bevel" => "Bevel selected vertices / edges", "Chamfer the active component selection", "vertex or edge component mode", true, "TopologyChanged", "docs/MODELING_BEVEL.md";
    "ui.bridge" => "Bridge edge loops", "Preview a bridge between two selected boundary loops", "edge component mode", true, "OperationOpened", "docs/MODELING_BRIDGE.md";
    "ui.weld" => "Weld by distance", "Preview merging selected source vertices within a distance", "vertex component mode", true, "OperationOpened", "docs/MODELING_DELETE.md";
}

pub fn action_registry() -> &'static [ActionDescriptor] {
    ACTION_DESCRIPTORS
}

pub fn action_descriptor(name: &str) -> Option<&'static ActionDescriptor> {
    action_registry()
        .iter()
        .find(|descriptor| descriptor.name == name)
}

/// Discover native actions with the same stable metadata shape as scene
/// commands. Native actions intentionally expose generic UI schemas because
/// their concrete execution remains owned by the native editor.
pub fn discover_actions(name: Option<&str>) -> crate::Result<Value> {
    let mut actions = action_registry()
        .iter()
        .map(|descriptor| {
            let mut value = serde_json::to_value(descriptor).expect("action descriptor serializes");
            value["kind"] = json!("native_action");
            value["permissions"] = if descriptor.mutates_scene {
                json!(["ui.focus", "document.write"])
            } else {
                json!(["ui.focus"])
            };
            value["requires_revision"] = json!(true);
            value["undoable"] = json!(false);
            value["dry_run"] = json!(false);
            value["execution_method"] = json!("native.action");
            value["python_method"] = json!("native_action");
            value["input_schema"] = json!({
                "$schema": "http://json-schema.org/draft-07/schema#",
                "type": "object",
                "properties": {
                    "name": {"const": descriptor.name},
                    "project_id": {"type": "string", "format": "uuid"},
                    "expected_revision": {"type": "integer", "minimum": 0}
                },
                "required": ["name", "project_id", "expected_revision"],
                "additionalProperties": false
            });
            value["output_schema"] = json!({
                "$schema": "http://json-schema.org/draft-07/schema#",
                "type": "object",
                "properties": {
                    "action": {"const": descriptor.name},
                    "result": {"type": "string"},
                    "status": {"type": "string"},
                    "project_id": {"type": "string", "format": "uuid"},
                    "revision": {"type": "integer", "minimum": 0}
                },
                "required": ["action", "result", "project_id", "revision"],
                "additionalProperties": true
            });
            value
        })
        .collect::<Vec<_>>();
    if let Some(name) = name {
        actions.retain(|action| action["name"] == name);
        if actions.is_empty() {
            return Err(crate::EzeeError::InvalidArgument(format!(
                "unknown action {name}"
            )));
        }
    }
    Ok(json!({"version": ACTION_REGISTRY_VERSION, "actions": actions}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn native_action_registry_is_unique_and_schema_backed() {
        assert_eq!(action_registry().len(), 59);
        let names = action_registry()
            .iter()
            .map(|descriptor| descriptor.name)
            .collect::<BTreeSet<_>>();
        assert_eq!(names.len(), action_registry().len());
        assert!(action_descriptor("ui.loop_cut").is_some());
        assert!(action_descriptor("ui.edge_slide").is_some());
        assert!(action_descriptor("ui.unknown").is_none());
        let document = discover_actions(None).unwrap();
        assert_eq!(document["version"], ACTION_REGISTRY_VERSION);
        assert_eq!(document["actions"].as_array().unwrap().len(), 59);
        assert!(document["actions"][0].get("input_schema").is_some());
        assert_eq!(
            document["actions"][0]["input_schema"]["required"],
            json!(["name", "project_id", "expected_revision"])
        );
        assert_eq!(document["actions"][0]["python_method"], "native_action");
        assert_eq!(
            discover_actions(Some("ui.loop_cut")).unwrap()["actions"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert!(discover_actions(Some("ui.unknown")).is_err());
    }
}
