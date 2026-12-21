mod agent_bridge;
mod agent_snapshot;
mod animation_panel;
mod bevel_after_recess;
mod bevel_profile;
mod boolean_panel;
mod boolean_transform_preview;
mod boolean_workflow;
mod component_transform;
mod diagnostics_panel;
mod edge_snap;
mod export_panel;
mod grid_snap;
mod history_panel;
mod import_panel;
mod interaction;
mod keymap;
mod knife_crossings;
mod knife_interaction;
mod loop_cut_interaction;
mod material_panel;
mod modeling_workflows;
mod modifier_catalog;
mod modifier_workflow;
mod native_performance;
mod native_render;
mod operation_panel;
mod primitive_panel;
mod property_animation;
mod render_panel;
mod repeat_operation;
mod safe_mode;
mod session;
mod shadows;
mod shape_panel;
mod simple_deform;
mod snapping;
mod surface_snap;
mod texture_cache;
mod tool_hints;
mod transform_freeze;
mod uv_canvas;
mod uv_panel;
mod vertex_snap;
mod viewport;

use agent_bridge::{AgentBridge, EditorState};
use eframe::egui::{self, Color32, Key, RichText, Stroke};
use eframe::{App, Frame, NativeOptions};
use ezee_core::{
    BevelBoundaryMode, BevelModifier, Command, EdgeRef, Interpolation, MirrorAxis, MiterMode,
    Modifier, ObjectId, Scene, Transform, TransformKeyframe,
};
use interaction::{
    BoxSelection, DragUpdate, SelectionMode, SelectionUpdate, TransformDrag, TransformPreview,
};
use keymap::Action;
use operation_panel::{
    bevel_boundary_controls, bevel_option_controls, OperationKind, OperationParameters,
};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
};
use viewport::{
    Camera, NamedView, PreselectionElement, PreselectionRejectReason, PreselectionTarget, Viewport,
};

const ACCENT: Color32 = Color32::from_rgb(105, 219, 192);

fn shortest_path_command(scene: &Scene, mode: SelectionMode) -> Result<Command, String> {
    let selection = scene.selection();
    let object_id = selection
        .active_object
        .ok_or_else(|| "Select an object first".to_string())?;
    let endpoints = match mode {
        SelectionMode::Vertex if selection.vertices.len() == 2 => {
            ezee_core::ShortestPathEndpoints::Vertices {
                start: selection.vertices[0],
                end: selection.vertices[1],
            }
        }
        SelectionMode::Edge if selection.edges.len() == 2 => {
            ezee_core::ShortestPathEndpoints::Edges {
                start: selection.edges[0],
                end: selection.edges[1],
            }
        }
        _ => return Err("Select exactly two vertices or two edges in the matching mode".into()),
    };
    Ok(Command::ShortestPath {
        object_id,
        endpoints,
    })
}

#[cfg(test)]
mod shortest_path_tests {
    use super::*;

    #[test]
    fn native_shortest_path_requires_two_matching_endpoints_and_is_undoable() {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Path".into(),
                size: 2.0,
            })
            .unwrap();
        assert!(shortest_path_command(&scene, SelectionMode::Vertex).is_err());
        scene
            .execute(Command::SelectVertices {
                object_id: ObjectId(1),
                vertex_ids: vec![ezee_core::ComponentId(1), ezee_core::ComponentId(7)],
            })
            .unwrap();
        let before = scene.digest().unwrap();
        assert!(shortest_path_command(&scene, SelectionMode::Edge).is_err());
        assert!(shortest_path_command(&scene, SelectionMode::Face).is_err());
        assert!(shortest_path_command(&scene, SelectionMode::Object).is_err());
        scene
            .execute(shortest_path_command(&scene, SelectionMode::Vertex).unwrap())
            .unwrap();
        assert_eq!(scene.selection().vertices.len(), 4);
        scene.undo().unwrap();
        assert_eq!(scene.digest().unwrap(), before);
        scene.redo().unwrap();
        assert_eq!(scene.selection().vertices.len(), 4);
        scene
            .execute(Command::SelectEdges {
                object_id: ObjectId(1),
                edges: vec![
                    EdgeRef::new(ezee_core::ComponentId(1), ezee_core::ComponentId(2)).unwrap(),
                    EdgeRef::new(ezee_core::ComponentId(7), ezee_core::ComponentId(8)).unwrap(),
                ],
            })
            .unwrap();
        scene
            .execute(shortest_path_command(&scene, SelectionMode::Edge).unwrap())
            .unwrap();
        assert!(scene.selection().vertices.is_empty());
        assert!(scene.selection().edges.len() >= 2);
    }
}

/// Retain the normal egui focus behavior, with an additional high-contrast
/// outline so keyboard focus is distinct from hover and selection.
pub(crate) fn focus_outline(response: egui::Response) -> egui::Response {
    if response.has_focus() {
        response.ctx.layer_painter(response.layer_id).rect_stroke(
            response.rect.expand(2.0),
            3.0,
            Stroke::new(2.0, ACCENT),
            egui::StrokeKind::Outside,
        );
    }
    response
}

pub(crate) fn named_button(response: egui::Response, label: &str) -> egui::Response {
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, response.enabled(), label)
    });
    focus_outline(response)
}

pub(crate) fn named_number(response: egui::Response, label: &str, value: f64) -> egui::Response {
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::drag_value(response.enabled(), value);
        info.label = Some(label.into());
        info
    });
    focus_outline(response)
}

pub(crate) fn named_slider(response: egui::Response, label: &str, value: f64) -> egui::Response {
    response.widget_info(|| egui::WidgetInfo::slider(response.enabled(), value, label));
    focus_outline(response)
}

pub(crate) fn named_text(
    response: egui::Response,
    label: &str,
    previous: &str,
    value: &str,
) -> egui::Response {
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::text_edit(response.enabled(), previous, value);
        info.label = Some(label.into());
        info
    });
    focus_outline(response)
}

pub(crate) fn named_checkbox(
    response: egui::Response,
    label: &str,
    checked: bool,
) -> egui::Response {
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::Checkbox,
            response.enabled(),
            checked,
            label,
        )
    });
    focus_outline(response)
}

/// Modifier stack toggles are repeated across each modifier editor. Include
/// the stack item name in their accessible label so a reader can distinguish
/// e.g. the viewport toggle on two different modifiers.
fn modifier_checkbox(
    response: egui::Response,
    modifier_name: &str,
    setting: &str,
    checked: bool,
) -> egui::Response {
    let label = format!("{modifier_name} {setting}");
    named_checkbox(response, &label, checked)
}

fn modifier_button(response: egui::Response, modifier_name: &str, action: &str) -> egui::Response {
    let label = format!("{modifier_name} {action}");
    named_button(response, &label)
}

fn project_path_control(ui: &mut egui::Ui, path: &mut String) -> egui::Response {
    path_text_control(ui, path, "Project", "Project file path", 360.0)
        .on_hover_text("Project file path for Save and Open (.ezee)")
}

fn pending_save_path_control(ui: &mut egui::Ui, path: &mut String) -> egui::Response {
    path_text_control(
        ui,
        path,
        "Save current document to:",
        "Save current document to",
        440.0,
    )
}

fn path_text_control(
    ui: &mut egui::Ui,
    path: &mut String,
    caption: &str,
    name: &str,
    width: f32,
) -> egui::Response {
    let label = ui.label(caption);
    let previous = path.clone();
    let response = ui
        .add(egui::TextEdit::singleline(path).desired_width(width))
        .labelled_by(label.id);
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::text_edit(response.enabled(), &previous, &*path);
        info.label = Some(name.into());
        info
    });
    focus_outline(response)
}

fn timeline_frame_control(
    ui: &mut egui::Ui,
    frame: &mut f32,
    start: f32,
    end: f32,
) -> egui::Response {
    let label = ui.label("Frame");
    let response = ui
        .add(egui::DragValue::new(frame).speed(0.25).range(start..=end))
        .labelled_by(label.id)
        .on_hover_text("Current animation frame; type a value or use the arrow keys");
    named_number(response, "Current animation frame", f64::from(*frame))
}

/// Announce changed command/document feedback without moving keyboard focus.
/// Keep the node in one stable slot; the native adapter then announces changes
/// rather than treating every ordinary repaint as a newly inserted message.
fn status_message_control(ui: &mut egui::Ui, message: &str) -> egui::Response {
    let response =
        ui.add(egui::Label::new(RichText::new(message).color(ACCENT)).sense(egui::Sense::hover()));
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_role(egui::accesskit::Role::Status);
        node.set_label(message);
        node.clear_value();
        node.set_live(egui::accesskit::Live::Polite);
        node.set_live_atomic();
    });
    response
}

fn workspace_layer() -> egui::LayerId {
    egui::LayerId::new(egui::Order::Middle, egui::Id::new("workspace_layout"))
}

fn workspace_owns_keyboard_focus(
    ctx: &egui::Context,
    open: bool,
    previous_focus: Option<egui::Id>,
) -> bool {
    open && ctx
        .memory(|memory| memory.focused())
        .or_else(|| {
            previous_focus.filter(|id| ctx.memory(|memory| memory.had_focus_last_frame(*id)))
        })
        .and_then(|id| ctx.read_response(id))
        .is_some_and(|response| response.layer_id == workspace_layer())
}

struct WorkspaceControls {
    initial: egui::Response,
    reset: egui::Response,
    save: egui::Response,
    close: egui::Response,
}

/// Keep the workspace form separate from persistence so the exact native
/// controls can be checked for keyboard and assistive-technology semantics.
fn workspace_layout_controls(
    ui: &mut egui::Ui,
    name: &str,
    layout: &mut session::WorkspaceLayout,
) -> WorkspaceControls {
    ui.label(format!("Editing workspace: {name}"));
    ui.small("Panel visibility and dimensions are session preferences; the scene is unchanged.");
    ui.separator();
    let response = ui.checkbox(&mut layout.outliner_visible, "Outliner panel");
    let initial = named_checkbox(response, "Show outliner panel", layout.outliner_visible);
    let response = ui.checkbox(&mut layout.properties_visible, "Properties panel");
    named_checkbox(response, "Show properties panel", layout.properties_visible);
    let response = ui.checkbox(&mut layout.timeline_visible, "Timeline panel");
    named_checkbox(response, "Show timeline panel", layout.timeline_visible);
    let response =
        ui.add(egui::Slider::new(&mut layout.outliner_width, 150.0..=900.0).text("Outliner width"));
    named_slider(
        response,
        "Outliner panel width",
        f64::from(layout.outliner_width),
    );
    let response = ui.add(
        egui::Slider::new(&mut layout.properties_width, 150.0..=900.0).text("Properties width"),
    );
    named_slider(
        response,
        "Properties panel width",
        f64::from(layout.properties_width),
    );
    let response = ui
        .add(egui::Slider::new(&mut layout.timeline_height, 86.0..=720.0).text("Timeline height"));
    named_slider(
        response,
        "Timeline panel height",
        f64::from(layout.timeline_height),
    );
    let (reset, save, close) = ui
        .horizontal(|ui| {
            (
                named_button(ui.button("Reset layout"), "Reset current workspace layout"),
                named_button(ui.button("Save workspace"), "Save current workspace layout"),
                named_button(ui.button("Close"), "Close workspace layout manager"),
            )
        })
        .inner;
    ui.small("Escape closes this manager. Layout changes stay in this session until saved.");
    WorkspaceControls {
        initial,
        reset,
        save,
        close,
    }
}

fn workspace_layout_window(
    ctx: &egui::Context,
    open: &mut bool,
    was_open: &mut bool,
    focused_control: &mut Option<egui::Id>,
    name: &str,
    layout: &mut session::WorkspaceLayout,
) -> (bool, bool) {
    if !*open {
        *was_open = false;
        *focused_control = None;
        return (false, false);
    }
    let opening = !*was_open;
    *was_open = true;
    let escape_closes = workspace_owns_keyboard_focus(ctx, *open, *focused_control)
        && !ctx.memory(|memory| memory.any_popup_open())
        && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    let mut close = escape_closes;
    let mut save = false;
    let mut reset = false;
    egui::Window::new("Workspace layout")
        .id(egui::Id::new("workspace_layout"))
        .open(open)
        .resizable(false)
        .show(ctx, |ui| {
            let controls = workspace_layout_controls(ui, name, layout);
            if opening {
                controls.initial.request_focus();
            }
            reset = controls.reset.clicked();
            save = controls.save.clicked();
            close |= controls.close.clicked();
        });
    *open &= !close && !save;
    *focused_control = ctx.memory(|memory| memory.focused()).filter(|id| {
        ctx.read_response(*id)
            .is_some_and(|response| response.layer_id == workspace_layer())
    });
    if !*open {
        *was_open = false;
        *focused_control = None;
    }
    (reset, save)
}

/// A palette control will disappear after dispatch. Release its focus before
/// another dialog can capture it as a return target on the following frame.
fn release_palette_focus(ctx: &egui::Context) {
    if let Some(id) = ctx.memory(|memory| memory.focused()) {
        ctx.memory_mut(|memory| memory.surrender_focus(id));
    }
}

/// Dialog buttons and radio controls do not request text input, but their
/// keyboard events must still be handled before global modeling shortcuts.
fn editor_shortcuts_available(
    ctx: &egui::Context,
    import: &import_panel::ImportPanel,
    export: &export_panel::ExportPanel,
    diagnostics: &diagnostics_panel::DiagnosticsPanel,
    primitives: &primitive_panel::PrimitivePanel,
    workspace_has_focus: bool,
) -> bool {
    !ctx.wants_keyboard_input()
        && !ctx.memory(|memory| memory.any_popup_open())
        && !import.owns_keyboard_focus(ctx)
        && !export.owns_keyboard_focus(ctx)
        && !diagnostics.owns_keyboard_focus(ctx)
        && !primitives.owns_keyboard_focus(ctx)
        && !operation_panel::operation_owns_keyboard_focus(ctx)
        && !animation_panel::keyframe_owns_keyboard_focus(ctx)
        && !workspace_has_focus
}

struct PaletteControls {
    #[cfg(test)]
    search: egui::Response,
    chosen: Option<Action>,
    close: bool,
}

fn command_palette_contents(
    ui: &mut egui::Ui,
    profile: &keymap::Profile,
    query: &mut String,
    selected: &mut usize,
    focus_search: bool,
) -> PaletteControls {
    let search_id = ui.make_persistent_id("command_palette_search");
    // TextEdit installs its arrow filter only after it had focus on a prior
    // pass. Initialize focus before rendering and request a second pass below
    // so the first navigation key cannot trigger egui's spatial traversal.
    let initialize_focus = focus_search && !ui.memory(|memory| memory.has_focus(search_id));
    if initialize_focus {
        ui.memory_mut(|memory| memory.request_focus(search_id));
    }
    let searching = focus_search || ui.memory(|memory| memory.has_focus(search_id));
    // Consume navigation before TextEdit handles cursor movement. Enter keeps
    // focus in the search field until the selected action is dispatched.
    let (previous, next, accept, close) = ui.input_mut(|input| {
        (
            searching && input.consume_key(egui::Modifiers::NONE, Key::ArrowUp),
            searching && input.consume_key(egui::Modifiers::NONE, Key::ArrowDown),
            searching && input.consume_key(egui::Modifiers::NONE, Key::Enter),
            input.consume_key(egui::Modifiers::NONE, Key::Escape),
        )
    });
    let label = ui.label("Search actions and descriptions");
    let old_query = query.clone();
    let search = ui
        .add(
            egui::TextEdit::singleline(query)
                .id(search_id)
                .hint_text("Type to filter…"),
        )
        .labelled_by(label.id);
    search.widget_info(|| {
        let mut info = egui::WidgetInfo::text_edit(search.enabled(), &old_query, &*query);
        info.label = Some("Search commands".into());
        info
    });
    if initialize_focus {
        ui.ctx()
            .request_discard("Initialize command search keyboard focus");
    }
    let search = focus_outline(search);
    if search.changed() {
        *selected = 0;
    }
    let entries: Vec<_> = keymap::action_catalog()
        .iter()
        .copied()
        .filter(|entry| keymap::action_matches(*entry, query))
        .collect();
    *selected = (*selected).min(entries.len().saturating_sub(1));
    if !entries.is_empty() {
        if previous {
            *selected = (*selected + entries.len() - 1) % entries.len();
        }
        if next {
            *selected = (*selected + 1) % entries.len();
        }
    }
    let mut chosen = accept
        .then(|| entries.get(*selected).map(|entry| entry.action))
        .flatten();
    ui.small("Up/Down: choose action · Enter: run · Tab: move focus · Escape: close");
    ui.separator();
    egui::ScrollArea::vertical()
        .max_height(480.0)
        .show(ui, |ui| {
            for (index, entry) in entries.iter().enumerate() {
                let shortcut = profile.shortcut_text(entry.action);
                let label = if shortcut.is_empty() {
                    entry.label.to_string()
                } else {
                    format!("{}    {}", entry.label, shortcut)
                };
                let response = named_button(
                    ui.selectable_label(index == *selected, label)
                        .on_hover_text(entry.description),
                    &format!("{}: {}", entry.label, entry.description),
                );
                if index == *selected && (previous || next) {
                    response.scroll_to_me(Some(egui::Align::Center));
                }
                if response.clicked() {
                    chosen = Some(entry.action);
                }
            }
        });
    if entries.is_empty() {
        ui.weak("No matching action");
    }
    #[cfg(not(test))]
    let _ = search;
    PaletteControls {
        #[cfg(test)]
        search,
        chosen,
        close,
    }
}

struct Options {
    native_performance: Option<native_performance::Request>,
    native_performance_ok: Arc<AtomicBool>,
    project: Option<PathBuf>,
    settings: Option<PathBuf>,
    safe_mode: bool,
    guide: bool,
    smoke: Option<PathBuf>,
    smoke_help: bool,
    smoke_import: Option<PathBuf>,
    smoke_modifiers: bool,
    smoke_modifier_catalog: bool,
    smoke_materials: bool,
    smoke_textures: bool,
    smoke_unsaved: bool,
    smoke_components: bool,
    smoke_component_transforms: bool,
    smoke_diagnostics: bool,
    smoke_bevel: bool,
    smoke_vertex_bevel: bool,
    smoke_rounded_bevel: bool,
    smoke_bevel_options: bool,
    smoke_bevel_profile: bool,
    smoke_bevel_boundary: bool,
    smoke_object_combine: bool,
    smoke_transform_freeze: bool,
    smoke_transform_channels: bool,
    smoke_repeat_last: bool,
    smoke_dissolve: bool,
    smoke_modifier_masks: bool,
    smoke_mirror: bool,
    smoke_array: bool,
    smoke_solidify: bool,
    smoke_subdivision: bool,
    smoke_orthographic: bool,
    smoke_auto_key: bool,
    smoke_keyframes: bool,
    smoke_multi_key_retime: bool,
    smoke_multi_key_scale: bool,
    smoke_depth_of_field: bool,
    smoke_knife: bool,
    smoke_knife_intersections: bool,
    smoke_planar_handles: bool,
    smoke_vertex_snapping: bool,
    smoke_edge_snapping: bool,
    smoke_surface_snapping: bool,
    smoke_boolean_modifier: bool,
    smoke_snap_preferences: bool,
    smoke_grid_snapping: bool,
    smoke_model_export: bool,
    smoke_obj_import_options: bool,
    smoke_timeline_drag: bool,
    smoke_native_render_jobs: bool,
    smoke_conformal_uv: bool,
    smoke_property_keying: bool,
    smoke_simple_deform: bool,
    smoke_uv_transform: bool,
    smoke_shapes: bool,
    smoke_bridge: bool,
    smoke_topology: bool,
    smoke_loop_multiple: bool,
    smoke_loop_offset: bool,
    smoke_edge_slide: bool,
    smoke_loop_hover: bool,
    smoke_operation_panel: bool,
    smoke_extrude_inset: bool,
    smoke_render_preview: bool,
    smoke_face_orientation: bool,
    smoke_normals: bool,
    smoke_quadrangulate: bool,
    smoke_light_presets: bool,
    smoke_modeling_workflows: bool,
    smoke_bevel_after_recess: bool,
    smoke_agent_snapshot: bool,
    agent_bridge: Option<PathBuf>,
    smoke_agent_bridge: bool,
    screenshot_ok: Arc<AtomicBool>,
}

struct RenderPreview {
    texture: egui::TextureHandle,
    width: u32,
    height: u32,
    digest: String,
}

fn action_label(action: Action) -> &'static str {
    keymap::action_catalog()
        .iter()
        .find(|entry| entry.action == action)
        .map_or("Unknown", |entry| entry.label)
}

fn help_action_rows(profile: &keymap::Profile) -> Vec<(&'static str, String, &'static str)> {
    [
        ("Create primitive", Action::CreatePrimitive, "Object mode"),
        ("Move", Action::Move, "Object or component mode"),
        ("Rotate", Action::Rotate, "Object or component mode"),
        ("Scale", Action::Scale, "Object or component mode"),
        (
            "Component mode",
            Action::ToggleMode,
            "Tab or profile equivalent",
        ),
        ("Vertex mode", Action::VertexMode, "Select source vertices"),
        ("Edge mode", Action::EdgeMode, "Select source edges"),
        ("Face mode", Action::FaceMode, "Select source faces"),
        ("Extrude", Action::Extrude, "Face mode"),
        ("Inset", Action::Inset, "Face mode"),
        ("Loop cut", Action::LoopCut, "Edge mode"),
        ("Bevel", Action::Bevel, "Edge or vertex mode"),
        (
            "Repeat last operation",
            Action::RepeatLast,
            "Current selection",
        ),
        ("Frame selected", Action::Frame, "Viewport"),
        ("Save", Action::Save, "Project"),
    ]
    .into_iter()
    .map(|(label, action, context)| {
        let value = profile.shortcut_text(action);
        let shortcut = if value.is_empty() {
            "—".to_owned()
        } else {
            value
        };
        (label, shortcut, context)
    })
    .collect()
}

fn help_navigation(profile: &keymap::Profile) -> (&'static str, &'static str) {
    match profile.mouse_navigation.as_str() {
        "max" => ("Alt + MMB", "MMB"),
        "maya" => ("Alt + LMB", "Alt + MMB"),
        _ => ("MMB", "Shift + MMB"),
    }
}

struct HelpControls {
    edit_shortcuts: egui::Response,
    close: egui::Response,
}

fn help_controls(ui: &mut egui::Ui) -> HelpControls {
    ui.horizontal(|ui| HelpControls {
        edit_shortcuts: named_button(ui.button("Edit shortcuts"), "Edit keyboard shortcuts"),
        close: named_button(ui.button("Close guide"), "Close getting started guide"),
    })
    .inner
}

struct WelcomeControls {
    profiles: Vec<egui::Response>,
    start: egui::Response,
    guide: egui::Response,
}

/// `selected` is the app's profile value, so choices survive until the user
/// accepts on a later frame. Merely browsing the chooser writes no settings.
fn welcome_dialog(
    ctx: &egui::Context,
    profiles: &[keymap::Profile],
    selected: &mut usize,
) -> WelcomeControls {
    egui::Modal::new(egui::Id::new("first_launch_keymap"))
        .show(ctx, |ui| {
            ui.set_max_width(560.0);
            ui.heading("Welcome to EZEE 3D");
            ui.label("Choose the shortcut and viewport navigation profile that feels familiar.");
            ui.label("You can change it later; custom overrides stay with each profile.");
            ui.add_space(8.0);
            let mut choices = Vec::new();
            for (index, profile) in profiles.iter().enumerate() {
                let (orbit, pan) = help_navigation(profile);
                let transforms = [Action::Move, Action::Rotate, Action::Scale]
                    .map(|action| profile.shortcut_text(action))
                    .join("/");
                choices.push(ui.selectable_value(selected, index, &profile.name));
                ui.indent(format!("first-launch-{index}"), |ui| {
                    ui.weak(format!(
                        "{transforms} transforms · {orbit} orbit · {pan} pan"
                    ));
                });
            }
            ui.add_space(8.0);
            let (start, guide) = ui
                .horizontal(|ui| {
                    (
                        ui.button("Start modeling"),
                        ui.button("Start with quick guide"),
                    )
                })
                .inner;
            WelcomeControls {
                profiles: choices,
                start,
                guide,
            }
        })
        .inner
}

fn deletion_command(mode: SelectionMode, selection: &ezee_core::Selection) -> Option<Command> {
    let object_id = selection.active_object?;
    match mode {
        SelectionMode::Object => Some(Command::Delete { object_id }),
        SelectionMode::Vertex if !selection.vertices.is_empty() => Some(Command::DeleteVertices {
            object_id,
            vertex_ids: selection.vertices.clone(),
        }),
        SelectionMode::Edge if !selection.edges.is_empty() => Some(Command::DeleteEdges {
            object_id,
            edges: selection.edges.clone(),
        }),
        SelectionMode::Face if !selection.faces.is_empty() => Some(Command::DeleteFaces {
            object_id,
            face_ids: selection.faces.clone(),
        }),
        _ => None,
    }
}

fn bevel_command(
    mode: SelectionMode,
    selection: &ezee_core::Selection,
    width: f32,
    segments: u32,
    profile: f32,
) -> Option<Command> {
    let object_id = selection.active_object?;
    match mode {
        SelectionMode::Vertex if !selection.vertices.is_empty() => Some(Command::BevelVertices {
            object_id,
            vertex_ids: selection.vertices.clone(),
            width,
            segments: 1,
            profile: 0.5,
        }),
        SelectionMode::Edge if !selection.edges.is_empty() => Some(Command::BevelEdges {
            object_id,
            edges: selection.edges.clone(),
            width,
            segments,
            profile,
        }),
        _ => None,
    }
}

fn selected_bevel_modifier_command(
    mode: SelectionMode,
    selection: &ezee_core::Selection,
    width: f32,
    segments: u32,
    profile: f32,
) -> Option<Command> {
    let object_id = selection.active_object?;
    let (edge_mask, vertex_mask, segments, profile) = match mode {
        SelectionMode::Edge if !selection.edges.is_empty() => {
            (selection.edges.clone(), Vec::new(), segments, profile)
        }
        SelectionMode::Vertex if !selection.vertices.is_empty() => {
            (Vec::new(), selection.vertices.clone(), 1, 0.5)
        }
        _ => return None,
    };
    Some(Command::AddBevel {
        object_id,
        name: "Bevel".into(),
        width,
        segments,
        profile,
        edge_mask,
        vertex_mask,
    })
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn bevel_options_command(
    mode: SelectionMode,
    selection: &ezee_core::Selection,
    width: f32,
    segments: u32,
    profile: f32,
    miter: MiterMode,
    clamp_overlap: bool,
    profile_curve: Option<&[[f32; 2]]>,
) -> Option<Command> {
    bevel_boundary_options_command(
        mode,
        selection,
        width,
        segments,
        profile,
        miter,
        clamp_overlap,
        profile_curve,
        BevelBoundaryMode::ClosedOnly,
    )
}

#[allow(clippy::too_many_arguments)]
fn bevel_boundary_options_command(
    mode: SelectionMode,
    selection: &ezee_core::Selection,
    width: f32,
    segments: u32,
    profile: f32,
    miter: MiterMode,
    clamp_overlap: bool,
    profile_curve: Option<&[[f32; 2]]>,
    boundary_mode: BevelBoundaryMode,
) -> Option<Command> {
    let object_id = selection.active_object?;
    match boundary_mode {
        BevelBoundaryMode::OpenInteriorEdges => {
            return (mode == SelectionMode::Edge && !selection.edges.is_empty()).then(|| {
                Command::BevelEdgesOpen {
                    object_id,
                    edges: selection.edges.clone(),
                    width,
                    segments,
                    profile,
                    miter,
                    clamp_overlap,
                    profile_curve: profile_curve.map(<[_]>::to_vec),
                }
            })
        }
        BevelBoundaryMode::BoundaryVertices => {
            return (mode == SelectionMode::Vertex && !selection.vertices.is_empty()).then(|| {
                Command::BevelBoundaryVertices {
                    object_id,
                    vertex_ids: selection.vertices.clone(),
                    width,
                    segments,
                    profile,
                    clamp_overlap,
                    profile_curve: profile_curve.map(<[_]>::to_vec),
                }
            })
        }
        BevelBoundaryMode::ClosedOnly => {}
    }
    if mode == SelectionMode::Vertex
        || (miter == MiterMode::Auto && !clamp_overlap && profile_curve.is_none())
    {
        return bevel_command(mode, selection, width, segments, profile);
    }
    let object_id = selection.active_object?;
    (mode == SelectionMode::Edge && !selection.edges.is_empty()).then(|| {
        Command::BevelEdgesOptions {
            object_id,
            edges: selection.edges.clone(),
            width,
            segments,
            profile,
            miter,
            clamp_overlap,
            profile_curve: profile_curve.map(<[_]>::to_vec),
        }
    })
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn selected_bevel_modifier_options_command(
    mode: SelectionMode,
    selection: &ezee_core::Selection,
    width: f32,
    segments: u32,
    profile: f32,
    miter: MiterMode,
    clamp_overlap: bool,
    profile_curve: Option<&[[f32; 2]]>,
) -> Option<Command> {
    selected_bevel_modifier_boundary_command(
        mode,
        selection,
        width,
        segments,
        profile,
        miter,
        clamp_overlap,
        profile_curve,
        BevelBoundaryMode::ClosedOnly,
    )
}

#[allow(clippy::too_many_arguments)]
fn selected_bevel_modifier_boundary_command(
    mode: SelectionMode,
    selection: &ezee_core::Selection,
    width: f32,
    segments: u32,
    profile: f32,
    miter: MiterMode,
    clamp_overlap: bool,
    profile_curve: Option<&[[f32; 2]]>,
    boundary_mode: BevelBoundaryMode,
) -> Option<Command> {
    if boundary_mode != BevelBoundaryMode::ClosedOnly {
        let object_id = selection.active_object?;
        let (edge_mask, vertex_mask) = match (boundary_mode, mode) {
            (BevelBoundaryMode::OpenInteriorEdges, SelectionMode::Edge)
                if !selection.edges.is_empty() =>
            {
                (selection.edges.clone(), Vec::new())
            }
            (BevelBoundaryMode::BoundaryVertices, SelectionMode::Vertex)
                if !selection.vertices.is_empty() =>
            {
                (Vec::new(), selection.vertices.clone())
            }
            _ => return None,
        };
        return Some(Command::AddBevelOptions {
            object_id,
            name: "Bevel".into(),
            width,
            segments,
            profile,
            edge_mask,
            vertex_mask,
            miter: if boundary_mode == BevelBoundaryMode::BoundaryVertices {
                MiterMode::Auto
            } else {
                miter
            },
            clamp_overlap,
            profile_curve: profile_curve.map(<[_]>::to_vec),
            boundary_mode,
        });
    }
    if mode == SelectionMode::Vertex
        || (miter == MiterMode::Auto && !clamp_overlap && profile_curve.is_none())
    {
        return selected_bevel_modifier_command(mode, selection, width, segments, profile);
    }
    let object_id = selection.active_object?;
    (mode == SelectionMode::Edge && !selection.edges.is_empty()).then(|| Command::AddBevelOptions {
        object_id,
        name: "Bevel".into(),
        width,
        segments,
        profile,
        edge_mask: selection.edges.clone(),
        vertex_mask: Vec::new(),
        miter,
        clamp_overlap,
        profile_curve: profile_curve.map(<[_]>::to_vec),
        boundary_mode: BevelBoundaryMode::ClosedOnly,
    })
}

fn transform_edit_command(
    scene: &Scene,
    object_id: ObjectId,
    transform: Transform,
    auto_key: bool,
) -> Command {
    if auto_key {
        let interpolation = scene
            .object(object_id)
            .ok()
            .and_then(|object| {
                object
                    .transform_keyframes
                    .iter()
                    .find(|keyframe| (keyframe.frame - scene.current_frame).abs() <= 1.0e-5)
            })
            .map_or(Interpolation::Linear, |keyframe| keyframe.interpolation);
        Command::SetTransformKeyframe {
            object_id,
            keyframe: TransformKeyframe {
                frame: scene.current_frame,
                transform,
                interpolation,
            },
        }
    } else {
        Command::Transform {
            object_id,
            transform,
        }
    }
}

/// Build the explicit final-TRS command used when object mode has multiple
/// selected objects. The active object's drag supplies the local move,
/// rotation, or scale delta; each selected object keeps its own base TRS.
/// Group-pivot composition remains a separate contract because arbitrary TRS
/// values cannot represent every matrix result without shear.
fn selected_object_transform_command(
    scene: &Scene,
    active_object: ObjectId,
    active_transform: Transform,
    tool: Action,
) -> Option<Command> {
    if !matches!(tool, Action::Move | Action::Rotate | Action::Scale) {
        return None;
    }
    let active = scene.object(active_object).ok()?.transform.clone();
    let updates = scene
        .selected_objects()
        .iter()
        .filter_map(|id| {
            let object = scene.object(*id).ok()?;
            let mut transform = object.transform.clone();
            match tool {
                Action::Move => {
                    for axis in 0..3 {
                        transform.translation[axis] +=
                            active_transform.translation[axis] - active.translation[axis];
                    }
                }
                Action::Rotate => {
                    for axis in 0..3 {
                        transform.rotation_degrees[axis] +=
                            active_transform.rotation_degrees[axis] - active.rotation_degrees[axis];
                    }
                }
                Action::Scale => {
                    for axis in 0..3 {
                        transform.scale[axis] *= active_transform.scale[axis] / active.scale[axis];
                    }
                }
                _ => return None,
            }
            Some(ezee_core::ObjectTransformUpdate {
                object_id: *id,
                transform,
            })
        })
        .collect::<Vec<_>>();
    Some(Command::TransformObjects { updates })
}

/// Preview, Apply, and Save must author the same transform transaction.
fn object_transform_edit_command(
    scene: &Scene,
    object_id: ObjectId,
    transform: Transform,
    auto_key: bool,
    tool: Action,
) -> ezee_core::Result<Command> {
    if !auto_key && scene.selected_objects().len() > 1 {
        selected_object_transform_command(scene, object_id, transform, tool).ok_or_else(|| {
            ezee_core::EzeeError::InvalidArgument(
                "Use Move, Rotate, or Scale for the selected-object transform draft.".into(),
            )
        })
    } else {
        Ok(transform_edit_command(
            scene, object_id, transform, auto_key,
        ))
    }
}

struct EzeeApp {
    native_performance: Option<native_performance::Probe>,
    scene: Scene,
    camera: Camera,
    viewport: Viewport,
    boolean_transform_preview: boolean_transform_preview::BooleanTransformPreview,
    base_profiles: Vec<keymap::Profile>,
    profiles: Vec<keymap::Profile>,
    profile: usize,
    mode: SelectionMode,
    component_mode: SelectionMode,
    tool: Action,
    draft: Transform,
    draft_dirty: bool,
    snap: snapping::SnapSettings,
    components: component_transform::ComponentDraft,
    diagnostics: diagnostics_panel::DiagnosticsPanel,
    primitives: primitive_panel::PrimitivePanel,
    transform_mode: SelectionMode,
    path: String,
    status: String,
    history_panel: history_panel::HistoryPanel,
    tool_hints: tool_hints::ToolHints,
    operation: Option<OperationKind>,
    modeling: OperationParameters,
    repeat_operation: repeat_operation::RepeatOperation,
    modeling_preview: operation_panel::ModelingPreview,
    loop_placement: Option<loop_cut_interaction::Placement>,
    knife_placement: Option<knife_interaction::Placement>,
    operation_error: Option<String>,
    operation_feedback: String,
    selection_set_name: String,
    modifier_drafts: BTreeMap<(ObjectId, ezee_core::ModifierId), BevelModifier>,
    transform_modifier_drafts:
        BTreeMap<(ObjectId, ezee_core::ModifierId), ezee_core::TransformModifier>,
    simple_deform_drafts: simple_deform::SimpleDeformDrafts,
    boolean_add: boolean_panel::BooleanAddDraft,
    uv_editor: uv_panel::UvTransformEditor,
    material_drafts: BTreeMap<String, ezee_core::Material>,
    render_draft: ezee_core::RenderSettings,
    render_dirty: bool,
    light_presets: render_panel::LightPresetEditor,
    render_preview: Option<RenderPreview>,
    render_preview_open: bool,
    native_render: native_render::NativeRenderTasks,
    native_render_viewport_epoch: u64,
    import_panel: import_panel::ImportPanel,
    export_panel: export_panel::ExportPanel,
    animation_draft: ezee_core::AnimationSettings,
    animation_dirty: bool,
    auto_key: bool,
    keyframe_editor: animation_panel::KeyframeEditor,
    property_animation: property_animation::PropertyAnimationPanel,
    shape_editor: shape_panel::ShapeEditor,
    preferences_path: Option<PathBuf>,
    workspaces_path: Option<PathBuf>,
    workspaces: session::Workspaces,
    workspace_name: String,
    workspace_layout: session::WorkspaceLayout,
    workspace_window_open: bool,
    workspace_was_open: bool,
    workspace_focused_control: Option<egui::Id>,
    keymap_overrides_path: Option<PathBuf>,
    keymap_overrides: session::KeymapOverrides,
    keymap_editor: bool,
    keymap_draft: Vec<String>,
    keymap_mouse_navigation_draft: Option<keymap::MouseNavigationConfig>,
    keymap_error: String,
    keymap_exchange_path: String,
    first_launch: bool,
    help_open: bool,
    help_smoke_baseline: Option<serde_json::Value>,
    autosave: session::AutosaveManager,
    autosave_editor: bool,
    autosave_enabled_draft: bool,
    autosave_interval_draft: u64,
    recovery_candidates: Vec<session::RecoveryCandidate>,
    recovery_dialog: bool,
    document_guard: session::DocumentGuard,
    document_path: Option<PathBuf>,
    pending_save_path: String,
    options: Options,
    frames: u32,
    screenshot_requested: bool,
    palette: bool,
    palette_query: String,
    palette_selected: usize,
    palette_focus_search: bool,
    drag: Option<TransformDrag>,
    box_selection: BoxSelection,
    selection_rect: Option<egui::Rect>,
    selection_path: Vec<egui::Pos2>,
    selection_circle: Option<(egui::Pos2, f32)>,
    selection_paint: Option<(Vec<egui::Pos2>, f32)>,
    agent_bridge: Option<AgentBridge>,
    agent_events: Option<ezee_core::RenderJobEvents>,
    agent_renders: Arc<AtomicUsize>,
    agent_jobs: ezee_core::RenderJobManager,
    agent_smoke_ready: bool,
    agent_smoke_started: std::time::Instant,
    user_camera: Camera,
    named_view_active: bool,
}

impl EzeeApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        options: Options,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let mut visuals = egui::Visuals::dark();
        cc.egui_ctx.set_theme(egui::Theme::Dark);
        visuals.selection.bg_fill = Color32::from_rgb(33, 82, 77);
        visuals.selection.stroke = Stroke::new(1.0, ACCENT);
        cc.egui_ctx.set_visuals(visuals);
        let mut scene = if let Some(path) = &options.project {
            Scene::open(path)?
        } else if options.smoke_import.is_some()
            || options
                .native_performance
                .as_ref()
                .is_some_and(native_performance::Request::starts_empty)
        {
            // The opt-in native benchmark can measure the real empty-scene
            // startup path. Ordinary launches retain the familiar default cube.
            Scene::default()
        } else {
            let mut s = Scene::default();
            s.execute(Command::CreateCube {
                name: "Cube".into(),
                size: 2.0,
            })?;
            s
        };
        if options.smoke.is_some() && !options.smoke_agent_bridge && options.smoke_import.is_none()
        {
            scene.execute(Command::Inset {
                object_id: ObjectId(1),
                face_ids: vec![ezee_core::ComponentId(10)],
                amount: 0.2,
            })?;
            let cap = scene.selection().faces.clone();
            scene.execute(Command::Extrude {
                object_id: ObjectId(1),
                face_ids: cap,
                distance: 0.65,
            })?;
        }
        let draft = scene
            .selection()
            .active_object
            .and_then(|id| scene.object(id).ok())
            .map(|o| o.transform.clone())
            .unwrap_or_default();
        let state = cc
            .wgpu_render_state
            .clone()
            .ok_or("wgpu renderer is required")?;
        let adapter = state.adapter.get_info();
        eprintln!("EZEE viewport: {} ({:?})", adapter.name, adapter.backend);
        let native_performance = options
            .native_performance
            .clone()
            .map(|request| native_performance::Probe::new(request, state.clone()))
            .transpose()?;
        let path = options
            .project
            .as_ref()
            .map_or("untitled.ezee".into(), |p| p.to_string_lossy().into_owned());
        let render_draft = scene.render_settings.clone();
        let animation_draft = scene.animation_settings.clone();
        let base_profiles = keymap::presets();
        let settings_location = options.settings.clone().or_else(|| {
            if options.smoke.is_none() {
                session::preferences_path()
            } else {
                None
            }
        });
        let startup = safe_mode::Startup::new(options.safe_mode, settings_location.as_deref());
        let preferences_path = startup.preferences;
        let keymap_overrides_path = startup.keymap;
        let workspaces_path = startup.workspaces;
        let workspaces = workspaces_path
            .as_deref()
            .and_then(|path| session::Workspaces::load(path).ok().flatten())
            .unwrap_or_default();
        let workspace_name = "Modeling".to_string();
        let workspace_layout = workspaces
            .layouts
            .get(&workspace_name)
            .cloned()
            .unwrap_or_default();
        let keymap_exchange_path = preferences_path
            .as_deref()
            .map(session::keymap_exchange_path)
            .unwrap_or_else(|| PathBuf::from("ezee-keymap.json"))
            .to_string_lossy()
            .into_owned();
        let first_launch =
            preferences_path.as_ref().is_some_and(|path| !path.exists()) && options.smoke.is_none();
        let autosave = session::AutosaveManager::new(true, 120, settings_location.as_deref());
        let recovery_candidates = if options.smoke.is_none() {
            session::discover_recovery(autosave.directory()).unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut app = Self {
            native_performance,
            scene,
            camera: Camera::default(),
            viewport: Viewport::new(state),
            boolean_transform_preview: boolean_transform_preview::BooleanTransformPreview::default(
            ),
            profiles: base_profiles.clone(),
            base_profiles,
            profile: startup.profile,
            mode: if options.smoke.is_some()
                && !options.smoke_agent_bridge
                && options.smoke_import.is_none()
            {
                SelectionMode::Edge
            } else {
                SelectionMode::Object
            },
            component_mode: SelectionMode::Face,
            tool: Action::Select,
            draft,
            draft_dirty: false,
            snap: snapping::SnapSettings::default(),
            components: component_transform::ComponentDraft::default(),
            diagnostics: diagnostics_panel::DiagnosticsPanel::default(),
            primitives: primitive_panel::PrimitivePanel::default(),
            transform_mode: SelectionMode::Object,
            path,
            status: "Ready".into(),
            history_panel: history_panel::HistoryPanel::default(),
            tool_hints: tool_hints::ToolHints::default(),
            operation: None,
            modeling: OperationParameters::default(),
            repeat_operation: repeat_operation::RepeatOperation::default(),
            modeling_preview: operation_panel::ModelingPreview::default(),
            loop_placement: None,
            knife_placement: None,
            operation_error: None,
            operation_feedback: String::new(),
            selection_set_name: "Selection".into(),
            modifier_drafts: BTreeMap::new(),
            transform_modifier_drafts: BTreeMap::new(),
            simple_deform_drafts: simple_deform::SimpleDeformDrafts::default(),
            boolean_add: boolean_panel::BooleanAddDraft::default(),
            uv_editor: uv_panel::UvTransformEditor::default(),
            material_drafts: BTreeMap::new(),
            render_draft,
            render_dirty: false,
            light_presets: render_panel::LightPresetEditor::default(),
            render_preview: None,
            render_preview_open: false,
            native_render: native_render::NativeRenderTasks::default(),
            native_render_viewport_epoch: 0,
            import_panel: import_panel::ImportPanel::default(),
            export_panel: export_panel::ExportPanel::default(),
            animation_draft,
            animation_dirty: false,
            auto_key: false,
            keyframe_editor: animation_panel::KeyframeEditor::default(),
            property_animation: property_animation::PropertyAnimationPanel::default(),
            shape_editor: shape_panel::ShapeEditor::default(),
            preferences_path,
            workspaces_path,
            workspaces,
            workspace_name,
            workspace_layout,
            workspace_window_open: false,
            workspace_was_open: false,
            workspace_focused_control: None,
            keymap_overrides_path,
            keymap_overrides: session::KeymapOverrides::default(),
            keymap_editor: false,
            keymap_draft: Vec::new(),
            keymap_mouse_navigation_draft: None,
            keymap_error: String::new(),
            keymap_exchange_path,
            first_launch,
            help_open: options.guide || options.smoke_help,
            help_smoke_baseline: None,
            autosave,
            autosave_editor: false,
            autosave_enabled_draft: true,
            autosave_interval_draft: 120,
            recovery_dialog: !recovery_candidates.is_empty(),
            recovery_candidates,
            document_guard: session::DocumentGuard::default(),
            document_path: options.project.clone(),
            pending_save_path: String::new(),
            options,
            frames: 0,
            screenshot_requested: false,
            palette: false,
            palette_query: String::new(),
            palette_selected: 0,
            palette_focus_search: false,
            drag: None,
            box_selection: BoxSelection::default(),
            selection_rect: None,
            selection_path: Vec::new(),
            selection_circle: None,
            selection_paint: None,
            agent_bridge: None,
            agent_events: None,
            agent_renders: Arc::new(AtomicUsize::new(0)),
            agent_jobs: ezee_core::RenderJobManager::default(),
            agent_smoke_ready: false,
            agent_smoke_started: std::time::Instant::now(),
            user_camera: Camera::default(),
            named_view_active: false,
        };
        if let Some(path) = app.options.agent_bridge.clone() {
            let repaint = cc.egui_ctx.clone();
            app.agent_bridge = Some(AgentBridge::bind(&path, move || repaint.request_repaint())?);
            app.status = format!("Agent bridge listening; descriptor {}", path.display());
        }
        if app.options.project.is_some() {
            if let Ok(digest) = app.scene.digest() {
                app.document_guard.saved(digest);
            }
        }
        if app.options.smoke_render_preview {
            app.render_preview(&cc.egui_ctx);
            app.finish_native_render_smoke(&cc.egui_ctx)?;
        }
        if let Some(path) = &app.preferences_path {
            match session::Preferences::load(path) {
                Ok(Some(preferences)) => {
                    app.first_launch = false;
                    app.snap = preferences.snap;
                    app.autosave.configure(
                        preferences.autosave_enabled,
                        preferences.autosave_interval_seconds,
                    );
                    app.autosave_enabled_draft = preferences.autosave_enabled;
                    app.autosave_interval_draft = preferences.autosave_interval_seconds;
                    if let Some(index) = app
                        .profiles
                        .iter()
                        .position(|p| p.navigation == preferences.keymap_preset)
                    {
                        app.profile = index;
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    app.status =
                        format!("Settings could not be loaded from {}: {e}", path.display())
                }
            }
        }
        if let Some(path) = app.keymap_overrides_path.clone() {
            match session::KeymapOverrides::load(&path) {
                Ok(Some(overrides)) => {
                    let mut profiles = app.profiles.clone();
                    let mut load_error = None;
                    for profile in &mut profiles {
                        if let Some(bindings) = overrides.profiles.get(&profile.navigation) {
                            if let Err(error) = keymap::apply_overrides(profile, bindings) {
                                load_error = Some(format!(
                                    "Keymap overrides for {} could not be applied: {error}",
                                    profile.name
                                ));
                                break;
                            }
                        }
                        if let Some(mouse_navigation) =
                            overrides.mouse_navigation.get(&profile.navigation)
                        {
                            profile.mouse_navigation_config = Some(mouse_navigation.clone());
                        }
                    }
                    if let Some(error) = load_error {
                        app.status = error;
                    } else {
                        app.profiles = profiles;
                        app.keymap_overrides = overrides;
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    app.status = format!(
                        "Keymap overrides could not be loaded from {}: {error}",
                        path.display()
                    );
                }
            }
        }
        if app.options.smoke.is_some()
            && !app.options.smoke_agent_bridge
            && app.options.smoke_import.is_none()
        {
            // Exercise the same selection and action path as the tool button.
            app.execute(Command::SelectEdges {
                object_id: ObjectId(1),
                edges: vec![EdgeRef::new(
                    ezee_core::ComponentId(1),
                    ezee_core::ComponentId(5),
                )?],
            });
            app.modeling.loop_position = 0.6;
            app.action(Action::LoopCut);
            app.apply_operation();
            app.operation = None;
            if app.status != "mesh.loop_cut" {
                return Err(app.status.clone().into());
            }
            if app.options.smoke_bevel
                || app.options.smoke_vertex_bevel
                || app.options.smoke_rounded_bevel
                || app.options.smoke_modifier_masks
            {
                app.execute(Command::CreateCube {
                    name: if app.options.smoke_vertex_bevel {
                        "Adjacent vertex chamfer"
                    } else {
                        "Connected-edge chamfer"
                    }
                    .into(),
                    size: 2.0,
                });
                let object_id = app
                    .scene
                    .selection()
                    .active_object
                    .ok_or("bevel fixture has no object")?;
                app.execute(Command::Delete {
                    object_id: ObjectId(1),
                });
                if app.options.smoke_vertex_bevel {
                    app.execute(Command::SelectVertices {
                        object_id,
                        vertex_ids: vec![ezee_core::ComponentId(2), ezee_core::ComponentId(6)],
                    });
                    app.mode = SelectionMode::Vertex;
                } else {
                    app.execute(Command::SelectEdges {
                        object_id,
                        edges: vec![
                            EdgeRef::new(ezee_core::ComponentId(2), ezee_core::ComponentId(6))?,
                            EdgeRef::new(ezee_core::ComponentId(5), ezee_core::ComponentId(6))?,
                            EdgeRef::new(ezee_core::ComponentId(6), ezee_core::ComponentId(7))?,
                        ],
                    });
                    app.mode = SelectionMode::Edge;
                }
                app.modeling.bevel_width = 0.3;
                app.modeling.bevel_segments =
                    if app.options.smoke_rounded_bevel || app.options.smoke_modifier_masks {
                        6
                    } else {
                        1
                    };
                if app.options.smoke_modifier_masks {
                    app.execute(
                        selected_bevel_modifier_command(
                            app.mode,
                            app.scene.selection(),
                            app.modeling.bevel_width,
                            app.modeling.bevel_segments,
                            app.modeling.bevel_profile,
                        )
                        .ok_or("no mask selection")?,
                    );
                    if app.status != "modifier.add_bevel" {
                        return Err(app.status.clone().into());
                    }
                    let object = app.scene.object(object_id)?;
                    let Modifier::Bevel(edge_bevel) = object.modifiers[0].clone() else {
                        return Err("modifier mask smoke expected a Bevel modifier".into());
                    };
                    let mut vertex_bevel = edge_bevel.clone();
                    vertex_bevel.edge_mask.clear();
                    vertex_bevel.vertex_mask =
                        vec![ezee_core::ComponentId(2), ezee_core::ComponentId(6)];
                    vertex_bevel.segments = 1;
                    app.execute(Command::SetModifier {
                        object_id,
                        modifier: Modifier::Bevel(vertex_bevel),
                    });
                    if app.status != "modifier.set"
                        || app
                            .scene
                            .object(object_id)?
                            .evaluated_mesh()?
                            .vertices
                            .len()
                            != 12
                    {
                        return Err("native vertex mask switch failed".into());
                    }
                    app.execute(Command::SetModifier {
                        object_id,
                        modifier: Modifier::Bevel(edge_bevel),
                    });
                    let object = app.scene.object(object_id)?;
                    let stats = object.evaluated_mesh()?.validate()?;
                    if app.status != "modifier.set"
                        || object.mesh.vertices.len() != 8
                        || stats.faces <= 10
                        || stats.boundary_edges != 0
                    {
                        return Err("native edge mask evaluation failed".into());
                    }
                    app.mode = SelectionMode::Object;
                    app.status = "Bevel masks: 3 rounded edges; source cage preserved; vertex switch verified".into();
                } else {
                    app.action(Action::Bevel);
                    app.apply_operation();
                    app.operation = None;
                    let stats = app.scene.object(object_id)?.mesh.validate()?;
                    let (command, faces) = if app.options.smoke_vertex_bevel {
                        ("mesh.bevel_vertices", 8)
                    } else {
                        ("mesh.bevel_edges", 10)
                    };
                    let face_count_ok = if app.options.smoke_rounded_bevel {
                        stats.faces > faces
                    } else {
                        stats.faces == faces
                    };
                    if app.status != command || !face_count_ok || stats.boundary_edges != 0 {
                        return Err(format!("selected bevel smoke failed: {}", app.status).into());
                    }
                }
            }
            if app.options.smoke_components {
                app.mode = SelectionMode::Face;
                let faces_before = app.scene.object(ObjectId(1))?.mesh.faces.len();
                let face = app.scene.object(ObjectId(1))?.mesh.faces[0].id;
                app.execute(Command::SelectFaces {
                    object_id: ObjectId(1),
                    face_ids: vec![face],
                });
                app.action(Action::Delete);
                if app.status != "mesh.delete_faces"
                    || app.scene.object(ObjectId(1))?.mesh.faces.len() != faces_before - 1
                {
                    return Err(format!("component deletion smoke failed: {}", app.status).into());
                }
                app.action(Action::Undo);
                app.mode = SelectionMode::Vertex;
                let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800., 600.));
                let (_, vertex, _, _) = app
                    .camera
                    .visible_vertices(&app.scene, rect, None)
                    .into_iter()
                    .next()
                    .ok_or("no visible source vertex")?;
                app.execute(Command::SelectVertices {
                    object_id: ObjectId(1),
                    vertex_ids: vec![vertex],
                });
                app.status = "Vertex selection / component delete + undo verified".into();
            }
            if app.options.smoke_modifiers
                || app.options.smoke_materials
                || app.options.smoke_textures
            {
                app.execute(Command::AddBevel {
                    object_id: ObjectId(1),
                    name: "Bevel".into(),
                    width: 0.04,
                    segments: 1,
                    profile: 0.5,
                    edge_mask: vec![],
                    vertex_mask: vec![],
                });
                if app.status != "modifier.add_bevel" {
                    return Err(app.status.clone().into());
                }
                app.mode = SelectionMode::Object;
            }
            if app.options.smoke_materials || app.options.smoke_textures {
                app.execute_commands(
                    vec![
                        Command::CreateMaterial {
                            material: ezee_core::Material {
                                name: "Ocean".into(),
                                base_color: [0.03, 0.28, 0.38, 1.0],
                                metallic: 0.65,
                                roughness: 0.22,
                                emission_color: [0.0, 0.15, 0.3],
                                emission_strength: 0.25,
                                ambient_occlusion: 0.8,
                                base_color_texture: None,
                                normal_texture: None,
                                height_texture: None,
                                normal_scale: 1.0,
                                height_scale: 0.05,
                                blend_mode: Default::default(),
                                transmission: 0.0,
                            },
                        },
                        Command::AssignMaterial {
                            object_id: ObjectId(1),
                            material: "Ocean".into(),
                        },
                    ],
                    "PBR material smoke",
                );
                if app.status != "PBR material smoke" {
                    return Err(app.status.clone().into());
                }
            }
            if app.options.smoke_textures {
                let output = app.options.smoke.as_ref().expect("smoke path");
                let texture_path = output.with_extension("texture.png");
                let project_path = output.with_extension("texture.ezee");
                let image = image::RgbaImage::from_fn(128, 128, |x, y| {
                    let color = if (x / 16 + y / 16) % 2 == 0 {
                        [32, 155, 190, 255]
                    } else {
                        [240, 220, 155, 255]
                    };
                    image::Rgba(color)
                });
                image.save(&texture_path)?;
                let mut material = app.scene.materials()["Ocean"].clone();
                material.base_color = [1.0; 4];
                material.metallic = 0.05;
                material.roughness = 0.5;
                material.emission_strength = 0.0;
                material.base_color_texture = Some(ezee_core::TextureRef {
                    path: texture_path
                        .file_name()
                        .expect("filename")
                        .to_string_lossy()
                        .into_owned(),
                    color_space: ezee_core::TextureColorSpace::Srgb,
                });
                app.execute_commands(
                    vec![
                        Command::SetMaterial {
                            name: "Ocean".into(),
                            material,
                        },
                        Command::UvBoxProject {
                            object_id: ObjectId(1),
                            tiles_per_meter: 1.0,
                        },
                    ],
                    "Texture smoke",
                );
                if app.status != "Texture smoke" || !app.save_to(project_path) {
                    return Err(app.status.clone().into());
                }
                let assets = app.scene.load_assets();
                if assets
                    .diagnostics
                    .iter()
                    .any(|r| r.status != "ready" || !r.objects_without_complete_uv0.is_empty())
                {
                    return Err("texture smoke assets did not resolve".into());
                }
                app.status = "Texture smoke: PNG decoded, UV0 propagated through Bevel".into();
            }
            if app.options.smoke_unsaved {
                let target = app
                    .options
                    .smoke
                    .as_ref()
                    .expect("smoke path")
                    .with_extension("open-target.ezee");
                if let Some(parent) = target.parent().filter(|p| !p.as_os_str().is_empty()) {
                    std::fs::create_dir_all(parent)?;
                }
                Scene::default().save(&target)?;
                let before = app.scene.summary()?;
                app.path = target.to_string_lossy().into_owned();
                app.open();
                if app.document_guard.pending != Some(session::PendingAction::Open(target))
                    || app.scene.summary()? != before
                {
                    return Err("unsaved Open guard did not preserve the current document".into());
                }
                app.status = "Unsaved Open guard smoke: current document preserved".into();
            }
        }
        if app.options.smoke_orthographic {
            let before = app.scene.summary()?;
            app.action(Action::FrameAll);
            app.action(Action::ToggleProjection);
            for action in [
                Action::ViewTop,
                Action::ViewBottom,
                Action::ViewFront,
                Action::ViewBack,
                Action::ViewLeft,
                Action::ViewRight,
                Action::ViewCamera,
                Action::ViewUser,
                Action::ViewTop,
            ] {
                app.action(action);
            }
            if !app.camera.orthographic || app.scene.summary()? != before {
                return Err("viewport camera actions changed scene content".into());
            }
        }
        if app.options.smoke_auto_key {
            let object_id = app
                .scene
                .selection()
                .active_object
                .ok_or("auto-key smoke has no selected object")?;
            let base = app.scene.object(object_id)?.transform.clone();
            app.execute(Command::SetFrame { frame: 10.0 });
            app.auto_key = true;
            app.sync_draft();
            let mut pose = app.draft.clone();
            pose.translation[0] += 1.5;
            app.commit_transform(object_id, pose.clone());
            let object = app.scene.object(object_id)?;
            if object.transform != base
                || object.transform_at(10.0)? != pose
                || object
                    .transform_keyframes
                    .iter()
                    .all(|keyframe| (keyframe.frame - 10.0).abs() > 1.0e-5)
            {
                return Err("auto-key smoke did not commit the current-frame pose".into());
            }
            app.status = "Auto-key smoke: current-frame pose committed".into();
        }
        if app.options.smoke_keyframes {
            app.smoke_keyframes()?;
        }
        if app.options.smoke_multi_key_retime {
            app.smoke_multi_key_retime()?;
        }
        if app.options.smoke_multi_key_scale {
            app.smoke_multi_key_scale()?;
        }
        if app.options.smoke_depth_of_field {
            app.smoke_depth_of_field(&cc.egui_ctx)?;
        }
        if app.options.smoke_knife {
            app.smoke_knife()?;
        }
        if app.options.smoke_knife_intersections {
            app.smoke_knife_intersections()?;
        }
        if app.options.smoke_planar_handles {
            app.scene = interaction::smoke_planar_handles()?;
            app.mode = SelectionMode::Object;
            app.sync_draft();
            app.tool = Action::Move;
            app.frame_all();
            app.status = "Planar Move handles: captured channels, snapping, history and cancellation verified".into();
        }
        if app.options.smoke_vertex_snapping {
            app.scene = interaction::smoke_vertex_snapping()?;
            app.mode = SelectionMode::Object;
            app.sync_draft();
            app.tool = Action::Move;
            app.snap.vertex_enabled = true;
            app.frame_all();
            app.status = "Move vertex snapping: captured targets, constrained witnesses and guarded history verified".into();
        }
        if app.options.smoke_edge_snapping {
            app.scene = interaction::smoke_edge_snapping()?;
            app.mode = SelectionMode::Object;
            app.sync_draft();
            app.tool = Action::Move;
            app.snap.vertex_enabled = false;
            app.snap.edge_enabled = true;
            app.frame_all();
            app.status = "Move edge snapping: captured source edges, constrained witnesses and guarded history verified".into();
        }
        if app.options.smoke_grid_snapping {
            app.scene = interaction::smoke_grid_snapping()?;
            app.mode = SelectionMode::Object;
            app.sync_draft();
            app.tool = Action::Move;
            app.snap.grid_enabled = true;
            app.snap.grid_step = 0.5;
            app.frame_all();
            app.status = "World grid Move: absolute coordinates, captured constraints and guarded history verified".into();
        }
        if app.options.smoke_modifier_catalog {
            app.smoke_modifier_catalog()?;
        }
        if app.options.smoke_surface_snapping {
            app.scene = interaction::smoke_surface_snapping()?;
            app.mode = SelectionMode::Object;
            app.sync_draft();
            app.tool = Action::Move;
            app.snap.vertex_enabled = false;
            app.snap.edge_enabled = false;
            app.snap.surface_enabled = true;
            app.frame_all();
            if let Some(capture) = &app.options.smoke {
                let report = serde_json::json!({
                    "workflow": "surface_snapping", "profiles": app.profiles.len(),
                    "case_count": app.profiles.len() * 2 * 2,
                    "perspective_and_orthographic": true, "axis_and_plane": true,
                    "face_interior_witnesses": true, "preview_source_unchanged": true,
                    "escape_restores_draft": true, "one_step_history_undo_redo": true,
                    "replay_digest": app.scene.command_log_file()?.replay()?.digest()?,
                    "scene_digest": app.scene.digest()?,
                    "input_evidence": "synthetic egui production controller"
                });
                std::fs::write(
                    capture.with_extension("surface-snap.json"),
                    serde_json::to_vec_pretty(&report)?,
                )?;
            }
            app.status = "Surface Move: face-interior targets, perspective witnesses, cancellation and history verified".into();
        }
        if app.options.smoke_model_export {
            let capture = app
                .options
                .smoke
                .as_ref()
                .ok_or("Export smoke needs a capture path")?;
            let output_base = capture.with_extension("export");
            let report = app
                .export_panel
                .smoke_export(&cc.egui_ctx, &app.scene, &output_base)?;
            std::fs::write(
                capture.with_extension("export.json"),
                serde_json::to_vec_pretty(&report)?,
            )?;
            app.status = "Native glTF/GLB export: worker, explicit replacement and scene/history preservation verified".into();
        }
        if app.options.smoke_boolean_modifier {
            app.smoke_boolean_modifier()?;
        }
        if app.options.smoke_snap_preferences {
            app.smoke_snap_preferences()?;
        }
        if app.options.smoke_obj_import_options {
            app.smoke_obj_import_options()?;
        }
        if app.options.smoke_timeline_drag {
            app.smoke_timeline_drag()?;
        }
        if app.options.smoke_native_render_jobs {
            app.smoke_native_render_jobs(&cc.egui_ctx)?;
        }
        if app.options.smoke_conformal_uv {
            app.smoke_conformal_uv()?;
        }
        if app.options.smoke_property_keying {
            app.smoke_property_keying()?;
        }
        if app.options.smoke_simple_deform {
            app.smoke_simple_deform()?;
        }
        if app.options.smoke_uv_transform {
            app.smoke_uv_transform()?;
        }
        if app.options.smoke_light_presets {
            app.smoke_light_presets()?;
        }
        if app.options.smoke_modeling_workflows {
            app.smoke_modeling_workflows()?;
        }
        if app.options.smoke_bevel_after_recess {
            app.smoke_bevel_after_recess()?;
        }
        if app.options.smoke_shapes {
            app.smoke_shapes()?;
        }
        if app.options.smoke_bridge {
            app.smoke_bridge_preview()?;
        }
        if app.options.smoke_topology {
            app.smoke_topology_preview()?;
        }
        if app.options.smoke_loop_multiple {
            app.smoke_multiple_loop_preview()?;
        }
        if app.options.smoke_loop_offset {
            app.smoke_loop_offset_preview()?;
        }
        if app.options.smoke_edge_slide {
            app.smoke_edge_slide_preview()?;
        }
        if app.options.smoke_loop_hover {
            app.smoke_loop_hover()?;
        }
        if app.options.smoke_operation_panel {
            app.smoke_operations()?;
        }
        if app.options.smoke_extrude_inset {
            app.smoke_extrude_inset_options()?;
        }
        if app.options.smoke_bevel_options {
            app.smoke_bevel_options()?;
        }
        if app.options.smoke_bevel_profile {
            app.smoke_bevel_profile()?;
        }
        if app.options.smoke_bevel_boundary {
            app.smoke_bevel_boundary()?;
        }
        if app.options.smoke_object_combine {
            app.smoke_object_combine()?;
        }
        if app.options.smoke_repeat_last {
            app.smoke_repeat_last_native()?;
        }
        if app.options.smoke_transform_channels {
            app.smoke_transform_channels()?;
        }
        if app.options.smoke_transform_freeze {
            app.smoke_transform_freeze()?;
        }
        if app.options.smoke_dissolve {
            app.smoke_dissolve()?;
        }
        if app.options.smoke_mirror {
            app.execute(Command::CreateCube {
                name: "Mirror fixture".into(),
                size: 2.0,
            });
            let object_id = app
                .scene
                .selection()
                .active_object
                .ok_or("mirror smoke has no active object")?;
            app.execute(Command::AddMirror {
                object_id,
                name: "Mirror".into(),
                axis: MirrorAxis::X,
                merge: true,
                clipping: true,
                bisect: true,
                merge_distance: 0.001,
            });
            let evaluated = app.scene.object(object_id)?.evaluated_mesh()?;
            let stats = evaluated.validate()?;
            if stats.boundary_edges != 0
                || evaluated.vertices.len() != 12
                || evaluated.faces.len() != 10
            {
                return Err("mirror smoke did not produce closed bisected geometry".into());
            }
            app.status = "Mirror smoke: bisect, merge, and closed evaluation verified".into();
        }
        if app.options.smoke_array {
            app.execute(Command::CreateCube {
                name: "Array fixture".into(),
                size: 2.0,
            });
            let object_id = app
                .scene
                .selection()
                .active_object
                .ok_or("array smoke has no active object")?;
            app.execute(Command::AddArray {
                object_id,
                name: "Array".into(),
                count: 3,
                offset: [2.5, 0.0, 0.0],
                object_offset: Transform::default(),
            });
            let evaluated = app.scene.object(object_id)?.evaluated_mesh()?;
            let stats = evaluated.validate()?;
            if stats.boundary_edges != 0 || stats.vertices != 24 || stats.faces != 18 {
                return Err("array smoke did not produce three closed copies".into());
            }
            app.status = "Array smoke: three closed local-space copies verified".into();
        }
        if app.options.smoke_solidify {
            app.execute(Command::CreateCube {
                name: "Solidify fixture".into(),
                size: 2.0,
            });
            let object_id = app
                .scene
                .selection()
                .active_object
                .ok_or("solidify smoke has no active object")?;
            app.execute(Command::DeleteFaces {
                object_id,
                face_ids: vec![ezee_core::ComponentId(9)],
            });
            app.execute(Command::AddSolidify {
                object_id,
                name: "Solidify".into(),
                thickness: 0.2,
                offset: 0.0,
            });
            let evaluated = app.scene.object(object_id)?.evaluated_mesh()?;
            let stats = evaluated.validate()?;
            if stats.boundary_edges != 0 || stats.vertices != 16 || stats.faces != 28 {
                return Err("solidify smoke did not close the open shell".into());
            }
            app.status = "Solidify smoke: open boundary closed with a validated shell".into();
        }
        if app.options.smoke_subdivision {
            app.execute(Command::CreateCube {
                name: "Subdivision fixture".into(),
                size: 2.0,
            });
            let object_id = app
                .scene
                .selection()
                .active_object
                .ok_or("subdivision smoke has no active object")?;
            app.execute(Command::AddSubdivision {
                object_id,
                name: "Subdivision".into(),
                levels: 1,
                render_levels: 2,
            });
            let object = app.scene.object(object_id)?;
            let viewport = object.evaluate(ezee_core::EvaluationTarget::Viewport)?;
            let viewport_stats = viewport.validate_renderable()?;
            let render = object.evaluate(ezee_core::EvaluationTarget::Render)?;
            let render_stats = render.validate_renderable()?;
            if viewport_stats.boundary_edges != 0
                || viewport_stats.vertices != 26
                || viewport_stats.faces != 24
                || render_stats.vertices != 98
                || render_stats.faces != 96
            {
                return Err(
                    "subdivision smoke did not produce expected Catmull-Clark levels".into(),
                );
            }
            app.status = "Subdivision smoke: viewport/render Catmull-Clark levels verified".into();
        }
        if let Some(path) = app.options.smoke_import.clone() {
            app.import_panel.open = true;
            app.import_panel.path = path.to_string_lossy().into_owned();
            if !app.import_model(path) {
                return Err(app.status.clone().into());
            }
        }
        if app.options.smoke_component_transforms {
            app.smoke_component_transforms()?;
        }
        if app.options.smoke_diagnostics {
            app.execute(Command::CreateCube {
                name: "Open boundary fixture".into(),
                size: 2.0,
            });
            let id = app
                .scene
                .selection()
                .active_object
                .ok_or("missing diagnostics fixture")?;
            app.execute(Command::Delete {
                object_id: ObjectId(1),
            });
            app.execute(Command::DeleteFaces {
                object_id: id,
                face_ids: vec![ezee_core::ComponentId(10)],
            });
            let before = app.scene.summary()?;
            app.action(Action::Diagnostics);
            app.diagnostics.update(&app.scene);
            if app
                .scene
                .mesh_diagnostics(id, ezee_core::DiagnosticsTarget::Source, None)?
                .diagnostics
                .stats
                .boundary_edges
                != 4
                || app.scene.summary()? != before
            {
                return Err("diagnostics smoke altered document or missed open boundary".into());
            }
            app.mode = SelectionMode::Object;
            app.frame_selected();
            app.status =
                "Mesh diagnostics: four boundary edges verified; document unchanged".into();
        }
        if app.options.smoke_face_orientation {
            app.smoke_face_orientation()?;
        }
        if app.options.smoke_normals {
            app.smoke_normals()?;
        }
        if app.options.smoke_quadrangulate {
            app.smoke_quadrangulate_preview()?;
        }
        if app.options.smoke_agent_snapshot {
            app.smoke_agent_snapshot()?;
        }
        if app.options.smoke_help {
            app.help_smoke_baseline = Some(serde_json::json!({
                "summary": app.scene.summary()?,
                "history": app.scene.command_log_file()?,
            }));
        }
        Ok(app)
    }

    fn smoke_face_orientation(&mut self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.scene = Scene::default();
        self.sync_draft();
        for (x, reversed) in [(-1.25, false), (1.25, true)] {
            self.scene.execute(Command::CreatePlane {
                name: if reversed {
                    "Back winding"
                } else {
                    "Front winding"
                }
                .into(),
                width: 2.0,
                length: 3.0,
                segments_x: 1,
                segments_y: 1,
            })?;
            let object_id = self
                .scene
                .selection()
                .active_object
                .ok_or("missing plane")?;
            self.scene.execute(Command::Transform {
                object_id,
                transform: Transform {
                    translation: [x, 0.0, 0.0],
                    ..Default::default()
                },
            })?;
            if reversed {
                let face_ids = self
                    .scene
                    .object(object_id)?
                    .mesh
                    .faces
                    .iter()
                    .map(|f| f.id)
                    .collect();
                self.scene.execute(Command::FlipNormals {
                    object_id,
                    face_ids,
                })?;
            }
        }
        self.sync_draft();
        let before = self.scene.summary()?;
        self.viewport.display_mode = viewport::ViewportDisplayMode::FaceOrientation;
        if self.scene.summary()? != before {
            return Err("Face Orientation changed scene state".into());
        }
        self.mode = SelectionMode::Object;
        self.frame_all();
        self.status =
            "Face orientation: blue front / red back; opaque diagnostic; scene unchanged".into();
        Ok(())
    }

    fn smoke_normals(&mut self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.scene = Scene::default();
        self.cancel_operation();
        self.scene.execute(Command::CreateCube {
            name: "Evaluated normal diagnostics".into(),
            size: 2.0,
        })?;
        let object_id = self
            .scene
            .selection()
            .active_object
            .ok_or("missing normal fixture")?;
        self.scene
            .execute(Command::RecalculateNormals { object_id })?;
        self.scene.execute(Command::Transform {
            object_id,
            transform: Transform {
                rotation_degrees: [20.0, -15.0, 15.0],
                scale: [1.4, 0.7, 1.2],
                ..Default::default()
            },
        })?;
        self.sync_draft();
        let before = self.scene.summary()?;
        let journal = serde_json::to_value(self.scene.command_log_file()?)?;
        self.viewport.display_mode = viewport::ViewportDisplayMode::Solid;
        self.viewport.normals.faces = true;
        self.viewport.normals.corners = true;
        self.viewport.normals.length = 0.45;
        self.viewport.normals.xray = false;
        if self.scene.summary()? != before
            || serde_json::to_value(self.scene.command_log_file()?)? != journal
        {
            return Err("Normal diagnostics changed the document".into());
        }
        self.mode = SelectionMode::Object;
        self.frame_all();
        self.status =
            "Normals: cyan faces / magenta corners; world length 0.45; scene unchanged".into();
        Ok(())
    }

    fn smoke_quadrangulate_preview(
        &mut self,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.smoke_modeling_previews()?;
        self.scene = Scene::default();
        self.cancel_operation();
        self.scene.execute(Command::CreatePlane {
            name: "Quadrangulate preview".into(),
            width: 6.0,
            length: 4.0,
            segments_x: 3,
            segments_y: 2,
        })?;
        let object_id = self
            .scene
            .selection()
            .active_object
            .ok_or("missing quad fixture")?;
        let face_ids = self
            .scene
            .object(object_id)?
            .mesh
            .faces
            .iter()
            .map(|face| face.id)
            .collect();
        self.scene.execute(Command::TriangulateFaces {
            object_id,
            face_ids,
        })?;
        self.sync_draft();
        let source = self.scene.summary()?;
        self.mode = SelectionMode::Face;
        self.action(Action::Quadrangulate);
        self.refresh_modeling_preview();
        let candidate = self
            .modeling_preview
            .scene
            .as_ref()
            .ok_or("missing quadrangulate preview")?;
        if candidate.object(object_id)?.mesh.faces.len() != 6
            || self.scene.summary()? != source
            || !self.has_pending_drafts()
        {
            return Err("Quadrangulate preview changed source or failed to form six quads".into());
        }
        self.frame_all();
        self.status =
            "56 operation/profile cases verified; Quadrangulate preview: 12 triangles to 6 quads"
                .into();
        Ok(())
    }

    fn import_model(&mut self, path: PathBuf) -> bool {
        if self.has_pending_drafts() || self.document_guard.pending.is_some() || self.drag.is_some()
        {
            self.status =
                "Apply or reset pending edits and resolve document dialogs before importing".into();
            return false;
        }
        match import_panel::import_model_with_options(
            &mut self.scene,
            &path,
            &self.import_panel.obj_options,
        ) {
            Ok(summary) => {
                let (count, warnings) = (summary.object_count, summary.warnings);
                self.sync_draft();
                self.mode = SelectionMode::Object;
                self.frame_selected();
                self.import_panel.feedback =
                    format!("Imported {count} object(s); {} warning(s)", warnings.len());
                self.status = self.import_panel.feedback.clone();
                self.import_panel.warnings = warnings;
                self.import_panel.conversion = summary.conversion;
                true
            }
            Err(error) => {
                self.import_panel.feedback = format!("Import failed; scene preserved: {error}");
                self.import_panel.warnings.clear();
                self.import_panel.conversion = None;
                self.status = self.import_panel.feedback.clone();
                false
            }
        }
    }

    fn sync_draft(&mut self) {
        self.repeat_operation.reconcile(&self.scene);
        self.keyframe_editor.cancel();
        self.property_animation.reset();
        self.shape_editor.reconcile(&self.scene);
        self.shape_editor.invalidate();
        self.components.reset();
        self.transform_mode = self.mode;
        self.draft = self
            .scene
            .selection()
            .active_object
            .and_then(|id| self.scene.object(id).ok())
            .and_then(|object| {
                if self.auto_key {
                    object.transform_at(self.scene.current_frame).ok()
                } else {
                    Some(object.transform.clone())
                }
            })
            .unwrap_or_default();
        self.draft_dirty = false;
        self.drag = None;
        self.box_selection.cancel();
        self.selection_rect = None;
        self.selection_path.clear();
        self.selection_circle = None;
        self.selection_paint = None;
        self.modifier_drafts.clear();
        self.transform_modifier_drafts.clear();
        self.simple_deform_drafts.reset();
        self.boolean_add.reset();
        self.boolean_transform_preview.reset();
        self.uv_editor.reset();
        self.material_drafts.clear();
        self.render_draft = self.scene.render_settings.clone();
        self.render_dirty = false;
        self.light_presets.reset();
        self.animation_draft = self.scene.animation_settings.clone();
        self.animation_dirty = false;
    }

    fn smoke_operations(&mut self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.smoke_modeling_previews()?;
        let object_id = self
            .scene
            .selection()
            .active_object
            .ok_or("operation smoke has no active object")?;
        let face_id = self
            .scene
            .object(object_id)?
            .mesh
            .faces
            .first()
            .ok_or("operation smoke object has no face")?
            .id;
        self.mode = SelectionMode::Face;
        self.execute(Command::SelectFaces {
            object_id,
            face_ids: vec![face_id],
        });
        let selected_revision = self.scene.revision;
        let before_apply = self.scene.digest()?;
        let before_vertices = self.scene.object(object_id)?.mesh.vertices.len();
        self.activate_operation(OperationKind::Extrude);
        self.modeling.extrude = 0.15;
        if self.scene.revision != selected_revision || self.scene.digest()? != before_apply {
            return Err("opening the operation panel changed the scene".into());
        }
        self.apply_operation();
        if self.operation_error.is_some() || self.status != "mesh.extrude" {
            return Err(format!("operation smoke apply failed: {}", self.status).into());
        }
        if self.scene.revision != selected_revision + 1
            || self.scene.object(object_id)?.mesh.vertices.len() <= before_vertices
        {
            return Err("operation smoke Apply did not commit one geometry change".into());
        }
        let applied = self.scene.digest()?;
        self.scene.undo()?;
        self.sync_draft();
        if self.scene.digest()? != before_apply {
            return Err("operation smoke undo did not restore the pre-Apply scene".into());
        }
        self.scene.redo()?;
        self.sync_draft();
        if self.scene.digest()? != applied {
            return Err("operation smoke undo/redo did not restore the applied result".into());
        }
        self.activate_operation(OperationKind::Extrude);
        self.operation_feedback = "Operation smoke: Apply, undo, and redo verified".into();
        Ok(())
    }

    fn smoke_modeling_previews(&mut self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        // These isolated cases exercise the real native document policy. They
        // deliberately do not stand in for native OS input delivery tests.
        let fixture_dir = tempfile::tempdir()?;
        let object_id = ObjectId(1);
        for profile in 0..self.profiles.len() {
            self.profile = profile;
            for (operation, mode, action) in [
                (
                    OperationKind::Extrude,
                    SelectionMode::Face,
                    Some(Action::Extrude),
                ),
                (
                    OperationKind::Inset,
                    SelectionMode::Face,
                    Some(Action::Inset),
                ),
                (
                    OperationKind::LoopCut,
                    SelectionMode::Edge,
                    Some(Action::LoopCut),
                ),
                (
                    OperationKind::EdgeSlide,
                    SelectionMode::Edge,
                    Some(Action::EdgeSlide),
                ),
                (
                    OperationKind::Bevel,
                    SelectionMode::Edge,
                    Some(Action::Bevel),
                ),
                (
                    OperationKind::Bevel,
                    SelectionMode::Vertex,
                    Some(Action::Bevel),
                ),
                (
                    OperationKind::Bridge,
                    SelectionMode::Edge,
                    Some(Action::Bridge),
                ),
                (OperationKind::ConnectEdges, SelectionMode::Edge, None),
                (
                    OperationKind::ConnectBoundaryEdges,
                    SelectionMode::Edge,
                    None,
                ),
                (
                    OperationKind::Weld,
                    SelectionMode::Vertex,
                    Some(Action::Weld),
                ),
                (
                    OperationKind::FillHoles,
                    SelectionMode::Edge,
                    Some(Action::FillHoles),
                ),
                (
                    OperationKind::Triangulate,
                    SelectionMode::Face,
                    Some(Action::Triangulate),
                ),
                (
                    OperationKind::Quadrangulate,
                    SelectionMode::Face,
                    Some(Action::Quadrangulate),
                ),
                (
                    OperationKind::BevelAll,
                    SelectionMode::Object,
                    Some(Action::Bevel),
                ),
            ] {
                self.scene = Scene::default();
                self.cancel_operation();
                self.execute(Command::CreateCube {
                    name: "Preview fixture".into(),
                    size: 2.0,
                });
                self.mode = mode;
                self.sync_transform_mode();
                if matches!(
                    operation,
                    OperationKind::Bridge | OperationKind::ConnectBoundaryEdges
                ) {
                    self.execute(Command::DeleteFaces {
                        object_id,
                        face_ids: vec![
                            ezee_core::ComponentId(11),
                            ezee_core::ComponentId(12),
                            ezee_core::ComponentId(13),
                            ezee_core::ComponentId(14),
                        ],
                    });
                }
                if operation == OperationKind::FillHoles {
                    self.execute(Command::DeleteFaces {
                        object_id,
                        face_ids: vec![ezee_core::ComponentId(10)],
                    });
                }
                if operation == OperationKind::Quadrangulate {
                    self.execute(Command::TriangulateFaces {
                        object_id,
                        face_ids: vec![ezee_core::ComponentId(10)],
                    });
                }
                match mode {
                    SelectionMode::Face => self.execute(Command::SelectFaces {
                        object_id,
                        face_ids: if operation == OperationKind::Quadrangulate {
                            self.scene.selection().faces.clone()
                        } else {
                            vec![ezee_core::ComponentId(10)]
                        },
                    }),
                    SelectionMode::Edge => self.execute(Command::SelectEdges {
                        object_id,
                        edges: if operation == OperationKind::ConnectEdges {
                            (1..=4)
                                .map(|id| {
                                    EdgeRef::new(
                                        ezee_core::ComponentId(id),
                                        ezee_core::ComponentId(id + 4),
                                    )
                                })
                                .collect::<ezee_core::Result<Vec<_>>>()?
                        } else if operation == OperationKind::ConnectBoundaryEdges {
                            vec![
                                EdgeRef::new(ezee_core::ComponentId(1), ezee_core::ComponentId(2))?,
                                EdgeRef::new(ezee_core::ComponentId(5), ezee_core::ComponentId(6))?,
                            ]
                        } else if matches!(
                            operation,
                            OperationKind::Bridge | OperationKind::FillHoles
                        ) {
                            self.scene
                                .object(object_id)?
                                .mesh
                                .edges()?
                                .into_iter()
                                .filter(|e| e.faces.len() == 1)
                                .map(|e| e.edge)
                                .collect()
                        } else {
                            vec![EdgeRef::new(
                                ezee_core::ComponentId(2),
                                ezee_core::ComponentId(6),
                            )?]
                        },
                    }),
                    SelectionMode::Vertex => self.execute(Command::SelectVertices {
                        object_id,
                        vertex_ids: if operation == OperationKind::Weld {
                            vec![ezee_core::ComponentId(1), ezee_core::ComponentId(2)]
                        } else {
                            vec![ezee_core::ComponentId(6)]
                        },
                    }),
                    SelectionMode::Object => {}
                }
                if operation == OperationKind::EdgeSlide {
                    self.execute(Command::LoopCut {
                        object_id,
                        edge: EdgeRef::new(ezee_core::ComponentId(2), ezee_core::ComponentId(6))?,
                        position: 0.5,
                    });
                }
                self.modeling = OperationParameters::default();
                self.modeling.edge_slide_factor = 0.35;
                self.modeling.weld_distance = 2.01;
                self.modeling.bridge_spans = 4;
                self.modeling.bridge_twist = 1;
                self.modeling.bridge_taper = 1.2;
                self.modeling.connect_segments = 2;
                self.modeling.connect_slide = 0.25;
                self.document_guard.saved(self.scene.digest()?);
                let source = self.scene.summary()?;
                let source_digest = self.scene.digest()?;
                let journal = serde_json::to_value(self.scene.command_log_file()?)?;
                if let Some(action) = action {
                    self.action(action);
                } else {
                    self.activate_operation(operation);
                }
                if operation == OperationKind::BevelAll {
                    self.activate_operation(operation);
                }
                self.refresh_modeling_preview();
                let candidate = self
                    .modeling_preview
                    .scene
                    .as_ref()
                    .ok_or("missing modeling preview")?;
                let expected_digest = candidate.digest()?;
                let expected_mesh = serde_json::to_value(&candidate.object(object_id)?.mesh)?;
                if self.scene.summary()? != source || !self.has_pending_drafts() || !self.is_dirty()
                {
                    return Err(
                        "modeling preview changed content or bypassed draft tracking".into(),
                    );
                }
                let editor = EditorState {
                    dirty: self.is_dirty(),
                    pending_drafts: self.has_pending_drafts(),
                    pending_document_action: false,
                    active_render_jobs: 0,
                };
                let request = serde_json::json!({"jsonrpc":"2.0","id":1,"method":"command.execute","params":{
                    "project_id":self.scene.project_id,"expected_revision":self.scene.revision,
                    "commands":[{"command":"scene.rename","args":{"object_id":1,"name":"Blocked"}}]
                }}).to_string();
                let response: serde_json::Value = serde_json::from_str(&agent_bridge::dispatch(
                    &mut self.scene,
                    &request,
                    &editor,
                ))?;
                if response["error"]["data"]["code"] != "ui_busy" || self.scene.summary()? != source
                {
                    return Err("modeling preview did not block live-agent writes".into());
                }
                self.frame_selected();
                self.frame_all();
                self.cancel_operation();
                if self.has_pending_drafts()
                    || self.is_dirty()
                    || self.scene.summary()? != source
                    || serde_json::to_value(self.scene.command_log_file()?)? != journal
                {
                    return Err("cancelled modeling preview changed history or dirty state".into());
                }
                self.activate_operation(operation);
                self.apply_operation();
                if operation == OperationKind::ConnectEdges && self.mode != SelectionMode::Edge {
                    return Err(
                        "Connect must keep its new connecting edges active in Edge mode".into(),
                    );
                }
                if self.operation.is_some()
                    || self.modeling_preview.scene.is_some()
                    || self.scene.revision != source["revision"].as_u64().unwrap() + 1
                    || self.scene.digest()? != expected_digest
                    || serde_json::to_value(&self.scene.object(object_id)?.mesh)? != expected_mesh
                {
                    return Err("Apply did not match preview exactly in one transaction".into());
                }
                self.action(Action::Undo);
                if self.scene.digest()? != source_digest {
                    return Err("preview Apply undo failed".into());
                }
                self.action(Action::Redo);
                if self.scene.digest()? != expected_digest {
                    return Err("preview Apply redo failed".into());
                }
                self.action(Action::Undo);
                self.mode = mode;
                self.activate_operation(operation);
                self.refresh_modeling_preview();
                // Component allocators intentionally do not reuse IDs after an
                // undo. The second preview is therefore the save candidate.
                let save_expected_digest = self
                    .modeling_preview
                    .scene
                    .as_ref()
                    .ok_or("missing save modeling preview")?
                    .digest()?;
                let before = self.scene.summary()?;
                if self.save_to(fixture_dir.path().join("missing-parent/failure.ezee"))
                    || self.scene.summary()? != before
                    || self.operation.is_none()
                {
                    return Err("failed save consumed modeling preview".into());
                }
                let saved = fixture_dir
                    .path()
                    .join(format!("{profile}-{operation:?}-{mode:?}.ezee"));
                let saved_ok = self.save_to(saved.clone());
                let scene_digest = self.scene.digest()?;
                let reopened_digest = if saved.exists() {
                    Some(Scene::open(&saved)?.digest()?)
                } else {
                    None
                };
                if !saved_ok
                    || self.operation.is_some()
                    || self.has_pending_drafts()
                    || self.is_dirty()
                    || scene_digest != save_expected_digest
                    || reopened_digest.as_deref() != Some(save_expected_digest.as_str())
                {
                    return Err(format!(
                        "saving a modeling preview failed: saved={saved_ok} operation={} drafts={} dirty={} scene={scene_digest} expected={expected_digest} reopened={reopened_digest:?}",
                        self.operation.is_some(), self.has_pending_drafts(), self.is_dirty()
                    ).into());
                }
            }
        }
        self.profile = 0;
        self.mode = SelectionMode::Object;
        self.scene = Scene::default();
        self.execute(Command::CreateCube {
            name: "Modeling preview".into(),
            size: 2.0,
        });
        self.document_path = None;
        self.path = "untitled.ezee".into();
        self.sync_draft();
        self.status =
            "56 modeling preview cases: cancel, Apply, history, save, and agent guards verified"
                .into();
        Ok(())
    }

    fn smoke_component_transforms(
        &mut self,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.execute(Command::CreateCube {
            name: "Component transform fixture".into(),
            size: 2.0,
        });
        let id = self
            .scene
            .selection()
            .active_object
            .ok_or("missing transform fixture")?;
        self.execute(Command::Delete {
            object_id: ObjectId(1),
        });
        self.mode = SelectionMode::Face;
        self.execute(Command::SelectFaces {
            object_id: id,
            face_ids: vec![ezee_core::ComponentId(10)],
        });
        self.action(Action::Move);
        let before = self.scene.digest()?;
        let revision = self.scene.revision;
        self.components.transform = Transform {
            translation: [0.25, 0., 0.7],
            scale: [0.65, 0.65, 1.],
            ..Default::default()
        };
        self.refresh_component_preview();
        let expected = self
            .components
            .preview
            .as_ref()
            .ok_or_else(|| {
                self.components
                    .error
                    .clone()
                    .unwrap_or("component preview missing".into())
            })?
            .digest()?;
        if self.scene.digest()? != before {
            return Err("component preview changed live source".into());
        }
        self.commit_components();
        if self.scene.revision != revision + 1 || self.scene.digest()? != expected {
            return Err(self.status.clone().into());
        }
        self.action(Action::Undo);
        if self.scene.digest()? != before {
            return Err("component undo failed".into());
        }
        self.action(Action::Redo);
        if self.scene.digest()? != expected {
            return Err("component redo failed".into());
        }
        self.components.transform.translation = [0., 0., 0.15];
        self.refresh_component_preview();
        if self.components.error.is_some() {
            return Err("final component preview invalid".into());
        }
        self.frame_selected();
        self.status =
            "Component transforms: preview, one-step Apply, undo and redo verified".into();
        Ok(())
    }

    fn add_modifier_choice(&mut self, id: ObjectId, choice: modifier_catalog::ModifierChoice) {
        use modifier_catalog::ModifierChoice;
        if self.has_pending_drafts() || self.document_guard.pending.is_some() {
            self.status = "Finish the current edit before adding a modifier".into();
            return;
        }
        let command = match choice {
            ModifierChoice::Bevel => {
                if self.modeling.bevel_miter == MiterMode::Auto
                    && !self.modeling.bevel_clamp_overlap
                    && self.modeling.bevel_profile_curve.is_none()
                {
                    Command::AddBevel {
                        object_id: id,
                        name: "Bevel".into(),
                        width: self.modeling.bevel_width,
                        segments: self.modeling.bevel_segments,
                        profile: self.modeling.bevel_profile,
                        edge_mask: vec![],
                        vertex_mask: vec![],
                    }
                } else {
                    Command::AddBevelOptions {
                        object_id: id,
                        name: "Bevel".into(),
                        width: self.modeling.bevel_width,
                        segments: self.modeling.bevel_segments,
                        profile: self.modeling.bevel_profile,
                        edge_mask: vec![],
                        vertex_mask: vec![],
                        miter: self.modeling.bevel_miter,
                        clamp_overlap: self.modeling.bevel_clamp_overlap,
                        profile_curve: self.modeling.bevel_profile_curve.clone(),
                        boundary_mode: BevelBoundaryMode::ClosedOnly,
                    }
                }
            }
            ModifierChoice::Mirror => Command::AddMirror {
                object_id: id,
                name: "Mirror".into(),
                axis: MirrorAxis::X,
                merge: true,
                clipping: false,
                bisect: false,
                merge_distance: 0.001,
            },
            ModifierChoice::Array => Command::AddArray {
                object_id: id,
                name: "Array".into(),
                count: 2,
                offset: [2.0, 0.0, 0.0],
                object_offset: Transform::default(),
            },
            ModifierChoice::Solidify => Command::AddSolidify {
                object_id: id,
                name: "Solidify".into(),
                thickness: 0.1,
                offset: 0.0,
            },
            ModifierChoice::Subdivision => Command::AddSubdivision {
                object_id: id,
                name: "Subdivision".into(),
                levels: 1,
                render_levels: 2,
            },
            ModifierChoice::WeightedNormal => Command::AddWeightedNormal {
                object_id: id,
                name: "Weighted Normal".into(),
                strength: 1.0,
            },
            ModifierChoice::Transform => Command::AddTransform {
                object_id: id,
                name: "XForm".into(),
                transform: Transform::default(),
            },
            ModifierChoice::SimpleDeform => simple_deform::add_simple_deform(id),
            ModifierChoice::Boolean => {
                self.boolean_add.ensure_target(&self.scene, id);
                self.boolean_add.open = true;
                self.status = "Choose an operand for the Boolean modifier".into();
                return;
            }
        };
        self.execute(command);
    }

    fn execute(&mut self, command: Command) {
        let command = if let (Some((object_id, _)), Command::ClearSelection) =
            (self.shape_editor.active(), &command)
        {
            match self.mode {
                SelectionMode::Edge => Command::SelectEdges {
                    object_id,
                    edges: Vec::new(),
                },
                SelectionMode::Face => Command::SelectFaces {
                    object_id,
                    face_ids: Vec::new(),
                },
                _ => Command::SelectVertices {
                    object_id,
                    vertex_ids: Vec::new(),
                },
            }
        } else {
            command
        };
        if !self.shape_editor.allows(&command) {
            self.status = "Finish target editing before changing other scene data".into();
            return;
        }
        if self.keyframe_editor.dirty() {
            self.status = "Apply or reset the keyframe edit before another scene change".into();
            return;
        }
        if self.property_animation.dirty() {
            self.status = "Key property or reset its value before another scene change".into();
            return;
        }
        if self.simple_deform_drafts.dirty() {
            self.status =
                "Update or reset Simple Deform settings before another scene change".into();
            return;
        }
        if self.boolean_add.dirty() {
            self.status = "Apply or cancel Boolean settings before another scene change".into();
            return;
        }
        if self.uv_editor.dirty() {
            self.status = "Apply or reset UV Transform before another scene change".into();
            return;
        }
        if self.light_presets.dirty() {
            self.status = "Apply or reset the light preset before another scene change".into();
            return;
        }
        self.cancel_operation();
        let name = command.name().to_string();
        match self.scene.execute_batch_from(
            self.scene.project_id,
            self.scene.revision,
            vec![command],
            false,
            ezee_core::CommandOrigin::new("native", &name),
        ) {
            Ok(_) => {
                self.status = name;
                self.sync_draft();
            }
            Err(e) => self.status = e.to_string(),
        }
    }

    fn execute_commands(&mut self, commands: Vec<Command>, label: &str) {
        if commands
            .iter()
            .any(|command| !self.shape_editor.allows(command))
        {
            self.status = "Finish target editing before changing other scene data".into();
            return;
        }
        if self.keyframe_editor.dirty() {
            self.status = "Apply or reset the keyframe edit before another scene change".into();
            return;
        }
        if self.property_animation.dirty() {
            self.status = "Key property or reset its value before another scene change".into();
            return;
        }
        if self.simple_deform_drafts.dirty() {
            self.status =
                "Update or reset Simple Deform settings before another scene change".into();
            return;
        }
        if self.boolean_add.dirty() {
            self.status = "Apply or cancel Boolean settings before another scene change".into();
            return;
        }
        if self.uv_editor.dirty() {
            self.status = "Apply or reset UV Transform before another scene change".into();
            return;
        }
        if self.light_presets.dirty() {
            self.status = "Apply or reset the light preset before another scene change".into();
            return;
        }
        self.cancel_operation();
        match self.scene.execute_batch_from(
            self.scene.project_id,
            self.scene.revision,
            commands,
            false,
            ezee_core::CommandOrigin::new("native", label),
        ) {
            Ok(_) => {
                self.status = label.into();
                self.sync_draft();
            }
            Err(e) => self.status = e.to_string(),
        }
    }

    fn transform_preview(&self) -> Option<Transform> {
        if self.shape_editor.active().is_some() {
            return None;
        }
        (self.draft_dirty || self.auto_key).then(|| self.draft.clone())
    }

    fn refresh_boolean_transform_preview(&mut self) {
        let transform = (self.mode == SelectionMode::Object)
            .then(|| self.transform_preview())
            .flatten();
        self.boolean_transform_preview.refresh(
            &self.scene,
            transform.as_ref(),
            self.draft_dirty,
            self.auto_key,
            self.tool,
        );
    }

    fn sync_transform_mode(&mut self) {
        if self.shape_editor.active().is_some() && self.mode == SelectionMode::Object {
            self.mode = SelectionMode::Vertex;
        }
        if self.transform_mode != self.mode {
            self.cancel_operation();
            self.components.reset();
            self.draft = self
                .scene
                .selection()
                .active_object
                .and_then(|id| self.scene.object(id).ok())
                .and_then(|object| {
                    if self.auto_key {
                        object.transform_at(self.scene.current_frame).ok()
                    } else {
                        Some(object.transform.clone())
                    }
                })
                .unwrap_or_default();
            self.draft_dirty = false;
            self.drag = None;
            self.transform_mode = self.mode;
        }
    }

    fn commit_components(&mut self) {
        if let Some(command) = self.component_edit_command() {
            self.execute(command);
        }
    }

    fn commit_transform(&mut self, object_id: ObjectId, transform: Transform) {
        match object_transform_edit_command(
            &self.scene,
            object_id,
            transform,
            self.auto_key,
            self.tool,
        ) {
            Ok(command) => self.execute(command),
            Err(error) => self.status = error.to_string(),
        }
    }

    fn key_transform_command(&self, object_id: ObjectId) -> Command {
        if self.auto_key {
            transform_edit_command(&self.scene, object_id, self.draft.clone(), true)
        } else {
            Command::InsertTransformKeyframe {
                object_id,
                frame: self.scene.current_frame,
            }
        }
    }

    fn key_transform(&mut self, object_id: ObjectId) {
        if self.components.dirty() {
            self.status =
                "Apply or reset component edits before inserting an object transform key".into();
            return;
        }
        if self.auto_key {
            self.execute(self.key_transform_command(object_id));
        } else if self.draft_dirty {
            self.execute_commands(
                vec![
                    Command::Transform {
                        object_id,
                        transform: self.draft.clone(),
                    },
                    Command::InsertTransformKeyframe {
                        object_id,
                        frame: self.scene.current_frame,
                    },
                ],
                "animation.key_transform",
            );
        } else {
            self.execute(self.key_transform_command(object_id));
        }
    }

    fn save(&mut self) -> bool {
        self.save_to(PathBuf::from(&self.path))
    }

    fn set_render_preview(&mut self, ctx: &egui::Context, image: &ezee_core::RenderImage) {
        let color_image = egui::ColorImage::from_rgba_unmultiplied(
            [image.width as usize, image.height as usize],
            &image.pixels,
        );
        self.render_preview = Some(RenderPreview {
            texture: ctx.load_texture(
                "ezee-last-render",
                color_image,
                egui::TextureOptions::LINEAR,
            ),
            width: image.width,
            height: image.height,
            digest: image.digest.clone(),
        });
        self.render_preview_open = true;
    }

    fn start_native_render(&mut self, ctx: &egui::Context, kind: native_render::NativeRenderKind) {
        if self.light_presets.dirty() {
            self.status = "Apply or reset the light preset, or Save, before rendering".into();
            return;
        }
        if self.shape_editor.active().is_some() {
            self.status = "Finish target editing before rendering the animated result".into();
            return;
        }
        if self.modeling_preview_pending() {
            self.status = "Apply or cancel the modeling preview before rendering".into();
            return;
        }
        match self.native_render.start(&self.scene, kind, ctx) {
            Ok(info) => {
                self.native_render_viewport_epoch = self.viewport.resource_epoch();
                self.status = format!(
                    "Rendering frame {}: {}x{}, {} samples; use Cancel render to stop",
                    info.frame, info.width, info.height, info.samples
                )
            }
            Err(error) => self.status = format!("Render could not start: {error}"),
        }
    }

    fn render_preview(&mut self, ctx: &egui::Context) {
        self.start_native_render(ctx, native_render::NativeRenderKind::Preview);
    }

    fn render_png(&mut self, ctx: &egui::Context) {
        let project = PathBuf::from(&self.path);
        let output = if project.as_os_str().is_empty() {
            PathBuf::from("render.png")
        } else {
            project.with_extension("png")
        };
        self.start_native_render(
            ctx,
            native_render::NativeRenderKind::Png {
                path: output,
                overwrite: true,
            },
        );
    }

    fn render_exr(&mut self, ctx: &egui::Context) {
        let project = PathBuf::from(&self.path);
        let output = if project.as_os_str().is_empty() {
            PathBuf::from("render.exr")
        } else {
            project.with_extension("exr")
        };
        self.start_native_render(
            ctx,
            native_render::NativeRenderKind::Exr {
                path: output,
                overwrite: true,
            },
        );
    }

    fn accept_native_render(
        &mut self,
        ctx: &egui::Context,
        outcome: native_render::NativeRenderOutcome,
    ) -> Result<(), String> {
        match outcome {
            native_render::NativeRenderOutcome::Completed {
                image,
                info,
                output,
            } => {
                self.set_render_preview(ctx, &image);
                self.status = format!(
                    "Render ready: {}x{}, frame {}{}",
                    image.width,
                    image.height,
                    info.frame,
                    output.map_or_else(String::new, |path| format!(", {}", path.display()))
                );
                Ok(())
            }
            native_render::NativeRenderOutcome::Cancelled { reason, .. } => {
                self.status = format!("Render cancelled: {reason}");
                Err(self.status.clone())
            }
            native_render::NativeRenderOutcome::Discarded { reason, .. } => {
                self.status = format!("Render discarded: {reason}");
                Err(self.status.clone())
            }
            native_render::NativeRenderOutcome::Failed { error, .. } => {
                self.status = format!("Render failed: {error}");
                Err(self.status.clone())
            }
        }
    }

    fn poll_native_render(&mut self, ctx: &egui::Context) {
        let epoch = self.viewport.resource_epoch();
        if epoch != self.native_render_viewport_epoch {
            self.native_render.invalidate("Viewport resources changed");
            self.native_render_viewport_epoch = epoch;
        }
        if let Some(outcome) = self.native_render.poll(&self.scene) {
            let _ = self.accept_native_render(ctx, outcome);
        }
        if self.native_render.is_active() {
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        }
    }

    fn finish_native_render_smoke(&mut self, ctx: &egui::Context) -> Result<(), String> {
        let outcome = self
            .native_render
            .wait_for_smoke(&self.scene, std::time::Duration::from_secs(120))?;
        self.accept_native_render(ctx, outcome)
    }

    fn save_to(&mut self, path: PathBuf) -> bool {
        self.refresh_modeling_preview();
        let mut commands = Vec::new();
        let mut committed_operation = None;
        if (self.modeling_preview_pending() || self.operation == Some(OperationKind::Knife))
            && self.operation.is_some()
        {
            // Saving uses the exact preview command. save_document validates
            // and writes a candidate before replacing live content/history.
            match self.modeling_command() {
                Ok(command) => {
                    commands.push(command);
                    committed_operation = self.operation;
                }
                Err(error) => {
                    self.status = format!("Save failed; modeling preview remains open: {error}");
                    return false;
                }
            }
        }
        if self.components.dirty() {
            if let Some(command) = self.component_edit_command() {
                commands.push(command);
            }
        }
        if self.draft_dirty {
            if let Some(id) = self.scene.selection().active_object {
                match object_transform_edit_command(
                    &self.scene,
                    id,
                    self.draft.clone(),
                    self.auto_key,
                    self.tool,
                ) {
                    Ok(command) => commands.push(command),
                    Err(error) => {
                        self.status = format!("Save failed; transform draft remains open: {error}");
                        return false;
                    }
                }
            }
        }
        for ((object_id, _), modifier) in &self.modifier_drafts {
            commands.push(Command::SetModifier {
                object_id: *object_id,
                modifier: Modifier::Bevel(modifier.clone()),
            });
        }
        for ((object_id, _), modifier) in &self.transform_modifier_drafts {
            commands.push(Command::SetModifier {
                object_id: *object_id,
                modifier: Modifier::Transform(modifier.clone()),
            });
        }
        match self.simple_deform_drafts.pending_commands(&self.scene) {
            Ok(modifier_commands) => commands.extend(modifier_commands),
            Err(error) => {
                self.status = format!("Save failed; Simple Deform settings remain open: {error}");
                return false;
            }
        }
        match self.boolean_add.pending_commands(&self.scene) {
            Ok(modifier_commands) => commands.extend(modifier_commands),
            Err(error) => {
                self.status = format!("Save failed; Boolean settings remain open: {error}");
                return false;
            }
        }
        match self.uv_editor.pending_commands(&self.scene) {
            Ok(uv_commands) => commands.extend(uv_commands),
            Err(error) => {
                self.status = format!("Save failed; UV Transform draft remains open: {error}");
                return false;
            }
        }
        for (name, material) in &self.material_drafts {
            commands.push(Command::SetMaterial {
                name: name.clone(),
                material: material.clone(),
            });
        }
        if self.render_dirty {
            match self.light_presets.commands(&self.scene, &self.render_draft) {
                Ok(render_commands) => commands.extend(render_commands),
                Err(error) => {
                    self.status = format!("Save failed; render settings remain open: {error}");
                    return false;
                }
            }
        }
        if self.animation_dirty {
            commands.push(Command::SetAnimationSettings {
                settings: self.animation_draft.clone(),
            });
        }
        match self.keyframe_editor.pending_commands(&self.scene) {
            Ok(key_commands) => commands.extend(key_commands),
            Err(error) => {
                self.status = format!("Save failed; keyframe edit remains open: {error}");
                return false;
            }
        }
        match self.property_animation.pending_commands(&self.scene) {
            Ok(key_commands) => commands.extend(key_commands),
            Err(error) => {
                self.status = format!("Save failed; property key draft remains open: {error}");
                return false;
            }
        }
        match session::save_document(&mut self.scene, commands, &path) {
            Ok(()) => {
                if let Some(operation) = committed_operation {
                    self.repeat_operation
                        .record(&self.scene, operation, &self.modeling);
                }
                let autosave_cleanup = self.autosave.clear_scene(&self.scene);
                self.cancel_operation();
                self.sync_draft();
                self.document_guard
                    .saved(self.scene.digest().expect("validated scene"));
                self.document_path = Some(path.clone());
                self.path = path.to_string_lossy().into_owned();
                self.status = match autosave_cleanup {
                    Ok(()) => format!("Saved {}", path.display()),
                    Err(error) => {
                        format!("Saved {}; recovery cleanup failed: {error}", path.display())
                    }
                };
                true
            }
            Err(e) => {
                self.status = format!("Save failed; changes remain open: {e}");
                false
            }
        }
    }

    fn request_action(&mut self, action: session::PendingAction) {
        let dirty = self.is_dirty();
        let had_pending = self.document_guard.pending.is_some();
        if let Some(action) = self.document_guard.request(action, dirty) {
            self.perform_pending(action);
        } else if !had_pending && dirty {
            self.pending_save_path = self.document_path.as_ref().map_or_else(
                || "untitled.ezee".into(),
                |p| p.to_string_lossy().into_owned(),
            );
        }
    }

    fn open(&mut self) {
        self.request_action(session::PendingAction::Open(PathBuf::from(&self.path)));
    }

    fn perform_pending(&mut self, action: session::PendingAction) {
        match action {
            session::PendingAction::Close => {
                self.native_render.invalidate("Editor is closing");
                self.export_panel.cancel("Editor is closing");
                let _ = self.autosave.clear_scene(&self.scene);
                self.document_guard.close_allowed = true;
            }
            session::PendingAction::Open(path) => match Scene::open(&path) {
                Ok(scene) => {
                    let _ = self.autosave.clear_scene(&self.scene);
                    self.native_render.invalidate("Project was opened");
                    self.export_panel.cancel("Project was opened");
                    self.repeat_operation.clear();
                    self.scene = scene;
                    self.cancel_operation();
                    self.viewport.textures.reload();
                    self.sync_draft();
                    self.frame_selected();
                    self.document_guard
                        .saved(self.scene.digest().expect("validated scene"));
                    self.path = path.to_string_lossy().into_owned();
                    self.document_path = Some(path);
                    self.status = "Project opened".into();
                }
                Err(e) => self.status = format!("Open failed; current document preserved: {e}"),
            },
        }
    }

    fn is_dirty(&self) -> bool {
        let has_drafts = self.has_nonmodeling_drafts() || self.modeling_preview_pending();
        self.scene.digest().map_or(true, |digest| {
            self.document_guard.dirty(&digest, has_drafts)
        })
    }

    fn poll_agent_bridge(&mut self, ctx: &egui::Context) {
        for _ in 0..4 {
            let Some(call) = self.agent_bridge.as_ref().and_then(AgentBridge::next) else {
                break;
            };
            let request = serde_json::from_str::<serde_json::Value>(&call.line).ok();
            let method = request
                .as_ref()
                .and_then(|value| value.get("method"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let editor = EditorState {
                dirty: self.is_dirty(),
                pending_drafts: self.has_pending_drafts(),
                pending_document_action: self.document_guard.pending.is_some(),
                active_render_jobs: self.agent_renders.load(Ordering::Acquire)
                    + self.agent_jobs.active_count()
                    + self.native_render.active_count(),
            };
            if matches!(
                method,
                "render.job.start"
                    | "render.job.status"
                    | "render.job.cancel"
                    | "render.job.subscribe"
                    | "render.job.unsubscribe"
            ) {
                let response = agent_bridge::dispatch_with_jobs(
                    &mut self.scene,
                    &call.line,
                    &editor,
                    &self.agent_jobs,
                );
                if method == "render.job.subscribe"
                    && serde_json::from_str::<serde_json::Value>(&response)
                        .ok()
                        .is_some_and(|value| value.get("error").is_none())
                {
                    if self.agent_events.is_none() {
                        self.agent_events = Some(self.agent_jobs.subscribe());
                    }
                    if let Some(bridge) = &self.agent_bridge {
                        bridge.set_render_events(call.client_id, true);
                    }
                } else if method == "render.job.unsubscribe"
                    && serde_json::from_str::<serde_json::Value>(&response)
                        .ok()
                        .is_some_and(|value| value.get("error").is_none())
                {
                    if let Some(bridge) = &self.agent_bridge {
                        bridge.set_render_events(call.client_id, false);
                        if bridge.subscribed_clients() == 0 {
                            self.agent_events = None;
                        }
                    }
                }
                let _ = call.reply.send(response);
                continue;
            }
            if method == "native.action" {
                let response = match request.as_ref() {
                    Some(request)
                        if request.get("jsonrpc") == Some(&serde_json::json!("2.0"))
                            && request
                                .get("id")
                                .is_some_and(|id| id.is_string() || id.is_number()) =>
                    {
                        let params = request.get("params").and_then(serde_json::Value::as_object);
                        let name = params
                            .and_then(|params| params.get("name"))
                            .and_then(serde_json::Value::as_str);
                        let project_id = params
                            .and_then(|params| params.get("project_id"))
                            .and_then(serde_json::Value::as_str);
                        let expected_revision = params
                            .and_then(|params| params.get("expected_revision"))
                            .and_then(serde_json::Value::as_u64);
                        let parsed_project_id = project_id
                            .and_then(|project_id| uuid::Uuid::parse_str(project_id).ok());
                        let action = name.and_then(Action::from_registry_name);
                        let valid_shape = params.is_some()
                            && name.is_some()
                            && project_id.is_some()
                            && expected_revision.is_some();
                        let response = if !valid_shape {
                            agent_bridge::reject(
                                &call.line,
                                "invalid_argument",
                                "native.action requires name, project_id, and expected_revision.",
                            )
                        } else if action.is_none() {
                            agent_bridge::reject(
                                &call.line,
                                "invalid_argument",
                                "Unknown native action name.",
                            )
                        } else if parsed_project_id.is_none() {
                            agent_bridge::reject(
                                &call.line,
                                "invalid_argument",
                                "native.action project_id must be a UUID.",
                            )
                        } else if parsed_project_id != Some(self.scene.project_id) {
                            agent_bridge::reject(
                                &call.line,
                                "project_conflict",
                                "The native action project_id does not match the live document.",
                            )
                        } else if expected_revision != Some(self.scene.revision) {
                            agent_bridge::reject(
                                &call.line,
                                "revision_conflict",
                                "The native action expected_revision does not match the live document.",
                            )
                        } else if editor.pending_drafts || editor.pending_document_action {
                            agent_bridge::reject(
                                &call.line,
                                "ui_busy",
                                "Apply or reset pending UI drafts and resolve document dialogs before native actions.",
                            )
                        } else {
                            let action = action.expect("validated native action");
                            let descriptor = ezee_core::action_descriptor(
                                name.expect("validated native action name"),
                            )
                            .expect("keymap action must have a core registry descriptor");
                            let before_revision = self.scene.revision;
                            self.action(action);
                            if action == Action::RepeatLast && self.scene.revision == before_revision {
                                let _ = call.reply.send(agent_bridge::reject(
                                    &call.line, "invalid_argument", &self.status,
                                ));
                                continue;
                            }
                            let digest = self.scene.digest().unwrap_or_default();
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": request.get("id").cloned().unwrap_or(serde_json::Value::Null),
                                "result": {
                                    "action": descriptor.name,
                                    "result": descriptor.result,
                                    "status": self.status,
                                    "project_id": self.scene.project_id,
                                    "revision": self.scene.revision,
                                    "digest": digest,
                                    "revision_changed": self.scene.revision != before_revision,
                                }
                            })
                            .to_string()
                        };
                        response
                    }
                    _ => agent_bridge::reject(
                        &call.line,
                        "invalid_argument",
                        "native.action requires a JSON-RPC 2.0 request with a numeric or string id.",
                    ),
                };
                let _ = call.reply.send(response);
                continue;
            }
            if matches!(method, "project.render" | "project.render_range") {
                if self.agent_renders.load(Ordering::Acquire) >= 2 {
                    let _ = call.reply.send(agent_bridge::reject(
                        &call.line,
                        "editor_busy",
                        "Two render snapshots are already running; wait for a result.",
                    ));
                } else {
                    let mut snapshot = self.scene.clone();
                    let renders = self.agent_renders.clone();
                    renders.fetch_add(1, Ordering::AcqRel);
                    std::thread::spawn(move || {
                        let mut response = serde_json::to_value(ezee_core::protocol::handle_line(
                            &mut snapshot,
                            &call.line,
                        ))
                        .expect("serializable response");
                        if let Some(result) = response.get_mut("result") {
                            result["project_id"] = serde_json::json!(snapshot.project_id);
                            result["revision"] = serde_json::json!(snapshot.revision);
                        }
                        let _ = call.reply.send(response.to_string());
                        renders.fetch_sub(1, Ordering::AcqRel);
                    });
                }
                continue;
            }
            let before = (self.scene.project_id, self.scene.revision);
            let response = agent_bridge::dispatch(&mut self.scene, &call.line, &editor);
            let parsed = serde_json::from_str::<serde_json::Value>(&response).ok();
            let succeeded = parsed
                .as_ref()
                .is_some_and(|value| value.get("error").is_none());
            if succeeded
                && before != (self.scene.project_id, self.scene.revision)
                && matches!(
                    method,
                    "command.execute"
                        | "history.undo"
                        | "history.redo"
                        | "command.log.replay"
                        | "project.import_gltf"
                        | "project.import_obj"
                )
            {
                self.sync_draft();
                self.status = format!("Agent: {method}");
            }
            if succeeded && method == "project.save" {
                if let Some(path) = request
                    .as_ref()
                    .and_then(|value| value.get("params"))
                    .and_then(|params| params.get("path"))
                    .and_then(serde_json::Value::as_str)
                {
                    let path = PathBuf::from(path);
                    self.document_path = Some(path.clone());
                    self.path = path.to_string_lossy().into_owned();
                    if let Ok(digest) = self.scene.digest() {
                        self.document_guard.saved(digest);
                    }
                }
                self.sync_draft();
                self.agent_smoke_ready = true;
                self.status = "Live Python/MCP edits saved in the shared native document".into();
            }
            if succeeded && method == "project.open" {
                self.native_render.invalidate("Agent opened a project");
                self.repeat_operation.clear();
                if let Some(path) = request
                    .as_ref()
                    .and_then(|value| value.get("params"))
                    .and_then(|params| params.get("path"))
                    .and_then(serde_json::Value::as_str)
                {
                    let path = PathBuf::from(path);
                    self.document_path = Some(path.clone());
                    self.path = path.to_string_lossy().into_owned();
                    self.viewport.textures.reload();
                    self.frame_selected();
                    self.sync_draft();
                    if let Ok(digest) = self.scene.digest() {
                        self.document_guard.saved(digest);
                    }
                }
            }
            let _ = call.reply.send(response);
        }
        if let (Some(bridge), Some(events)) = (&self.agent_bridge, self.agent_events.as_ref()) {
            for _ in 0..32 {
                match events.try_recv() {
                    Ok(event) => bridge.broadcast_render_event(&event),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        self.agent_events = None;
                        break;
                    }
                }
            }
        }
        if self.agent_bridge.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }

    fn has_pending_drafts(&self) -> bool {
        // Isolation also blocks foreign writes while no target offsets are pending.
        // Only actual component drafts contribute to the document's dirty state.
        self.has_nonmodeling_drafts()
            || self.modeling_preview_pending()
            || self.loop_placement.is_some()
            || self.operation == Some(OperationKind::Knife)
            || self.shape_editor.active().is_some()
            || self.box_selection.is_dragging()
    }

    /// Modeling previews are disposable viewport state, while these drafts are
    /// actual document edits that must block other transactions.
    fn has_nonmodeling_drafts(&self) -> bool {
        self.components.dirty()
            || self.draft_dirty
            || !self.modifier_drafts.is_empty()
            || !self.transform_modifier_drafts.is_empty()
            || self.simple_deform_drafts.dirty()
            || self.boolean_add.dirty()
            || self.uv_editor.dirty()
            || !self.material_drafts.is_empty()
            || self.render_dirty
            || self.light_presets.dirty()
            || self.animation_dirty
            || self.keyframe_editor.dirty()
            || self.property_animation.dirty()
    }

    fn save_preferences(&mut self) -> std::io::Result<()> {
        if let Some(path) = &self.preferences_path {
            let (autosave_enabled, autosave_interval_seconds) = self.autosave.settings();
            session::Preferences::new(&self.profiles[self.profile].navigation)
                .with_autosave(autosave_enabled, autosave_interval_seconds)
                .with_snap(self.snap)
                .save(path)?;
        }
        Ok(())
    }

    fn smoke_snap_preferences(&mut self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let path = self
            .options
            .settings
            .clone()
            .ok_or("Snap preferences smoke requires an explicit --settings path")?;
        let capture = self
            .options
            .smoke
            .clone()
            .ok_or("Snap preferences smoke requires a --smoke capture path")?;
        let loaded = self.snap;
        let existing = session::Preferences::load(&path)?;
        let expected = existing
            .as_ref()
            .map_or_else(snapping::SnapSettings::default, |preferences| {
                preferences.snap
            });
        if loaded != expected {
            return Err("Startup did not restore the persisted snapping preferences".into());
        }
        let digest = self.scene.digest()?;
        let revision = self.scene.revision;
        let journal = serde_json::to_value(self.scene.command_log_file()?)?;
        let desired = snapping::SnapSettings {
            enabled: true,
            move_increment: 0.25,
            rotation_increment: 22.5,
            scale_increment: 0.125,
            vertex_enabled: true,
            vertex_radius: 18.0,
            edge_enabled: true,
            edge_radius: 24.0,
            surface_enabled: true,
            surface_radius: 20.0,
            grid_enabled: true,
            grid_step: 0.5,
        };
        self.snap = desired;
        self.save_preferences()?;
        let saved = session::Preferences::load(&path)?.ok_or("Saved preferences are missing")?;
        if saved.snap != desired
            || self.scene.digest()? != digest
            || self.scene.revision != revision
            || serde_json::to_value(self.scene.command_log_file()?)? != journal
        {
            return Err("Snapping preference persistence or scene preservation failed".into());
        }
        std::fs::write(
            capture.with_extension("snap-preferences.json"),
            serde_json::to_vec_pretty(&serde_json::json!({
                "workflow": "native_snap_preferences", "settings": path,
                "existing_preferences_loaded": existing.is_some(),
                "loaded": loaded, "saved": saved.snap,
                "loaded_preference_values_match": true,
                "saved_preference_values_match": true,
                "scene_and_history_unchanged": true,
                "source_digest": digest,
                "native_os_input": false,
            }))?,
        )?;
        self.status = "Snapping preferences: startup restoration, atomic save and scene/history preservation verified".into();
        Ok(())
    }

    fn save_workspaces(&mut self) {
        self.workspaces
            .layouts
            .insert(self.workspace_name.clone(), self.workspace_layout.clone());
        let Some(path) = &self.workspaces_path else {
            self.status = format!(
                "Workspace '{}' updated for this session",
                self.workspace_name
            );
            return;
        };
        match self.workspaces.save(path) {
            Ok(()) => self.status = format!("Workspace '{}' saved", self.workspace_name),
            Err(error) => {
                self.status = format!("Workspace updated for this session; save failed: {error}")
            }
        }
    }

    fn choose_workspace(&mut self, name: &str) {
        self.workspaces
            .layouts
            .insert(self.workspace_name.clone(), self.workspace_layout.clone());
        if let Some(layout) = self.workspaces.layouts.get(name).cloned() {
            self.workspace_name = name.to_owned();
            self.workspace_layout = layout;
            self.status = format!("Workspace '{}' active", self.workspace_name);
        }
    }

    fn reset_workspace(&mut self) {
        self.workspace_layout = session::WorkspaceLayout::default();
        self.status = format!("Workspace '{}' reset", self.workspace_name);
    }

    fn workspace_editor(&mut self, ctx: &egui::Context) {
        let (reset, save) = workspace_layout_window(
            ctx,
            &mut self.workspace_window_open,
            &mut self.workspace_was_open,
            &mut self.workspace_focused_control,
            &self.workspace_name,
            &mut self.workspace_layout,
        );
        if reset {
            self.reset_workspace();
        }
        if save {
            self.save_workspaces();
        }
    }

    fn begin_keymap_editor(&mut self) {
        self.keymap_draft = self.profiles[self.profile]
            .bindings
            .iter()
            .map(|binding| binding.key.clone())
            .collect();
        self.keymap_mouse_navigation_draft =
            Some(self.profiles[self.profile].resolved_mouse_navigation());
        self.keymap_error.clear();
        self.keymap_editor = true;
    }

    fn save_keymap_overrides(&mut self) {
        let Some(path) = &self.keymap_overrides_path else {
            self.status = "Keymap changed for this session".into();
            return;
        };
        match self.keymap_overrides.save(path) {
            Ok(()) => self.status = "Keymap overrides saved".into(),
            Err(error) => {
                self.status =
                    format!("Keymap changed for this session; settings save failed: {error}")
            }
        }
    }

    fn apply_keymap_editor(&mut self) {
        let mut updated = self.profiles[self.profile].clone();
        if self.keymap_draft.len() != updated.bindings.len() {
            self.keymap_error = "Shortcut editor is out of date; reopen it".into();
            return;
        }
        for (binding, key) in updated.bindings.iter_mut().zip(&self.keymap_draft) {
            let Some(canonical) = keymap::canonical_key(key) else {
                self.keymap_error = format!("Unknown key {key:?}");
                return;
            };
            binding.key = canonical;
        }
        let conflicts = keymap::conflicts(&updated);
        if !conflicts.is_empty() {
            self.keymap_error = format!(
                "Resolve {} conflicting binding{} before applying",
                conflicts.len(),
                if conflicts.len() == 1 { "" } else { "s" }
            );
            return;
        }
        let profile_index = self.profile;
        let profile_name = updated.navigation.clone();
        updated.mouse_navigation_config = self.keymap_mouse_navigation_draft.clone();
        self.profiles[profile_index] = updated.clone();
        self.keymap_overrides.profiles.insert(
            profile_name.clone(),
            keymap::overrides_against(&self.base_profiles[profile_index], &updated),
        );
        self.keymap_overrides
            .mouse_navigation
            .insert(profile_name, updated.resolved_mouse_navigation());
        self.keymap_editor = false;
        self.keymap_mouse_navigation_draft = None;
        self.keymap_error.clear();
        self.save_keymap_overrides();
    }

    fn reset_keymap_overrides(&mut self) {
        let profile_index = self.profile;
        let profile_name = self.base_profiles[profile_index].navigation.clone();
        self.profiles[profile_index] = self.base_profiles[profile_index].clone();
        self.keymap_overrides.profiles.remove(&profile_name);
        self.keymap_overrides.mouse_navigation.remove(&profile_name);
        self.keymap_editor = false;
        self.keymap_mouse_navigation_draft = None;
        self.keymap_error.clear();
        self.save_keymap_overrides();
    }

    fn import_keymap_draft(&mut self) {
        let result = (|| -> Result<(Vec<String>, keymap::MouseNavigationConfig), String> {
            let imported =
                keymap::import_file(std::path::Path::new(self.keymap_exchange_path.trim()))
                    .map_err(|error| error.to_string())?;
            let current = &self.profiles[self.profile];
            let incoming = imported
                .iter()
                .find(|profile| profile.navigation == current.navigation)
                .ok_or_else(|| format!("This file has no {} profile", current.name))?;
            let merged = keymap::merge_import(
                std::slice::from_ref(current),
                std::slice::from_ref(incoming),
            )?;
            Ok((
                merged[0]
                    .bindings
                    .iter()
                    .map(|binding| binding.key.clone())
                    .collect(),
                merged[0].resolved_mouse_navigation(),
            ))
        })();
        match result {
            Ok((draft, mouse_navigation)) => {
                self.keymap_draft = draft;
                self.keymap_mouse_navigation_draft = Some(mouse_navigation);
                self.keymap_error.clear();
                self.status = format!(
                    "{} shortcuts imported into draft; Apply to use them",
                    self.profiles[self.profile].name
                );
            }
            Err(error) => self.keymap_error = format!("Import failed; draft unchanged: {error}"),
        }
    }

    fn export_keymap_draft(&mut self) {
        let mut profile = self.profiles[self.profile].clone();
        for (binding, key) in profile.bindings.iter_mut().zip(&self.keymap_draft) {
            let Some(key) = keymap::canonical_key(key) else {
                self.keymap_error = format!("Export failed: unknown key {key:?}");
                return;
            };
            binding.key = key;
        }
        profile.mouse_navigation_config = self.keymap_mouse_navigation_draft.clone();
        match keymap::export_file(
            std::path::Path::new(self.keymap_exchange_path.trim()),
            &[profile],
        ) {
            Ok(()) => {
                self.keymap_error.clear();
                self.status = format!("Shortcuts exported to {}", self.keymap_exchange_path.trim());
            }
            Err(error) => self.keymap_error = format!("Export failed: {error}"),
        }
    }

    fn choose_profile(&mut self, index: usize) {
        self.profile = index;
        self.keymap_editor = false;
        self.status = match self.save_preferences() {
            Ok(()) => format!("Keymap: {}", self.profiles[index].name),
            Err(e) => format!("Keymap changed for this session; settings save failed: {e}"),
        };
    }

    fn autosave_tick(&mut self) {
        if self.options.smoke.is_some()
            || self.first_launch
            || self.document_guard.pending.is_some()
            || self.has_pending_drafts()
            || self.drag.is_some()
        {
            return;
        }
        match self
            .autosave
            .tick(&self.scene, self.document_path.as_deref(), self.is_dirty())
        {
            Ok(Some(candidate)) => {
                self.status = format!(
                    "Autosaved recovery copy {}",
                    candidate.project_path.display()
                );
                if !self
                    .recovery_candidates
                    .iter()
                    .any(|existing| existing.project_path == candidate.project_path)
                {
                    self.recovery_candidates.insert(0, candidate);
                }
            }
            Ok(None) => {}
            Err(error) => {
                self.status = format!("Autosave failed; your document remains open: {error}");
            }
        }
    }

    pub(crate) fn autosave_before_risky_edit(&mut self) {
        if self.options.smoke.is_some()
            || !self.autosave.settings().0
            || !self.is_dirty()
            || self.has_pending_drafts()
            || self.drag.is_some()
        {
            return;
        }
        match self
            .autosave
            .write_now(&self.scene, self.document_path.as_deref())
        {
            Ok(candidate) => {
                if !self
                    .recovery_candidates
                    .iter()
                    .any(|existing| existing.project_path == candidate.project_path)
                {
                    self.recovery_candidates.insert(0, candidate);
                }
            }
            Err(error) => {
                self.status = format!("Risky edit not autosaved: {error}");
            }
        }
    }

    fn recovery_dialog(&mut self, ctx: &egui::Context) {
        if !self.recovery_dialog {
            return;
        }
        let Some(candidate) = self.recovery_candidates.first().cloned() else {
            self.recovery_dialog = false;
            return;
        };
        let mut recover = false;
        let mut dismiss = false;
        let mut discard = false;
        egui::Modal::new(egui::Id::new("recovery_found")).show(ctx, |ui| {
            ui.set_max_width(560.0);
            ui.heading("Recovery copy found");
            if let Some(source) = &candidate.metadata.source_path {
                ui.label(format!("EZEE found an autosave for {source}."));
            } else {
                ui.label("EZEE found an autosave for an unsaved document.");
            }
            ui.label(format!(
                "Recovery copy: {}",
                candidate.project_path.display()
            ));
            ui.label(
                "Open it to inspect the latest committed scene. The original project is never overwritten.",
            );
            ui.horizontal(|ui| {
                if ui.button("Open recovered copy").clicked() {
                    recover = true;
                }
                if ui.button("Keep for later").clicked() {
                    dismiss = true;
                }
                if ui.button("Discard recovery copy").clicked() {
                    discard = true;
                }
            });
        });
        if recover {
            match ezee_core::Scene::open(&candidate.project_path) {
                Ok(scene) => {
                    self.native_render.invalidate("Recovery project was opened");
                    self.scene = scene;
                    self.cancel_operation();
                    self.viewport.textures.reload();
                    self.sync_draft();
                    self.frame_selected();
                    let recovered_path = candidate
                        .metadata
                        .source_path
                        .as_deref()
                        .map(PathBuf::from)
                        .map(|path| path.with_extension("recovered.ezee"))
                        .unwrap_or_else(|| PathBuf::from("recovered.ezee"));
                    self.path = recovered_path.to_string_lossy().into_owned();
                    self.document_path = None;
                    let recovered_digest = self.scene.digest().expect("validated recovery scene");
                    self.document_guard
                        .saved(format!("recovered:{recovered_digest}"));
                    let _ = session::remove_recovery(&candidate);
                    self.recovery_candidates.remove(0);
                    self.recovery_dialog = false;
                    self.status =
                        "Recovered autosave opened; save it to a project path when ready".into();
                }
                Err(error) => {
                    self.status = format!("Recovery open failed: {error}");
                }
            }
        } else if dismiss {
            self.recovery_dialog = false;
            self.status = "Recovery copy kept for later".into();
        } else if discard {
            match session::remove_recovery(&candidate) {
                Ok(()) => {
                    self.recovery_candidates.remove(0);
                    self.recovery_dialog = !self.recovery_candidates.is_empty();
                    self.status = "Recovery copy discarded".into();
                }
                Err(error) => self.status = format!("Recovery discard failed: {error}"),
            }
        }
    }

    fn first_launch_dialog(&mut self, ctx: &egui::Context) {
        if !self.first_launch {
            return;
        }
        let controls = welcome_dialog(ctx, &self.profiles, &mut self.profile);
        if controls.profiles.iter().any(egui::Response::changed) {
            self.status = format!("Selected keymap: {}", self.profiles[self.profile].name);
        }
        if controls.start.clicked() || controls.guide.clicked() {
            self.help_open |= controls.guide.clicked();
            self.first_launch = false;
            self.keymap_editor = false;
            self.status = match self.save_preferences() {
                Ok(()) => format!("Keymap: {}", self.profiles[self.profile].name),
                Err(error) => {
                    format!("Keymap selected for this session; settings save failed: {error}")
                }
            };
        }
    }

    /// A compact, always-available orientation guide for users arriving from
    /// Max, Blender, or Maya, using text labels and the effective shortcuts.
    fn getting_started(&mut self, ctx: &egui::Context) {
        if !self.help_open {
            return;
        }
        let profiles = self.profiles.clone();
        let profile = &profiles[self.profile];
        let mut close = false;
        let mut edit_shortcuts = false;
        let mut help_open = self.help_open;
        egui::Window::new("Getting started and shortcuts")
            .id(egui::Id::new("getting_started_help"))
            .open(&mut help_open)
            .resizable(true)
            .default_width(620.0)
            .vscroll(true)
            .show(ctx, |ui| {
                ui.heading("EZEE 3D in five minutes");
                ui.label(format!(
                    "Active profile: {}. F3 opens the searchable command palette. Right-click in the viewport to browse the same action catalog; common controls are also in the toolbar.",
                    profile.name
                ));
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Workflow").strong());
                    ui.label("1. Create a primitive  ·  2. Select and frame it  ·  3. Edit components  ·  4. Save  ·  5. Render PNG");
                });
                ui.separator();
                ui.label(RichText::new("Core actions").strong());
                ui.small("Shortcuts include your overrides. A dash means use F3 or the matching visible button; [mesh] means component mode.");
                egui::Grid::new("getting_started_actions")
                    .striped(true)
                    .num_columns(3)
                    .show(ui, |ui| {
                        for (label, shortcut, context) in help_action_rows(profile) {
                            ui.label(label).on_hover_text(context);
                            ui.label(shortcut);
                            ui.label(context);
                            ui.end_row();
                        }
                    });
                ui.separator();
                ui.label(RichText::new("Navigation profiles").strong());
                egui::Grid::new("getting_started_profiles")
                    .striped(true)
                    .num_columns(4)
                    .show(ui, |ui| {
                        ui.label(RichText::new("Profile").strong());
                        ui.label(RichText::new("Orbit").strong());
                        ui.label(RichText::new("Pan").strong());
                        ui.label(RichText::new("Transforms").strong());
                        ui.end_row();
                        for profile in &profiles {
                            let (orbit, pan) = help_navigation(profile);
                            let transforms = [Action::Move, Action::Rotate, Action::Scale]
                                .map(|action| profile.shortcut_text(action))
                                .join(" / ");
                            ui.label(&profile.name);
                            ui.label(orbit);
                            ui.label(pan);
                            ui.label(transforms);
                            ui.end_row();
                        }
                    });
                ui.separator();
                ui.label("Modeling: choose Face mode for Extrude/Inset or Edge mode for Loop cut/Bevel, then select source components. The operation panel previews numeric values; Apply commits one undo step and Close/Escape cancels. Vertex bevel is also available in Vertex mode.");
                ui.label("Save and render: enter a .ezee path in Project, then Save (also commits valid pending numeric edits). Render PNG creates an offline image. Expand Camera / lights / output in Properties to set the camera, lights, output size, and samples.");
                ui.label("Selection: click selects; Shift-click toggles components. For box and lasso selection, Shift adds and Ctrl subtracts. Find both tools in the viewport context menu. Escape cancels a modeling preview or transient tool.");
                ui.label("Animation: set the frame in the timeline, enable Auto-key when desired, and use the transform controls or shape-key editor. Save preserves the editable project.");
                ui.label("Keyboard access: Tab and Shift+Tab move between controls. A mint outline marks keyboard focus. Enter or Space activates focused buttons. In command search, type an action, use Up/Down to choose it, Enter to run, or Escape to close.");
                let controls = help_controls(ui);
                edit_shortcuts = controls.edit_shortcuts.clicked();
                close = controls.close.clicked();
            });
        self.help_open = help_open && !close;
        if edit_shortcuts {
            self.begin_keymap_editor();
        }
    }

    fn unsaved_dialog(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.document_guard.pending.clone() else {
            return;
        };
        let response = egui::Modal::new(egui::Id::new("unsaved_document")).show(ctx, |ui| {
            ui.set_max_width(500.0);
            ui.heading("Save changes?");
            ui.label(match &pending {
                session::PendingAction::Open(path) => format!(
                    "Opening {} will replace the current document.",
                    path.display()
                ),
                session::PendingAction::Close => "The current document has unsaved changes.".into(),
            });
            pending_save_path_control(ui, &mut self.pending_save_path);
            ui.label(&self.status);
            ui.horizontal(|ui| {
                if ui.button("Save and continue").clicked() {
                    let save_path = PathBuf::from(&self.pending_save_path);
                    // Never let this dialog save over the document about to open.
                    let overwrites_open_target = match &pending {
                        session::PendingAction::Open(open_path) => {
                            session::same_path(&save_path, open_path)
                        }
                        session::PendingAction::Close => false,
                    };
                    if overwrites_open_target {
                        self.status =
                            "Choose a save path different from the file being opened".into();
                    } else if self.save_to(save_path) {
                        if let Some(action) = self.document_guard.accept() {
                            self.perform_pending(action);
                        }
                    }
                }
                if ui.button("Discard and continue").clicked() {
                    if let Some(action) = self.document_guard.accept() {
                        self.perform_pending(action);
                    }
                }
                if ui.button("Cancel").clicked() {
                    self.document_guard.cancel();
                }
            });
        });
        if response.should_close() {
            self.document_guard.cancel();
        }
    }

    fn frame_selected(&mut self) {
        self.refresh_component_preview();
        self.refresh_modeling_preview();
        self.refresh_boolean_transform_preview();
        let transform = self.transform_preview();
        let preview = (!self.boolean_transform_preview.active())
            .then(|| self.scene.selection().active_object.zip(transform.as_ref()))
            .flatten();
        match self.camera.frame_scene(
            self.modeling_preview
                .scene
                .as_ref()
                .or(self.components.preview.as_ref())
                .or(self.shape_editor.cage.as_ref())
                .or(self.boolean_transform_preview.scene())
                .unwrap_or(&self.scene),
            self.mode != SelectionMode::Object,
            preview,
        ) {
            Ok(true) => {}
            Ok(false) => self.status = "No visible geometry to frame".into(),
            Err(error) => self.status = error.to_string(),
        }
    }

    fn frame_all(&mut self) {
        self.refresh_component_preview();
        self.refresh_modeling_preview();
        self.refresh_boolean_transform_preview();
        let transform = self.transform_preview();
        let preview = (!self.boolean_transform_preview.active())
            .then(|| self.scene.selection().active_object.zip(transform.as_ref()))
            .flatten();
        match self.camera.frame_all(
            self.modeling_preview
                .scene
                .as_ref()
                .or(self.components.preview.as_ref())
                .or(self.shape_editor.cage.as_ref())
                .or(self.boolean_transform_preview.scene())
                .unwrap_or(&self.scene),
            self.mode != SelectionMode::Object,
            preview,
        ) {
            Ok(true) => {}
            Ok(false) => self.status = "No visible geometry to frame".into(),
            Err(error) => self.status = error.to_string(),
        }
    }

    fn repeat_last_operation(&mut self) {
        let blocked = self.has_pending_drafts()
            || self.operation.is_some()
            || self.document_guard.pending.is_some()
            || self.recovery_dialog
            || self.import_panel.open
            || self.export_panel.open
            || self.export_panel.is_busy()
            || self.primitives.open
            || self.workspace_window_open
            || self.keymap_editor
            || self.autosave_editor
            || self.first_launch
            || self.help_open
            || self.drag.is_some()
            || self.selection_rect.is_some()
            || !self.selection_path.is_empty()
            || self.selection_circle.is_some()
            || self.selection_paint.is_some();
        let result = self
            .repeat_operation
            .prepare(&self.scene, self.mode, blocked)
            .and_then(|prepared| prepared.commit(&mut self.scene));
        match result {
            Ok(outcome) => {
                self.mode = outcome.mode;
                self.repeat_operation
                    .record(&self.scene, outcome.operation, &outcome.parameters);
                self.cancel_operation();
                self.sync_draft();
                let feedback = operation_panel::modeling_result_feedback(&outcome.results);
                self.status = if feedback.is_empty() {
                    format!("Repeated {}", outcome.name)
                } else {
                    format!("Repeated {}: {feedback}", outcome.name)
                };
            }
            Err(error) => self.status = format!("Repeat failed: {error}"),
        }
    }

    fn action(&mut self, action: Action) {
        match action {
            Action::RepeatLast => self.repeat_last_operation(),
            Action::CreatePrimitive => self.primitives.open = true,
            Action::AddBoolean => self.boolean_add.open = true,
            Action::Select
            | Action::BoxSelect
            | Action::LassoSelect
            | Action::CircleSelect
            | Action::PaintSelect
            | Action::Move
            | Action::Rotate
            | Action::Scale => {
                self.cancel_operation();
                self.box_selection.cancel();
                self.selection_rect = None;
                self.selection_path.clear();
                self.selection_circle = None;
                self.selection_paint = None;
                self.tool = action;
                if action == Action::LassoSelect {
                    self.status =
                        "Lasso: drag around components; Shift adds, Ctrl subtracts, Escape cancels"
                            .into();
                } else if action == Action::CircleSelect {
                    self.status =
                        "Circle: drag a radius around components; Shift adds, Ctrl subtracts, Escape cancels"
                            .into();
                } else if action == Action::PaintSelect {
                    self.status =
                        "Paint: brush over components; Shift adds, Ctrl subtracts, Escape cancels"
                            .into();
                }
            }
            Action::SelectionThrough => {
                self.box_selection.cancel();
                self.selection_rect = None;
                self.selection_path.clear();
                self.selection_circle = None;
                self.selection_paint = None;
                self.box_selection.through = !self.box_selection.through;
                self.status = if self.box_selection.through {
                    "Component selection: through"
                } else {
                    "Component selection: visible only"
                }
                .into();
            }
            Action::CrossingSelection => {
                self.box_selection.cancel();
                self.selection_rect = None;
                self.selection_path.clear();
                self.selection_circle = None;
                self.selection_paint = None;
                self.box_selection.crossing = !self.box_selection.crossing;
                self.status = if self.box_selection.crossing {
                    "Rectangle selection: crossing (touching components)"
                } else {
                    "Rectangle selection: window (enclosed components)"
                }
                .into();
            }
            Action::ShortestPath => {
                if self.has_nonmodeling_drafts() || self.modeling_preview_pending() {
                    self.status =
                        "Apply or reset pending edits before changing the selection".into();
                } else {
                    match shortest_path_command(&self.scene, self.mode) {
                        Ok(command) => self.execute(command),
                        Err(message) => self.status = message,
                    }
                }
            }
            Action::SelectAll
            | Action::SelectNone
            | Action::SelectInvert
            | Action::SelectGrow
            | Action::SelectShrink
            | Action::SelectLinked
            | Action::SelectBoundary
            | Action::SelectLoop
            | Action::SelectRing => self.modify_component_selection(action),
            Action::ToggleMode => {
                if self.mode == SelectionMode::Object {
                    self.mode = self.component_mode;
                } else {
                    self.component_mode = self.mode;
                    self.mode = SelectionMode::Object;
                }
            }
            Action::VertexMode => self.mode = SelectionMode::Vertex,
            Action::FaceMode => self.mode = SelectionMode::Face,
            Action::EdgeMode => self.mode = SelectionMode::Edge,
            Action::LoopCut => {
                if self.mode == SelectionMode::Edge && self.scene.selection().edges.len() == 1 {
                    self.activate_operation(OperationKind::LoopCut);
                } else {
                    self.begin_loop_placement();
                }
            }
            Action::EdgeSlide => self.activate_operation(OperationKind::EdgeSlide),
            Action::Dissolve => self.activate_operation(OperationKind::Dissolve),
            Action::DetachFaces => self.activate_operation(OperationKind::Detach),
            Action::AttachObjects => self.activate_operation(OperationKind::Attach),
            Action::FreezeTransforms => self.activate_operation(OperationKind::FreezeTransforms),
            Action::ResetTransforms => self.activate_operation(OperationKind::ResetTransforms),
            Action::Bridge => self.activate_operation(OperationKind::Bridge),
            Action::Weld => self.activate_operation(OperationKind::Weld),
            Action::FillHoles => self.activate_operation(OperationKind::FillHoles),
            Action::Triangulate => self.activate_operation(OperationKind::Triangulate),
            Action::Quadrangulate => self.activate_operation(OperationKind::Quadrangulate),
            Action::Knife => {
                if self.mode == SelectionMode::Object {
                    self.mode = SelectionMode::Face;
                }
                self.activate_operation(OperationKind::Knife);
                self.knife_placement = Some(knife_interaction::Placement::default());
            }
            Action::Frame => self.frame_selected(),
            Action::FrameAll => self.frame_all(),
            Action::ToggleProjection => {
                self.camera.orthographic = !self.camera.orthographic;
                self.status = if self.camera.orthographic {
                    "Orthographic view"
                } else {
                    "Perspective view"
                }
                .into();
            }
            Action::ViewTop => self.set_named_view(NamedView::Top, "Top view"),
            Action::ViewBottom => self.set_named_view(NamedView::Bottom, "Bottom view"),
            Action::ViewFront => self.set_named_view(NamedView::Front, "Front view"),
            Action::ViewBack => self.set_named_view(NamedView::Back, "Back view"),
            Action::ViewLeft => self.set_named_view(NamedView::Left, "Left view"),
            Action::ViewRight => self.set_named_view(NamedView::Right, "Right view"),
            Action::ViewCamera => self.set_camera_view(),
            Action::ViewUser => self.set_user_view(),
            Action::Delete => {
                if let Some(command) = deletion_command(self.mode, self.scene.selection()) {
                    self.autosave_before_risky_edit();
                    self.execute(command);
                } else {
                    self.status = "Select components before deleting".into();
                }
            }
            Action::Undo | Action::Redo => {
                if self.shape_editor.active().is_some() && self.components.dirty() {
                    self.components.reset();
                    self.drag = None;
                    self.status = "Shape target offsets reset; committed history unchanged".into();
                    return;
                }
                if self.keyframe_editor.dirty() {
                    self.keyframe_editor.cancel();
                    self.status = "Keyframe edit cancelled; committed history unchanged".into();
                    return;
                }
                if self.property_animation.dirty() {
                    self.property_animation.reset();
                    self.status =
                        "Property key draft cancelled; committed history unchanged".into();
                    return;
                }
                if self.simple_deform_drafts.dirty() {
                    self.simple_deform_drafts.reset();
                    self.status =
                        "Simple Deform settings cancelled; committed history unchanged".into();
                    return;
                }
                if self.boolean_add.dirty() || self.boolean_add.open {
                    self.boolean_add.reset();
                    self.status = "Boolean settings cancelled; committed history unchanged".into();
                    return;
                }
                if self.uv_editor.dirty() {
                    self.uv_editor.reset();
                    self.status =
                        "UV Transform draft cancelled; committed history unchanged".into();
                    return;
                }
                if self.light_presets.dirty() {
                    self.reset_render_settings_draft();
                    self.status =
                        "Light preset draft cancelled; committed history unchanged".into();
                    return;
                }
                if self.operation.is_some() {
                    self.cancel_operation();
                    self.status = "Modeling preview cancelled; committed history unchanged".into();
                    return;
                }
                let result = if action == Action::Undo {
                    self.scene
                        .undo_from(ezee_core::CommandOrigin::new("native", "history.undo"))
                } else {
                    self.scene
                        .redo_from(ezee_core::CommandOrigin::new("native", "history.redo"))
                };
                self.status = result.unwrap_or_else(|e| e.to_string());
                self.sync_draft();
            }
            Action::Save => {
                self.save();
            }
            Action::Extrude => self.activate_operation(OperationKind::Extrude),
            Action::Inset => self.activate_operation(OperationKind::Inset),
            Action::Bevel => self.activate_operation(OperationKind::Bevel),
            Action::Diagnostics => self.diagnostics.open = true,
        }
    }

    fn modify_component_selection(&mut self, action: Action) {
        use ezee_core::{
            ComponentSelectionMode as Mode, ComponentTargets, SelectionOperation as Op,
        };
        let mode = match self.mode {
            SelectionMode::Vertex => Mode::Vertex,
            SelectionMode::Edge => Mode::Edge,
            SelectionMode::Face => Mode::Face,
            SelectionMode::Object => {
                self.status = "Choose Vertex, Edge or Face mode to select components".into();
                return;
            }
        };
        let Some(object_id) = self.scene.selection().active_object else {
            self.status = "Select an object before selecting its components".into();
            return;
        };
        if self.has_nonmodeling_drafts() || self.modeling_preview_pending() {
            self.status = "Apply or reset pending edits before changing the selection".into();
            return;
        }
        let selection = self.scene.selection();
        let seeds = ComponentTargets {
            vertices: if mode == Mode::Vertex {
                selection.vertices.clone()
            } else {
                Vec::new()
            },
            edges: if mode == Mode::Edge {
                selection.edges.clone()
            } else {
                Vec::new()
            },
            faces: if mode == Mode::Face {
                selection.faces.clone()
            } else {
                Vec::new()
            },
        };
        let operation = match action {
            Action::SelectAll => Op::All,
            Action::SelectNone => Op::None,
            Action::SelectInvert => Op::Invert,
            Action::SelectGrow => Op::Grow,
            Action::SelectShrink => Op::Shrink,
            Action::SelectLinked => Op::Linked,
            Action::SelectBoundary => Op::Boundary,
            Action::SelectLoop => Op::Loop,
            Action::SelectRing => Op::Ring,
            _ => return,
        };
        self.execute(Command::ModifyComponentSelection {
            object_id,
            mode,
            operation,
            seeds,
        });
    }

    fn set_named_view(&mut self, view: NamedView, status: &str) {
        if !self.named_view_active {
            self.user_camera = self.camera.clone();
        }
        self.camera.set_named_view(view);
        self.named_view_active = true;
        self.status = status.into();
    }

    fn set_user_view(&mut self) {
        if self.named_view_active {
            self.camera = self.user_camera.clone();
            self.named_view_active = false;
        }
        self.status = "User view".into();
    }

    fn set_camera_view(&mut self) {
        if !self.named_view_active {
            self.user_camera = self.camera.clone();
        }
        self.camera
            .set_render_camera(&self.scene.render_settings.camera);
        self.named_view_active = true;
        self.status = "Camera view".into();
    }

    fn toolbar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("EZEE / 3D").strong().color(ACCENT).size(19.0));
                if let Some(bridge) = &self.agent_bridge {
                    ui.label(
                        RichText::new(format!("Agent access · {} connection(s)", bridge.clients()))
                            .small()
                            .color(ACCENT),
                    );
                }
                ui.separator();
                if self.tool_hints.attach(named_button(ui.button("+ Create"), "Create primitive"),
                    "Create primitive", "Open the primitive form to create a cube, plane, cylinder, or sphere in one undo step.").clicked() {
                    self.action(Action::CreatePrimitive);
                }
                let undo_hint = self.scene.undo_label().map_or_else(
                    || "There are no committed operations to undo.".to_owned(),
                    |label| format!("Next committed undo: {} ({label}). Pending previews are cancelled first.", history_panel::readable_label(label)),
                );
                if named_button(
                    self.tool_hints.attach(ui.add_enabled(self.scene.can_undo(), egui::Button::new("Undo")), "Undo", &undo_hint),
                    &format!("Undo {}", self.scene.undo_label().unwrap_or("no scene change")),
                )
                .clicked()
                {
                    self.action(Action::Undo);
                }
                let redo_hint = self.scene.redo_label().map_or_else(
                    || "There are no committed operations to redo.".to_owned(),
                    |label| format!("Next committed redo: {} ({label}). Pending previews are cancelled first.", history_panel::readable_label(label)),
                );
                if named_button(
                    self.tool_hints.attach(ui.add_enabled(self.scene.can_redo(), egui::Button::new("Redo")), "Redo", &redo_hint),
                    &format!("Redo {}", self.scene.redo_label().unwrap_or("no scene change")),
                )
                .clicked()
                {
                    self.action(Action::Redo);
                }
                let history_button = named_button(
                    self.tool_hints.attach(
                        ui.button("History"),
                        "Operation history",
                        "Review the session's undo and redo operation labels.",
                    ),
                    "Open operation history",
                );
                if history_button.clicked() {
                    self.history_panel.open = true;
                }
                if named_button(ui.button("Hints"), "Open persistent control hints").clicked() {
                    self.tool_hints.open = true;
                }
                if named_button(ui.button("Workspace"), "Open workspace layout manager").clicked() {
                    self.workspace_window_open = true;
                }
                ui.separator();
                if named_button(ui.button("Find command / F3"), "Find command (F3)").clicked() {
                    self.palette = true;
                    self.palette_query.clear();
                    self.palette_selected = 0;
                    self.palette_focus_search = true;
                }
                if named_button(
                    ui.button("Help")
                        .on_hover_text("Open the workflow and shortcut guide"),
                    "Open getting started and shortcut guide",
                )
                .clicked()
                {
                    self.help_open = true;
                }
                if named_button(
                    ui.button("Operation panel"),
                    "Open modeling operation panel",
                )
                .clicked()
                {
                    self.activate_operation(match self.mode {
                        SelectionMode::Face => OperationKind::Extrude,
                        SelectionMode::Edge => OperationKind::LoopCut,
                        _ => OperationKind::Bevel,
                    });
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut chosen_profile = None;
                    let profile_response = egui::ComboBox::from_id_salt("profile")
                        .selected_text(&self.profiles[self.profile].name)
                        .width(120.0)
                        .show_ui(ui, |ui| {
                            for (i, p) in self.profiles.iter().enumerate() {
                                if ui.selectable_label(self.profile == i, &p.name).clicked() {
                                    chosen_profile = Some(i);
                                    ui.close_menu();
                                }
                            }
                            ui.separator();
                            if ui.button("Getting started and shortcuts…").clicked() {
                                self.help_open = true;
                                ui.close_menu();
                            }
                        });
                    profile_response.response.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::ComboBox,
                            ui.is_enabled(),
                            format!(
                                "Keyboard and navigation profile: {}",
                                self.profiles[self.profile].name
                            ),
                        )
                    });
                    focus_outline(profile_response.response);
                    if let Some(index) = chosen_profile {
                        self.choose_profile(index);
                    }
                    if named_button(ui.button("Edit shortcuts"), "Edit keyboard shortcuts")
                        .clicked()
                    {
                        self.begin_keymap_editor();
                    }
                    if named_button(ui.button("Autosave…"), "Configure autosave and recovery")
                        .clicked()
                    {
                        let (enabled, interval) = self.autosave.settings();
                        self.autosave_enabled_draft = enabled;
                        self.autosave_interval_draft = interval;
                        self.autosave_editor = true;
                    }
                    let mut chosen_workspace = None;
                    let workspace_box = egui::ComboBox::from_id_salt("workspace")
                        .selected_text(&self.workspace_name)
                        .width(120.0)
                        .show_ui(ui, |ui| {
                            for name in self.workspaces.layouts.keys() {
                                if ui
                                    .selectable_label(self.workspace_name == name.as_str(), name)
                                    .clicked()
                                {
                                    chosen_workspace = Some(name.clone());
                                    ui.close_menu();
                                }
                            }
                        });
                    workspace_box.response.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::ComboBox,
                            ui.is_enabled(),
                            format!("Workspace layout: {}", self.workspace_name),
                        )
                    });
                    focus_outline(workspace_box.response);
                    if let Some(name) = chosen_workspace {
                        self.choose_workspace(&name);
                    }
                    ui.label("Keymap");
                });
            });
            ui.horizontal_wrapped(|ui| {
                project_path_control(ui, &mut self.path);
                if named_button(ui.button("Save"), "Save project").clicked() {
                    self.save();
                }
                if named_button(ui.button("Open"), "Open project").clicked() {
                    self.open();
                }
                if named_button(
                    ui.button("Import...")
                        .on_hover_text("Append an OBJ or glTF / GLB model in one undo step"),
                    "Import OBJ or glTF / GLB model",
                )
                .clicked()
                {
                    self.import_panel.open = true;
                }
                if named_button(
                    ui.button("Export...")
                        .on_hover_text("Export committed scene geometry, PBR materials and supported animation to glTF / GLB"),
                    "Export scene to glTF or GLB",
                )
                .clicked()
                {
                    self.export_panel.open_for_project(self.document_path.as_deref());
                }
                if named_button(
                    ui.button("Render PNG").on_hover_text(
                        "Render the saved scene with the deterministic CPU renderer",
                    ),
                    "Render scene to PNG image",
                )
                .clicked()
                {
                    self.render_png(ctx);
                }
                if named_button(
                    ui.button("Render EXR").on_hover_text("Render scene-linear RGB float32 for compositing; preview uses the display transform"),
                    "Render scene to linear OpenEXR image",
                ).clicked() {
                    self.render_exr(ctx);
                }
                if self.is_dirty() {
                    ui.label(
                        RichText::new("Unsaved changes").color(Color32::from_rgb(245, 170, 70)),
                    );
                }
                ui.separator();
                if self.snap.toolbar(ui, self.drag.is_some()) {
                    self.status = match self.save_preferences() {
                        Ok(()) => self.snap.status(self.tool),
                        Err(error) => format!("{}; snapping preferences could not be saved: {error}", self.snap.status(self.tool)),
                    };
                }
            });
        });
    }

    fn keymap_editor(&mut self, ctx: &egui::Context) {
        if !self.keymap_editor {
            return;
        }
        let mut open = true;
        let mut apply = false;
        let mut reset = false;
        let mut cancel = false;
        let mut import = false;
        let mut export = false;
        let profile = self.profiles[self.profile].clone();
        let mut draft = profile.clone();
        for (binding, key) in draft.bindings.iter_mut().zip(&self.keymap_draft) {
            binding.key = key.clone();
        }
        draft.mouse_navigation_config = self.keymap_mouse_navigation_draft.clone();
        let conflicts = keymap::conflicts(&draft);
        egui::Window::new(format!("{} shortcuts", profile.name))
            .open(&mut open)
            .resizable(true)
            .default_width(520.0)
            .show(ctx, |ui| {
                ui.label("Edit the key portion of a binding. Leave it blank to unbind it.");
                ui.label("Modifiers and mesh context come from the shipped preset.");
                ui.small("Import replaces this profile's draft. Apply accepts it; Cancel keeps your current shortcuts.");
                if draft.mouse_navigation_controls(ui) {
                    self.keymap_mouse_navigation_draft = draft.mouse_navigation_config.clone();
                }
                if !conflicts.is_empty() {
                    ui.colored_label(
                        Color32::from_rgb(245, 170, 70),
                        format!(
                            "{} conflicting binding{}",
                            conflicts.len(),
                            if conflicts.len() == 1 { "" } else { "s" }
                        ),
                    );
                    for conflict in &conflicts {
                        let first = &profile.bindings[conflict.first];
                        let second = &profile.bindings[conflict.second];
                        ui.horizontal(|ui| {
                            ui.label(format!(
                                "{} conflicts with {}",
                                action_label(first.action),
                                action_label(second.action)
                            ));
                            if ui
                                .button(format!("Unbind {}", action_label(second.action)))
                                .clicked()
                            {
                                self.keymap_draft[conflict.second].clear();
                            }
                        });
                    }
                }
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(420.0)
                    .show(ui, |ui| {
                        for (index, binding) in profile.bindings.iter().enumerate() {
                            ui.horizontal(|ui| {
                                let label = ui.label(action_label(binding.action));
                                let mut modifiers = String::new();
                                if binding.ctrl {
                                    modifiers.push_str("Ctrl+");
                                }
                                if binding.shift {
                                    modifiers.push_str("Shift+");
                                }
                                if binding.alt {
                                    modifiers.push_str("Alt+");
                                }
                                if let Some(context) = binding.context.as_deref() {
                                    modifiers.push_str(&format!(" [{context}]"));
                                }
                                ui.weak(modifiers);
                                focus_outline(
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.keymap_draft[index])
                                            .desired_width(100.0)
                                            .hint_text("Unbound"),
                                    )
                                    .labelled_by(label.id),
                                );
                            });
                        }
                    });
                if !self.keymap_error.is_empty() {
                    ui.colored_label(Color32::from_rgb(245, 120, 120), &self.keymap_error);
                }
                ui.separator();
                let path_label = ui.label("Keymap JSON file");
                let previous_path = self.keymap_exchange_path.clone();
                named_text(
                    ui.add(egui::TextEdit::singleline(&mut self.keymap_exchange_path).desired_width(f32::INFINITY))
                        .labelled_by(path_label.id),
                    "Keymap import or export file path",
                    &previous_path,
                    &self.keymap_exchange_path,
                );
                ui.horizontal(|ui| {
                    let has_path = !self.keymap_exchange_path.trim().is_empty();
                    import = named_button(ui.add_enabled(has_path, egui::Button::new("Import draft")), "Import shortcuts into current profile draft").clicked();
                    export = named_button(ui.add_enabled(has_path && conflicts.is_empty(), egui::Button::new("Export draft")), "Export current profile shortcut draft").clicked();
                });
                ui.small("Exports contain one profile. Replacing an existing export keeps a .bak copy.");
                ui.horizontal(|ui| {
                    if named_button(ui
                        .add_enabled(conflicts.is_empty(), egui::Button::new("Apply")), "Apply keyboard shortcut draft")
                        .clicked()
                    {
                        apply = true;
                    }
                    if named_button(ui.button("Reset preset"), "Reset current keymap to shipped preset").clicked() {
                        reset = true;
                    }
                    if named_button(ui.button("Cancel"), "Cancel keyboard shortcut draft").clicked() {
                        cancel = true;
                    }
                });
            });
        if !open || cancel {
            self.keymap_editor = false;
            self.keymap_error.clear();
        } else if reset {
            self.reset_keymap_overrides();
        } else if apply {
            self.apply_keymap_editor();
        } else if import {
            self.import_keymap_draft();
        } else if export {
            self.export_keymap_draft();
        }
    }

    fn autosave_panel(&mut self, ctx: &egui::Context) {
        if !self.autosave_editor {
            return;
        }
        let mut open = true;
        let mut apply = false;
        egui::Window::new("Autosave and recovery")
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| {
                ui.checkbox(
                    &mut self.autosave_enabled_draft,
                    "Keep timed recovery copies",
                );
                ui.horizontal(|ui| {
                    ui.label("Interval (seconds)");
                    ui.add(
                        egui::DragValue::new(&mut self.autosave_interval_draft)
                            .range(5..=3600)
                            .speed(5),
                    );
                });
                if let Some(directory) = self.autosave.directory() {
                    ui.small(format!("Recovery folder: {}", directory.display()));
                }
                ui.small(
                    "Recovery copies are removed after a successful Save or a clean close. A crash leaves the latest copy for the next launch.",
                );
                if ui.button("Apply").clicked() {
                    apply = true;
                }
            });
        if apply {
            self.autosave
                .configure(self.autosave_enabled_draft, self.autosave_interval_draft);
            match self.save_preferences() {
                Ok(()) if self.options.safe_mode => {
                    self.status = "Autosave changed for this session".into()
                }
                Ok(()) => self.status = "Autosave settings saved".into(),
                Err(error) => {
                    self.status =
                        format!("Autosave changed for this session; settings save failed: {error}")
                }
            }
            self.autosave_editor = false;
        } else if !open {
            self.autosave_editor = false;
        }
    }

    fn outliner(&mut self, ctx: &egui::Context) {
        if !self.workspace_layout.outliner_visible {
            return;
        }
        let panel = egui::SidePanel::left("outliner")
            .default_width(self.workspace_layout.outliner_width)
            .min_width(150.0)
            .resizable(true)
            .show(ctx, |ui| {
                ui.add_space(8.0);
                ui.label(RichText::new("SCENE").small().color(ACCENT));
                ui.separator();
                let items: Vec<_> = self
                    .scene
                    .objects()
                    .values()
                    .map(|o| (o.id, o.name.clone(), o.hidden))
                    .collect();
                for (id, name, hidden) in items {
                    ui.horizontal(|ui| {
                        if named_button(
                            ui.small_button(if hidden { "○" } else { "●" })
                                .on_hover_text("Toggle visibility"),
                            &format!(
                                "{name} visibility ({})",
                                if hidden { "hidden" } else { "visible" }
                            ),
                        )
                        .clicked()
                        {
                            self.execute(Command::Hide {
                                object_id: id,
                                hidden: !hidden,
                            });
                        }
                        if focus_outline(ui.selectable_label(
                            self.scene.selected_objects().contains(&id),
                            &name,
                        ))
                        .clicked()
                        {
                            let modifiers = ui.ctx().input(|input| input.modifiers);
                            let operation = if modifiers.ctrl {
                                ezee_core::ObjectSelectionOperation::Subtract
                            } else if modifiers.shift {
                                if self.scene.selected_objects().contains(&id) {
                                    ezee_core::ObjectSelectionOperation::Subtract
                                } else {
                                    ezee_core::ObjectSelectionOperation::Add
                                }
                            } else {
                                ezee_core::ObjectSelectionOperation::Replace
                            };
                            self.execute(Command::SelectObjects {
                                object_ids: vec![id],
                                operation,
                                active_object: (operation
                                    != ezee_core::ObjectSelectionOperation::Subtract)
                                    .then_some(id),
                            });
                        }
                    });
                }
                ui.add_space(12.0);
                ui.separator();
                ui.label(RichText::new("TOOLS").small().color(ACCENT));
                for (action, label) in [
                    (Action::Select, "Select"),
                    (Action::BoxSelect, "Box select"),
                    (Action::LassoSelect, "Lasso select"),
                    (Action::CircleSelect, "Circle select"),
                    (Action::PaintSelect, "Paint select"),
                    (Action::Move, "Move"),
                    (Action::Rotate, "Rotate"),
                    (Action::Scale, "Scale"),
                ] {
                    if focus_outline(ui.selectable_label(self.tool == action, label)).clicked() {
                        self.action(action);
                    }
                }
                if self.mode != SelectionMode::Object {
                    let mut through = self.box_selection.through;
                    if named_checkbox(
                        ui.checkbox(&mut through, "Select through")
                        .on_hover_text(
                            "Box, lasso, circle, and paint selection include components behind other source surfaces",
                        )
                        , "Select through hidden components", through)
                        .changed()
                    {
                        self.action(Action::SelectionThrough);
                    }
                    let mut crossing = self.box_selection.crossing;
                    if named_checkbox(
                        ui.checkbox(&mut crossing, "Crossing rectangle")
                            .on_hover_text("Include edges and faces touched by a box, instead of requiring full enclosure"),
                        "Rectangle selects touched components",
                        crossing,
                    ).changed() {
                        self.action(Action::CrossingSelection);
                    }
                    ui.small(
                        "Drag a box or lasso around components. Shift adds; Ctrl removes. Escape cancels.",
                    );
                    ui.horizontal_wrapped(|ui| {
                        for (action, label) in [
                            (Action::SelectAll, "All"),
                            (Action::SelectNone, "None"),
                            (Action::SelectInvert, "Invert"),
                            (Action::SelectGrow, "Grow"),
                            (Action::SelectShrink, "Shrink"),
                            (Action::SelectLinked, "Linked"),
                        ] {
                            if named_button(ui.small_button(label), &format!("Select {label} components")).clicked() {
                                self.action(action);
                            }
                        }
                    });
                    if self.mode == SelectionMode::Edge {
                        ui.horizontal_wrapped(|ui| {
                            for (action, label) in [
                                (Action::SelectBoundary, "Boundary"),
                                (Action::SelectLoop, "Loop"),
                                (Action::SelectRing, "Ring"),
                            ] {
                                if named_button(ui.small_button(label), &format!("Select edge {label}")).clicked() {
                                    self.action(action);
                                }
                            }
                        });
                    }
                    if matches!(self.mode, SelectionMode::Vertex | SelectionMode::Edge)
                        && named_button(ui.button("Shortest path"), "Select shortest path between two selected components").clicked() {
                        self.action(Action::ShortestPath);
                    }
                }
                ui.add_space(8.0);
                if named_button(ui.button("Frame selected"), "Frame selected object or components").clicked() {
                    self.frame_selected();
                }
                if named_button(ui.button("Frame all"), "Frame all visible objects").clicked() {
                    self.frame_all();
                }
                if named_button(ui
                    .button(if self.camera.orthographic {
                        "Perspective view"
                    } else {
                        "Orthographic view"
                    })
                    , if self.camera.orthographic { "Switch to perspective view" } else { "Switch to orthographic view" })
                    .clicked()
                {
                    self.action(Action::ToggleProjection);
                }
                ui.horizontal_wrapped(|ui| {
                    for (action, label) in [
                        (Action::ViewTop, "Top"),
                        (Action::ViewBottom, "Bottom"),
                        (Action::ViewFront, "Front"),
                        (Action::ViewBack, "Back"),
                        (Action::ViewLeft, "Left"),
                        (Action::ViewRight, "Right"),
                        (Action::ViewCamera, "Camera"),
                        (Action::ViewUser, "User"),
                    ] {
                        if named_button(ui.small_button(label), &format!("Set {label} view")).clicked() {
                            self.action(action);
                        }
                    }
                });
                if self.camera.clipping_controls(ui) {
                    self.status = "Viewport clipping updated".into();
                }
                if self.viewport.overlays.controls(ui) {
                    self.status = "Viewport overlays updated".into();
                }
                if self.viewport.display_mode.controls(ui) {
                    self.status = format!(
                        "Viewport display: {}",
                        self.viewport.display_mode.label()
                    );
                }
                if self.viewport.effects.controls(ui) {
                    self.status = "Viewport effects updated".into();
                }
                if self.viewport.normals.controls(ui) {
                    self.status = "Viewport normal diagnostics updated".into();
                }
                ui.separator();
                ui.small("Scene units: meters");
                ui.small("World up: Z");
                ui.add_space(8.0);
                ui.small("Orbit / pan / zoom:");
                match self.profiles[self.profile].navigation.as_str() {
                    "max" => {
                        ui.small("Alt + MMB / MMB / wheel");
                    }
                    "maya" => {
                        ui.small("Alt + LMB / Alt + MMB / wheel");
                    }
                    _ => {
                        ui.small("MMB / Shift + MMB / wheel");
                    }
                }
            });
        self.workspace_layout.outliner_width = panel.response.rect.width().clamp(150.0, 900.0);
    }

    fn properties(&mut self, ctx: &egui::Context) {
        if !self.workspace_layout.properties_visible {
            return;
        }
        self.sync_transform_mode();
        let panel = egui::SidePanel::right("properties")
            .default_width(self.workspace_layout.properties_width)
            .min_width(255.0)
            .resizable(true)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.add_space(8.0);
                if self.native_render.controls(ui) {
                    self.status = "Cancelling native render; no PNG will be published".into();
                }
                if self.keyframe_editor.dirty() {
                    ui.label("Keyframe edit pending");
                    ui.small("Apply key, Reset key, or Save before editing other properties.");
                    return;
                }
                if self.property_animation.dirty() {
                    if let Some(id) = self.scene.selection().active_object {
                        self.property_animation_panel(ui, id);
                    }
                    return;
                }
                if self.simple_deform_drafts.dirty() {
                    self.pending_simple_deform_controls(ui);
                    return;
                }
                if self.boolean_add.dirty() {
                    self.pending_boolean_controls(ui);
                    return;
                }
                if self.uv_editor.dirty() {
                    if let Some(id) = self.uv_editor.object_id() { self.uv_transform_panel(ui, id); }
                    return;
                }
                if self.light_presets.dirty() {
                    self.render_panel(ui);
                    return;
                }
                if let Some((id, _)) = self.shape_editor.active() {
                    self.shape_panel(ui, id);
                    return;
                }
                self.render_panel(ui);
                ui.separator();
                ui.label(RichText::new("OBJECT").small().color(ACCENT));
                let Some(id) = self.scene.selection().active_object else {
                    ui.label("Select an object to begin.");
                    return;
                };
                let (name, vertex_count, face_count, modifier_items) = {
                    let object = self.scene.object(id).unwrap();
                    (
                        object.name.clone(),
                        object.mesh.vertices.len(),
                        object.mesh.faces.len(),
                        object.modifiers.clone(),
                    )
                };
                ui.heading(&name);
                ui.small(format!("{vertex_count} vertices  /  {face_count} faces"));
                self.property_animation_panel(ui, id);
                ui.separator();
                if named_button(ui.button("Mesh diagnostics…"), "Open mesh diagnostics").clicked() {
                    self.action(Action::Diagnostics);
                }
                ui.horizontal(|ui| {
                    if named_button(ui.button("Duplicate"), "Duplicate selected object").clicked() {
                        self.execute(Command::Duplicate { object_id: id });
                    }
                    if named_button(ui.button("Delete object"), "Delete selected object").clicked() {
                        self.execute(Command::Delete { object_id: id });
                    }
                });
                if self.mode == SelectionMode::Object
                    && named_button(
                        ui.add_enabled(
                            self.scene.objects().len() > 1,
                            egui::Button::new("Attach objects…"),
                        ),
                        "Attach selected objects",
                    )
                    .clicked()
                {
                    self.action(Action::AttachObjects);
                }
                if self.mode == SelectionMode::Object {
                    ui.horizontal_wrapped(|ui| {
                        if named_button(ui.button("Freeze transforms…"), "Freeze object transforms").clicked() { self.action(Action::FreezeTransforms); }
                        if named_button(ui.button("Reset transforms…"), "Reset object transforms").clicked() { self.action(Action::ResetTransforms); }
                    });
                }
                ui.separator();
                self.shape_panel(ui, id);
                if self.shape_editor.active().is_some() { return; }
                ui.separator();
                if self.mode == SelectionMode::Object {
                ui.label(RichText::new("OBJECT TRANSFORM").small().color(ACCENT));
                ui.small("Numeric edits preview in the viewport.");
                if self.snap.enabled {
                    ui.small("Increment snap applies to viewport handles; numeric values stay exact.");
                }
                for (label, values, step) in [
                    ("Position (m)", &mut self.draft.translation, 0.05),
                    ("Rotation (°)", &mut self.draft.rotation_degrees, 1.0),
                    ("Scale", &mut self.draft.scale, 0.01),
                ] {
                    ui.label(label);
                    ui.horizontal(|ui| {
                        for (axis, v) in ["X", "Y", "Z"].into_iter().zip(values.iter_mut()) {
                            let axis_label = ui.label(axis);
                            let field_label = format!("{label} {axis}");
                            let response = ui
                                .add(egui::DragValue::new(v).speed(step).max_decimals(3))
                                .labelled_by(axis_label.id);
                            if named_number(response, &field_label, f64::from(*v)).changed()
                            {
                                self.draft_dirty = true;
                            }
                        }
                    });
                }
                ui.horizontal(|ui| {
                    if named_button(
                        ui.button("Origin to bounds center"),
                        "Move object origin to the local mesh bounds center",
                    )
                    .clicked()
                    {
                        if let Ok(object) = self.scene.object(id) {
                            let mut min = [f32::INFINITY; 3];
                            let mut max = [f32::NEG_INFINITY; 3];
                            for vertex in &object.mesh.vertices {
                                for axis in 0..3 {
                                    min[axis] = min[axis].min(vertex.position[axis]);
                                    max[axis] = max[axis].max(vertex.position[axis]);
                                }
                            }
                            if min.iter().zip(max).all(|(a, b)| a.is_finite() && b.is_finite()) {
                                let pivot = std::array::from_fn(|axis| (min[axis] + max[axis]) * 0.5);
                                self.execute(Command::SetOrigin { object_id: id, pivot });
                                self.sync_draft();
                            }
                        }
                    }
                    if named_button(
                        ui.add_enabled(self.draft_dirty, egui::Button::new("Apply transform")),
                        "Apply object transform",
                    )
                    .clicked()
                    {
                        self.commit_transform(id, self.draft.clone());
                    }
                    if named_button(
                        ui.add_enabled(self.draft_dirty, egui::Button::new("Reset")),
                        "Reset object transform draft",
                    )
                    .clicked()
                    {
                        self.sync_draft();
                    }
                });
                } else {
                    self.component_transform_panel(ui);
                }
                ui.separator();
                ui.label(RichText::new("POLYGON TOOLS").small().color(ACCENT));
                ui.horizontal(|ui| {
                    focus_outline(ui.selectable_value(&mut self.mode, SelectionMode::Object, "Object"));
                    focus_outline(ui.selectable_value(&mut self.mode, SelectionMode::Vertex, "Vertex"));
                    focus_outline(ui.selectable_value(&mut self.mode, SelectionMode::Edge, "Edge"));
                    focus_outline(ui.selectable_value(&mut self.mode, SelectionMode::Face, "Face"));
                });
                if self.mode == SelectionMode::Vertex {
                    let selected = self.scene.selection().vertices.clone();
                    let mut next_vertex_selection = None;
                    egui::ComboBox::new("vertices", "Selected vertices")
                        .selected_text(format!("{} vertex/vertices selected", selected.len()))
                        .show_ui(ui, |ui| {
                            // Component inventories are only needed while this dropdown is open.
                            let vertices: Vec<_> = self
                                .scene
                                .object(id)
                                .map(|object| object.mesh.vertices.iter().map(|vertex| vertex.id).collect())
                                .unwrap_or_default();
                            for vertex in &vertices {
                                if ui.selectable_label(selected.contains(vertex), format!("Vertex {}", vertex.0)).clicked() {
                                    let mut vertex_ids = selected.clone();
                                    if vertex_ids.contains(vertex) { vertex_ids.retain(|v| v != vertex); }
                                    else { vertex_ids.push(*vertex); }
                                    next_vertex_selection = Some(vertex_ids);
                                }
                            }
                        });
                    if let Some(vertex_ids) = next_vertex_selection {
                        self.execute(Command::SelectVertices { object_id: id, vertex_ids });
                    }
                    ui.small("Click a visible vertex. Shift adds/removes.");
                    if named_button(ui.button("Chamfer selected vertices…"), "Chamfer selected vertices").clicked() {
                        self.action(Action::Bevel);
                    }
                    ui.small("Closed vertex chamfer uses one segment. Choose Boundary corners in the operation panel for rounded open corners.");
                    if named_button(ui.button("Weld by distance…"), "Weld selected vertices by distance").clicked() { self.action(Action::Weld); }
                } else if self.mode == SelectionMode::Face {
                    let selected = self.scene.selection().faces.clone();
                    let mut next_face_selection = None;
                    let text = if selected.is_empty() {
                        "Choose a face".into()
                    } else {
                        format!("{} face(s) selected", selected.len())
                    };
                    egui::ComboBox::new("faces", "Selected faces")
                        .selected_text(text)
                        .show_ui(ui, |ui| {
                            // Component inventories are only needed while this dropdown is open.
                            let faces: Vec<_> = self
                                .scene
                                .object(id)
                                .map(|object| object.mesh.faces.iter().map(|face| face.id).collect())
                                .unwrap_or_default();
                            for face in &faces {
                                if ui
                                    .selectable_label(
                                        selected.contains(face),
                                        format!("Face {}", face.0),
                                    )
                                    .clicked()
                                {
                                    let mut face_ids = selected.clone();
                                    if face_ids.contains(face) { face_ids.retain(|f| f != face); }
                                    else { face_ids.push(*face); }
                                    next_face_selection = Some(face_ids);
                                }
                            }
                        });
                    if let Some(face_ids) = next_face_selection {
                        self.execute(Command::SelectFaces { object_id: id, face_ids });
                    }
                    ui.small("Click faces in the viewport. Shift adds/removes.");
                    if named_button(ui.button("Triangulate faces…"), "Triangulate selected faces").clicked() { self.action(Action::Triangulate); }
                    if named_button(ui.button("Quadrangulate triangles…"), "Quadrangulate selected triangles").clicked() { self.action(Action::Quadrangulate); }
                    if named_button(ui.button("Knife / Cut…"), "Draw source face cuts").clicked() { self.action(Action::Knife); }
                    if named_button(
                        ui.add_enabled(!selected.is_empty(), egui::Button::new("Detach / copy faces…")),
                        "Detach or copy selected faces",
                    )
                    .clicked()
                    {
                        self.action(Action::DetachFaces);
                    }
                    ui.horizontal(|ui| {
                        if named_button(ui.button("Extrude…"), "Extrude selected faces").clicked() {
                            self.action(Action::Extrude);
                        }
                        if named_button(ui.button("Inset…"), "Inset selected faces").clicked() {
                            self.action(Action::Inset);
                        }
                    });
                } else if self.mode == SelectionMode::Edge {
                    let selected = self.scene.selection().edges.clone();
                    let mut next_edge_selection = None;
                    egui::ComboBox::new("edges", "Selected edges")
                        .selected_text(format!("{} edge(s) selected", selected.len()))
                        .show_ui(ui, |ui| {
                            // Edge topology is expensive on dense meshes; build it only for the open dropdown.
                            let edges = self
                                .scene
                                .object(id)
                                .ok()
                                .and_then(|object| object.mesh.edges().ok())
                                .unwrap_or_default();
                            for entry in &edges {
                                let edge = entry.edge;
                                if ui
                                    .selectable_label(
                                        selected.contains(&edge),
                                        format!("Edge {} / {}", edge.from.0, edge.to.0),
                                    )
                                    .clicked()
                                {
                                    let mut selected_edges = selected.clone();
                                    if selected_edges.contains(&edge) { selected_edges.retain(|e| *e != edge); }
                                    else { selected_edges.push(edge); }
                                    next_edge_selection = Some(selected_edges);
                                }
                            }
                        });
                    if let Some(edges) = next_edge_selection {
                        self.execute(Command::SelectEdges { object_id: id, edges });
                    }
                    ui.small("Click a visible edge. Shift adds/removes.");
                    if named_button(ui.button("Insert loop…"), "Insert loop cut").clicked() {
                        self.action(Action::LoopCut);
                    }
                    ui.small("Select one seed edge; the cut follows opposite edges through quads.");
                    if named_button(
                        ui.add_enabled(!selected.is_empty(), egui::Button::new("Slide selected edges…")),
                        "Slide selected edges",
                    )
                    .clicked()
                    {
                        self.action(Action::EdgeSlide);
                    }
                    ui.small("Complete quad loops or chains ending at two boundaries; compatible neighboring loops slide together.");
                    if named_button(ui.button("Select all boundary edges"), "Select all boundary edges").clicked() {
                        // This action needs topology only when the user invokes it.
                        let edges = self
                            .scene
                            .object(id)
                            .ok()
                            .and_then(|object| object.mesh.edges().ok())
                            .unwrap_or_default();
                        self.execute(Command::SelectEdges { object_id: id,
                            edges: edges.iter().filter(|e| e.faces.len() == 1).map(|e| e.edge).collect() });
                    }
                    if named_button(ui.button("Bridge edge loops…"), "Bridge selected edge loops").clicked() { self.action(Action::Bridge); }
                    if named_button(
                        ui.add_enabled(selected.len() >= 2, egui::Button::new("Connect selected edges...")),
                        "Connect selected source edges",
                    )
                    .clicked()
                    {
                        self.activate_operation(OperationKind::ConnectEdges);
                    }
                    if named_button(
                        ui.add_enabled(selected.len() == 2, egui::Button::new("Connect boundary edges...")),
                        "Connect selected boundary edges",
                    )
                    .clicked()
                    {
                        self.activate_operation(OperationKind::ConnectBoundaryEdges);
                    }
                    ui.small("Select exactly two distinct source boundary edges. The operation panel validates endpoints, faces, materials, and planar preview before Apply.");
                    if named_button(
                        ui.add_enabled(selected.len() == 1, egui::Button::new("Roll boundary edge…")),
                        "Roll selected sheet boundary edge",
                    ).on_hover_text("Bend one edge of a single planar face into a quarter-round lip.").clicked() {
                        self.activate_operation(OperationKind::RollBoundaryEdge);
                    }
                    if named_button(ui.button("Fill holes…"), "Fill selected holes").clicked() { self.action(Action::FillHoles); }
                    ui.separator();
                    if named_button(ui.button("Bevel selected edges…"), "Bevel selected edges").clicked() {self.action(Action::Bevel);}
                    if named_button(ui.button("Bevel all edges…"), "Bevel all object edges").clicked() {
                        self.activate_operation(OperationKind::BevelAll);
                    }
                    ui.small("Profile 0.5 is circular. Choose Open interior edges in the operation panel to bevel folds on an open surface.");
                } else {
                    ui.small("Face mode: extrude / inset. Edge mode: loop cut.");
                }
                if self.mode != SelectionMode::Object {
                    if matches!(self.mode, SelectionMode::Vertex | SelectionMode::Edge) {
                        let can_dissolve = OperationParameters::default()
                            .command(OperationKind::Dissolve, self.mode, self.scene.selection())
                            .is_ok();
                        if named_button(
                            ui.add_enabled(can_dissolve, egui::Button::new("Dissolve selected components…")),
                            "Dissolve selected components",
                        )
                        .clicked()
                        {
                            self.action(Action::Dissolve);
                        }
                    }
                    if named_button(
                        ui.add_enabled(
                            deletion_command(self.mode, self.scene.selection()).is_some(),
                            egui::Button::new("Delete selected components"),
                        ),
                        "Delete selected components",
                    )
                    .clicked()
                    {
                        self.action(Action::Delete);
                    }
                    ui.small("Delete removes incident faces and unused vertices. Undo restores them.");
                }
                ui.separator();
                ui.label(RichText::new("SELECTION SETS").small().color(ACCENT));
                ui.small("Store a named source selection for repeatable modeling.");
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [150.0, 22.0],
                        egui::TextEdit::singleline(&mut self.selection_set_name)
                            .hint_text("Set name"),
                    );
                    let has_components = !self.scene.selection().vertices.is_empty()
                        || !self.scene.selection().edges.is_empty()
                        || !self.scene.selection().faces.is_empty();
                    if ui
                        .add_enabled(has_components, egui::Button::new("Save"))
                        .clicked()
                    {
                        self.execute(Command::SaveSelectionSet {
                            name: self.selection_set_name.trim().to_owned(),
                        });
                    }
                });
                let selection_set_names: Vec<String> = self
                    .scene
                    .selection_sets()
                    .keys()
                    .cloned()
                    .collect();
                if selection_set_names.is_empty() {
                    ui.small("No saved component sets.");
                } else {
                    for name in selection_set_names {
                        ui.horizontal(|ui| {
                            ui.label(&name);
                            if ui.small_button("Apply").clicked() {
                                self.execute(Command::ApplySelectionSet { name: name.clone() });
                            }
                            if ui.small_button("Delete").clicked() {
                                self.execute(Command::DeleteSelectionSet { name: name.clone() });
                            }
                        });
                    }
                }
                ui.separator();
                ui.label(RichText::new("MODIFIERS").small().color(ACCENT));
                let can_add = !self.has_pending_drafts() && self.document_guard.pending.is_none();
                if let Some(choice) = modifier_catalog::show(ui, can_add) {
                    self.add_modifier_choice(id, choice);
                }
                self.add_boolean_modifier_controls(ui, id);
                let selected_modifier = selected_bevel_modifier_boundary_command(
                    self.mode, self.scene.selection(), self.modeling.bevel_width,
                    self.modeling.bevel_segments, self.modeling.bevel_profile,
                    self.modeling.bevel_miter, self.modeling.bevel_clamp_overlap,
                    self.modeling.bevel_profile_curve.as_deref(),
                    self.modeling.bevel_boundary_mode,
                );
                if named_button(ui.add_enabled(selected_modifier.is_some(), egui::Button::new("Add Bevel from selection")), "Add Bevel from selection")
                    .on_hover_text("Use the current boundary mode and selected source components")
                    .clicked()
                {
                    self.execute(selected_modifier.expect("enabled selection"));
                }
                for (index, modifier) in modifier_items.iter().enumerate() {
                    if self.boolean_modifier_controls(ui, id, index, modifier, modifier_items.len()) {
                        continue;
                    }
                    if self.simple_deform_modifier_controls(ui, id, index, modifier, modifier_items.len()) {
                        continue;
                    }
                    if self.transform_modifier_controls(ui, id, index, modifier, modifier_items.len()) {
                        continue;
                    }
                    if let Modifier::WeightedNormal(weighted) = modifier {
                        let mut edited = weighted.clone();
                        let mut changed = false;
                        egui::CollapsingHeader::new(format!("{}  (#{})", edited.name, edited.id.0))
                            .id_salt((id, edited.id))
                            .default_open(true)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let label = ui.label("Strength");
                                    let response = ui
                                        .add(
                                            egui::DragValue::new(&mut edited.strength)
                                                .speed(0.05)
                                                .range(0.0..=1.0),
                                        )
                                        .labelled_by(label.id);
                                    changed |= named_number(
                                        response,
                                        "Weighted normal strength",
                                        f64::from(edited.strength),
                                    )
                                    .changed();
                                });
                                ui.small("Area-weighted corner normals; strength 0 keeps flat face shading.");
                                changed |= modifier_checkbox(ui.checkbox(&mut edited.enabled, "Enabled"), &edited.name, "enabled", edited.enabled).changed();
                                changed |= modifier_checkbox(ui.checkbox(&mut edited.show_viewport, "Viewport"), &edited.name, "viewport", edited.show_viewport).changed();
                                changed |= modifier_checkbox(ui.checkbox(&mut edited.show_render, "Render"), &edited.name, "render", edited.show_render).changed();
                                ui.horizontal_wrapped(|ui| {
                                    if modifier_button(ui.button("Apply through"), &edited.name, "apply through").clicked() {
                                        changed = false;
                                        self.execute(Command::ApplyModifier {
                                            object_id: id,
                                            modifier_id: edited.id,
                                            target: ezee_core::EvaluationTarget::Viewport,
                                        });
                                    }
                                    if modifier_button(ui.button("Remove"), &edited.name, "remove").clicked() {
                                        changed = false;
                                        self.execute(Command::RemoveModifier {
                                            object_id: id,
                                            modifier_id: edited.id,
                                        });
                                    }
                                });
                            });
                        if changed {
                            self.execute(Command::SetModifier {
                                object_id: id,
                                modifier: Modifier::WeightedNormal(edited),
                            });
                        }
                        continue;
                    }
                    if let Modifier::Subdivision(subdivision) = modifier {
                        let mut edited = subdivision.clone();
                        let mut changed = false;
                        egui::CollapsingHeader::new(format!("{}  (#{})", edited.name, edited.id.0))
                            .id_salt((id, edited.id))
                            .default_open(true)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let label = ui.label("Viewport levels");
                                    let response = ui
                                        .add(egui::DragValue::new(&mut edited.levels).range(0..=4))
                                        .labelled_by(label.id);
                                    changed |= named_number(
                                        response,
                                        "Subdivision viewport levels",
                                        f64::from(edited.levels),
                                    )
                                    .changed();
                                    let label = ui.label("Render levels");
                                    let response = ui
                                        .add(
                                            egui::DragValue::new(&mut edited.render_levels)
                                                .range(0..=4),
                                        )
                                        .labelled_by(label.id);
                                    changed |= named_number(
                                        response,
                                        "Subdivision render levels",
                                        f64::from(edited.render_levels),
                                    )
                                    .changed();
                                });
                                ui.small("Catmull-Clark subdivision. Generated quads may be non-planar and are triangulated at render time.");
                                changed |= modifier_checkbox(ui.checkbox(&mut edited.enabled, "Enabled"), &edited.name, "enabled", edited.enabled).changed();
                                changed |= modifier_checkbox(ui.checkbox(&mut edited.show_viewport, "Viewport"), &edited.name, "viewport", edited.show_viewport).changed();
                                changed |= modifier_checkbox(ui.checkbox(&mut edited.show_render, "Render"), &edited.name, "render", edited.show_render).changed();
                                ui.horizontal_wrapped(|ui| {
                                    if modifier_button(ui.button("Apply through"), &edited.name, "apply through").clicked() {
                                        changed = false;
                                        self.execute(Command::ApplyModifier {
                                            object_id: id,
                                            modifier_id: edited.id,
                                            target: ezee_core::EvaluationTarget::Viewport,
                                        });
                                    }
                                    if modifier_button(ui.button("Remove"), &edited.name, "remove").clicked() {
                                        changed = false;
                                        self.execute(Command::RemoveModifier {
                                            object_id: id,
                                            modifier_id: edited.id,
                                        });
                                    }
                                });
                            });
                        if changed {
                            self.execute(Command::SetModifier {
                                object_id: id,
                                modifier: Modifier::Subdivision(edited),
                            });
                        }
                        continue;
                    }
                    if let Modifier::Solidify(solidify) = modifier {
                        let mut edited = solidify.clone();
                        let mut changed = false;
                        egui::CollapsingHeader::new(format!("{}  (#{})", edited.name, edited.id.0))
                            .id_salt((id, edited.id))
                            .default_open(true)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let label = ui.label("Thickness");
                                    let response = ui
                                        .add(
                                            egui::DragValue::new(&mut edited.thickness)
                                                .speed(0.01)
                                                .range(0.0001..=1000.0),
                                        )
                                        .labelled_by(label.id);
                                    changed |= named_number(
                                        response,
                                        "Solidify thickness",
                                        f64::from(edited.thickness),
                                    )
                                    .changed();
                                    let label = ui.label("Offset");
                                    let response = ui
                                        .add(
                                            egui::DragValue::new(&mut edited.offset)
                                                .speed(0.01)
                                                .range(-1.0..=1.0),
                                        )
                                        .labelled_by(label.id);
                                    changed |= named_number(
                                        response,
                                        "Solidify offset",
                                        f64::from(edited.offset),
                                    )
                                    .changed();
                                });
                                ui.small("Offset -1 keeps the source on the outer surface; +1 keeps it on the inner surface.");
                                changed |= modifier_checkbox(ui.checkbox(&mut edited.enabled, "Enabled"), &edited.name, "enabled", edited.enabled).changed();
                                changed |= modifier_checkbox(ui.checkbox(&mut edited.show_viewport, "Viewport"), &edited.name, "viewport", edited.show_viewport).changed();
                                changed |= modifier_checkbox(ui.checkbox(&mut edited.show_render, "Render"), &edited.name, "render", edited.show_render).changed();
                                ui.horizontal_wrapped(|ui| {
                                    if modifier_button(ui.button("Apply through"), &edited.name, "apply through").clicked() {
                                        changed = false;
                                        self.execute(Command::ApplyModifier {
                                            object_id: id,
                                            modifier_id: edited.id,
                                            target: ezee_core::EvaluationTarget::Viewport,
                                        });
                                    }
                                    if modifier_button(ui.button("Remove"), &edited.name, "remove").clicked() {
                                        changed = false;
                                        self.execute(Command::RemoveModifier {
                                            object_id: id,
                                            modifier_id: edited.id,
                                        });
                                    }
                                });
                            });
                        if changed {
                            self.execute(Command::SetModifier {
                                object_id: id,
                                modifier: Modifier::Solidify(edited),
                            });
                        }
                        continue;
                    }
                    if let Modifier::Array(array) = modifier {
                        let mut edited = array.clone();
                        let mut changed = false;
                        egui::CollapsingHeader::new(format!("{}  (#{})", edited.name, edited.id.0))
                            .id_salt((id, edited.id))
                            .default_open(true)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let label = ui.label("Count");
                                    let response = ui
                                        .add(egui::DragValue::new(&mut edited.count).range(1..=1000))
                                        .labelled_by(label.id);
                                    changed |= named_number(
                                        response,
                                        "Array copy count",
                                        f64::from(edited.count),
                                    )
                                    .changed();
                                });
                                ui.small("Each copy receives the constant local offset, then the repeated object transform.");
                                ui.horizontal(|ui| {
                                    ui.label("Linear offset");
                                    for value in &mut edited.offset {
                                        changed |= ui
                                            .add(egui::DragValue::new(value).speed(0.05))
                                            .changed();
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Object translation");
                                    for value in &mut edited.object_offset.translation {
                                        changed |= ui
                                            .add(egui::DragValue::new(value).speed(0.05))
                                            .changed();
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Object rotation");
                                    for value in &mut edited.object_offset.rotation_degrees {
                                        changed |= ui
                                            .add(egui::DragValue::new(value).speed(0.5))
                                            .changed();
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Object scale");
                                    for value in &mut edited.object_offset.scale {
                                        changed |= ui
                                            .add(egui::DragValue::new(value).speed(0.01).range(0.0001..=1000.0))
                                            .changed();
                                    }
                                });
                                changed |= modifier_checkbox(ui.checkbox(&mut edited.enabled, "Enabled"), &edited.name, "enabled", edited.enabled).changed();
                                changed |= modifier_checkbox(ui.checkbox(&mut edited.show_viewport, "Viewport"), &edited.name, "viewport", edited.show_viewport).changed();
                                changed |= modifier_checkbox(ui.checkbox(&mut edited.show_render, "Render"), &edited.name, "render", edited.show_render).changed();
                                ui.horizontal_wrapped(|ui| {
                                    if modifier_button(ui.button("Apply through"), &edited.name, "apply through").clicked() {
                                        changed = false;
                                        self.execute(Command::ApplyModifier {
                                            object_id: id,
                                            modifier_id: edited.id,
                                            target: ezee_core::EvaluationTarget::Viewport,
                                        });
                                    }
                                    if modifier_button(ui.button("Remove"), &edited.name, "remove").clicked() {
                                        changed = false;
                                        self.execute(Command::RemoveModifier {
                                            object_id: id,
                                            modifier_id: edited.id,
                                        });
                                    }
                                });
                            });
                        if changed {
                            self.execute(Command::SetModifier {
                                object_id: id,
                                modifier: Modifier::Array(edited),
                            });
                        }
                        continue;
                    }
                    if let Modifier::Mirror(mirror) = modifier {
                        let mut edited = mirror.clone();
                        let mut changed = false;
                        egui::CollapsingHeader::new(format!("{}  (#{})", edited.name, edited.id.0))
                            .id_salt((id, edited.id))
                            .default_open(true)
                            .show(ui, |ui| {
                                let axis_combo = egui::ComboBox::new(
                                    (id, edited.id, "mirror-axis"),
                                    "Mirror axis",
                                )
                                    .selected_text(format!("Axis: {:?}", edited.axis))
                                    .show_ui(ui, |ui| {
                                        for (axis, label) in [
                                            (MirrorAxis::X, "X"),
                                            (MirrorAxis::Y, "Y"),
                                            (MirrorAxis::Z, "Z"),
                                        ] {
                                            if focus_outline(ui.selectable_value(&mut edited.axis, axis, label)).changed() {
                                                changed = true;
                                            }
                                        }
                                    });
                                focus_outline(axis_combo.response);
                                changed |= modifier_checkbox(ui.checkbox(&mut edited.merge, "Merge on plane"), &edited.name, "merge on plane", edited.merge).changed();
                                changed |= modifier_checkbox(ui.checkbox(&mut edited.clipping, "Clipping"), &edited.name, "clipping", edited.clipping).changed();
                                changed |= modifier_checkbox(ui.checkbox(&mut edited.bisect, "Bisect positive half"), &edited.name, "bisect positive half", edited.bisect).changed();
                                ui.horizontal(|ui| {
                                    ui.label("Merge distance");
                                    changed |= ui
                                        .add(egui::DragValue::new(&mut edited.merge_distance)
                                            .speed(0.0001)
                                            .range(0.0..=1000.0))
                                        .changed();
                                });
                                ui.small("Mirror is object-local. Bisect keeps the positive side before reflection; clipping requires that source side.");
                                changed |= modifier_checkbox(ui.checkbox(&mut edited.enabled, "Enabled"), &edited.name, "enabled", edited.enabled).changed();
                                changed |= modifier_checkbox(ui.checkbox(&mut edited.show_viewport, "Viewport"), &edited.name, "viewport", edited.show_viewport).changed();
                                changed |= modifier_checkbox(ui.checkbox(&mut edited.show_render, "Render"), &edited.name, "render", edited.show_render).changed();
                                ui.horizontal_wrapped(|ui| {
                                    if modifier_button(ui.button("Apply through"), &edited.name, "apply through").clicked() {
                                        changed = false;
                                        self.execute(Command::ApplyModifier {
                                            object_id: id,
                                            modifier_id: edited.id,
                                            target: ezee_core::EvaluationTarget::Viewport,
                                        });
                                    }
                                    if modifier_button(ui.button("Remove"), &edited.name, "remove").clicked() {
                                        changed = false;
                                        self.execute(Command::RemoveModifier {
                                            object_id: id,
                                            modifier_id: edited.id,
                                        });
                                    }
                                });
                            });
                        if changed {
                            self.execute(Command::SetModifier {
                                object_id: id,
                                modifier: Modifier::Mirror(edited),
                            });
                        }
                        continue;
                    }
                    let Modifier::Bevel(bevel) = modifier else {
                        continue;
                    };
                    let mut edited = self.modifier_drafts.get(&(id,bevel.id)).cloned().unwrap_or_else(||bevel.clone());
                    let selected_edges = if self.scene.selection().active_object == Some(id) {
                        self.scene.selection().edges.clone()
                    } else {
                        Vec::new()
                    };
                    let selected_vertices = if self.scene.selection().active_object == Some(id) {
                        self.scene.selection().vertices.clone()
                    } else {
                        Vec::new()
                    };
                    let mut command = None;
                    egui::CollapsingHeader::new(format!("{}  (#{})", edited.name, edited.id.0))
                        .id_salt((id, edited.id))
                        .default_open(true)
                        .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Width");
                            ui.add(egui::DragValue::new(&mut edited.width).speed(0.01).range(0.0001..=1000.0));
                        });
                        bevel_boundary_controls(ui, &mut edited.boundary_mode);
                        let legacy_vertex = !edited.vertex_mask.is_empty()
                            && edited.boundary_mode == BevelBoundaryMode::ClosedOnly;
                        if !legacy_vertex {
                            bevel_profile::controls(ui, &mut edited.segments, &mut edited.profile, &mut edited.profile_curve);
                        } else {
                            edited.segments = 1;
                            edited.profile = 0.5;
                            edited.profile_curve = None;
                            ui.small("Vertex chamfer uses one segment and profile 0.5.");
                        }
                        let mask_label = if !edited.edge_mask.is_empty() {
                            format!("Edge mask: {} edge(s)", edited.edge_mask.len())
                        } else if !edited.vertex_mask.is_empty() {
                            format!("Vertex mask: {} vertex/vertices", edited.vertex_mask.len())
                        } else {
                            "Mask: all input edges".to_owned()
                        };
                        ui.label(mask_label);
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(!selected_edges.is_empty(), egui::Button::new("Use selected edges"))
                                .on_hover_text("Store the current source-edge selection as this modifier's mask")
                                .clicked()
                            {
                                edited.edge_mask = selected_edges.clone();
                                edited.vertex_mask.clear();
                            }
                            if ui
                                .add_enabled(!selected_vertices.is_empty(), egui::Button::new("Use selected vertices"))
                                .on_hover_text("Store the current source-vertex selection as this modifier's mask")
                                .clicked()
                            {
                                edited.vertex_mask = selected_vertices.clone();
                                edited.edge_mask.clear();
                                if edited.boundary_mode == BevelBoundaryMode::ClosedOnly {
                                    edited.segments = 1;
                                    edited.profile = 0.5;
                                    edited.profile_curve = None;
                                }
                            }
                            if ui
                                .add_enabled(!edited.edge_mask.is_empty() || !edited.vertex_mask.is_empty(), egui::Button::new("Clear mask"))
                                .clicked()
                            {
                                edited.edge_mask.clear();
                                edited.vertex_mask.clear();
                            }
                        });
                        if edited.boundary_mode == BevelBoundaryMode::BoundaryVertices {
                            edited.miter = MiterMode::Auto;
                            modifier_checkbox(
                                ui.checkbox(&mut edited.clamp_overlap, "Clamp overlap"),
                                &edited.name,
                                "clamp overlap",
                                edited.clamp_overlap,
                            );
                            ui.small("Boundary corners require a vertex mask. Rounded and custom profiles are supported.");
                        } else if !legacy_vertex {
                            bevel_option_controls(ui, &mut edited.miter, &mut edited.clamp_overlap);
                        } else {
                            edited.miter = MiterMode::Auto;
                            edited.clamp_overlap = false;
                            edited.profile_curve = None;
                            ui.small("Miter and overlap clamp apply to edge masks; vertex masks use the legacy chamfer.");
                        }
                        if edited.boundary_mode == BevelBoundaryMode::OpenInteriorEdges {
                            ui.small("Open interior edges require an edge mask; boundary edges are not selected by this mode.");
                        }
                        ui.small("Masks use source IDs at this stack position. Update validates the boundary mode and matching mask together.");
                        ui.horizontal_wrapped(|ui| {
                            modifier_checkbox(
                                ui.checkbox(&mut edited.enabled, "Enabled"),
                                &edited.name,
                                "enabled",
                                edited.enabled,
                            );
                            modifier_checkbox(
                                ui.checkbox(&mut edited.show_viewport, "Viewport"),
                                &edited.name,
                                "viewport",
                                edited.show_viewport,
                            );
                            modifier_checkbox(
                                ui.checkbox(&mut edited.show_render, "Render"),
                                &edited.name,
                                "render",
                                edited.show_render,
                            );
                        });
                        if modifier_button(ui.add_enabled(edited != *bevel,egui::Button::new("Update settings")), &edited.name, "update settings").clicked() {
                            command = Some(Command::SetModifier {
                                object_id:id,modifier:Modifier::Bevel(edited.clone()),
                            });
                        }
                        if modifier_button(ui.add_enabled(edited != *bevel, egui::Button::new("Reset settings")), &edited.name, "reset settings").clicked() {
                            edited = bevel.clone();
                        }
                        ui.horizontal_wrapped(|ui| {
                            if modifier_button(ui.add_enabled(index > 0, egui::Button::new("Move up")), &edited.name, "move up").clicked() {
                                command = Some(Command::MoveModifier {object_id:id,modifier_id:edited.id,index:index-1});
                            }
                            if modifier_button(ui.add_enabled(index + 1 < modifier_items.len(), egui::Button::new("Move down")), &edited.name, "move down").clicked() {
                                command = Some(Command::MoveModifier {object_id:id,modifier_id:edited.id,index:index+1});
                            }
                            if modifier_button(ui.button("Apply through").on_hover_text("Collapse the stack through this modifier using viewport settings"), &edited.name, "apply through").clicked() {
                                command = Some(Command::ApplyModifier {object_id:id,modifier_id:edited.id,target:ezee_core::EvaluationTarget::Viewport});
                            }
                            if modifier_button(ui.button("Remove"), &edited.name, "remove").clicked() {
                                command = Some(Command::RemoveModifier {object_id:id,modifier_id:edited.id});
                            }
                        });
                    });
                    if self.options.smoke_modifier_masks {
                        ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
                    }
                    if edited != *bevel {
                        self.modifier_drafts.insert((id,bevel.id),edited);
                    } else {
                        self.modifier_drafts.remove(&(id, bevel.id));
                    }
                    if let Some(command) = command {
                        self.execute(command);
                    }
                }
                ui.separator();
                self.material_panel(ui, id);
                self.uv_transform_panel(ui, id);
                if self.options.smoke_materials {
                    ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
                }
                });
            });
        self.workspace_layout.properties_width = panel.response.rect.width().clamp(150.0, 900.0);
    }

    fn render_preview_window(&mut self, ctx: &egui::Context) {
        let Some(preview) = self.render_preview.as_ref() else {
            return;
        };
        let mut open = self.render_preview_open;
        egui::Window::new("Render preview")
            .open(&mut open)
            .resizable(true)
            .default_size([680.0, 560.0])
            .show(ctx, |ui| {
                ui.label(format!(
                    "{} × {}  ·  {}",
                    preview.width, preview.height, preview.digest
                ));
                let available = ui.available_size();
                let aspect = preview.width as f32 / preview.height.max(1) as f32;
                let mut size = egui::vec2(available.x.max(1.0), available.x.max(1.0) / aspect);
                if size.y > available.y.max(1.0) {
                    size = egui::vec2(available.y.max(1.0) * aspect, available.y.max(1.0));
                }
                ui.centered_and_justified(|ui| {
                    ui.image((preview.texture.id(), size));
                });
            });
        self.render_preview_open = open;
    }

    fn viewport(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let size = ui.available_size().max(egui::vec2(1.0, 1.0));
                let (response, painter) = ui.allocate_painter(size, egui::Sense::click_and_drag());
                let mut context_action = None;
                let profile = &self.profiles[self.profile];
                if self.loop_placement.is_none() && self.operation != Some(OperationKind::Knife) {
                    response.context_menu(|ui| {
                        ui.set_min_width(280.0);
                        ui.label(RichText::new("EZEE actions").strong());
                        ui.separator();
                        egui::ScrollArea::vertical()
                            .max_height(420.0)
                            .show(ui, |ui| {
                                for entry in keymap::action_catalog().iter().copied() {
                                    let shortcut = profile.shortcut_text(entry.action);
                                    let label = if shortcut.is_empty() {
                                        entry.label.to_string()
                                    } else {
                                        format!("{}    {}", entry.label, shortcut)
                                    };
                                    if ui.button(label).on_hover_text(entry.description).clicked() {
                                        context_action = Some(entry.action);
                                        ui.close_menu();
                                    }
                                }
                            });
                    });
                }
                if let Some(action) = context_action {
                    self.action(action);
                }
                let axis_widget_rect = egui::Rect::from_min_size(
                    response.rect.right_top() - egui::vec2(178.0, 152.0) + egui::vec2(-12.0, 12.0),
                    egui::vec2(178.0, 152.0),
                );
                let axis_widget_action = ui.allocate_new_ui(egui::UiBuilder::new().max_rect(axis_widget_rect), |ui| self.camera.axis_widget(ui)).inner;
                if let Some(action) = axis_widget_action {
                    match action {
                        viewport::axis_widget::AxisWidgetAction::View(view) => {
                            self.set_named_view(view, "Axis widget view");
                        }
                        viewport::axis_widget::AxisWidgetAction::User => self.set_user_view(),
                    }
                }
                self.sync_transform_mode();
                self.refresh_component_preview();
                self.refresh_modeling_preview();
                let navigation = self.profiles[self.profile].resolved_mouse_navigation();
                let loop_input_active = self.loop_placement.is_some();
                // The smoke fixture already exercised the production pointer
                // dispatcher in a focused egui context. Keep its final chosen
                // candidate visible through native startup focus/size changes.
                if !self.options.smoke_loop_hover {
                    self.update_loop_placement(&response);
                }
                let knife_input_active = self.operation == Some(OperationKind::Knife);
                self.update_knife_placement(&response);
                let modeling_preview_active =
                    self.modeling_preview.scene.is_some() || self.modeling_preview.error.is_some();
                let editing_blocked = modeling_preview_active
                    || loop_input_active
                    || knife_input_active
                    || self.keyframe_editor.dirty()
                    || self.property_animation.dirty();
                let editing_blocked = editing_blocked || self.simple_deform_drafts.dirty() || self.boolean_add.dirty();
                let editing_blocked = editing_blocked || self.uv_editor.dirty();
                let editing_blocked = editing_blocked || self.light_presets.dirty();
                let editing_blocked = editing_blocked
                    || (self.shape_editor.active().is_some() && self.shape_editor.cage.is_none());
                let transform_preview = self.transform_preview();
                let displayed = if self.mode == SelectionMode::Object {
                    transform_preview.clone()
                } else {
                    Some(self.components.transform.clone())
                };
                let pending_preview = if self.mode == SelectionMode::Object {
                    self.draft_dirty.then(|| self.draft.clone())
                } else {
                    self.components
                        .dirty()
                        .then(|| self.components.transform.clone())
                };
                let handles = if editing_blocked {
                    Vec::new()
                } else if self.mode == SelectionMode::Object {
                    interaction::handles(
                        &self.scene,
                        &self.camera,
                        response.rect,
                        self.mode,
                        self.tool,
                        transform_preview.as_ref(),
                    )
                } else {
                    self.components.handles(
                        self.shape_editor.cage.as_ref().unwrap_or(&self.scene),
                        &self.camera,
                        response.rect,
                        self.mode,
                        self.tool,
                    )
                };
                let handles = interaction::with_planar_handles(handles, self.tool);
                match interaction::transform_drag(
                    &response,
                    &self.scene,
                    self.tool,
                    self.mode,
                    &handles,
                    TransformPreview {
                        displayed: displayed.as_ref(),
                        pending: pending_preview.as_ref(),
                        snap: self.snap,
                        vertex_snap: Some(vertex_snap::VertexSnapInput {
                            camera: &self.camera,
                            target_scene: &self.scene,
                        }),
                    },
                    &mut self.drag,
                ) {
                    DragUpdate::None => {}
                    DragUpdate::Preview(value) => {
                        if self.mode == SelectionMode::Object {
                            self.draft = value;
                            self.draft_dirty = true;
                        } else {
                            self.components.transform = value;
                        }
                    }
                    DragUpdate::Commit(object_id, transform) => {
                        if self.mode != SelectionMode::Object {
                            self.components.transform = transform;
                            self.commit_components();
                        } else {
                            self.draft = transform.clone();
                            self.draft_dirty = true;
                            self.commit_transform(object_id, transform);
                        }
                    }
                    DragUpdate::Cancel(preview) => {
                        if self.mode != SelectionMode::Object {
                            self.components.transform = preview.unwrap_or_default();
                        } else {
                            self.draft_dirty = preview.is_some();
                            self.draft = preview.unwrap_or_else(|| {
                                self.scene
                                    .selection()
                                    .active_object
                                    .and_then(|id| self.scene.object(id).ok())
                                    .and_then(|object| {
                                        if self.auto_key {
                                            object.transform_at(self.scene.current_frame).ok()
                                        } else {
                                            Some(object.transform.clone())
                                        }
                                    })
                                    .unwrap_or_default()
                            });
                        }
                    }
                }
                if self.drag.is_none() {
                    if !self.box_selection.is_dragging() {
                        interaction::navigate_with_config(&response, &mut self.camera, &navigation);
                    }
                    self.refresh_boolean_transform_preview();
                    let selection_transform_preview = if self.boolean_transform_preview.active() {
                        None
                    } else {
                        transform_preview.as_ref()
                    };
                    let source = self
                        .components
                        .preview
                        .as_ref()
                        .or(self.shape_editor.cage.as_ref())
                        .or(self.boolean_transform_preview.scene())
                        .unwrap_or(&self.scene);
                    let selection_update = if editing_blocked
                        || self.has_nonmodeling_drafts()
                        || !matches!(
                            self.tool,
                            Action::Select
                                | Action::BoxSelect
                                | Action::LassoSelect
                                | Action::CircleSelect
                                | Action::PaintSelect
                        ) {
                        self.box_selection.cancel();
                        SelectionUpdate::None
                    } else if self.tool == Action::LassoSelect {
                        interaction::selection_lasso(
                            &response,
                            source,
                            &self.camera,
                            self.mode,
                            &handles,
                            selection_transform_preview,
                            &mut self.box_selection,
                        )
                    } else if self.tool == Action::CircleSelect {
                        interaction::selection_circle(
                            &response,
                            source,
                            &self.camera,
                            self.mode,
                            &handles,
                            selection_transform_preview,
                            &mut self.box_selection,
                        )
                    } else if self.tool == Action::PaintSelect {
                        interaction::selection_paint(
                            &response,
                            source,
                            &self.camera,
                            self.mode,
                            &handles,
                            selection_transform_preview,
                            &mut self.box_selection,
                        )
                    } else {
                        interaction::selection_box(
                            &response,
                            source,
                            &self.camera,
                            self.mode,
                            &handles,
                            selection_transform_preview,
                            &mut self.box_selection,
                        )
                    };
                    self.selection_rect = None;
                    self.selection_path.clear();
                    self.selection_circle = None;
                    self.selection_paint = None;
                    let command = match selection_update {
                        SelectionUpdate::Preview(area) => {
                            self.selection_rect = Some(area);
                            None
                        }
                        SelectionUpdate::PreviewLasso(points) => {
                            self.selection_path = points;
                            None
                        }
                        SelectionUpdate::PreviewCircle { center, radius } => {
                            self.selection_circle = Some((center, radius));
                            None
                        }
                        SelectionUpdate::PreviewPaint { points, radius } => {
                            self.selection_paint = Some((points, radius));
                            None
                        }
                        SelectionUpdate::InvalidLasso(message) => {
                            self.status = message.into();
                            None
                        }
                        SelectionUpdate::Commit(command) => command,
                        SelectionUpdate::Cancel => None,
                        SelectionUpdate::None if !editing_blocked => interaction::select(
                            &response,
                            source,
                            &self.camera,
                            self.mode,
                            &handles,
                            selection_transform_preview,
                        ),
                        _ => None,
                    };
                    if let Some(command) = command {
                        self.execute(command);
                    }
                }
                let transform_preview = self.transform_preview();
                self.refresh_boolean_transform_preview();
                self.refresh_component_preview();
                self.light_presets.refresh(&self.scene, &self.render_draft);
                let displayed_scene = self
                    .modeling_preview
                    .scene
                    .as_ref()
                    .or(self.components.preview.as_ref())
                    .or(self.shape_editor.cage.as_ref())
                    .or(self.light_presets.preview.as_ref())
                    .or(self.keyframe_editor.preview_scene(&self.scene))
                    .or(self.boolean_transform_preview.scene())
                    .unwrap_or(&self.scene);
                let pending_scene_transform = self.boolean_transform_preview.active();
                let preview = if pending_scene_transform {
                    None
                } else {
                    self.scene.selection().active_object.zip(transform_preview.as_ref())
                };
                if !response.hovered() {
                    self.viewport.clear_preselection();
                } else if editing_blocked {
                    self.viewport.reject_preselection(
                        displayed_scene,
                        &self.camera,
                        PreselectionRejectReason::EditingBlocked,
                    );
                } else if let Some(pointer) = response.hover_pos() {
                    let picked = match self.mode {
                        SelectionMode::Object => self
                            .camera
                            .pick(displayed_scene, response.rect, pointer, preview)
                            .map(|(object, _)| PreselectionTarget {
                                object,
                                element: PreselectionElement::Object,
                            }),
                        SelectionMode::Vertex => self
                            .camera
                            .pick_vertex(displayed_scene, response.rect, pointer, preview)
                            .map(|(object, vertex)| PreselectionTarget {
                                object,
                                element: PreselectionElement::Vertex(vertex),
                            }),
                        SelectionMode::Edge => self
                            .camera
                            .pick_edge(displayed_scene, response.rect, pointer, preview)
                            .map(|(object, edge)| PreselectionTarget {
                                object,
                                element: PreselectionElement::Edge(edge),
                            }),
                        SelectionMode::Face => self
                            .camera
                            .pick_face(displayed_scene, response.rect, pointer, preview)
                            .map(|(object, face)| PreselectionTarget {
                                object,
                                element: PreselectionElement::Face(face),
                            }),
                    };
                    if let Some(target) = picked {
                        if self.mode != SelectionMode::Object
                            && self.scene.selection().active_object != Some(target.object)
                        {
                            self.viewport.reject_preselection(
                                displayed_scene,
                                &self.camera,
                                PreselectionRejectReason::InactiveObject,
                            );
                        } else {
                            self.viewport
                                .set_preselection(displayed_scene, &self.camera, target);
                        }
                    } else {
                        self.viewport.reject_preselection(
                            displayed_scene,
                            &self.camera,
                            PreselectionRejectReason::NoHit,
                        );
                    }
                }
                let ppp = ctx.pixels_per_point();
                let resolution = [(size.x * ppp) as u32, (size.y * ppp) as u32];
                let rendered = self.viewport.render_with_pending_transform(
                    displayed_scene,
                    &self.camera,
                    resolution,
                    preview,
                    self.mode != SelectionMode::Object,
                    pending_scene_transform,
                );
                if let Some(probe) = &mut self.native_performance {
                    probe.viewport_rendered(&rendered, resolution);
                }
                if let Err(e) = rendered {
                    self.status = e.to_string();
                }
                let rendered_status = self
                    .viewport
                    .rendered_preview_status(
                        &self.camera,
                        preview.is_some() || pending_scene_transform,
                        self.mode != SelectionMode::Object,
                    )
                    .map(str::to_owned);
                let rendered_needs_repaint = self.viewport.rendered_preview_needs_repaint();
                painter.image(
                    self.viewport.texture,
                    response.rect,
                    egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
                if let Some(feedback) = self.drag.as_ref().and_then(|drag| drag.surface_snap_feedback()) {
                    feedback.paint(&painter);
                    painter.text(response.rect.left_bottom() + egui::vec2(12.0, -38.0),
                        egui::Align2::LEFT_BOTTOM, feedback.status(), egui::FontId::proportional(12.0),
                        Color32::from_rgb(105, 220, 255));
                } else if let Some(feedback) = self.drag.as_ref().and_then(|drag| drag.grid_snap_feedback()) {
                    feedback.paint(&painter);
                    painter.text(response.rect.left_bottom() + egui::vec2(12.0, -38.0),
                        egui::Align2::LEFT_BOTTOM, feedback.status(), egui::FontId::proportional(12.0),
                        Color32::from_rgb(105, 219, 192));
                } else if let Some(feedback) = self.drag.as_ref().and_then(|drag| drag.edge_snap_feedback()) {
                    feedback.paint(&painter);
                    painter.text(response.rect.left_bottom() + egui::vec2(12.0, -38.0),
                        egui::Align2::LEFT_BOTTOM, feedback.status(), egui::FontId::proportional(12.0),
                        Color32::from_rgb(255, 170, 105));
                } else if let Some(feedback) = self.drag.as_ref().and_then(|drag| drag.vertex_snap_feedback()) {
                    feedback.paint(&painter);
                    let message = feedback.status();
                    painter.text(response.rect.left_bottom() + egui::vec2(12.0, -38.0),
                        egui::Align2::LEFT_BOTTOM, message, egui::FontId::proportional(12.0),
                        Color32::from_rgb(255, 211, 85));
                }
                let rendered_status = self.boolean_transform_preview.error()
                    .map(str::to_owned).or(rendered_status);
                if let Some(message) = rendered_status {
                    self.status = message.clone();
                    painter.text(
                        response.rect.min + egui::vec2(18.0, 18.0),
                        egui::Align2::LEFT_TOP,
                        message,
                        egui::FontId::monospace(12.0),
                        ACCENT,
                    );
                    if rendered_needs_repaint {
                        ctx.request_repaint_after(std::time::Duration::from_millis(40));
                    }
                }
                if let Some(message) = self.viewport.normal_diagnostics_status() {
                    painter.text(
                        response.rect.left_bottom() + egui::vec2(18.0, -18.0),
                        egui::Align2::LEFT_BOTTOM,
                        message,
                        egui::FontId::monospace(12.0),
                        ACCENT,
                    );
                }
                if let Some(message) = self
                    .viewport
                    .preselection_status(displayed_scene, &self.camera)
                {
                    painter.text(
                        response.rect.min + egui::vec2(18.0, 38.0),
                        egui::Align2::LEFT_TOP,
                        message,
                        egui::FontId::monospace(12.0),
                        Color32::from_rgb(120, 220, 255),
                    );
                }
                if let Some(placement) = &self.loop_placement {
                    if let Some(segment) =
                        placement.segment(&self.scene, &self.camera, response.rect)
                    {
                        painter.line_segment(
                            segment,
                            Stroke::new(3.0, Color32::from_rgb(250, 205, 95)),
                        );
                    }
                    painter.text(
                        response.rect.min + egui::vec2(18.0, 76.0),
                        egui::Align2::LEFT_TOP,
                        placement.hint(),
                        egui::FontId::monospace(12.0),
                        Color32::from_rgb(250, 205, 95),
                    );
                }
                if self.operation == Some(OperationKind::Knife) {
                    if let Some(segment) = self.knife_placement.as_ref()
                        .and_then(|placement| placement.segment(&self.camera, response.rect)) {
                        painter.line_segment(segment, Stroke::new(2.5, Color32::from_rgb(250, 205, 95)));
                    }
                    painter.text(response.rect.min + egui::vec2(18.0, 76.0),
                        egui::Align2::LEFT_TOP,
                        "Knife: click source boundaries across each face · Enter applies · right-click ends path · Escape cancels",
                        egui::FontId::monospace(11.0), Color32::from_rgb(250, 205, 95));
                }
                if let Some(area) = self.selection_rect {
                    let area = area.intersect(response.rect);
                    painter.rect_filled(area, 0.0, ACCENT.gamma_multiply(0.12));
                    painter.rect_stroke(
                        area,
                        0.0,
                        Stroke::new(1.0, ACCENT),
                        egui::StrokeKind::Inside,
                    );
                    painter.text(
                        area.min + egui::vec2(4.0, 4.0),
                        egui::Align2::LEFT_TOP,
                        match (
                            self.box_selection.crossing && self.mode != SelectionMode::Object,
                            self.box_selection.through,
                        ) {
                            (true, true) => "Crossing · through",
                            (true, false) => "Crossing · visible only",
                            (false, true) => "Window · through",
                            (false, false) => "Window · visible only",
                        },
                        egui::FontId::monospace(11.0),
                        ACCENT,
                    );
                }
                if self.selection_path.len() >= 2 {
                    painter.add(egui::Shape::closed_line(
                        self.selection_path.clone(),
                        Stroke::new(1.5, ACCENT),
                    ));
                    painter.text(
                        self.selection_path[0] + egui::vec2(4.0, -4.0),
                        egui::Align2::LEFT_BOTTOM,
                        if self.box_selection.through {
                            "Lasso · through"
                        } else {
                            "Lasso · visible only"
                        },
                        egui::FontId::monospace(11.0),
                        ACCENT,
                    );
                }
                if let Some((center, radius)) = self.selection_circle {
                    painter.circle_stroke(center, radius, Stroke::new(1.5, ACCENT));
                    painter.text(
                        center + egui::vec2(radius + 5.0, -radius - 5.0),
                        egui::Align2::LEFT_TOP,
                        if self.box_selection.through {
                            "Circle · through"
                        } else {
                            "Circle · visible only"
                        },
                        egui::FontId::monospace(11.0),
                        ACCENT,
                    );
                }
                if let Some((points, radius)) = &self.selection_paint {
                    for center in points {
                        painter.circle_stroke(
                            *center,
                            *radius,
                            Stroke::new(1.0, ACCENT.gamma_multiply(0.55)),
                        );
                    }
                    if points.len() >= 2 {
                        painter.add(egui::Shape::line(points.clone(), Stroke::new(1.5, ACCENT)));
                    }
                    if let Some(center) = points.first() {
                        painter.text(
                            *center + egui::vec2(4.0, -radius - 5.0),
                            egui::Align2::LEFT_BOTTOM,
                            if self.box_selection.through {
                                "Paint · through"
                            } else {
                                "Paint · visible only"
                            },
                            egui::FontId::monospace(11.0),
                            ACCENT,
                        );
                    }
                }
                if self.mode == SelectionMode::Vertex && !editing_blocked {
                    for (object, vertex, pos, _) in
                        self.camera
                            .visible_vertices(displayed_scene, response.rect, preview)
                    {
                        if self
                            .shape_editor
                            .active()
                            .is_some_and(|(target, _)| target != object)
                        {
                            continue;
                        }
                        let selected = self.scene.selection().active_object == Some(object)
                            && self.scene.selection().vertices.contains(&vertex);
                        let active =
                            selected && self.viewport.active_vertex_for(object) == Some(vertex);
                        painter.circle_filled(
                            pos,
                            if active {
                                6.5
                            } else if selected {
                                5.0
                            } else {
                                3.5
                            },
                            if active {
                                Color32::from_rgb(255, 205, 55)
                            } else if selected {
                                ACCENT
                            } else {
                                Color32::from_gray(215)
                            },
                        );
                    }
                }
                let handles = if editing_blocked {
                    Vec::new()
                } else if self.mode == SelectionMode::Object {
                    interaction::handles(
                        &self.scene,
                        &self.camera,
                        response.rect,
                        self.mode,
                        self.tool,
                        transform_preview.as_ref(),
                    )
                } else {
                    self.components.handles(
                        self.shape_editor.cage.as_ref().unwrap_or(&self.scene),
                        &self.camera,
                        response.rect,
                        self.mode,
                        self.tool,
                    )
                };
                let handles = interaction::with_planar_handles(handles, self.tool);
                interaction::paint_handles(&painter, &handles, response.hover_pos());
                painter.text(
                    response.rect.min + egui::vec2(18.0, 16.0),
                    egui::Align2::LEFT_TOP,
                    format!(
                        "{}  /  {}  /  {:?}",
                        if self.camera.orthographic {
                            "ORTHOGRAPHIC"
                        } else {
                            "PERSPECTIVE"
                        },
                        match self.mode {
                            SelectionMode::Object => "OBJECT",
                            SelectionMode::Vertex => "VERTEX",
                            SelectionMode::Edge => "EDGE",
                            SelectionMode::Face => "FACE",
                        },
                        self.tool
                    ),
                    egui::FontId::monospace(12.0),
                    Color32::from_gray(195),
                );
                if !self.viewport.shadows_supported {
                    painter.text(
                        response.rect.right_top() + egui::vec2(-18.0, 16.0),
                        egui::Align2::RIGHT_TOP,
                        "Preview shadows unavailable on this GPU",
                        egui::FontId::monospace(12.0),
                        Color32::from_gray(195),
                    );
                } else if let Some(reason) = self.viewport.shadow_fallback_reason() {
                    painter.text(
                        response.rect.right_top() + egui::vec2(-18.0, 16.0),
                        egui::Align2::RIGHT_TOP,
                        reason,
                        egui::FontId::monospace(12.0),
                        Color32::from_rgb(235, 190, 105),
                    );
                }
                if self.shape_editor.active().is_some() {
                    painter.text(
                        response.rect.min + egui::vec2(18., 56.),
                        egui::Align2::LEFT_TOP,
                        "SHAPE TARGET EDIT / isolated cage / weights and modifiers preserved",
                        egui::FontId::monospace(12.),
                        ACCENT,
                    );
                }
                if self.mode != SelectionMode::Object
                    && self
                        .scene
                        .objects()
                        .values()
                        .any(|o| !o.modifiers.is_empty())
                {
                    painter.text(
                        response.rect.min + egui::vec2(18., 36.),
                        egui::Align2::LEFT_TOP,
                        "Source mesh cage / Object mode shows modifiers",
                        egui::FontId::monospace(12.),
                        ACCENT,
                    );
                }
                if self.draft_dirty || self.components.dirty() {
                    painter.text(
                        response.rect.min + egui::vec2(18.0, 36.0),
                        egui::Align2::LEFT_TOP,
                        "Transform preview — Apply or Reset",
                        egui::FontId::monospace(12.0),
                        ACCENT,
                    );
                }
                if modeling_preview_active {
                    painter.text(
                        response.rect.min + egui::vec2(18.0, 56.0),
                        egui::Align2::LEFT_TOP,
                        if self.modeling_preview.error.is_some() {
                            "Invalid modeling preview / showing committed geometry"
                        } else {
                            "Modeling preview / Apply commits / Escape cancels"
                        },
                        egui::FontId::monospace(12.0),
                        ACCENT,
                    );
                }
            });
    }

    fn screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = &self.options.smoke else {
            return;
        };
        if self.options.smoke_native_render_jobs && !self.native_render.smoke_ready() {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
            return;
        }
        if self.options.smoke_agent_bridge && !self.agent_smoke_ready {
            if self.agent_smoke_started.elapsed() > std::time::Duration::from_secs(60) {
                eprintln!("Live agent smoke timed out waiting for project.save");
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
            return;
        }
        self.frames += 1;
        for event in ctx.input(|i| i.events.clone()) {
            if let egui::Event::Screenshot { image, .. } = event {
                let bytes: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                let result = (|| -> Result<(), Box<dyn std::error::Error>> {
                    if let Some(parent) = path.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    if let Some(baseline) = &self.help_smoke_baseline {
                        let current = serde_json::json!({
                            "summary": self.scene.summary()?,
                            "history": self.scene.command_log_file()?,
                        });
                        if baseline != &current || !self.help_open {
                            return Err(
                                "help smoke changed committed document state or closed the guide"
                                    .into(),
                            );
                        }
                        let profile = &self.profiles[self.profile];
                        std::fs::write(
                            path.with_extension("help.json"),
                            serde_json::to_vec_pretty(&serde_json::json!({
                                "fixture": "getting-started-guide",
                                "profile": profile.name,
                                "project_id": self.scene.project_id,
                                "revision": self.scene.revision,
                                "digest": self.scene.digest()?,
                                "guide_open": self.help_open,
                                "action_rows": help_action_rows(profile),
                                "navigation": help_navigation(profile),
                                "reads_preserved_revision_and_history": true,
                                "native_os_input": false,
                            }))?,
                        )?;
                    }
                    image::save_buffer(
                        path,
                        &bytes,
                        image.size[0] as u32,
                        image.size[1] as u32,
                        image::ColorType::Rgba8,
                    )?;
                    self.scene.save(path.with_extension("ezee"))?;
                    std::fs::write(
                        path.with_extension("json"),
                        serde_json::to_vec_pretty(&self.scene.summary()?)?,
                    )?;
                    Ok(())
                })();
                match result {
                    Ok(()) => {
                        self.options.screenshot_ok.store(true, Ordering::SeqCst);
                        eprintln!("Smoke capture saved: {}", path.display());
                    }
                    Err(e) => eprintln!("Smoke capture failed: {e}"),
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if self.frames >= 6 && !self.screenshot_requested {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            self.screenshot_requested = true;
        }
        if self.frames > 150 {
            eprintln!("Smoke capture timed out");
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(30));
    }
}

impl App for EzeeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut Frame) {
        self.keyframe_editor.guard_timeline_input(ctx, &self.scene);
        if self.options.smoke_native_render_jobs && !self.native_render.smoke_ready() {
            if let Err(error) = self.native_render_smoke_tick(ctx) {
                eprintln!("Native render smoke failed: {error}");
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
        }
        if !self.native_render.smoke_running() {
            self.poll_native_render(ctx);
        }
        if let Some(mut probe) = self.native_performance.take() {
            if let Err(error) = probe.begin_frame(self, ctx) {
                eprintln!("Native performance probe failed: {error}");
                self.document_guard.close_allowed = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            self.native_performance = Some(probe);
        }
        self.poll_agent_bridge(ctx);
        self.autosave_tick();
        if self.options.smoke.is_none()
            && ctx.input(|i| i.viewport().close_requested())
            && !self.document_guard.close_allowed
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.request_action(session::PendingAction::Close);
        }
        let help_was_open = self.help_open;
        if help_was_open && !self.first_launch && ctx.input(|input| input.key_pressed(Key::Escape))
        {
            self.help_open = false;
        }
        if help_was_open
            && !self.first_launch
            && !ctx.wants_keyboard_input()
            && ctx.input(|input| input.key_pressed(Key::F3))
        {
            self.help_open = false;
            self.palette = true;
            self.palette_query.clear();
            self.palette_selected = 0;
            self.palette_focus_search = true;
        }
        if !self.first_launch
            && !help_was_open
            && !self.palette
            && editor_shortcuts_available(
                ctx,
                &self.import_panel,
                &self.export_panel,
                &self.diagnostics,
                &self.primitives,
                workspace_owns_keyboard_focus(
                    ctx,
                    self.workspace_window_open,
                    self.workspace_focused_control,
                ),
            )
            && self.document_guard.pending.is_none()
        {
            if let Some(action) = ctx.input(|i| {
                self.profiles[self.profile].action(i, self.mode != SelectionMode::Object)
            }) {
                self.action(action);
            }
            if ctx.input(|i| i.key_pressed(Key::F3)) {
                self.palette = true;
                self.palette_query.clear();
                self.palette_selected = 0;
                self.palette_focus_search = true;
            }
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                if self.operation.is_some() {
                    self.cancel_operation();
                } else if self.drag.is_none() && !self.box_selection.is_dragging() {
                    if self.shape_editor.active().is_some() {
                        self.finish_shape_edit();
                    } else {
                        self.sync_draft();
                    }
                }
                self.palette = false;
            }
        }
        self.toolbar(ctx);
        self.history_panel.show(ctx, &self.scene);
        self.tool_hints.show(ctx);
        if !self.first_launch {
            self.recovery_dialog(ctx);
        }
        self.first_launch_dialog(ctx);
        if !self.first_launch {
            self.getting_started(ctx);
        }
        let ready_to_import = !self.has_pending_drafts()
            && self.document_guard.pending.is_none()
            && self.drag.is_none();
        if let Some(path) = self.import_panel.show(ctx, ready_to_import) {
            self.import_model(path);
        }
        self.keymap_editor(ctx);
        self.autosave_panel(ctx);
        self.workspace_editor(ctx);
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                if self.options.safe_mode {
                    ui.strong("Safe mode").on_hover_text(
                        "Using factory settings; preference changes last only this session.",
                    );
                }
                status_message_control(ui, &self.status);
                ui.separator();
                ui.label(format!(
                    "Mode: {}",
                    match self.mode {
                        SelectionMode::Object => "Object",
                        SelectionMode::Vertex => "Vertex",
                        SelectionMode::Edge => "Edge",
                        SelectionMode::Face => "Face",
                    }
                ));
                ui.label(format!("Tool: {}", action_label(self.tool)));
                ui.label(format!("Keymap: {}", self.profiles[self.profile].name));
                let orientation = if self.mode == SelectionMode::Object {
                    "World"
                } else {
                    match self.components.space {
                        ezee_core::TransformSpace::Local => "Local",
                        ezee_core::TransformSpace::World => "World",
                    }
                };
                ui.label(format!("Orientation: {orientation}"));
                ui.label(self.snap.status(self.tool))
                    .on_hover_text(self.snap.description());
                ui.label("Units: m");
                ui.label(format!("Frame: {:.0}", self.scene.current_frame));
                if self.auto_key {
                    ui.label(RichText::new("Auto-key: On").color(ACCENT));
                } else {
                    ui.label("Auto-key: Off");
                }
            });
        });
        self.outliner(ctx);
        self.properties(ctx);
        self.diagnostics_panel(ctx);
        if self.workspace_layout.timeline_visible {
            let timeline_panel = egui::TopBottomPanel::bottom("timeline")
                .resizable(true)
                .default_height(self.workspace_layout.timeline_height)
                .min_height(86.0)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("timeline_contents")
                        .show(ui, |ui| {
                            ui.add_enabled_ui(
                                !self.keyframe_editor.dirty()
                                    && !self.property_animation.dirty()
                                    && !self.simple_deform_drafts.dirty()
                                    && !self.boolean_add.dirty()
                                    && !self.uv_editor.dirty()
                                    && !self.light_presets.dirty()
                                    && self.shape_editor.active().is_none(),
                                |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("TIMELINE").small().color(ACCENT));
                                        ui.separator();
                                        if named_button(ui.button("◀"), "Previous animation frame")
                                            .clicked()
                                        {
                                            self.execute(Command::SetFrame {
                                                frame: (self.scene.current_frame - 1.0)
                                                    .max(self.scene.animation_settings.frame_start),
                                            });
                                        }
                                        let mut frame = self.scene.current_frame;
                                        if timeline_frame_control(
                                            ui,
                                            &mut frame,
                                            self.scene.animation_settings.frame_start,
                                            self.scene.animation_settings.frame_end,
                                        )
                                        .changed()
                                        {
                                            self.execute(Command::SetFrame { frame });
                                        }
                                        if named_button(ui.button("▶"), "Next animation frame")
                                            .clicked()
                                        {
                                            self.execute(Command::SetFrame {
                                                frame: (self.scene.current_frame + 1.0)
                                                    .min(self.scene.animation_settings.frame_end),
                                            });
                                        }
                                        if let Some(id) = self.scene.selection().active_object {
                                            let previous_auto_key = self.auto_key;
                                            if focus_outline(ui.checkbox(
                                                &mut self.auto_key,
                                                "Auto-key transform edits",
                                            ))
                                            .changed()
                                            {
                                                if self.draft_dirty {
                                                    self.auto_key = previous_auto_key;
                                                    self.status =
                                    "Apply or reset the transform preview before changing auto-key"
                                        .into();
                                                } else {
                                                    self.sync_draft();
                                                    self.status = if self.auto_key {
                                    "Auto-key on: transforms edit the current-frame pose"
                                } else {
                                    "Auto-key off: transforms edit the base pose"
                                }
                                .into();
                                                }
                                            }
                                            if named_button(
                                                ui.button("Key transform"),
                                                "Key selected object transform at current frame",
                                            )
                                            .clicked()
                                            {
                                                self.key_transform(id);
                                            }
                                            let count = self
                                                .scene
                                                .object(id)
                                                .map(|object| object.transform_keyframes.len())
                                                .unwrap_or(0);
                                            ui.weak(format!("{count} transform keys"));
                                        }
                                        ui.separator();
                                        ui.weak("Transform, shape, modifier and material keys");
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label("Range");
                                        let mut start = self.animation_draft.frame_start;
                                        let mut end = self.animation_draft.frame_end;
                                        let mut fps = self.animation_draft.frame_rate;
                                        let start_control = ui.add(
                                            egui::DragValue::new(&mut start)
                                                .speed(0.25)
                                                .prefix("Start "),
                                        );
                                        if named_number(
                                            start_control,
                                            "Animation start frame",
                                            f64::from(start),
                                        )
                                        .changed()
                                        {
                                            self.animation_draft.frame_start = start.max(0.0);
                                            self.animation_dirty = true;
                                        }
                                        let end_control = ui.add(
                                            egui::DragValue::new(&mut end)
                                                .speed(0.25)
                                                .prefix("End "),
                                        );
                                        if named_number(
                                            end_control,
                                            "Animation end frame",
                                            f64::from(end),
                                        )
                                        .changed()
                                        {
                                            self.animation_draft.frame_end = end.max(0.0);
                                            self.animation_dirty = true;
                                        }
                                        let fps_control = ui.add(
                                            egui::DragValue::new(&mut fps)
                                                .speed(0.5)
                                                .prefix("FPS ")
                                                .range(1.0..=240.0),
                                        );
                                        if named_number(
                                            fps_control,
                                            "Animation frames per second",
                                            f64::from(fps),
                                        )
                                        .changed()
                                        {
                                            self.animation_draft.frame_rate = fps;
                                            self.animation_dirty = true;
                                        }
                                        if named_button(
                                            ui.add_enabled(
                                                self.animation_dirty,
                                                egui::Button::new("Apply animation settings"),
                                            ),
                                            "Apply animation settings",
                                        )
                                        .clicked()
                                        {
                                            let settings = self.animation_draft.clone();
                                            self.execute(Command::SetAnimationSettings {
                                                settings,
                                            });
                                        }
                                        if named_button(
                                            ui.button("Reset"),
                                            "Reset pending animation settings",
                                        )
                                        .clicked()
                                        {
                                            self.animation_draft =
                                                self.scene.animation_settings.clone();
                                            self.animation_dirty = false;
                                        }
                                    });
                                },
                            );
                            self.animation_editor(ui);
                        });
                });
            self.workspace_layout.timeline_height =
                timeline_panel.response.rect.height().clamp(86.0, 720.0);
        }
        self.viewport(ctx);
        self.operation_panel(ctx);
        if let Some(command) = self.primitives.show(ctx, self.scene.revision) {
            let revision = self.scene.revision;
            self.execute(command);
            if self.scene.revision != revision {
                self.primitives.open = false;
                self.mode = SelectionMode::Object;
                self.tool = Action::Select;
            }
        }
        if self.palette {
            let mut open = true;
            let mut chosen = None;
            let mut close_palette = false;
            let focus_search = std::mem::take(&mut self.palette_focus_search);
            egui::Window::new("Commands")
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .show(ctx, |ui| {
                    let controls = command_palette_contents(
                        ui,
                        &self.profiles[self.profile],
                        &mut self.palette_query,
                        &mut self.palette_selected,
                        focus_search,
                    );
                    chosen = controls.chosen;
                    close_palette = controls.close;
                });
            if let Some(action) = chosen {
                self.action(action);
                close_palette = true;
            }
            if close_palette {
                open = false;
            }
            if !open {
                release_palette_focus(ctx);
            }
            self.palette = open;
        }
        self.unsaved_dialog(ctx);
        if self.autosave.settings().0 && self.options.smoke.is_none() {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
        self.render_preview_window(ctx);
        // Process all scene-editing controls before an export may publish.
        // Same-frame draft edits and document actions invalidate its snapshot.
        let ready_to_export = !self.has_pending_drafts()
            && self.document_guard.pending.is_none()
            && !self.recovery_dialog
            && !self.first_launch
            && !self.document_guard.close_allowed
            && self.drag.is_none();
        if let Some(message) = self.export_panel.show(ctx, &self.scene, ready_to_export) {
            self.status = message;
        }
        if self.document_guard.close_allowed {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.screenshot(ctx);
        if let Some(mut probe) = self.native_performance.take() {
            match probe.end_frame(self, ctx) {
                Ok(true) => {
                    self.options
                        .native_performance_ok
                        .store(true, Ordering::SeqCst);
                }
                Ok(false) => self.native_performance = Some(probe),
                Err(error) => {
                    eprintln!("Native performance probe failed: {error}");
                    self.document_guard.close_allowed = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let native_request = native_performance::Request::from_environment(std::time::Instant::now())
        .map_err(|error| error as Box<dyn std::error::Error>)?;
    let mut args = std::env::args().skip(1);
    let mut project = None;
    let mut settings = None;
    let mut safe_mode = false;
    let mut guide = false;
    let mut smoke = None;
    let mut smoke_help = false;
    let mut smoke_import = None;
    let mut smoke_modifiers = false;
    let mut smoke_modifier_catalog = false;
    let mut smoke_materials = false;
    let mut smoke_textures = false;
    let mut smoke_unsaved = false;
    let mut smoke_components = false;
    let mut smoke_component_transforms = false;
    let mut smoke_diagnostics = false;
    let mut smoke_bevel = false;
    let mut smoke_vertex_bevel = false;
    let mut smoke_rounded_bevel = false;
    let mut smoke_bevel_options = false;
    let mut smoke_bevel_profile = false;
    let mut smoke_bevel_boundary = false;
    let mut smoke_object_combine = false;
    let mut smoke_transform_freeze = false;
    let mut smoke_transform_channels = false;
    let mut smoke_repeat_last = false;
    let mut smoke_dissolve = false;
    let mut smoke_modifier_masks = false;
    let mut smoke_mirror = false;
    let mut smoke_array = false;
    let mut smoke_solidify = false;
    let mut smoke_subdivision = false;
    let mut smoke_orthographic = false;
    let mut smoke_auto_key = false;
    let mut smoke_keyframes = false;
    let mut smoke_multi_key_retime = false;
    let mut smoke_multi_key_scale = false;
    let mut smoke_depth_of_field = false;
    let mut smoke_knife = false;
    let mut smoke_knife_intersections = false;
    let mut smoke_planar_handles = false;
    let mut smoke_vertex_snapping = false;
    let mut smoke_edge_snapping = false;
    let mut smoke_surface_snapping = false;
    let mut smoke_boolean_modifier = false;
    let mut smoke_snap_preferences = false;
    let mut smoke_grid_snapping = false;
    let mut smoke_model_export = false;
    let mut smoke_obj_import_options = false;
    let mut smoke_timeline_drag = false;
    let mut smoke_native_render_jobs = false;
    let mut smoke_conformal_uv = false;
    let mut smoke_property_keying = false;
    let mut smoke_simple_deform = false;
    let mut smoke_uv_transform = false;
    let mut smoke_shapes = false;
    let mut smoke_bridge = false;
    let mut smoke_topology = false;
    let mut smoke_loop_multiple = false;
    let mut smoke_loop_offset = false;
    let mut smoke_edge_slide = false;
    let mut smoke_loop_hover = false;
    let mut smoke_operation_panel = false;
    let mut smoke_extrude_inset = false;
    let mut smoke_render_preview = false;
    let mut smoke_face_orientation = false;
    let mut smoke_normals = false;
    let mut smoke_quadrangulate = false;
    let mut smoke_light_presets = false;
    let mut smoke_modeling_workflows = false;
    let mut smoke_bevel_after_recess = false;
    let mut smoke_agent_snapshot = false;
    let mut agent_bridge = None;
    let mut smoke_agent_bridge = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--project" => {
                project = Some(PathBuf::from(args.next().ok_or("--project needs a path")?))
            }
            "--settings" => {
                settings = Some(PathBuf::from(
                    args.next().ok_or("--settings needs a JSON path")?,
                ))
            }
            "--safe-mode" => safe_mode = true,
            "--guide" => guide = true,
            "--smoke-help" => smoke_help = true,
            "--smoke" => {
                smoke = Some(PathBuf::from(
                    args.next().ok_or("--smoke needs a PNG path")?,
                ))
            }
            "--smoke-import" => {
                smoke_import = Some(PathBuf::from(
                    args.next()
                        .ok_or("--smoke-import needs an OBJ, glTF or GLB path")?,
                ))
            }
            "--smoke-modifiers" => smoke_modifiers = true,
            "--smoke-modifier-catalog" => smoke_modifier_catalog = true,
            "--smoke-materials" => smoke_materials = true,
            "--smoke-textures" => smoke_textures = true,
            "--smoke-unsaved" => smoke_unsaved = true,
            "--smoke-components" => smoke_components = true,
            "--smoke-component-transforms" => smoke_component_transforms = true,
            "--smoke-diagnostics" => smoke_diagnostics = true,
            "--smoke-bevel" => smoke_bevel = true,
            "--smoke-vertex-bevel" => smoke_vertex_bevel = true,
            "--smoke-rounded-bevel" => smoke_rounded_bevel = true,
            "--smoke-bevel-options" => smoke_bevel_options = true,
            "--smoke-bevel-profile" => smoke_bevel_profile = true,
            "--smoke-bevel-boundary" => smoke_bevel_boundary = true,
            "--smoke-object-combine" => smoke_object_combine = true,
            "--smoke-transform-freeze" => smoke_transform_freeze = true,
            "--smoke-transform-channels" => smoke_transform_channels = true,
            "--smoke-repeat-last" => smoke_repeat_last = true,
            "--smoke-dissolve" => smoke_dissolve = true,
            "--smoke-modifier-masks" => smoke_modifier_masks = true,
            "--smoke-mirror" => smoke_mirror = true,
            "--smoke-array" => smoke_array = true,
            "--smoke-solidify" => smoke_solidify = true,
            "--smoke-subdivision" => smoke_subdivision = true,
            "--smoke-orthographic" => smoke_orthographic = true,
            "--smoke-auto-key" => smoke_auto_key = true,
            "--smoke-keyframes" => smoke_keyframes = true,
            "--smoke-multi-key-retime" => smoke_multi_key_retime = true,
            "--smoke-multi-key-scale" => smoke_multi_key_scale = true,
            "--smoke-depth-of-field" => smoke_depth_of_field = true,
            "--smoke-knife" => smoke_knife = true,
            "--smoke-knife-intersections" => smoke_knife_intersections = true,
            "--smoke-planar-handles" => smoke_planar_handles = true,
            "--smoke-vertex-snapping" => smoke_vertex_snapping = true,
            "--smoke-edge-snapping" => smoke_edge_snapping = true,
            "--smoke-surface-snapping" => smoke_surface_snapping = true,
            "--smoke-boolean-modifier" => smoke_boolean_modifier = true,
            "--smoke-snap-preferences" => smoke_snap_preferences = true,
            "--smoke-grid-snapping" => smoke_grid_snapping = true,
            "--smoke-model-export" => smoke_model_export = true,
            "--smoke-obj-import-options" => smoke_obj_import_options = true,
            "--smoke-timeline-drag" => smoke_timeline_drag = true,
            "--smoke-native-render-jobs" => smoke_native_render_jobs = true,
            "--smoke-conformal-uv" => smoke_conformal_uv = true,
            "--smoke-property-keying" => smoke_property_keying = true,
            "--smoke-simple-deform" => smoke_simple_deform = true,
            "--smoke-uv-transform" => smoke_uv_transform = true,
            "--smoke-shapes" => smoke_shapes = true,
            "--smoke-bridge" => smoke_bridge = true,
            "--smoke-topology" => smoke_topology = true,
            "--smoke-loop-multiple" => smoke_loop_multiple = true,
            "--smoke-loop-offset" => smoke_loop_offset = true,
            "--smoke-edge-slide" => smoke_edge_slide = true,
            "--smoke-loop-hover" => smoke_loop_hover = true,
            "--smoke-operation-panel" => smoke_operation_panel = true,
            "--smoke-extrude-inset" => smoke_extrude_inset = true,
            "--smoke-render-preview" => smoke_render_preview = true,
            "--smoke-face-orientation" => smoke_face_orientation = true,
            "--smoke-normals" => smoke_normals = true,
            "--smoke-quadrangulate" => smoke_quadrangulate = true,
            "--smoke-light-presets" => smoke_light_presets = true,
            "--smoke-modeling-workflows" => smoke_modeling_workflows = true,
            "--smoke-bevel-after-recess" => smoke_bevel_after_recess = true,
            "--smoke-agent-snapshot" => smoke_agent_snapshot = true,
            "--smoke-agent-bridge" => smoke_agent_bridge = true,
            "--agent-bridge" => {
                agent_bridge = Some(PathBuf::from(
                    args.next()
                        .ok_or("--agent-bridge needs a descriptor path")?,
                ))
            }
            "--help" | "-h" => {
                println!("Safe startup: ezee-app --safe-mode [--project <file.ezee>]. Starts with factory shortcuts and preferences for one session.");
                println!("Open the getting-started guide: ezee-app --guide\nGuide capture: ezee-app --smoke <capture.png> --smoke-help");
                println!("Grouped modifier capture/report: ezee-app --smoke <capture.png> --smoke-modifier-catalog");
                println!("Agent snapshot capture/report: ezee-app --smoke <capture.png> --smoke-agent-snapshot");
                println!(
                    "Multiple loop capture: ezee-app --smoke <capture.png> --smoke-loop-multiple"
                );
                println!("Loop hover capture: ezee-app --smoke <capture.png> --smoke-loop-hover");
                println!("Distance-offset loop capture: ezee-app --smoke <capture.png> --smoke-loop-offset");
                println!("Edge-slide capture: ezee-app --smoke <capture.png> --smoke-edge-slide");
                println!(
                    "Bevel options capture: ezee-app --smoke <capture.png> --smoke-bevel-options"
                );
                println!("Custom bevel profile capture: ezee-app --smoke <capture.png> --smoke-bevel-profile");
                println!("Open-boundary bevel capture: ezee-app --smoke <capture.png> --smoke-bevel-boundary");
                println!(
                    "Detach/Attach capture: ezee-app --smoke <capture.png> --smoke-object-combine"
                );
                println!("Dissolve capture: ezee-app --smoke <capture.png> --smoke-dissolve");
                println!("Live Boolean modifier capture: ezee-app --smoke <capture.png> --smoke-boolean-modifier");
                println!("Freeze/Reset transforms capture: ezee-app --smoke <capture.png> --smoke-transform-freeze");
                println!("Extrude/Inset options capture: ezee-app --smoke <capture.png> --smoke-extrude-inset");
                println!("Bridge preview capture: ezee-app --smoke <capture.png> --smoke-bridge");
                println!("Face orientation capture: ezee-app --smoke <capture.png> --smoke-face-orientation");
                println!(
                    "Normal diagnostics capture: ezee-app --smoke <capture.png> --smoke-normals"
                );
                println!("Quadrangulate preview capture: ezee-app --smoke <capture.png> --smoke-quadrangulate");
                println!("Multi-key retime capture: ezee-app --smoke <capture.png> --smoke-multi-key-retime");
                println!("Multi-key scale capture: ezee-app --smoke <capture.png> --smoke-multi-key-scale");
                println!(
                    "Depth of field capture: ezee-app --smoke <capture.png> --smoke-depth-of-field"
                );
                println!("Knife path capture: ezee-app --smoke <capture.png> --smoke-knife");
                println!("Intersecting Knife capture: ezee-app --smoke <capture.png> --smoke-knife-intersections");
                println!("Move vertex snapping capture: ezee-app --smoke <capture.png> --smoke-vertex-snapping");
                println!("Move edge snapping capture: ezee-app --smoke <capture.png> --smoke-edge-snapping");
                println!("Move surface snapping capture: ezee-app --smoke <capture.png> --smoke-surface-snapping");
                println!("Saved snapping preferences: ezee-app --smoke <capture.png> --smoke-snap-preferences --settings <settings.json>");
                println!("Absolute grid Move capture: ezee-app --smoke <capture.png> --smoke-grid-snapping");
                println!("Native glTF/GLB export capture: ezee-app --smoke <capture.png> --smoke-model-export");
                println!("Planar Move handles capture: ezee-app --smoke <capture.png> --smoke-planar-handles");
                println!("OBJ units/up-axis capture: ezee-app --smoke <capture.png> --smoke-obj-import-options");
                println!(
                    "Conformal UV capture: ezee-app --smoke <capture.png> --smoke-conformal-uv"
                );
                println!("Timeline box selection and drag capture: ezee-app --smoke <capture.png> --smoke-timeline-drag");
                println!("Background render progress/cancellation capture: ezee-app --smoke <capture.png> --smoke-native-render-jobs");
                println!(
                    "Fill/Triangulate capture: ezee-app --smoke <capture.png> --smoke-topology"
                );
                println!("Shape target capture: ezee-app --smoke <capture.png> --smoke-shapes");
                println!(
                    "Keyframe editor capture: ezee-app --smoke <capture.png> --smoke-keyframes"
                );
                println!("Property animation capture: ezee-app --smoke <capture.png> --smoke-property-keying");
                println!(
                    "Simple Deform capture: ezee-app --smoke <capture.png> --smoke-simple-deform"
                );
                println!("Selective transforms capture: ezee-app --smoke <capture.png> --smoke-transform-channels\nRepeat capture: ezee-app --smoke <capture.png> --smoke-repeat-last");
                println!("Import capture: ezee-app --smoke <capture.png> --smoke-import <model.obj|model.gltf|model.glb>");
                println!(
                    "Light presets capture: ezee-app --smoke <capture.png> --smoke-light-presets"
                );
                println!(
                    "Modeling workflow capture/report: ezee-app --smoke <capture.png> --smoke-modeling-workflows"
                );
                println!(
                    "Bevel after recess capture/report: ezee-app --smoke <capture.png> --smoke-bevel-after-recess"
                );
                println!("EZEE 3D native editor\n\n  ezee-app [--safe-mode] [--project <file.ezee>] [--settings <settings.json>] [--agent-bridge <descriptor.json>]\n  ezee-app --smoke <capture.png> [--smoke-modifiers] [--smoke-materials] [--smoke-textures] [--smoke-unsaved] [--smoke-components] [--smoke-component-transforms] [--smoke-diagnostics] [--smoke-bevel] [--smoke-vertex-bevel] [--smoke-rounded-bevel] [--smoke-bevel-options] [--smoke-bevel-profile] [--smoke-modifier-masks] [--smoke-mirror] [--smoke-array] [--smoke-solidify] [--smoke-subdivision] [--smoke-orthographic] [--smoke-auto-key] [--smoke-keyframes] [--smoke-property-keying] [--smoke-simple-deform] [--smoke-operation-panel] [--smoke-render-preview]\n  ezee-app --smoke <capture.png> --smoke-agent-bridge --agent-bridge <descriptor.json>\n\nThe opt-in agent bridge is loopback-only and token-authenticated. Smoke captures use isolated fixtures and exit automatically; --smoke-agent-bridge waits for an agent-driven save before capture.");
                return Ok(());
            }
            _ => {
                return Err(format!(
                    "Unknown argument: {arg}. Use --help for project, settings, and smoke options."
                )
                .into())
            }
        }
    }
    safe_mode::validate(
        safe_mode,
        agent_bridge.is_some(),
        smoke.is_some(),
        native_request.is_some(),
    )?;
    if project.is_some() && smoke.is_some() {
        return Err("Use --project or --smoke separately".into());
    }
    if native_request.is_some()
        && (project.is_some()
            || smoke.is_some()
            || guide
            || agent_bridge.is_some()
            || settings.is_none())
    {
        return Err("Native performance mode requires isolated --settings and cannot combine with --project, --smoke, --guide, or --agent-bridge".into());
    }
    if (smoke_help
        || smoke_modifiers
        || smoke_modifier_catalog
        || smoke_materials
        || smoke_textures
        || smoke_unsaved
        || smoke_components
        || smoke_component_transforms
        || smoke_diagnostics
        || smoke_bevel
        || smoke_vertex_bevel
        || smoke_rounded_bevel
        || smoke_bevel_options
        || smoke_bevel_profile
        || smoke_bevel_boundary
        || smoke_object_combine
        || smoke_transform_freeze
        || smoke_transform_channels
        || smoke_repeat_last
        || smoke_dissolve
        || smoke_modifier_masks
        || smoke_mirror
        || smoke_array
        || smoke_solidify
        || smoke_subdivision
        || smoke_orthographic
        || smoke_auto_key
        || smoke_keyframes
        || smoke_multi_key_retime
        || smoke_multi_key_scale
        || smoke_depth_of_field
        || smoke_knife
        || smoke_knife_intersections
        || smoke_planar_handles
        || smoke_vertex_snapping
        || smoke_edge_snapping
        || smoke_surface_snapping
        || smoke_boolean_modifier
        || smoke_snap_preferences
        || smoke_grid_snapping
        || smoke_model_export
        || smoke_obj_import_options
        || smoke_timeline_drag
        || smoke_native_render_jobs
        || smoke_conformal_uv
        || smoke_property_keying
        || smoke_simple_deform
        || smoke_uv_transform
        || smoke_shapes
        || smoke_bridge
        || smoke_topology
        || smoke_loop_multiple
        || smoke_loop_offset
        || smoke_edge_slide
        || smoke_loop_hover
        || smoke_operation_panel
        || smoke_extrude_inset
        || smoke_render_preview
        || smoke_face_orientation
        || smoke_normals
        || smoke_quadrangulate
        || smoke_light_presets
        || smoke_modeling_workflows
        || smoke_bevel_after_recess
        || smoke_agent_snapshot
        || smoke_agent_bridge
        || smoke_import.is_some())
        && smoke.is_none()
    {
        return Err("smoke fixture options require --smoke <png>".into());
    }
    if smoke_agent_bridge && agent_bridge.is_none() {
        return Err("--smoke-agent-bridge requires --agent-bridge <descriptor.json>".into());
    }
    if smoke_agent_bridge && smoke_import.is_some() {
        return Err("Use --smoke-agent-bridge or --smoke-import separately".into());
    }
    let screenshot_ok = Arc::new(AtomicBool::new(false));
    let expect_capture = smoke.is_some();
    let expect_native_performance = native_request.is_some();
    let native_performance_ok = Arc::new(AtomicBool::new(false));
    let options = Options {
        native_performance: native_request,
        native_performance_ok: native_performance_ok.clone(),
        project,
        settings,
        safe_mode,
        guide,
        smoke,
        smoke_help,
        smoke_import,
        smoke_modifiers,
        smoke_modifier_catalog,
        smoke_materials,
        smoke_textures,
        smoke_unsaved,
        smoke_components,
        smoke_component_transforms,
        smoke_diagnostics,
        smoke_bevel,
        smoke_vertex_bevel,
        smoke_rounded_bevel,
        smoke_bevel_options,
        smoke_bevel_profile,
        smoke_bevel_boundary,
        smoke_object_combine,
        smoke_transform_freeze,
        smoke_transform_channels,
        smoke_repeat_last,
        smoke_dissolve,
        smoke_modifier_masks,
        smoke_mirror,
        smoke_array,
        smoke_solidify,
        smoke_subdivision,
        smoke_orthographic,
        smoke_auto_key,
        smoke_keyframes,
        smoke_multi_key_retime,
        smoke_multi_key_scale,
        smoke_depth_of_field,
        smoke_knife,
        smoke_knife_intersections,
        smoke_planar_handles,
        smoke_vertex_snapping,
        smoke_edge_snapping,
        smoke_surface_snapping,
        smoke_boolean_modifier,
        smoke_snap_preferences,
        smoke_grid_snapping,
        smoke_model_export,
        smoke_obj_import_options,
        smoke_timeline_drag,
        smoke_native_render_jobs,
        smoke_conformal_uv,
        smoke_property_keying,
        smoke_simple_deform,
        smoke_uv_transform,
        smoke_shapes,
        smoke_bridge,
        smoke_topology,
        smoke_loop_multiple,
        smoke_loop_offset,
        smoke_edge_slide,
        smoke_loop_hover,
        smoke_operation_panel,
        smoke_extrude_inset,
        smoke_render_preview,
        smoke_face_orientation,
        smoke_normals,
        smoke_quadrangulate,
        smoke_light_presets,
        smoke_modeling_workflows,
        smoke_bevel_after_recess,
        smoke_agent_snapshot,
        agent_bridge,
        smoke_agent_bridge,
        screenshot_ok: screenshot_ok.clone(),
    };
    let native = NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1360.0, 840.0])
            .with_min_inner_size([1000.0, 660.0]),
        ..Default::default()
    };
    eframe::run_native(
        if safe_mode {
            "EZEE 3D — Safe mode"
        } else {
            "EZEE 3D — Modeling"
        },
        native,
        Box::new(|cc| Ok(Box::new(EzeeApp::new(cc, options)?))),
    )?;
    if expect_capture && !screenshot_ok.load(Ordering::SeqCst) {
        return Err("native smoke capture did not complete".into());
    }
    if expect_native_performance && !native_performance_ok.load(Ordering::SeqCst) {
        return Err("native performance measurement did not complete".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_object_transform_command_applies_local_delta_to_every_selected_object() {
        let mut scene = Scene::default();
        for name in ["One", "Two"] {
            scene
                .execute(Command::CreateCube {
                    name: name.into(),
                    size: 2.0,
                })
                .unwrap();
        }
        scene
            .execute(Command::Transform {
                object_id: ObjectId(1),
                transform: Transform {
                    translation: [1.0, 2.0, 3.0],
                    rotation_degrees: [10.0, 20.0, 30.0],
                    scale: [2.0, 3.0, 4.0],
                },
            })
            .unwrap();
        scene
            .execute(Command::Transform {
                object_id: ObjectId(2),
                transform: Transform {
                    translation: [-1.0, 0.0, 0.0],
                    rotation_degrees: [2.0, 4.0, 6.0],
                    scale: [1.0, 2.0, 1.0],
                },
            })
            .unwrap();
        scene
            .execute(Command::SelectObjects {
                object_ids: vec![ObjectId(1), ObjectId(2)],
                operation: ezee_core::ObjectSelectionOperation::Replace,
                active_object: Some(ObjectId(1)),
            })
            .unwrap();
        let command = selected_object_transform_command(
            &scene,
            ObjectId(1),
            Transform {
                translation: [1.5, 1.0, 3.0],
                rotation_degrees: [20.0, 20.0, 30.0],
                scale: [2.5, 3.0, 2.0],
            },
            Action::Move,
        )
        .unwrap();
        scene.execute(command).unwrap();
        assert_eq!(
            scene.object(ObjectId(1)).unwrap().transform.translation,
            [1.5, 1.0, 3.0]
        );
        assert_eq!(
            scene.object(ObjectId(2)).unwrap().transform.translation,
            [-0.5, -1.0, 0.0]
        );
        assert_eq!(scene.selected_objects(), &[ObjectId(1), ObjectId(2)]);
        assert_eq!(scene.selection().active_object, Some(ObjectId(1)));
    }

    fn keyboard_event(key: Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn core_controls_publish_accesskit_names_roles_values_and_label_relationships() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut path = "accessible.ezee".to_owned();
        let mut save_path = "recover.ezee".to_owned();
        let mut current_frame = 12.0;
        let mut query = "loop cut".to_owned();
        let mut selected = 0;
        let profile = keymap::presets().remove(0);
        let mut responses = None;
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200.0, 1000.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let project = ui
                        .horizontal(|ui| project_path_control(ui, &mut path))
                        .inner;
                    let frame = ui
                        .horizontal(|ui| timeline_frame_control(ui, &mut current_frame, 0.0, 100.0))
                        .inner;
                    let help = help_controls(ui);
                    let palette =
                        command_palette_contents(ui, &profile, &mut query, &mut selected, true);
                    let save = pending_save_path_control(ui, &mut save_path);
                    responses = Some((project, frame, help, palette.search, save));
                });
            },
        );
        let tree = output
            .platform_output
            .accesskit_update
            .expect("AccessKit tree update");
        let (project, frame, help, search, save) = responses.unwrap();
        let node = |response: &egui::Response| {
            &tree
                .nodes
                .iter()
                .find(|(id, _)| *id == response.id.value().into())
                .expect("control is present in the native accessibility tree")
                .1
        };
        let project_node = node(&project);
        assert_eq!(project_node.role(), egui::accesskit::Role::TextInput);
        assert_eq!(project_node.label(), Some("Project file path"));
        assert_eq!(project_node.value(), Some("accessible.ezee"));
        let frame_node = node(&frame);
        assert_eq!(frame_node.role(), egui::accesskit::Role::SpinButton);
        assert_eq!(frame_node.label(), Some("Current animation frame"));
        assert_eq!(frame_node.numeric_value(), Some(12.0));
        let save_node = node(&save);
        assert_eq!(save_node.role(), egui::accesskit::Role::TextInput);
        assert_eq!(save_node.label(), Some("Save current document to"));
        assert_eq!(save_node.value(), Some("recover.ezee"));
        for control in [project_node, save_node, frame_node, node(&search)] {
            assert!(!control.labelled_by().is_empty());
            for label in control.labelled_by() {
                assert!(tree.nodes.iter().any(|(id, node)| {
                    id == label && node.role() == egui::accesskit::Role::Label
                }));
            }
        }
        assert_eq!(node(&search).label(), Some("Search commands"));
        assert_eq!(node(&search).value(), Some("loop cut"));
        assert_eq!(tree.focus, search.id.value().into());
        for (response, name) in [
            (&help.edit_shortcuts, "Edit keyboard shortcuts"),
            (&help.close, "Close getting started guide"),
        ] {
            assert_eq!(node(response).role(), egui::accesskit::Role::Button);
            assert_eq!(node(response).label(), Some(name));
            assert!(node(response).supports_action(egui::accesskit::Action::Click));
        }
    }

    #[test]
    fn status_feedback_publishes_a_polite_live_status_without_focus() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut response = None;
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(700.0, 120.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    response = Some(status_message_control(
                        ui,
                        "Save failed; changes remain open",
                    ));
                });
            },
        );
        let response = response.expect("status control response");
        let tree = output
            .platform_output
            .accesskit_update
            .expect("status feedback publishes an AccessKit tree");
        let node = &tree
            .nodes
            .iter()
            .find(|(id, _)| *id == response.id.value().into())
            .expect("status control is present in the native accessibility tree")
            .1;
        assert_eq!(node.role(), egui::accesskit::Role::Status);
        assert_eq!(node.label(), Some("Save failed; changes remain open"));
        assert_eq!(node.live(), Some(egui::accesskit::Live::Polite));
        assert!(node.is_live_atomic());
        assert!(!node.supports_action(egui::accesskit::Action::Focus));
    }

    #[test]
    fn status_feedback_keeps_identity_on_wrap_and_does_not_steal_editor_focus() {
        fn draw(
            ctx: &egui::Context,
            message: &str,
            width: f32,
            text: &mut String,
        ) -> (egui::FullOutput, egui::Response, egui::Response) {
            let mut status = None;
            let mut editor = None;
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 240.0),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            status = Some(status_message_control(ui, message));
                            ui.separator();
                            ui.label("Mode: Object");
                        });
                    });
                    egui::CentralPanel::default().show(ctx, |ui| {
                        editor = Some(ui.text_edit_singleline(text));
                    });
                },
            );
            (output, status.unwrap(), editor.unwrap())
        }

        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        ctx.memory_mut(|memory| memory.options.screen_reader = true);
        let mut text = "accessible.ezee".to_owned();
        let (_, initial, editor) = draw(&ctx, "Ready", 700.0, &mut text);
        editor.request_focus();
        let message = "Save failed; changes remain open: the target directory is unavailable. Correct the project path and retry Save.";
        let (changed, status, editor) = draw(&ctx, message, 280.0, &mut text);
        assert_eq!(
            initial.id, status.id,
            "wrapping does not insert a new status"
        );
        assert!(editor.has_focus(), "feedback must not move editor focus");
        let changed_tree = changed.platform_output.accesskit_update.unwrap();
        assert_eq!(changed_tree.focus, editor.id.value().into());
        let changed_node = &changed_tree
            .nodes
            .iter()
            .find(|(id, _)| *id == status.id.value().into())
            .unwrap()
            .1;
        assert_eq!(changed_node.label(), Some(message));
        assert!(!changed_node.supports_action(egui::accesskit::Action::Focus));

        let (unchanged, repeated, editor) = draw(&ctx, message, 280.0, &mut text);
        assert_eq!(status.id, repeated.id);
        assert!(editor.has_focus());
        let unchanged_tree = unchanged.platform_output.accesskit_update.unwrap();
        let unchanged_node = &unchanged_tree
            .nodes
            .iter()
            .find(|(id, _)| *id == repeated.id.value().into())
            .unwrap()
            .1;
        assert_eq!(changed_node.label(), unchanged_node.label());
        assert_eq!(changed_node.value(), unchanged_node.value());
        assert_eq!(changed_node.live(), unchanged_node.live());
        assert_eq!(changed_node.role(), unchanged_node.role());
    }

    #[test]
    fn focused_dialog_escape_is_reserved_before_global_modeling_shortcuts() {
        for panel_kind in 0..4 {
            let importing = panel_kind == 0;
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let scene = Scene::default();
            let before = scene.summary().unwrap();
            let mut import = import_panel::ImportPanel::default();
            import.open = importing;
            let mut export = export_panel::ExportPanel::default();
            export.open = panel_kind == 3;
            let mut diagnostics = diagnostics_panel::DiagnosticsPanel::default();
            diagnostics.open = panel_kind == 1;
            let mut primitives = primitive_panel::PrimitivePanel::default();
            primitives.open = panel_kind == 2;
            let mut draw = |events: Vec<egui::Event>| {
                let mut global_escape = false;
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1200.0, 850.0),
                        )),
                        events,
                        focused: true,
                        ..Default::default()
                    },
                    |ctx| {
                        // Use the production pre-panel shortcut gate and panel
                        // render order, including a blocked import/draft state.
                        global_escape = editor_shortcuts_available(
                            ctx,
                            &import,
                            &export,
                            &diagnostics,
                            &primitives,
                            false,
                        ) && ctx.input(|input| input.key_pressed(Key::Escape));
                        egui::CentralPanel::default().show(ctx, |ui| {
                            let _ = ui.button("Background control");
                        });
                        assert!(import.show(ctx, false).is_none());
                        let _ = export.show(ctx, &scene, false);
                        assert!(diagnostics.show(ctx, &scene, true).is_none());
                        assert!(primitives.show(ctx, scene.revision).is_none());
                    },
                );
                (output, global_escape)
            };
            draw(vec![]);
            draw(vec![]);
            // Reach a non-text control, where egui's text-input guard alone
            // cannot reserve Escape for the dialog.
            let expected = match panel_kind {
                0 => "Cancel model import",
                1 => "Close mesh diagnostics",
                2 => "Reset primitive values",
                _ => "Close model export",
            };
            let mut reached_close = false;
            for _ in 0..8 {
                draw(vec![keyboard_event(Key::Tab, egui::Modifiers::NONE)]);
                let (output, _) = draw(vec![]);
                let tree = output.platform_output.accesskit_update.unwrap();
                if tree
                    .nodes
                    .iter()
                    .any(|(id, node)| *id == tree.focus && node.label() == Some(expected))
                {
                    reached_close = true;
                    break;
                }
            }
            assert!(reached_close);
            let (_, global_escape) = draw(vec![keyboard_event(Key::Escape, egui::Modifiers::NONE)]);
            assert!(!global_escape, "dialog Escape must not reset editor drafts");
            let (output, _) = draw(vec![]);
            let tree = output.platform_output.accesskit_update.unwrap();
            assert!(tree.nodes.iter().any(|(id, _)| *id == tree.focus));
            assert!(!import.open && !export.open && !diagnostics.open && !primitives.open);
            assert_eq!(scene.summary().unwrap(), before);
        }
    }

    #[test]
    fn core_keyboard_focus_traverses_enabled_buttons_and_draws_visible_outline() {
        let ctx = egui::Context::default();
        fn draw(
            ctx: &egui::Context,
            events: Vec<egui::Event>,
        ) -> (egui::FullOutput, [egui::Response; 3]) {
            let mut controls = None;
            let modifiers = events
                .iter()
                .find_map(|event| match event {
                    egui::Event::Key { modifiers, .. } => Some(*modifiers),
                    _ => None,
                })
                .unwrap_or_default();
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(600.0, 400.0),
                    )),
                    modifiers,
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        controls = Some([
                            named_button(ui.button("Save"), "Save project"),
                            named_button(
                                ui.add_enabled(false, egui::Button::new("Undo")),
                                "Undo scene change",
                            ),
                            named_button(ui.button("Open"), "Open project"),
                        ]);
                    });
                },
            );
            (output, controls.unwrap())
        }
        let (_, controls) = draw(&ctx, vec![]);
        controls[0].request_focus();
        let (_, controls) = draw(&ctx, vec![keyboard_event(Key::Tab, egui::Modifiers::NONE)]);
        assert!(controls[2].has_focus(), "Tab skips disabled Undo");
        // egui applies Shift+Tab's previous-focus target at the end of the
        // pass, so observe it on the following idle frame.
        let (_, _) = draw(&ctx, vec![keyboard_event(Key::Tab, egui::Modifiers::SHIFT)]);
        let (_, controls) = draw(&ctx, vec![]);
        assert!(controls[0].has_focus(), "Shift+Tab returns to Save");
        let (output, controls) = draw(
            &ctx,
            vec![keyboard_event(Key::Enter, egui::Modifiers::NONE)],
        );
        assert!(controls[0].clicked(), "Enter activates focused Save");
        assert!(
            output.shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::epaint::Shape::Rect(rect)
                if rect.stroke.color == ACCENT && rect.stroke.width == 2.0
                    && rect.rect == controls[0].rect.expand(2.0))
            }),
            "focused control has a visible accent outline"
        );
        controls[2].request_focus();
        let (_, controls) = draw(
            &ctx,
            vec![keyboard_event(Key::Space, egui::Modifiers::NONE)],
        );
        assert!(controls[2].clicked(), "Space activates focused Open");
    }

    #[test]
    fn properties_and_viewport_action_controls_publish_names_and_focus() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(700.0, 500.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    named_button(
                        ui.button("Frame selected"),
                        "Frame selected object or components",
                    );
                    named_button(ui.button("Frame all"), "Frame all visible objects");
                    named_button(ui.button("Delete object"), "Delete selected object");
                    named_button(ui.button("Apply transform"), "Apply object transform");
                    focus_outline(ui.selectable_label(true, "Face"));
                });
            },
        );
        let tree = output
            .platform_output
            .accesskit_update
            .expect("properties and viewport controls publish an AccessKit tree");
        let labels: Vec<String> = tree
            .nodes
            .iter()
            .filter_map(|(_, node)| node.label().map(ToOwned::to_owned))
            .collect();
        for expected in [
            "Frame selected object or components",
            "Frame all visible objects",
            "Delete selected object",
            "Apply object transform",
            "Face",
        ] {
            assert!(
                labels.iter().any(|label| label == expected),
                "missing AccessKit label {expected:?}; labels={labels:?}"
            );
        }
    }

    struct WorkspaceHarness {
        open: bool,
        was_open: bool,
        focused_control: Option<egui::Id>,
        layout: session::WorkspaceLayout,
    }

    impl Default for WorkspaceHarness {
        fn default() -> Self {
            Self {
                open: true,
                was_open: false,
                focused_control: None,
                layout: session::WorkspaceLayout::default(),
            }
        }
    }

    impl WorkspaceHarness {
        fn frame(
            &mut self,
            ctx: &egui::Context,
            events: Vec<egui::Event>,
            focus_background: bool,
        ) -> (egui::FullOutput, (bool, bool), bool) {
            let mut requested = (false, false);
            let mut global_shortcuts = false;
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1000.0, 800.0),
                    )),
                    events,
                    focused: true,
                    ..Default::default()
                },
                |ctx| {
                    global_shortcuts = editor_shortcuts_available(
                        ctx,
                        &import_panel::ImportPanel::default(),
                        &export_panel::ExportPanel::default(),
                        &diagnostics_panel::DiagnosticsPanel::default(),
                        &primitive_panel::PrimitivePanel::default(),
                        workspace_owns_keyboard_focus(ctx, self.open, self.focused_control),
                    );
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let background =
                            named_button(ui.button("Background"), "Background control");
                        if focus_background {
                            background.request_focus();
                        }
                    });
                    requested = workspace_layout_window(
                        ctx,
                        &mut self.open,
                        &mut self.was_open,
                        &mut self.focused_control,
                        "Modeling",
                        &mut self.layout,
                    );
                },
            );
            (output, requested, global_shortcuts)
        }
    }

    fn workspace_focused_label(output: &egui::FullOutput) -> Option<&str> {
        let tree = output.platform_output.accesskit_update.as_ref()?;
        tree.nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .and_then(|(_, node)| node.label())
    }

    #[test]
    fn workspace_controls_publish_names_values_and_visible_keyboard_focus() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let scene = Scene::default();
        let before = scene.summary().unwrap();
        let mut panel = WorkspaceHarness::default();
        panel.frame(&ctx, vec![], false);
        let (output, requested, global_shortcuts) = panel.frame(&ctx, vec![], false);
        assert_eq!(requested, (false, false));
        assert!(
            !global_shortcuts,
            "focused layout controls reserve editor shortcuts"
        );
        assert_eq!(
            workspace_focused_label(&output),
            Some("Show outliner panel")
        );
        let tree = output.platform_output.accesskit_update.as_ref().unwrap();
        for (label, role) in [
            ("Show outliner panel", egui::accesskit::Role::CheckBox),
            ("Show properties panel", egui::accesskit::Role::CheckBox),
            ("Show timeline panel", egui::accesskit::Role::CheckBox),
            (
                "Reset current workspace layout",
                egui::accesskit::Role::Button,
            ),
            (
                "Save current workspace layout",
                egui::accesskit::Role::Button,
            ),
            (
                "Close workspace layout manager",
                egui::accesskit::Role::Button,
            ),
        ] {
            let node = &tree
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some(label))
                .unwrap()
                .1;
            assert_eq!(node.role(), role, "role for {label}");
        }
        for (label, value) in [
            ("Outliner panel width", 205.0),
            ("Properties panel width", 290.0),
            ("Timeline panel height", 210.0),
        ] {
            let node = &tree
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some(label))
                .unwrap()
                .1;
            assert_eq!(node.role(), egui::accesskit::Role::Slider);
            assert_eq!(node.numeric_value(), Some(value));
        }
        assert!(output.shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::epaint::Shape::Rect(rect)
                if rect.stroke.color == ACCENT && rect.stroke.width == 2.0)
        }));
        panel.frame(
            &ctx,
            vec![keyboard_event(Key::Space, egui::Modifiers::NONE)],
            false,
        );
        assert!(
            !panel.layout.outliner_visible,
            "Space toggles the initially focused panel"
        );
        assert_eq!(
            scene.summary().unwrap(),
            before,
            "workspace edits do not change the document"
        );
    }

    #[test]
    fn workspace_keyboard_traversal_reaches_reset_save_and_close() {
        for (label, expected, stays_open) in [
            ("Reset current workspace layout", (true, false), true),
            ("Save current workspace layout", (false, true), false),
            ("Close workspace layout manager", (false, false), false),
        ] {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let mut panel = WorkspaceHarness::default();
            panel.frame(&ctx, vec![], false);
            panel.frame(&ctx, vec![], false);
            let mut reached = false;
            for _ in 0..24 {
                panel.frame(
                    &ctx,
                    vec![keyboard_event(Key::Tab, egui::Modifiers::NONE)],
                    false,
                );
                let (output, _, _) = panel.frame(&ctx, vec![], false);
                if workspace_focused_label(&output) == Some(label) {
                    reached = true;
                    break;
                }
            }
            assert!(reached, "Tab reaches {label}");
            let (_, requested, global_shortcuts) = panel.frame(
                &ctx,
                vec![keyboard_event(Key::Enter, egui::Modifiers::NONE)],
                false,
            );
            assert!(!global_shortcuts);
            assert_eq!(requested, expected);
            assert_eq!(panel.open, stays_open);
            let (output, _, _) = panel.frame(&ctx, vec![], false);
            let tree = output.platform_output.accesskit_update.unwrap();
            assert!(tree.nodes.iter().any(|(id, _)| *id == tree.focus));
        }
    }

    #[test]
    fn workspace_escape_is_owned_and_preserves_session_layout() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut panel = WorkspaceHarness::default();
        panel.layout.outliner_width = 350.0;
        let expected = panel.layout.clone();
        panel.frame(&ctx, vec![], false);
        panel.frame(&ctx, vec![], true);
        let (_, requested, _) = panel.frame(
            &ctx,
            vec![keyboard_event(Key::Escape, egui::Modifiers::NONE)],
            false,
        );
        assert!(
            panel.open,
            "Escape from another control leaves the manager open"
        );
        assert_eq!(requested, (false, false));
        panel.open = false;
        panel.frame(&ctx, vec![], false);
        panel.open = true;
        panel.frame(&ctx, vec![], false);
        panel.frame(&ctx, vec![], false);
        let (_, requested, global_shortcuts) = panel.frame(
            &ctx,
            vec![keyboard_event(Key::Escape, egui::Modifiers::NONE)],
            false,
        );
        assert!(
            !global_shortcuts,
            "Escape does not reach modeling or draft reset actions"
        );
        assert!(!panel.open);
        assert_eq!(requested, (false, false), "Escape neither saves nor resets");
        assert_eq!(panel.layout, expected);
        let (output, _, _) = panel.frame(&ctx, vec![], false);
        let tree = output.platform_output.accesskit_update.unwrap();
        assert!(tree.nodes.iter().any(|(id, _)| *id == tree.focus));
    }

    #[test]
    fn modifier_stack_controls_include_modifier_context_and_keyboard_focus() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut first = true;
        let mut second = false;
        let mut responses = None;
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(700.0, 300.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let first_response = modifier_checkbox(
                        ui.checkbox(&mut first, "Viewport"),
                        "Bevel",
                        "viewport",
                        first,
                    );
                    let second_response = modifier_checkbox(
                        ui.checkbox(&mut second, "Viewport"),
                        "Mirror",
                        "viewport",
                        second,
                    );
                    let apply =
                        modifier_button(ui.button("Apply through"), "Bevel", "apply through");
                    responses = Some((first_response, second_response, apply));
                });
            },
        );
        let tree = output
            .platform_output
            .accesskit_update
            .expect("modifier controls publish an AccessKit tree");
        for expected in ["Bevel viewport", "Mirror viewport", "Bevel apply through"] {
            assert!(
                tree.nodes
                    .iter()
                    .any(|(_, node)| node.label() == Some(expected)),
                "missing modifier context label {expected:?}"
            );
        }
        let (first_response, _, _) = responses.expect("modifier responses");
        first_response.request_focus();
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(700.0, 300.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let first_response = modifier_checkbox(
                        ui.checkbox(&mut first, "Viewport"),
                        "Bevel",
                        "viewport",
                        first,
                    );
                    modifier_checkbox(
                        ui.checkbox(&mut second, "Viewport"),
                        "Mirror",
                        "viewport",
                        second,
                    );
                    modifier_button(ui.button("Apply through"), "Bevel", "apply through");
                    assert!(ctx.memory(|memory| memory.has_focus(first_response.id)));
                });
            },
        );
        assert!(output.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::epaint::Shape::Rect(rect)
                if rect.stroke.color == ACCENT && rect.stroke.width == 2.0
                    && rect.rect == first_response.rect.expand(2.0)
        )));
    }

    #[test]
    fn command_palette_keyboard_routes_selected_catalog_action_and_handles_no_matches() {
        fn draw(
            ctx: &egui::Context,
            profile: &keymap::Profile,
            query: &mut String,
            selected: &mut usize,
            focus: bool,
            events: Vec<egui::Event>,
        ) -> PaletteControls {
            let mut controls = None;
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 1000.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        controls = Some(command_palette_contents(
                            ui, profile, query, selected, focus,
                        ));
                    });
                },
            );
            controls.unwrap()
        }
        for profile in keymap::presets() {
            let ctx = egui::Context::default();
            let mut query = String::new();
            let mut selected = 0;
            let controls = draw(&ctx, &profile, &mut query, &mut selected, true, vec![]);
            assert!(controls.search.has_focus());
            let controls = draw(
                &ctx,
                &profile,
                &mut query,
                &mut selected,
                false,
                vec![keyboard_event(Key::ArrowDown, egui::Modifiers::NONE)],
            );
            assert_eq!(selected, 1);
            assert!(controls.search.has_focus());
            let controls = draw(
                &ctx,
                &profile,
                &mut query,
                &mut selected,
                false,
                vec![keyboard_event(Key::Enter, egui::Modifiers::NONE)],
            );
            assert_eq!(controls.chosen, Some(keymap::action_catalog()[1].action));
            assert!(!controls.close);
            // The app closes after dispatch. Reopen before exercising a
            // separate typed-search session.
            ctx.memory_mut(|memory| memory.surrender_focus(controls.search.id));
            query.clear();
            selected = 0;
            let controls = draw(&ctx, &profile, &mut query, &mut selected, true, vec![]);
            assert!(controls.search.has_focus());
            let _ = draw(
                &ctx,
                &profile,
                &mut query,
                &mut selected,
                false,
                vec![keyboard_event(Key::ArrowUp, egui::Modifiers::NONE)],
            );
            assert_eq!(selected, keymap::action_catalog().len() - 1);
            let _ = draw(
                &ctx,
                &profile,
                &mut query,
                &mut selected,
                false,
                vec![egui::Event::Text("quad strip".into())],
            );
            assert_eq!(query, "quad strip", "typing reaches the focused search");
            assert_eq!(selected, 0, "typing resets the selected result");
            let expected = keymap::action_catalog()
                .iter()
                .find(|entry| keymap::action_matches(**entry, &query))
                .unwrap()
                .action;
            let controls = draw(
                &ctx,
                &profile,
                &mut query,
                &mut selected,
                false,
                vec![keyboard_event(Key::Enter, egui::Modifiers::NONE)],
            );
            assert_eq!(controls.chosen, Some(expected));
            ctx.memory_mut(|memory| memory.surrender_focus(controls.search.id));
            query = "no-command-matches-this-phrase".into();
            let controls = draw(&ctx, &profile, &mut query, &mut selected, true, vec![]);
            assert!(controls.search.has_focus());
            let controls = draw(
                &ctx,
                &profile,
                &mut query,
                &mut selected,
                false,
                vec![keyboard_event(Key::Enter, egui::Modifiers::NONE)],
            );
            assert!(controls.chosen.is_none());
            assert_eq!(selected, 0);
            let controls = draw(
                &ctx,
                &profile,
                &mut query,
                &mut selected,
                false,
                vec![keyboard_event(Key::Escape, egui::Modifiers::NONE)],
            );
            assert!(controls.close);
            assert!(controls.chosen.is_none());
        }
    }

    #[test]
    fn palette_primitive_dispatch_and_cancel_never_restore_a_vanished_focus_target() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let profile = keymap::presets().remove(0);
        let mut panel = primitive_panel::PrimitivePanel::default();
        let mut palette_open = true;
        let mut query = "Create primitive".to_string();
        let mut selected = 0;
        let mut search_id = None;
        let cancelled = {
            let mut draw = |events: Vec<egui::Event>, focus_search: bool| {
                ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1000.0, 800.0),
                        )),
                        events,
                        focused: true,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            ui.label("Main editor");
                        });
                        // Match production ordering: primitive form before palette.
                        assert!(panel.show(ctx, 0).is_none());
                        if palette_open {
                            egui::Window::new("Commands").show(ctx, |ui| {
                                let controls = command_palette_contents(
                                    ui,
                                    &profile,
                                    &mut query,
                                    &mut selected,
                                    focus_search,
                                );
                                search_id = Some(controls.search.id);
                                if let Some(action) = controls.chosen {
                                    assert_eq!(action, Action::CreatePrimitive);
                                    panel.open = true;
                                    palette_open = false;
                                }
                                if controls.close {
                                    palette_open = false;
                                }
                            });
                            if !palette_open {
                                release_palette_focus(ctx);
                            }
                        }
                    },
                )
            };
            let _ = draw(Vec::new(), true);
            let _ = draw(
                vec![keyboard_event(Key::Enter, egui::Modifiers::NONE)],
                false,
            );
            assert_eq!(ctx.memory(|memory| memory.focused()), None);
            let _ = draw(Vec::new(), false);
            draw(
                vec![keyboard_event(Key::Escape, egui::Modifiers::NONE)],
                false,
            )
        };
        assert!(!panel.open);
        assert!(!palette_open);
        let tree = cancelled.platform_output.accesskit_update.unwrap();
        let vanished: egui::accesskit::NodeId = search_id.unwrap().value().into();
        assert_ne!(tree.focus, vanished);
        assert!(
            tree.nodes.iter().any(|(id, _)| *id == tree.focus),
            "cancel-frame accessibility focus must refer to an emitted node"
        );
    }

    #[test]
    fn first_launch_choice_survives_later_frame_acceptance_and_settings_reopen() {
        fn draw(
            ctx: &egui::Context,
            profiles: &[keymap::Profile],
            selected: &mut usize,
            events: Vec<egui::Event>,
        ) -> WelcomeControls {
            let mut controls = None;
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1000.0, 800.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    controls = Some(welcome_dialog(ctx, profiles, selected));
                },
            );
            controls.unwrap()
        }
        fn pointer(pos: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        }
        let profiles = keymap::presets();
        for target in 0..profiles.len() {
            for with_guide in [false, true] {
                let ctx = egui::Context::default();
                let mut selected = 0;
                let _ = draw(&ctx, &profiles, &mut selected, Vec::new());
                let controls = draw(&ctx, &profiles, &mut selected, Vec::new());
                let pos = controls.profiles[target].rect.center();
                let _ = draw(&ctx, &profiles, &mut selected, pointer(pos, true));
                let _ = draw(&ctx, &profiles, &mut selected, pointer(pos, false));
                assert_eq!(selected, target);
                let controls = draw(&ctx, &profiles, &mut selected, Vec::new());
                assert_eq!(selected, target, "choice must survive a later idle frame");
                let pos = if with_guide {
                    controls.guide.rect.center()
                } else {
                    controls.start.rect.center()
                };
                let _ = draw(&ctx, &profiles, &mut selected, pointer(pos, true));
                let controls = draw(&ctx, &profiles, &mut selected, pointer(pos, false));
                assert_eq!(controls.guide.clicked(), with_guide);
                assert_eq!(controls.start.clicked(), !with_guide);
                assert_eq!(selected, target);
                let directory = tempfile::tempdir().unwrap();
                let path = directory.path().join("settings.json");
                session::Preferences::new(&profiles[selected].navigation)
                    .save(&path)
                    .unwrap();
                assert_eq!(
                    session::Preferences::load(&path)
                        .unwrap()
                        .unwrap()
                        .keymap_preset,
                    profiles[target].navigation
                );
            }
        }
    }

    #[test]
    fn getting_started_uses_each_profiles_effective_shortcuts_and_navigation() {
        for mut profile in keymap::presets() {
            let rows = help_action_rows(&profile);
            let lookup = |name| rows.iter().find(|row| row.0 == name).unwrap().1.as_str();
            assert_eq!(
                lookup("Move"),
                if profile.navigation == "blender" {
                    "G"
                } else {
                    "W"
                }
            );
            assert_eq!(lookup("Loop cut"), "Ctrl+R [mesh]");
            assert_eq!(lookup("Save"), "Ctrl+S");
            assert_eq!(
                help_navigation(&profile),
                match profile.navigation.as_str() {
                    "max" => ("Alt + MMB", "MMB"),
                    "maya" => ("Alt + LMB", "Alt + MMB"),
                    _ => ("MMB", "Shift + MMB"),
                }
            );
            profile
                .bindings
                .iter_mut()
                .find(|binding| binding.action == Action::Move)
                .unwrap()
                .key = "T".into();
            assert_eq!(
                help_action_rows(&profile)
                    .iter()
                    .find(|row| row.0 == "Move")
                    .unwrap()
                    .1,
                "T"
            );
            profile
                .bindings
                .iter_mut()
                .find(|binding| binding.action == Action::Move)
                .unwrap()
                .key
                .clear();
            assert_eq!(
                help_action_rows(&profile)
                    .iter()
                    .find(|row| row.0 == "Move")
                    .unwrap()
                    .1,
                "Unbound"
            );
        }
    }

    #[test]
    fn getting_started_footer_accepts_pointer_and_keyboard_activation() {
        let ctx = egui::Context::default();
        let mut output = None;
        let mut frame = |events: Vec<egui::Event>| {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(600.0, 400.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        output = Some(help_controls(ui));
                    });
                },
            );
            output.take().unwrap()
        };
        let controls = frame(Vec::new());
        let target = controls.close.rect.center();
        let _ = frame(vec![
            egui::Event::PointerMoved(target),
            egui::Event::PointerButton {
                pos: target,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        assert!(frame(vec![egui::Event::PointerButton {
            pos: target,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }])
        .close
        .clicked());
        let controls = frame(Vec::new());
        controls.edit_shortcuts.request_focus();
        assert!(frame(vec![egui::Event::Key {
            key: Key::Enter,
            physical_key: Some(Key::Enter),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }])
        .edit_shortcuts
        .clicked());
        let controls = frame(Vec::new());
        controls.close.request_focus();
        assert!(frame(vec![egui::Event::Key {
            key: Key::Space,
            physical_key: Some(Key::Space),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }])
        .close
        .clicked());
    }

    #[test]
    fn transform_edit_policy_targets_base_or_current_pose_and_preserves_interpolation() {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Auto key".into(),
                size: 2.0,
            })
            .unwrap();
        scene
            .execute(Command::SetTransformKeyframe {
                object_id: ObjectId(1),
                keyframe: TransformKeyframe {
                    frame: 0.0,
                    transform: Transform::default(),
                    interpolation: Interpolation::Step,
                },
            })
            .unwrap();
        scene
            .execute(Command::SetTransformKeyframe {
                object_id: ObjectId(1),
                keyframe: TransformKeyframe {
                    frame: 10.0,
                    transform: Transform {
                        translation: [10.0, 0.0, 0.0],
                        ..Default::default()
                    },
                    interpolation: Interpolation::Linear,
                },
            })
            .unwrap();
        scene.execute(Command::SetFrame { frame: 5.0 }).unwrap();
        let pose = Transform {
            translation: [3.0, 4.0, 5.0],
            ..Default::default()
        };
        scene
            .execute(transform_edit_command(
                &scene,
                ObjectId(1),
                pose.clone(),
                false,
            ))
            .unwrap();
        assert_eq!(scene.object(ObjectId(1)).unwrap().transform, pose);
        assert_eq!(
            scene
                .object(ObjectId(1))
                .unwrap()
                .transform_at(5.0)
                .unwrap()
                .translation,
            [0.0, 0.0, 0.0]
        );

        scene
            .execute(transform_edit_command(
                &scene,
                ObjectId(1),
                Transform {
                    translation: [6.0, 7.0, 8.0],
                    ..Default::default()
                },
                true,
            ))
            .unwrap();
        let object = scene.object(ObjectId(1)).unwrap();
        let key = object
            .transform_keyframes
            .iter()
            .find(|keyframe| (keyframe.frame - 5.0).abs() < 1.0e-5)
            .unwrap();
        assert_eq!(key.interpolation, Interpolation::Linear);
        assert_eq!(key.transform.translation, [6.0, 7.0, 8.0]);
        assert_eq!(object.transform.translation, [3.0, 4.0, 5.0]);
        assert_eq!(
            object.transform_at(5.0).unwrap().translation,
            [6.0, 7.0, 8.0]
        );

        scene.execute(Command::SetFrame { frame: 0.0 }).unwrap();
        scene
            .execute(transform_edit_command(
                &scene,
                ObjectId(1),
                Transform {
                    translation: [9.0, 0.0, 0.0],
                    ..Default::default()
                },
                true,
            ))
            .unwrap();
        assert_eq!(
            scene
                .object(ObjectId(1))
                .unwrap()
                .transform_keyframes
                .iter()
                .find(|keyframe| keyframe.frame.abs() < 1.0e-5)
                .unwrap()
                .interpolation,
            Interpolation::Step
        );
    }

    #[test]
    fn selected_modifier_and_mask_drafts_use_atomic_save_and_keep_source_selection() {
        use ezee_core::ComponentId as Id;
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Native masks".into(),
                size: 2.0,
            })
            .unwrap();
        scene
            .execute(Command::SelectEdges {
                object_id: ObjectId(1),
                edges: vec![EdgeRef::new(Id(2), Id(6)).unwrap()],
            })
            .unwrap();
        let selection = serde_json::to_value(scene.selection()).unwrap();
        let command =
            selected_bevel_modifier_command(SelectionMode::Edge, scene.selection(), 0.2, 6, 0.7)
                .unwrap();
        scene.execute(command).unwrap();
        assert_eq!(serde_json::to_value(scene.selection()).unwrap(), selection);
        assert_eq!(scene.object(ObjectId(1)).unwrap().mesh.vertices.len(), 8);
        let before = scene.summary().unwrap();
        let Modifier::Bevel(mut draft) = scene.object(ObjectId(1)).unwrap().modifiers[0].clone()
        else {
            panic!("expected bevel")
        };
        draft.width = 0.3;
        draft.miter = MiterMode::Sharp;
        draft.clamp_overlap = true;
        let commands = vec![Command::SetModifier {
            object_id: ObjectId(1),
            modifier: Modifier::Bevel(draft),
        }];
        let dir = tempfile::tempdir().unwrap();
        assert!(session::save_document(
            &mut scene,
            commands.clone(),
            &dir.path().join("missing/masks.ezee")
        )
        .is_err());
        assert_eq!(scene.summary().unwrap(), before);
        let path = dir.path().join("masks.ezee");
        session::save_document(&mut scene, commands, &path).unwrap();
        let reopened = Scene::open(path).unwrap();
        assert_eq!(reopened.objects(), scene.objects());
        let Modifier::Bevel(saved) = &reopened.object(ObjectId(1)).unwrap().modifiers[0] else {
            panic!("expected bevel")
        };
        assert_eq!(saved.edge_mask, vec![EdgeRef::new(Id(2), Id(6)).unwrap()]);
        assert_eq!(saved.width, 0.3);
        assert_eq!(saved.segments, 6);
        assert_eq!(saved.profile, 0.7);
        assert_eq!(saved.miter, MiterMode::Sharp);
        assert!(saved.clamp_overlap);
        scene.undo().unwrap();
        assert_eq!(scene.digest().unwrap(), before["digest"]);
        scene
            .execute(Command::SelectVertices {
                object_id: ObjectId(1),
                vertex_ids: vec![Id(2), Id(6)],
            })
            .unwrap();
        let command =
            selected_bevel_modifier_command(SelectionMode::Vertex, scene.selection(), 0.2, 6, 0.7)
                .unwrap();
        assert!(
            matches!(command, Command::AddBevel { edge_mask, vertex_mask, segments: 1, profile: 0.5, .. } if edge_mask.is_empty() && vertex_mask == vec![Id(2), Id(6)])
        );
        assert!(selected_bevel_modifier_command(
            SelectionMode::Face,
            scene.selection(),
            0.2,
            1,
            0.5
        )
        .is_none());
        assert!(selected_bevel_modifier_command(
            SelectionMode::Edge,
            scene.selection(),
            0.2,
            1,
            0.5
        )
        .is_none());
    }

    #[test]
    fn bevel_routes_only_the_active_vertex_or_edge_selection() {
        let selection = ezee_core::Selection {
            active_object: Some(ObjectId(1)),
            vertices: vec![ezee_core::ComponentId(2), ezee_core::ComponentId(6)],
            edges: vec![
                EdgeRef::new(ezee_core::ComponentId(2), ezee_core::ComponentId(6)).unwrap(),
            ],
            faces: vec![ezee_core::ComponentId(10)],
        };
        assert!(
            matches!(bevel_command(SelectionMode::Vertex, &selection, 0.2, 4, 0.7), Some(Command::BevelVertices { vertex_ids, width, segments, profile, .. }) if vertex_ids == selection.vertices && width == 0.2 && segments == 1 && profile == 0.5)
        );
        assert!(
            matches!(bevel_command(SelectionMode::Edge, &selection, 0.3, 4, 0.7), Some(Command::BevelEdges { edges, width, segments, profile, .. }) if edges == selection.edges && width == 0.3 && segments == 4 && profile == 0.7)
        );
        for mode in [SelectionMode::Object, SelectionMode::Face] {
            assert!(bevel_command(mode, &selection, 0.2, 4, 0.5).is_none());
        }
        for mode in [SelectionMode::Vertex, SelectionMode::Edge] {
            assert!(bevel_command(mode, &ezee_core::Selection::default(), 0.2, 4, 0.5).is_none());
        }
    }

    #[test]
    fn bevel_boundary_modifier_builders_require_matching_masks_and_keep_corner_profiles() {
        let selection = ezee_core::Selection {
            active_object: Some(ObjectId(1)),
            vertices: vec![ezee_core::ComponentId(2)],
            edges: vec![
                EdgeRef::new(ezee_core::ComponentId(2), ezee_core::ComponentId(6)).unwrap(),
            ],
            ..Default::default()
        };
        assert!(matches!(
            selected_bevel_modifier_boundary_command(
                SelectionMode::Edge, &selection, 0.2, 4, 0.5, MiterMode::Sharp, true,
                None, BevelBoundaryMode::OpenInteriorEdges,
            ),
            Some(Command::AddBevelOptions {
                boundary_mode: BevelBoundaryMode::OpenInteriorEdges,
                miter: MiterMode::Sharp, edge_mask, vertex_mask, ..
            }) if edge_mask == selection.edges && vertex_mask.is_empty()
        ));
        let curve = crate::bevel_profile::rounded_profile(4, 0.7);
        assert!(matches!(
            selected_bevel_modifier_boundary_command(
                SelectionMode::Vertex, &selection, 0.2, 4, 0.7, MiterMode::Sharp, true,
                Some(&curve), BevelBoundaryMode::BoundaryVertices,
            ),
            Some(Command::AddBevelOptions {
                boundary_mode: BevelBoundaryMode::BoundaryVertices,
                miter: MiterMode::Auto, segments: 4, profile: 0.7,
                edge_mask, vertex_mask, profile_curve: Some(points), ..
            }) if edge_mask.is_empty() && vertex_mask == selection.vertices && points == curve
        ));
        for mode in [
            SelectionMode::Object,
            SelectionMode::Face,
            SelectionMode::Vertex,
        ] {
            assert!(selected_bevel_modifier_boundary_command(
                mode,
                &selection,
                0.2,
                4,
                0.5,
                MiterMode::Auto,
                false,
                None,
                BevelBoundaryMode::OpenInteriorEdges,
            )
            .is_none());
        }
        for mode in [
            SelectionMode::Object,
            SelectionMode::Face,
            SelectionMode::Edge,
        ] {
            assert!(selected_bevel_modifier_boundary_command(
                mode,
                &selection,
                0.2,
                4,
                0.5,
                MiterMode::Auto,
                false,
                None,
                BevelBoundaryMode::BoundaryVertices,
            )
            .is_none());
        }
    }

    #[test]
    fn bevel_option_builders_keep_legacy_defaults_and_vertex_mask_restrictions() {
        let selection = ezee_core::Selection {
            active_object: Some(ObjectId(1)),
            vertices: vec![ezee_core::ComponentId(2)],
            edges: vec![
                EdgeRef::new(ezee_core::ComponentId(2), ezee_core::ComponentId(6)).unwrap(),
            ],
            ..Default::default()
        };
        assert!(matches!(
            bevel_options_command(
                SelectionMode::Edge,
                &selection,
                0.2,
                4,
                0.5,
                MiterMode::Auto,
                false,
                None
            ),
            Some(Command::BevelEdges { .. })
        ));
        assert!(matches!(
            bevel_options_command(
                SelectionMode::Edge,
                &selection,
                0.2,
                4,
                0.5,
                MiterMode::Sharp,
                true,
                None
            ),
            Some(Command::BevelEdgesOptions {
                miter: MiterMode::Sharp,
                clamp_overlap: true,
                ..
            })
        ));
        assert!(
            matches!(selected_bevel_modifier_options_command(SelectionMode::Edge, &selection, 0.2, 4, 0.5, MiterMode::Patch, true, None), Some(Command::AddBevelOptions { miter: MiterMode::Patch, clamp_overlap: true, edge_mask, vertex_mask, .. }) if edge_mask == selection.edges && vertex_mask.is_empty())
        );
        assert!(
            matches!(selected_bevel_modifier_options_command(SelectionMode::Vertex, &selection, 0.2, 4, 0.7, MiterMode::Sharp, true, None), Some(Command::AddBevel { segments: 1, profile: 0.5, vertex_mask, .. }) if vertex_mask == selection.vertices)
        );
        let curve = [[1.0, 0.0], [0.2, 0.35], [0.0, 1.0]];
        assert!(matches!(
            bevel_options_command(SelectionMode::Edge, &selection, 0.2, 2, 0.5, MiterMode::Auto, false, Some(&curve)),
            Some(Command::BevelEdgesOptions { profile_curve: Some(points), .. }) if points == curve
        ));
        assert!(matches!(
            selected_bevel_modifier_options_command(SelectionMode::Edge, &selection, 0.2, 2, 0.5, MiterMode::Auto, false, Some(&curve)),
            Some(Command::AddBevelOptions { profile_curve: Some(points), .. }) if points == curve
        ));
        assert!(matches!(
            bevel_options_command(
                SelectionMode::Vertex,
                &selection,
                0.2,
                2,
                0.5,
                MiterMode::Sharp,
                true,
                Some(&curve)
            ),
            Some(Command::BevelVertices {
                segments: 1,
                profile: 0.5,
                ..
            })
        ));
        assert!(matches!(
            selected_bevel_modifier_options_command(
                SelectionMode::Vertex,
                &selection,
                0.2,
                2,
                0.5,
                MiterMode::Sharp,
                true,
                Some(&curve)
            ),
            Some(Command::AddBevel {
                segments: 1,
                profile: 0.5,
                ..
            })
        ));
        for mode in [SelectionMode::Object, SelectionMode::Face] {
            assert!(bevel_options_command(
                mode,
                &selection,
                0.2,
                4,
                0.5,
                MiterMode::Sharp,
                true,
                None
            )
            .is_none());
            assert!(selected_bevel_modifier_options_command(
                mode,
                &selection,
                0.2,
                4,
                0.5,
                MiterMode::Patch,
                true,
                None
            )
            .is_none());
        }
    }
    #[test]
    fn delete_routes_only_the_active_component_mode() {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Cube".into(),
                size: 2.0,
            })
            .unwrap();
        assert!(deletion_command(SelectionMode::Vertex, scene.selection()).is_none());
        assert!(deletion_command(SelectionMode::Edge, scene.selection()).is_none());
        assert!(deletion_command(SelectionMode::Face, scene.selection()).is_none());
        assert!(matches!(
            deletion_command(SelectionMode::Object, scene.selection()),
            Some(Command::Delete { .. })
        ));
        scene
            .execute(Command::SelectVertices {
                object_id: ObjectId(1),
                vertex_ids: vec![ezee_core::ComponentId(1)],
            })
            .unwrap();
        assert!(deletion_command(SelectionMode::Face, scene.selection()).is_none());
        let command = deletion_command(SelectionMode::Vertex, scene.selection()).unwrap();
        assert!(matches!(command, Command::DeleteVertices { .. }));
        scene.execute(command).unwrap();
        assert_eq!(scene.object(ObjectId(1)).unwrap().mesh.faces.len(), 3);
        scene.undo().unwrap();
        assert_eq!(scene.selection().vertices, vec![ezee_core::ComponentId(1)]);
        scene
            .execute(Command::SelectFaces {
                object_id: ObjectId(1),
                face_ids: vec![ezee_core::ComponentId(10)],
            })
            .unwrap();
        assert!(deletion_command(SelectionMode::Vertex, scene.selection()).is_none());
        assert!(matches!(
            deletion_command(SelectionMode::Face, scene.selection()),
            Some(Command::DeleteFaces { .. })
        ));
        scene
            .execute(Command::SelectEdges {
                object_id: ObjectId(1),
                edges: vec![
                    EdgeRef::new(ezee_core::ComponentId(1), ezee_core::ComponentId(2)).unwrap(),
                ],
            })
            .unwrap();
        assert!(matches!(
            deletion_command(SelectionMode::Edge, scene.selection()),
            Some(Command::DeleteEdges { .. })
        ));
    }
}
