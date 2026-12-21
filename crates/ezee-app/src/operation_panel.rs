//! Cached, disposable modeling previews use the same commands as Apply.
use crate::{
    bevel_boundary_options_command, interaction::SelectionMode, keymap::Action, EzeeApp, ACCENT,
};
use eframe::egui::{self, Color32, RichText, Stroke};
use ezee_core::{
    BevelBoundaryMode, BooleanBoxOperation, Command, CommandResult, EvaluationTarget, KnifeCut,
    KnifePoint, MiterMode, ObjectId, RolledRimSide, Scene, Selection, TransformChannels,
};

fn focus_outline(response: egui::Response) -> egui::Response {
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

fn named_button(response: egui::Response, label: &str) -> egui::Response {
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, response.enabled(), label)
    });
    focus_outline(response)
}

fn named_number(response: egui::Response, label: &str, value: f64) -> egui::Response {
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::drag_value(response.enabled(), value);
        info.label = Some(label.into());
        info
    });
    focus_outline(response)
}

fn named_slider(response: egui::Response, label: &str, value: f64) -> egui::Response {
    response.widget_info(|| egui::WidgetInfo::slider(response.enabled(), value, label));
    focus_outline(response)
}

fn named_checkbox(response: egui::Response, label: &str, checked: bool) -> egui::Response {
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

fn transform_channel_controls(ui: &mut egui::Ui, channels: &mut TransformChannels, verb: &str) {
    ui.label("Channels");
    ui.horizontal(|ui| {
        for (label, value) in [
            ("Translation", &mut channels.translation),
            ("Rotation", &mut channels.rotation),
            ("Scale", &mut channels.scale),
        ] {
            let response = ui.checkbox(value, label);
            named_checkbox(response, &format!("{verb} {label}"), *value);
        }
    });
    if channels.is_empty() {
        ui.colored_label(Color32::LIGHT_RED, "Select at least one transform channel.");
    }
}

fn named_text(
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

/// Keep preview/commit failures in stable live regions so a changed error is
/// announced without moving focus away from the parameter being corrected.
fn operation_error_control(
    ui: &mut egui::Ui,
    id: &str,
    context: &str,
    message: Option<&str>,
) -> egui::Response {
    let color = Color32::from_rgb(245, 120, 120);
    let text: egui::WidgetText = RichText::new(message.unwrap_or_default())
        .color(color)
        .into();
    let galley = text.into_galley(
        ui,
        Some(egui::TextWrapMode::Wrap),
        ui.available_width(),
        egui::TextStyle::Body,
    );
    let rect = if message.is_some() {
        ui.allocate_space(galley.size()).1
    } else {
        egui::Rect::from_min_size(ui.cursor().min, egui::Vec2::ZERO)
    };
    let response = ui.interact(rect, ui.make_persistent_id(id), egui::Sense::hover());
    ui.painter().galley(rect.min, galley, color);
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_role(egui::accesskit::Role::Alert);
        node.set_label(message.map_or_else(String::new, |message| format!("{context}: {message}")));
        node.clear_value();
        node.set_live(egui::accesskit::Live::Assertive);
        node.set_live_atomic();
    });
    response
}

fn operation_status_control(ui: &mut egui::Ui, id: &str, message: &str) -> egui::Response {
    let color = ACCENT;
    let text: egui::WidgetText = RichText::new(message).color(color).into();
    let galley = text.into_galley(
        ui,
        Some(egui::TextWrapMode::Wrap),
        ui.available_width(),
        egui::TextStyle::Body,
    );
    let rect = if message.is_empty() {
        egui::Rect::from_min_size(ui.cursor().min, egui::Vec2::ZERO)
    } else {
        ui.allocate_space(galley.size()).1
    };
    let response = ui.interact(rect, ui.make_persistent_id(id), egui::Sense::hover());
    ui.painter().galley(rect.min, galley, color);
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_role(egui::accesskit::Role::Status);
        node.set_label(message);
        node.clear_value();
        node.set_live(egui::accesskit::Live::Polite);
        node.set_live_atomic();
    });
    response
}

fn operation_window_id() -> egui::Id {
    egui::Id::new("modeling_operation")
}

fn operation_focus_state_id() -> egui::Id {
    egui::Id::new("modeling_operation_focus_state")
}

fn operation_focus_state(ctx: &egui::Context) -> (Option<egui::Id>, Option<egui::Id>) {
    ctx.data(|data| {
        data.get_temp::<(Option<egui::Id>, Option<egui::Id>)>(operation_focus_state_id())
            .unwrap_or_default()
    })
}

fn set_operation_focus_state(
    ctx: &egui::Context,
    return_focus: Option<egui::Id>,
    focused: Option<egui::Id>,
) {
    ctx.data_mut(|data| {
        data.insert_temp(operation_focus_state_id(), (return_focus, focused));
    });
}

fn clear_operation_focus_state(ctx: &egui::Context) {
    ctx.data_mut(|data| {
        data.remove::<(Option<egui::Id>, Option<egui::Id>)>(operation_focus_state_id());
    });
}

/// Used by the app's global shortcut gate before the operation panel renders.
pub(crate) fn operation_owns_keyboard_focus(ctx: &egui::Context) -> bool {
    let focused = ctx.memory(|memory| memory.focused()).or_else(|| {
        let (_, focused) = operation_focus_state(ctx);
        focused.filter(|id| ctx.memory(|memory| memory.had_focus_last_frame(*id)))
    });
    focused
        .and_then(|id| ctx.read_response(id))
        .is_some_and(|response| {
            response.layer_id == egui::LayerId::new(egui::Order::Middle, operation_window_id())
        })
}

fn begin_operation_focus(ctx: &egui::Context) -> (bool, bool) {
    let opening = ctx.data(|data| {
        data.get_temp::<(Option<egui::Id>, Option<egui::Id>)>(operation_focus_state_id())
            .is_none()
    });
    if opening {
        let return_focus = ctx.memory(|memory| memory.focused()).filter(|id| {
            ctx.read_response(*id).is_some_and(|response| {
                response.enabled() && response.layer_id.order == egui::Order::Background
            })
        });
        set_operation_focus_state(ctx, return_focus, None);
    }
    let owns_focus = operation_owns_keyboard_focus(ctx);
    let popup_open = ctx.memory(|memory| memory.any_popup_open());
    if owns_focus && popup_open && ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
        // egui clears focus before dismissing a popup. Keep its emitted parent
        // control focused so a following Escape can cancel the operation.
        if let Some(id) = operation_focus_state(ctx).1 {
            if ctx.read_response(id).is_some() {
                ctx.memory_mut(|memory| memory.request_focus(id));
            }
        }
    }
    let escape_closes = owns_focus
        && !popup_open
        && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    (opening, escape_closes)
}

fn finish_operation_focus(ctx: &egui::Context, closed: bool) {
    let (return_focus, _) = operation_focus_state(ctx);
    let focused = ctx.memory(|memory| memory.focused());
    let focused_here = focused.filter(|id| {
        ctx.read_response(*id).is_some_and(|response| {
            response.layer_id == egui::LayerId::new(egui::Order::Middle, operation_window_id())
        })
    });
    if closed {
        if let Some(id) = focused_here {
            ctx.memory_mut(|memory| memory.surrender_focus(id));
        }
        if focused.is_none() || focused_here.is_some() {
            if let Some(id) = return_focus.filter(|id| {
                ctx.read_response(*id).is_some_and(|response| {
                    response.enabled() && response.layer_id.order == egui::Order::Background
                })
            }) {
                ctx.memory_mut(|memory| memory.request_focus(id));
            }
        }
        clear_operation_focus_state(ctx);
    } else {
        set_operation_focus_state(ctx, return_focus, focused_here);
    }
}

fn operation_choice(
    ui: &mut egui::Ui,
    selected: bool,
    operation: OperationKind,
    focus: bool,
) -> egui::Response {
    let response = ui.selectable_label(selected, operation.label());
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::RadioButton,
            response.enabled(),
            selected,
            format!("Modeling operation: {}", operation.label()),
        )
    });
    if focus && selected {
        response.request_focus();
    }
    focus_outline(response)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperationKind {
    FillHoles,
    Triangulate,
    Quadrangulate,
    Knife,
    Extrude,
    Inset,
    LoopCut,
    EdgeSlide,
    Bevel,
    BevelAll,
    Dissolve,
    Detach,
    Attach,
    BooleanUnionDisjoint,
    BooleanBoxUnion,
    BooleanBoxIntersection,
    BooleanBoxDifference,
    FreezeTransforms,
    ResetTransforms,
    Bridge,
    ConnectEdges,
    ConnectBoundaryEdges,
    RollBoundaryEdge,
    Weld,
}

fn knife_point_controls(ui: &mut egui::Ui, index: usize, label: &str, point: &mut KnifePoint) {
    ui.push_id(label, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(label);
            let edge_mode = matches!(point, KnifePoint::Edge { .. });
            for (edge, text) in [(false, "Vertex"), (true, "Edge point")] {
                let response = ui.selectable_label(edge_mode == edge, text);
                response.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::WidgetType::RadioButton,
                        response.enabled(),
                        edge_mode == edge,
                        format!("Knife cut {} {label} {text}", index + 1),
                    )
                });
                if focus_outline(response).clicked() && edge != edge_mode {
                    *point = if edge {
                        KnifePoint::Edge {
                            edge: ezee_core::EdgeRef {
                                from: ezee_core::ComponentId(0),
                                to: ezee_core::ComponentId(0),
                            },
                            position: 0.5,
                        }
                    } else {
                        KnifePoint::Vertex {
                            vertex_id: ezee_core::ComponentId(0),
                        }
                    };
                }
            }
        });
        match point {
            KnifePoint::Vertex { vertex_id } => {
                let label_response = ui.label("Vertex ID");
                named_number(
                    ui.add(egui::DragValue::new(&mut vertex_id.0))
                        .labelled_by(label_response.id),
                    &format!("Knife cut {} {label} vertex ID", index + 1),
                    vertex_id.0 as f64,
                );
            }
            KnifePoint::Edge { edge, position } => {
                for (name, value) in [
                    ("Edge vertex A ID", &mut edge.from.0),
                    ("Edge vertex B ID", &mut edge.to.0),
                ] {
                    let label_response = ui.label(name);
                    named_number(
                        ui.add(egui::DragValue::new(value))
                            .labelled_by(label_response.id),
                        &format!("Knife cut {} {label} {name}", index + 1),
                        *value as f64,
                    );
                }
                let label_response = ui.label("Canonical edge position");
                named_number(
                    ui.add(egui::DragValue::new(position).speed(0.001))
                        .labelled_by(label_response.id),
                    &format!("Knife cut {} {label} edge position", index + 1),
                    f64::from(*position),
                );
            }
        }
    });
}

pub(crate) fn bevel_option_controls(
    ui: &mut egui::Ui,
    miter: &mut MiterMode,
    clamp_overlap: &mut bool,
) {
    let miter_combo = egui::ComboBox::from_label("Miter")
        .selected_text(match miter {
            MiterMode::Auto => "Auto",
            MiterMode::Patch => "Patch",
            MiterMode::Sharp => "Sharp",
        })
        .show_ui(ui, |ui| {
            focus_outline(ui.selectable_value(miter, MiterMode::Auto, "Auto"));
            focus_outline(ui.selectable_value(miter, MiterMode::Patch, "Patch"));
            focus_outline(ui.selectable_value(miter, MiterMode::Sharp, "Sharp"));
        });
    focus_outline(miter_combo.response);
    named_checkbox(
        ui.checkbox(clamp_overlap, "Clamp overlap"),
        "Clamp bevel overlap",
        *clamp_overlap,
    );
    ui.small("Auto uses a corner patch. Sharp meets bevel planes when valid; Patch keeps the corner face. Clamp reduces width to fit supported corners.");
}

pub(crate) fn bevel_boundary_controls(ui: &mut egui::Ui, mode: &mut BevelBoundaryMode) {
    let boundary_combo = egui::ComboBox::from_label("Boundary mode")
        .selected_text(match mode {
            BevelBoundaryMode::ClosedOnly => "Closed only",
            BevelBoundaryMode::OpenInteriorEdges => "Open interior edges",
            BevelBoundaryMode::BoundaryVertices => "Boundary corners",
        })
        .show_ui(ui, |ui| {
            focus_outline(ui.selectable_value(mode, BevelBoundaryMode::ClosedOnly, "Closed only"));
            focus_outline(ui.selectable_value(
                mode,
                BevelBoundaryMode::OpenInteriorEdges,
                "Open interior edges",
            ));
            focus_outline(ui.selectable_value(
                mode,
                BevelBoundaryMode::BoundaryVertices,
                "Boundary corners",
            ));
        });
    focus_outline(boundary_combo.response);
    ui.small("Closed only preserves the traditional bevel. Open interior edges and boundary corners operate on selected components of an open mesh.");
}

/// Draw the explicit object selectors used by the conservative Boolean panel.
/// Keeping this as a small, labelled widget group makes the target/operand
/// semantics testable without constructing the GPU-backed application shell.
pub(crate) fn boolean_object_controls(
    ui: &mut egui::Ui,
    candidates: &[(ObjectId, String, bool)],
    target: &mut Option<ObjectId>,
    operand: &mut Option<ObjectId>,
    fallback_target: Option<ObjectId>,
) {
    let selected_target = target.or(fallback_target);
    let target_label = candidates
        .iter()
        .find(|(id, _, _)| Some(*id) == selected_target)
        .map_or_else(
            || "Choose target".to_owned(),
            |(id, name, hidden)| {
                format!(
                    "{} (#{}){}",
                    name,
                    id.0,
                    if *hidden { " [hidden]" } else { "" }
                )
            },
        );
    let target_combo = egui::ComboBox::from_label("Target object")
        .selected_text(target_label)
        .show_ui(ui, |ui| {
            for (id, name, hidden) in candidates {
                let label = format!(
                    "{} (#{}){}",
                    name,
                    id.0,
                    if *hidden { " [hidden]" } else { "" }
                );
                if focus_outline(ui.selectable_value(target, Some(*id), label)).changed()
                    && *operand == Some(*id)
                {
                    *operand = None;
                }
            }
        });
    focus_outline(target_combo.response);
    let operand_label = candidates
        .iter()
        .find(|(id, _, _)| Some(*id) == *operand)
        .map_or_else(
            || "Choose operand".to_owned(),
            |(id, name, hidden)| {
                format!(
                    "{} (#{}){}",
                    name,
                    id.0,
                    if *hidden { " [hidden]" } else { "" }
                )
            },
        );
    let operand_combo = egui::ComboBox::from_label("Operand object")
        .selected_text(operand_label)
        .show_ui(ui, |ui| {
            for (id, name, hidden) in candidates {
                if Some(*id) == target.or(fallback_target) {
                    continue;
                }
                let label = format!(
                    "{} (#{}){}",
                    name,
                    id.0,
                    if *hidden { " [hidden]" } else { "" }
                );
                focus_outline(ui.selectable_value(operand, Some(*id), label));
            }
        });
    focus_outline(operand_combo.response);
    if operand.is_none() {
        operation_status_control(
            ui,
            "boolean_operand_hint",
            "Choose one separate operand object.",
        );
    }
}

pub(crate) fn modeling_result_feedback(results: &[CommandResult]) -> String {
    results
        .iter()
        .find_map(|result| {
            if let CommandResult::BevelApplied {
                requested_width,
                effective_width,
                clamped,
                ..
            } = result
            {
                Some(if *clamped {
                    format!("Width clamped: {requested_width:.6} to {effective_width:.6} m")
                } else {
                    format!("Effective bevel width {effective_width:.6} m")
                })
            } else if let CommandResult::ObjectDetached {
                object_id,
                copied,
                source_removed,
                ..
            } = result
            {
                Some(format!(
                    "{} faces into object #{}{}",
                    if *copied { "Copied" } else { "Detached" },
                    object_id.0,
                    if *source_removed {
                        "; emptied source removed"
                    } else {
                        ""
                    }
                ))
            } else if let CommandResult::ObjectsAttached {
                object_id,
                removed_object_ids,
                baked,
                ..
            } = result
            {
                Some(format!(
                    "Attached {} object(s) into #{}{}",
                    removed_object_ids.len(),
                    object_id.0,
                    if *baked {
                        "; evaluated snapshot baked"
                    } else {
                        ""
                    }
                ))
            } else if let CommandResult::TransformsFrozen {
                modifier_id,
                animation_baked,
                ..
            } = result
            {
                Some(format!(
                    "{}{}",
                    modifier_id.map_or_else(
                        || "Transform already identity".to_owned(),
                        |id| format!("World pose retained by XForm #{}", id.0),
                    ),
                    if *animation_baked {
                        "; transform animation sampled and cleared"
                    } else {
                        ""
                    }
                ))
            } else if let CommandResult::TransformChannelsFrozen {
                modifier_ids,
                animation_baked,
                ..
            } = result
            {
                Some(format!(
                    "Selected channels frozen; world pose retained by {} XForm modifier(s){}",
                    modifier_ids.len(),
                    if *animation_baked {
                        "; transform animation sampled and cleared"
                    } else {
                        ""
                    },
                ))
            } else if let CommandResult::TransformChannelsReset {
                animation_cleared, ..
            } = result
            {
                Some(format!(
                    "Selected transform channels reset{}",
                    if *animation_cleared {
                        "; transform animation cleared"
                    } else {
                        ""
                    },
                ))
            } else if let CommandResult::TransformsReset {
                animation_cleared, ..
            } = result
            {
                Some(format!(
                    "Object transform reset to identity{}",
                    if *animation_cleared {
                        "; transform animation cleared"
                    } else {
                        ""
                    }
                ))
            } else if let CommandResult::BooleanBoxesApplied {
                target_object_id,
                removed_object_id,
                mesh,
                ..
            } = result
            {
                Some(format!(
                    "Retained target #{}; removed operand #{}; volume {:.4}; {} faces",
                    target_object_id.0, removed_object_id.0, mesh.volume, mesh.faces
                ))
            } else if let CommandResult::BooleanUnionApplied {
                target_object_id,
                removed_object_id,
            } = result
            {
                Some(format!(
                    "Retained target #{}; removed operand #{}",
                    target_object_id.0, removed_object_id.0
                ))
            } else {
                None
            }
        })
        .unwrap_or_default()
}

impl OperationKind {
    fn is_boolean(self) -> bool {
        matches!(
            self,
            Self::BooleanUnionDisjoint
                | Self::BooleanBoxUnion
                | Self::BooleanBoxIntersection
                | Self::BooleanBoxDifference
        )
    }

    fn label(self) -> &'static str {
        match self {
            Self::FillHoles => "Fill holes",
            Self::Triangulate => "Triangulate faces",
            Self::Quadrangulate => "Tris to Quads",
            Self::Knife => "Knife / Cut",
            Self::Extrude => "Extrude",
            Self::Inset => "Inset",
            Self::LoopCut => "Loop cut",
            Self::EdgeSlide => "Slide edges",
            Self::Bevel => "Bevel selection",
            Self::BevelAll => "Bevel all edges",
            Self::Dissolve => "Dissolve selection",
            Self::Detach => "Detach faces",
            Self::Attach => "Attach objects",
            Self::BooleanUnionDisjoint => "Boolean union (disjoint)",
            Self::BooleanBoxUnion => "Box union",
            Self::BooleanBoxIntersection => "Box intersection",
            Self::BooleanBoxDifference => "Box difference",
            Self::FreezeTransforms => "Freeze transforms",
            Self::ResetTransforms => "Reset transforms",
            Self::Bridge => "Bridge edge loops",
            Self::ConnectEdges => "Connect selected edges",
            Self::ConnectBoundaryEdges => "Connect boundary edges",
            Self::RollBoundaryEdge => "Roll boundary edge",
            Self::Weld => "Weld by distance",
        }
    }

    fn selection_hint(self) -> &'static str {
        match self {
            Self::FillHoles => "Select complete planar boundary loops in Edge mode.",
            Self::Triangulate => "Select one or more source faces in Face mode.",
            Self::Quadrangulate => "Select at least two source triangles in Face mode.",
            Self::Knife => "Pick two source face boundary points or enter an explicit cut below.",
            Self::Extrude | Self::Inset => "Select one or more faces in Face mode.",
            Self::LoopCut => "Select exactly one seed edge in Edge mode.",
            Self::EdgeSlide => {
                "Select complete quad edge loops or chains ending at two boundaries in Edge mode."
            }
            Self::Bevel => "Select vertices in Vertex mode or edges in Edge mode.",
            Self::BevelAll => "Select an object in Object or Edge mode.",
            Self::Dissolve => "Select vertices in Vertex mode or edges in Edge mode.",
            Self::Detach => "Select source faces in Face mode to detach or copy.",
            Self::Attach => "Choose a target in Object mode and check one or more source objects.",
            Self::BooleanUnionDisjoint => "Choose a target in Object mode and select one separate closed solid as the operand.",
            Self::BooleanBoxUnion | Self::BooleanBoxIntersection | Self::BooleanBoxDifference => "Choose two axis-aligned box solids in Object mode. Difference subtracts the operand from the target.",
            Self::FreezeTransforms => "Select one object in Object mode; Freeze keeps its world pose with an editable XForm.",
            Self::ResetTransforms => "Select one object in Object mode; Reset returns its object transform to identity.",
            Self::Bridge => "Select two complete boundary loops in Edge mode.",
            Self::ConnectEdges => "Select at least two source edges in Edge mode. Each cut face needs exactly two selected edges.",
            Self::ConnectBoundaryEdges => "Select exactly two source boundary edges in Edge mode.",
            Self::RollBoundaryEdge => "In Edge mode, select one outer edge of a single planar face.",
            Self::Weld => "Select at least two vertices in Vertex mode.",
        }
    }
}

fn parameter_scroll(
    ui: &mut egui::Ui,
    screen_height: f32,
    controls: impl FnOnce(&mut egui::Ui),
) -> egui::scroll_area::ScrollAreaOutput<()> {
    egui::ScrollArea::vertical()
        .id_salt("operation_parameters")
        .max_height(operation_parameter_height(screen_height))
        .show(ui, controls)
}

fn operation_parameter_height(screen_height: f32) -> f32 {
    (screen_height - 470.0).max(220.0)
}

fn commit_buttons(ui: &mut egui::Ui, enabled: bool) -> (bool, bool, bool, egui::Rect) {
    let mut apply = false;
    let mut reset = false;
    let mut close = false;
    let response = ui.horizontal(|ui| {
        apply = named_button(
            ui.add_enabled(enabled, egui::Button::new("Apply")),
            "Apply modeling operation",
        )
        .clicked();
        reset = named_button(ui.button("Reset values"), "Reset operation values").clicked();
        close = named_button(ui.button("Cancel / Close"), "Cancel and close operation").clicked();
    });
    (apply, reset, close, response.response.rect)
}

#[derive(Clone, Debug, PartialEq)]
pub struct OperationParameters {
    pub fill_triangulate: bool,
    pub fill_material_slot: Option<u32>,
    pub extrude: f32,
    pub extrude_individual: bool,
    pub extrude_use_direction: bool,
    pub extrude_direction: [f32; 3],
    pub inset: f32,
    pub inset_percentage: bool,
    pub inset_individual: bool,
    pub loop_position: f32,
    pub loop_count: u32,
    pub loop_slide: f32,
    pub loop_use_offset: bool,
    pub loop_offset: f32,
    pub edge_slide_factor: f32,
    pub bevel_width: f32,
    pub bevel_segments: u32,
    pub bevel_profile: f32,
    pub bevel_profile_curve: Option<Vec<[f32; 2]>>,
    pub bevel_miter: MiterMode,
    pub bevel_clamp_overlap: bool,
    pub bevel_boundary_mode: BevelBoundaryMode,
    pub bridge_spans: u32,
    pub bridge_twist: i32,
    pub bridge_taper: f32,
    pub rim_radius: f32,
    pub rim_segments: u32,
    pub rim_side: RolledRimSide,
    pub connect_segments: u32,
    pub connect_slide: f32,
    pub knife_cuts: Vec<KnifeCut>,
    pub weld_distance: f32,
    pub detach_name: String,
    pub detach_copy: bool,
    pub attach_target: Option<ObjectId>,
    pub attach_sources: Vec<ObjectId>,
    pub attach_bake_evaluated: bool,
    pub attach_evaluation_target: EvaluationTarget,
    pub boolean_target: Option<ObjectId>,
    pub boolean_operand: Option<ObjectId>,
    pub freeze_bake_animation: bool,
    pub reset_clear_animation: bool,
    pub freeze_channels: TransformChannels,
    pub reset_channels: TransformChannels,
}

pub struct ModelingPreview {
    pub enabled: bool,
    pub scene: Option<Scene>,
    pub error: Option<String>,
    pub feedback: String,
    key: String,
}

impl Default for ModelingPreview {
    fn default() -> Self {
        Self {
            enabled: true,
            scene: None,
            error: None,
            feedback: String::new(),
            key: String::new(),
        }
    }
}

impl ModelingPreview {
    pub fn clear(&mut self) {
        self.scene = None;
        self.error = None;
        self.feedback.clear();
        self.key.clear();
    }

    pub fn update(&mut self, source: &Scene, command: Option<Command>, blocked: bool) {
        let Some(command) = command.filter(|_| self.enabled && !blocked) else {
            self.clear();
            return;
        };
        let key = format!(
            "{}:{}:{}:{}",
            source.project_id,
            source.revision,
            source.current_frame.to_bits(),
            serde_json::to_string(&command).unwrap_or_default()
        );
        if key == self.key {
            return;
        }
        self.key = key;
        match source.preview_commands_with_results(vec![command]) {
            Ok((scene, results)) => {
                self.scene = Some(scene);
                self.error = None;
                self.feedback = modeling_result_feedback(&results);
            }
            Err(error) => {
                // Never leave a previous valid preview on screen after invalid input.
                self.scene = None;
                self.error = Some(error.to_string());
                self.feedback.clear();
            }
        }
    }
}

impl Default for OperationParameters {
    fn default() -> Self {
        Self {
            fill_triangulate: false,
            fill_material_slot: None,
            extrude: 0.4,
            extrude_individual: false,
            extrude_use_direction: false,
            extrude_direction: [0.0, 0.0, 1.0],
            inset: 0.2,
            inset_percentage: false,
            inset_individual: true,
            loop_position: 0.5,
            loop_count: 1,
            loop_slide: 0.0,
            loop_use_offset: false,
            loop_offset: 0.0,
            edge_slide_factor: 0.0,
            bevel_width: 0.1,
            bevel_segments: 4,
            bevel_profile: 0.5,
            bevel_profile_curve: None,
            bevel_miter: MiterMode::Auto,
            bevel_clamp_overlap: false,
            bevel_boundary_mode: BevelBoundaryMode::ClosedOnly,
            bridge_spans: 1,
            bridge_twist: 0,
            bridge_taper: 1.0,
            rim_radius: 0.1,
            rim_segments: 4,
            rim_side: RolledRimSide::AlongNormal,
            connect_segments: 1,
            connect_slide: 0.0,
            knife_cuts: Vec::new(),
            weld_distance: 0.001,
            detach_name: "Detached faces".into(),
            detach_copy: false,
            attach_target: None,
            attach_sources: Vec::new(),
            attach_bake_evaluated: false,
            attach_evaluation_target: EvaluationTarget::Viewport,
            boolean_target: None,
            boolean_operand: None,
            freeze_bake_animation: false,
            reset_clear_animation: false,
            freeze_channels: TransformChannels::default(),
            reset_channels: TransformChannels::default(),
        }
    }
}

impl OperationParameters {
    pub fn loop_command(&self, seed: crate::loop_cut_interaction::Seed) -> Command {
        if self.loop_use_offset {
            Command::LoopCutOffset {
                object_id: seed.object_id,
                edge: seed.edge,
                count: self.loop_count,
                offset: self.loop_offset,
            }
        } else if self.loop_count == 1 {
            Command::LoopCut {
                object_id: seed.object_id,
                edge: seed.edge,
                position: self.loop_position,
            }
        } else {
            Command::LoopCutMultiple {
                object_id: seed.object_id,
                edge: seed.edge,
                count: self.loop_count,
                slide: self.loop_slide,
            }
        }
    }

    /// The pointer slides the group's center in source seed-edge space, even
    /// when each crossed edge receives an absolute local-distance offset.
    pub fn loop_center(
        &self,
        scene: &Scene,
        seed: Option<crate::loop_cut_interaction::Seed>,
    ) -> f32 {
        if self.loop_use_offset {
            seed.and_then(|seed| seed.length(scene))
                .map_or(0.5, |length| 0.5 + self.loop_offset / length)
        } else if self.loop_count == 1 {
            self.loop_position
        } else {
            0.5 + self.loop_slide / (self.loop_count + 1) as f32
        }
    }

    pub fn set_loop_center(
        &mut self,
        scene: &Scene,
        seed: Option<crate::loop_cut_interaction::Seed>,
        center: f32,
    ) {
        if self.loop_use_offset {
            if let Some(length) = seed.and_then(|seed| seed.length(scene)) {
                self.loop_offset = (center - 0.5) * length;
            }
        } else if self.loop_count == 1 {
            self.loop_position = center.clamp(0.01, 0.99);
        } else {
            self.loop_slide = ((center - 0.5) * (self.loop_count + 1) as f32).clamp(-0.99, 0.99);
        }
    }

    fn reset(&mut self, operation: OperationKind) {
        let defaults = Self::default();
        match operation {
            OperationKind::FillHoles => {
                self.fill_triangulate = defaults.fill_triangulate;
                self.fill_material_slot = defaults.fill_material_slot;
            }
            OperationKind::Triangulate
            | OperationKind::Quadrangulate
            | OperationKind::Dissolve
            | OperationKind::ConnectBoundaryEdges => {}
            OperationKind::RollBoundaryEdge => {
                self.rim_radius = defaults.rim_radius;
                self.rim_segments = defaults.rim_segments;
                self.rim_side = defaults.rim_side;
            }
            OperationKind::ConnectEdges => {
                self.connect_segments = defaults.connect_segments;
                self.connect_slide = defaults.connect_slide;
            }
            OperationKind::Knife => self.knife_cuts.clear(),
            OperationKind::Detach => {
                self.detach_name = defaults.detach_name;
                self.detach_copy = defaults.detach_copy;
            }
            OperationKind::Attach => {
                self.attach_target = defaults.attach_target;
                self.attach_sources = defaults.attach_sources;
                self.attach_bake_evaluated = defaults.attach_bake_evaluated;
                self.attach_evaluation_target = defaults.attach_evaluation_target;
            }
            OperationKind::BooleanUnionDisjoint
            | OperationKind::BooleanBoxUnion
            | OperationKind::BooleanBoxIntersection
            | OperationKind::BooleanBoxDifference => {
                self.boolean_target = defaults.boolean_target;
                self.boolean_operand = defaults.boolean_operand;
            }
            OperationKind::FreezeTransforms => {
                self.freeze_bake_animation = defaults.freeze_bake_animation;
                self.freeze_channels = defaults.freeze_channels;
            }
            OperationKind::ResetTransforms => {
                self.reset_clear_animation = defaults.reset_clear_animation;
                self.reset_channels = defaults.reset_channels;
            }
            OperationKind::Extrude => {
                self.extrude = defaults.extrude;
                self.extrude_individual = defaults.extrude_individual;
                self.extrude_use_direction = defaults.extrude_use_direction;
                self.extrude_direction = defaults.extrude_direction;
            }
            OperationKind::Inset => {
                self.inset = defaults.inset;
                self.inset_percentage = defaults.inset_percentage;
                self.inset_individual = defaults.inset_individual;
            }
            OperationKind::LoopCut => {
                self.loop_position = defaults.loop_position;
                self.loop_count = defaults.loop_count;
                self.loop_slide = defaults.loop_slide;
                self.loop_use_offset = defaults.loop_use_offset;
                self.loop_offset = defaults.loop_offset;
            }
            OperationKind::EdgeSlide => self.edge_slide_factor = defaults.edge_slide_factor,
            OperationKind::Bevel | OperationKind::BevelAll => {
                self.bevel_width = defaults.bevel_width;
                self.bevel_segments = defaults.bevel_segments;
                self.bevel_profile = defaults.bevel_profile;
                self.bevel_profile_curve = defaults.bevel_profile_curve;
                self.bevel_miter = defaults.bevel_miter;
                self.bevel_clamp_overlap = defaults.bevel_clamp_overlap;
                self.bevel_boundary_mode = defaults.bevel_boundary_mode;
            }
            OperationKind::Bridge => {
                self.bridge_spans = defaults.bridge_spans;
                self.bridge_twist = defaults.bridge_twist;
                self.bridge_taper = defaults.bridge_taper;
            }
            OperationKind::Weld => self.weld_distance = defaults.weld_distance,
        }
    }

    pub fn command(
        &self,
        operation: OperationKind,
        mode: SelectionMode,
        selection: &Selection,
    ) -> Result<Command, String> {
        if matches!(operation, OperationKind::Bevel | OperationKind::BevelAll) {
            match self.bevel_boundary_mode {
                BevelBoundaryMode::OpenInteriorEdges
                    if operation == OperationKind::BevelAll || mode != SelectionMode::Edge =>
                {
                    return Err("Open interior edges requires a selected edge mask in Edge mode. Use Bevel selection.".into());
                }
                BevelBoundaryMode::BoundaryVertices
                    if operation == OperationKind::BevelAll || mode != SelectionMode::Vertex =>
                {
                    return Err("Boundary corners requires selected vertices in Vertex mode. Use Bevel selection.".into());
                }
                _ => {}
            }
        }
        if operation.is_boolean() {
            if mode != SelectionMode::Object {
                return Err(operation.selection_hint().to_string());
            }
            let target_object_id = self
                .boolean_target
                .or(selection.active_object)
                .ok_or_else(|| operation.selection_hint().to_string())?;
            let operand_object_id = self
                .boolean_operand
                .ok_or_else(|| operation.selection_hint().to_string())?;
            if target_object_id == operand_object_id {
                return Err("Boolean union target and operand must be distinct objects.".into());
            }
            return Ok(match operation {
                OperationKind::BooleanUnionDisjoint => Command::BooleanUnionDisjoint {
                    target_object_id,
                    operand_object_id,
                },
                _ => Command::BooleanBoxes {
                    target_object_id,
                    operand_object_id,
                    operation: match operation {
                        OperationKind::BooleanBoxUnion => BooleanBoxOperation::Union,
                        OperationKind::BooleanBoxIntersection => BooleanBoxOperation::Intersection,
                        OperationKind::BooleanBoxDifference => BooleanBoxOperation::Difference,
                        _ => unreachable!(),
                    },
                },
            });
        }
        let object_id = selection
            .active_object
            .ok_or_else(|| operation.selection_hint().to_string())?;
        let command = match operation {
            OperationKind::FillHoles
                if mode == SelectionMode::Edge && selection.edges.len() >= 3 =>
            {
                Some(Command::FillHoles {
                    object_id,
                    edges: selection.edges.clone(),
                    triangulate: self.fill_triangulate,
                    material_slot: self.fill_material_slot,
                })
            }
            OperationKind::Triangulate
                if mode == SelectionMode::Face && !selection.faces.is_empty() =>
            {
                Some(Command::TriangulateFaces {
                    object_id,
                    face_ids: selection.faces.clone(),
                })
            }
            OperationKind::Quadrangulate
                if mode == SelectionMode::Face && selection.faces.len() >= 2 =>
            {
                Some(Command::QuadrangulateFaces {
                    object_id,
                    face_ids: selection.faces.clone(),
                })
            }
            OperationKind::Knife if !self.knife_cuts.is_empty() => Some(Command::Knife {
                object_id,
                cuts: self.knife_cuts.clone(),
            }),
            OperationKind::Detach if mode == SelectionMode::Face && !selection.faces.is_empty() => {
                Some(Command::DetachFaces {
                    object_id,
                    face_ids: selection.faces.clone(),
                    name: self.detach_name.clone(),
                    copy: self.detach_copy,
                })
            }
            OperationKind::Attach
                if mode == SelectionMode::Object && !self.attach_sources.is_empty() =>
            {
                Some(Command::AttachObjects {
                    target_object_id: self.attach_target.unwrap_or(object_id),
                    object_ids: self.attach_sources.clone(),
                    bake_evaluated: self.attach_bake_evaluated,
                    evaluation_target: self.attach_evaluation_target,
                })
            }
            OperationKind::FreezeTransforms if mode == SelectionMode::Object => {
                Some(if self.freeze_channels.is_all() {
                    Command::FreezeTransforms {
                        object_id,
                        bake_animation: self.freeze_bake_animation,
                    }
                } else {
                    Command::FreezeTransformChannels {
                        object_id,
                        channels: self.freeze_channels,
                        bake_animation: self.freeze_bake_animation,
                    }
                })
            }
            OperationKind::ResetTransforms if mode == SelectionMode::Object => {
                Some(if self.reset_channels.is_all() {
                    Command::ResetTransforms {
                        object_id,
                        clear_animation: self.reset_clear_animation,
                    }
                } else {
                    Command::ResetTransformChannels {
                        object_id,
                        channels: self.reset_channels,
                        clear_animation: self.reset_clear_animation,
                    }
                })
            }
            OperationKind::Extrude
                if mode == SelectionMode::Face && !selection.faces.is_empty() =>
            {
                Some(if self.extrude_individual || self.extrude_use_direction {
                    Command::ExtrudeOptions {
                        object_id,
                        face_ids: selection.faces.clone(),
                        distance: self.extrude,
                        individual: self.extrude_individual,
                        direction: self.extrude_use_direction.then_some(self.extrude_direction),
                    }
                } else {
                    Command::Extrude {
                        object_id,
                        face_ids: selection.faces.clone(),
                        distance: self.extrude,
                    }
                })
            }
            OperationKind::Inset if mode == SelectionMode::Face && !selection.faces.is_empty() => {
                Some(if self.inset_percentage || !self.inset_individual {
                    Command::InsetOptions {
                        object_id,
                        face_ids: selection.faces.clone(),
                        amount: self.inset,
                        percentage: self.inset_percentage,
                        individual: self.inset_individual,
                    }
                } else {
                    Command::Inset {
                        object_id,
                        face_ids: selection.faces.clone(),
                        amount: self.inset,
                    }
                })
            }
            OperationKind::LoopCut if mode == SelectionMode::Edge && selection.edges.len() == 1 => {
                Some(self.loop_command(crate::loop_cut_interaction::Seed {
                    object_id,
                    edge: selection.edges[0],
                }))
            }
            OperationKind::EdgeSlide
                if mode == SelectionMode::Edge && !selection.edges.is_empty() =>
            {
                Some(Command::SlideEdges {
                    object_id,
                    edges: selection.edges.clone(),
                    factor: self.edge_slide_factor,
                })
            }
            OperationKind::Bevel => bevel_boundary_options_command(
                mode,
                selection,
                self.bevel_width,
                self.bevel_segments,
                self.bevel_profile,
                self.bevel_miter,
                self.bevel_clamp_overlap,
                self.bevel_profile_curve.as_deref(),
                self.bevel_boundary_mode,
            ),
            OperationKind::BevelAll
                if matches!(mode, SelectionMode::Object | SelectionMode::Edge) =>
            {
                Some(
                    if self.bevel_miter == MiterMode::Auto
                        && !self.bevel_clamp_overlap
                        && self.bevel_profile_curve.is_none()
                    {
                        Command::Bevel {
                            object_id,
                            width: self.bevel_width,
                            segments: self.bevel_segments,
                            profile: self.bevel_profile,
                        }
                    } else {
                        Command::BevelOptions {
                            object_id,
                            width: self.bevel_width,
                            segments: self.bevel_segments,
                            profile: self.bevel_profile,
                            miter: self.bevel_miter,
                            clamp_overlap: self.bevel_clamp_overlap,
                            profile_curve: self.bevel_profile_curve.clone(),
                        }
                    },
                )
            }
            OperationKind::Dissolve
                if mode == SelectionMode::Edge && !selection.edges.is_empty() =>
            {
                Some(Command::DissolveEdges {
                    object_id,
                    edges: selection.edges.clone(),
                })
            }
            OperationKind::Dissolve
                if mode == SelectionMode::Vertex && !selection.vertices.is_empty() =>
            {
                Some(Command::DissolveVertices {
                    object_id,
                    vertex_ids: selection.vertices.clone(),
                })
            }
            OperationKind::ConnectEdges
                if mode == SelectionMode::Edge && selection.edges.len() >= 2 =>
            {
                Some(Command::ConnectEdges {
                    object_id,
                    edges: selection.edges.clone(),
                    segments: self.connect_segments,
                    slide: self.connect_slide,
                })
            }
            OperationKind::RollBoundaryEdge
                if mode == SelectionMode::Edge && selection.edges.len() == 1 =>
            {
                Some(Command::RollBoundaryEdge {
                    object_id,
                    edge: selection.edges[0],
                    radius: self.rim_radius,
                    segments: self.rim_segments,
                    side: self.rim_side,
                })
            }
            OperationKind::ConnectBoundaryEdges
                if mode == SelectionMode::Edge && selection.edges.len() == 2 =>
            {
                Some(Command::ConnectBoundaryEdges {
                    object_id,
                    edges: selection.edges.clone(),
                })
            }
            OperationKind::Bridge if mode == SelectionMode::Edge && selection.edges.len() >= 6 => {
                Some(Command::BridgeEdgeLoops {
                    object_id,
                    edges: selection.edges.clone(),
                    spans: self.bridge_spans,
                    twist: self.bridge_twist,
                    taper: self.bridge_taper,
                })
            }
            OperationKind::Weld
                if mode == SelectionMode::Vertex && selection.vertices.len() >= 2 =>
            {
                Some(Command::MergeVertices {
                    object_id,
                    vertex_ids: selection.vertices.clone(),
                    distance: self.weld_distance,
                })
            }
            _ => None,
        };
        command.ok_or_else(|| operation.selection_hint().to_string())
    }

    fn apply(
        &self,
        scene: &mut Scene,
        operation: OperationKind,
        mode: SelectionMode,
        blocked: bool,
    ) -> Result<(&'static str, String), String> {
        if blocked {
            return Err(
                "Apply or reset other drafts and resolve document dialogs before modeling.".into(),
            );
        }
        let command = self.command(operation, mode, scene.selection())?;
        let name = command.name();
        let execution = scene
            .execute_batch_from(
                scene.project_id,
                scene.revision,
                vec![command],
                false,
                ezee_core::CommandOrigin::new("native", name),
            )
            .map_err(|error| error.to_string())?;
        Ok((name, modeling_result_feedback(&execution.results)))
    }

    fn controls(&mut self, ui: &mut egui::Ui, operation: OperationKind, mode: SelectionMode) {
        match operation {
            OperationKind::Detach => {
                let label = ui.label("New object name");
                let previous = self.detach_name.clone();
                let response = ui
                    .text_edit_singleline(&mut self.detach_name)
                    .labelled_by(label.id);
                named_text(
                    response,
                    "Detached object name",
                    &previous,
                    &self.detach_name,
                );
                named_checkbox(
                    ui.checkbox(
                        &mut self.detach_copy,
                        "Copy selection (keep original faces)",
                    ),
                    "Copy selection and keep original faces",
                    self.detach_copy,
                );
                ui.small("Creates a separate object in the same position. Shared border vertices become independent. A full detach removes the emptied source object.");
            }
            OperationKind::Attach => {
                named_checkbox(
                    ui.checkbox(
                        &mut self.attach_bake_evaluated,
                        "Bake evaluated at current frame",
                    ),
                    "Bake evaluated attach at current frame",
                    self.attach_bake_evaluated,
                );
                if self.attach_bake_evaluated {
                    let evaluated_combo = egui::ComboBox::from_label("Evaluated result")
                        .selected_text(match self.attach_evaluation_target {
                            EvaluationTarget::Viewport => "Viewport",
                            EvaluationTarget::Render => "Render",
                        })
                        .show_ui(ui, |ui| {
                            focus_outline(ui.selectable_value(
                                &mut self.attach_evaluation_target,
                                EvaluationTarget::Viewport,
                                "Viewport",
                            ));
                            focus_outline(ui.selectable_value(
                                &mut self.attach_evaluation_target,
                                EvaluationTarget::Render,
                                "Render",
                            ));
                        });
                    focus_outline(evaluated_combo.response);
                }
                ui.small(if self.attach_bake_evaluated {
                    "Combines the chosen evaluated shapes at this frame, freezes the target pose, and removes its modifiers and animation. Source objects are removed."
                } else {
                    "Combines source geometry into the target, retaining its modifiers and animation. Animated or deformed sources need Bake evaluated. Source objects are removed."
                });
            }
            OperationKind::BooleanUnionDisjoint => {
                ui.small("Creates a conservative disconnected union of two separated closed solids. The target remains and the operand is removed.");
                ui.small("Only identity-transform objects with matching material assignments are supported. Intersecting, touching, animated, modified, or shape-key operands are rejected.");
            }
            OperationKind::BooleanBoxUnion
            | OperationKind::BooleanBoxIntersection
            | OperationKind::BooleanBoxDifference => {
                ui.small("Combines exact axis-aligned boxes. The target remains and the operand is removed. Difference subtracts the operand from the target.");
                ui.small("Use source component transforms to position the boxes. Object transforms must be identity, materials must match, and modifiers or animation must be applied first. Empty or ambiguous contact results are rejected.");
            }
            OperationKind::FreezeTransforms => {
                transform_channel_controls(ui, &mut self.freeze_channels, "Freeze");
                named_checkbox(
                    ui.checkbox(
                        &mut self.freeze_bake_animation,
                        "Bake transform animation at current frame",
                    ),
                    "Bake transform animation at current frame",
                    self.freeze_bake_animation,
                );
                ui.small("Resets the selected channels and keeps the world pose with final editable XForm modifiers. Unselected channels keep their sampled values.");
                ui.small("Animated object transforms require the explicit bake option. It samples this frame and clears transform keys; shape keys and their animation remain.");
            }
            OperationKind::ResetTransforms => {
                transform_channel_controls(ui, &mut self.reset_channels, "Reset");
                named_checkbox(
                    ui.checkbox(&mut self.reset_clear_animation, "Clear transform animation"),
                    "Clear transform animation",
                    self.reset_clear_animation,
                );
                ui.small("Sets selected position/rotation channels to zero and scale to one. Unselected channels keep their sampled values. The object may move or change size in world space.");
                ui.small("Transform keys require the explicit clear option. Use Freeze transforms to retain the current world pose.");
            }
            OperationKind::FillHoles => {
                named_checkbox(
                    ui.checkbox(&mut self.fill_triangulate, "Triangulate convex caps too"),
                    "Triangulate convex caps too",
                    self.fill_triangulate,
                );
                let mut use_slot = self.fill_material_slot.is_some();
                if named_checkbox(
                    ui.checkbox(&mut use_slot, "Use an existing material slot"),
                    "Use an existing material slot",
                    use_slot,
                )
                .changed()
                {
                    self.fill_material_slot = use_slot.then_some(0);
                }
                if let Some(slot) = &mut self.fill_material_slot {
                    ui.horizontal(|ui| {
                        let label = ui.label("Slot index (0-based)");
                        let response = ui.add(egui::DragValue::new(slot)).labelled_by(label.id);
                        named_number(response, "Fill material slot index", f64::from(*slot));
                    });
                }
                ui.small("Concave or collinear loops become triangles. New UVs use planar projection at one tile per meter; material defaults to the object fallback.");
                ui.small("Non-planar, incomplete, self-intersecting, nested or overlapping boundaries are rejected. Use Bridge to join two loops.");
            }
            OperationKind::Dissolve => {
                ui.small("Dissolve joins the surrounding faces while removing selected interior edges or vertices.");
                ui.small("The remaining boundary must be one planar polygon, with matching materials and continuous UVs/normals. Unsupported holes, corners, or attributes leave the mesh unchanged.");
            }
            OperationKind::Triangulate => {
                ui.small("Uses the same fan diagonals as rendering. Existing triangles keep their IDs. UV seams, material slots, and corner normals are preserved.");
            }
            OperationKind::Quadrangulate => {
                ui.small("Pairs selected neighboring triangles into convex planar quads, preferring right-angle corners and balanced diagonals. Unmatched triangles remain selected.");
                ui.small("Material differences, UV/corner-normal seams, missing corner channels, bent or concave pairs are skipped. No compatible pair reports an error; shape keys must be removed first.");
                ui.small("Preview is disposable. Apply or Save commits one undo step; Cancel discards it.");
            }
            OperationKind::Knife => {
                ui.small("Pick source vertices or points along source edges in the viewport. Each complete pair cuts one common source face; shared endpoints let the path continue across faces.");
                ui.small("Edge position runs from the lower vertex ID to the higher one, strictly between 0 and 1. Uncut incident faces split too, preserving their separate UVs, normals and materials.");
                ui.small("Crossing, duplicate, boundary-only and degenerate cuts reject atomically. Interior endpoints and concave source faces remain unsupported. Apply/Save commits the whole list; Cancel discards it.");
                let mut remove = None;
                for (index, cut) in self.knife_cuts.iter_mut().enumerate() {
                    ui.push_id(("knife_cut", index), |ui| {
                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                let label = ui.label(format!("Cut {} · Source face ID", index + 1));
                                named_number(
                                    ui.add(egui::DragValue::new(&mut cut.face_id.0))
                                        .labelled_by(label.id),
                                    &format!("Knife cut {} source face ID", index + 1),
                                    cut.face_id.0 as f64,
                                );
                            });
                            knife_point_controls(ui, index, "Start", &mut cut.start);
                            knife_point_controls(ui, index, "End", &mut cut.end);
                            if named_button(
                                ui.button("Remove cut"),
                                &format!("Remove knife cut {}", index + 1),
                            )
                            .clicked()
                            {
                                remove = Some(index);
                            }
                        });
                    });
                }
                if let Some(index) = remove {
                    self.knife_cuts.remove(index);
                }
                ui.horizontal_wrapped(|ui| {
                    if named_button(ui.button("Add explicit cut"), "Add explicit knife cut")
                        .clicked()
                    {
                        self.knife_cuts.push(KnifeCut {
                            face_id: ezee_core::ComponentId(0),
                            start: KnifePoint::Vertex {
                                vertex_id: ezee_core::ComponentId(0),
                            },
                            end: KnifePoint::Vertex {
                                vertex_id: ezee_core::ComponentId(0),
                            },
                        });
                    }
                    if named_button(ui.button("Clear cuts"), "Clear all knife cuts").clicked() {
                        self.knife_cuts.clear();
                    }
                });
            }
            OperationKind::ConnectEdges => {
                ui.horizontal(|ui| {
                    let label = ui.label("Segments");
                    let response = ui
                        .add(egui::DragValue::new(&mut self.connect_segments).range(1..=64))
                        .labelled_by(label.id);
                    named_number(
                        response,
                        "Connect segments",
                        f64::from(self.connect_segments),
                    );
                });
                ui.horizontal(|ui| {
                    let label = ui.label("Slide");
                    let response = ui
                        .add(
                            egui::DragValue::new(&mut self.connect_slide)
                                .speed(0.01)
                                .range(-0.99..=0.99),
                        )
                        .labelled_by(label.id);
                    named_number(response, "Connect slide", f64::from(self.connect_slide));
                });
                ui.small("Splits the selected source edges and connects them across faces with exactly two selected edges. Selection does not grow beyond those edges.");
                ui.small("Faces at the ends are triangulated to retain shared split vertices. Faces with more than two selected edges and unsupported cuts report an error before Apply.");
            }
            OperationKind::RollBoundaryEdge => {
                ui.small("Extend the edge into an open quarter-round lip. The sheet must lie entirely on one side of the edge.");
                ui.horizontal(|ui| {
                    let label = ui.label("Radius (m)");
                    let response = ui
                        .add(
                            egui::DragValue::new(&mut self.rim_radius)
                                .speed(0.01)
                                .max_decimals(8),
                        )
                        .labelled_by(label.id);
                    named_number(
                        response,
                        "Rolled rim radius in meters",
                        f64::from(self.rim_radius),
                    );
                });
                ui.horizontal(|ui| {
                    let label = ui.label("Segments");
                    let response = ui
                        .add(egui::DragValue::new(&mut self.rim_segments).range(1..=16))
                        .labelled_by(label.id);
                    named_number(
                        response,
                        "Rolled rim segments",
                        f64::from(self.rim_segments),
                    );
                });
                ui.label("Bend toward");
                focus_outline(ui.radio_value(
                    &mut self.rim_side,
                    RolledRimSide::AlongNormal,
                    "Along face normal (+)",
                ));
                focus_outline(ui.radio_value(
                    &mut self.rim_side,
                    RolledRimSide::AgainstNormal,
                    "Against face normal (−)",
                ));
            }
            OperationKind::ConnectBoundaryEdges => {
                ui.small("Joins exactly two source boundary edges with one planar quad. Select edges from different faces with four separate endpoints and matching material slots.");
                ui.small("The new cross edges must not already exist. Unsupported pairs show a preview error and leave the source unchanged. Use Bridge for two complete boundary loops.");
                ui.small("Preview is temporary until Apply or Save commits it. Cancel / Close or Escape discards it; Reset values leaves the selected edges unchanged.");
            }
            OperationKind::Bridge => {
                ui.horizontal(|ui| {
                    let label = ui.label("Spans");
                    let response = ui
                        .add(egui::DragValue::new(&mut self.bridge_spans).range(1..=64))
                        .labelled_by(label.id);
                    named_number(response, "Bridge spans", f64::from(self.bridge_spans));
                });
                ui.horizontal(|ui| {
                    let label = ui.label("Twist (vertex steps)");
                    let response = ui
                        .add(egui::DragValue::new(&mut self.bridge_twist))
                        .labelled_by(label.id);
                    named_number(
                        response,
                        "Bridge twist in vertex steps",
                        f64::from(self.bridge_twist),
                    );
                });
                ui.horizontal(|ui| {
                    let label = ui.label("Middle taper");
                    let response = ui
                        .add(
                            egui::DragValue::new(&mut self.bridge_taper)
                                .speed(0.01)
                                .range(0.01..=10.0),
                        )
                        .labelled_by(label.id);
                    named_number(
                        response,
                        "Bridge middle taper",
                        f64::from(self.bridge_taper),
                    );
                });
                ui.small(
                    "Two complete, disjoint open boundary loops. Unequal counts use triangles.",
                );
                ui.small("Twist offsets automatic alignment. Taper needs at least 2 spans; endpoints stay fixed.");
            }
            OperationKind::Weld => {
                ui.horizontal(|ui| {
                    let label = ui.label("Distance (m)");
                    let response = ui
                        .add(
                            egui::DragValue::new(&mut self.weld_distance)
                                .speed(0.001)
                                .range(0.0000001..=1000.0),
                        )
                        .labelled_by(label.id);
                    named_number(
                        response,
                        "Weld distance in meters",
                        f64::from(self.weld_distance),
                    );
                });
                ui.small("Merges selected vertices within this distance. Lowest stable ID wins.");
                ui.small("No matching pair is an error; reduce distance if topology collapses.");
            }
            OperationKind::Extrude => {
                ui.horizontal(|ui| {
                    let label = ui.label("Distance (m)");
                    let response = ui
                        .add(egui::DragValue::new(&mut self.extrude).speed(0.01))
                        .labelled_by(label.id);
                    named_number(
                        response,
                        "Extrude distance in meters",
                        f64::from(self.extrude),
                    );
                });
                named_checkbox(
                    ui.checkbox(&mut self.extrude_individual, "Individual faces"),
                    "Extrude individual faces",
                    self.extrude_individual,
                );
                let direction_combo = egui::ComboBox::new("extrude_direction", "Extrude direction")
                    .selected_text(if self.extrude_use_direction {
                        "Local direction"
                    } else {
                        "Surface normals"
                    })
                    .show_ui(ui, |ui| {
                        focus_outline(ui.selectable_value(
                            &mut self.extrude_use_direction,
                            false,
                            "Surface normals",
                        ));
                        focus_outline(ui.selectable_value(
                            &mut self.extrude_use_direction,
                            true,
                            "Local direction",
                        ));
                    });
                focus_outline(direction_combo.response);
                if self.extrude_use_direction {
                    ui.horizontal(|ui| {
                        for (label, value) in
                            ["X", "Y", "Z"].into_iter().zip(&mut self.extrude_direction)
                        {
                            let label_response = ui.label(label);
                            let field_label = format!("Extrude local direction {label}");
                            let response = ui
                                .add(egui::DragValue::new(value).speed(0.1))
                                .labelled_by(label_response.id);
                            named_number(response, &field_label, f64::from(*value));
                        }
                    });
                    ui.small("Direction uses object-local axes and is normalized. Distance sets the travel.");
                } else {
                    ui.small(
                        "Region uses averaged vertex normals; Individual uses each face normal.",
                    );
                }
                ui.small("New cap faces become the selection. Preview errors leave the source unchanged.");
            }
            OperationKind::Inset => {
                named_checkbox(
                    ui.checkbox(&mut self.inset_individual, "Individual faces"),
                    "Inset individual faces",
                    self.inset_individual,
                );
                named_checkbox(
                    ui.checkbox(&mut self.inset_percentage, "Percentage"),
                    "Inset amount as percentage",
                    self.inset_percentage,
                );
                ui.horizontal(|ui| {
                    if self.inset_percentage {
                        let label = ui.label("Amount (%)");
                        let mut percent = self.inset * 100.0;
                        let response = ui
                            .add(
                                egui::DragValue::new(&mut percent)
                                    .speed(1.0)
                                    .range(0.01..=99.99),
                            )
                            .labelled_by(label.id);
                        if named_number(response, "Inset amount percentage", f64::from(percent))
                            .changed()
                        {
                            self.inset = percent / 100.0;
                        }
                    } else {
                        let label = ui.label("Amount (m)");
                        let response = ui
                            .add(
                                egui::DragValue::new(&mut self.inset)
                                    .speed(0.01)
                                    .range(0.0001..=1000.0),
                            )
                            .labelled_by(label.id);
                        named_number(response, "Inset amount in meters", f64::from(self.inset));
                    }
                });
                if self.inset_percentage {
                    ui.small("Uniformly shrinks toward the centroid: 20% leaves 80% of the original size.");
                } else {
                    ui.small("Offsets convex boundaries by a true edge distance.");
                }
                if !self.inset_individual {
                    ui.small(
                        "Region requires coplanar faces forming a convex boundary without holes.",
                    );
                }
            }
            OperationKind::LoopCut => {
                ui.horizontal(|ui| {
                    let label = ui.label("Cuts");
                    let response = ui
                        .add(egui::DragValue::new(&mut self.loop_count).range(1..=64))
                        .labelled_by(label.id);
                    named_number(response, "Loop cut count", f64::from(self.loop_count));
                });
                named_checkbox(
                    ui.checkbox(&mut self.loop_use_offset, "Distance offset"),
                    "Use loop cut distance offset",
                    self.loop_use_offset,
                );
                if self.loop_use_offset {
                    ui.horizontal(|ui| {
                        let label = ui.label("Offset (m, local)");
                        let response = ui
                            .add(egui::DragValue::new(&mut self.loop_offset).speed(0.01))
                            .labelled_by(label.id);
                        named_number(
                            response,
                            "Loop cut local offset in meters",
                            f64::from(self.loop_offset),
                        );
                    });
                    ui.small(
                        "Shifts centered cuts by this distance along each crossed source edge.",
                    );
                    ui.small("Positive follows the seed's lower to higher vertex ID. Reduce offset if a cut reaches a boundary.");
                } else if self.loop_count == 1 {
                    let response = ui.add(
                        egui::Slider::new(&mut self.loop_position, 0.01..=0.99).text("Position"),
                    );
                    named_slider(response, "Loop cut position", f64::from(self.loop_position));
                    ui.small("Position starts at the seed edge's lower vertex ID.");
                } else {
                    let response =
                        ui.add(egui::Slider::new(&mut self.loop_slide, -0.99..=0.99).text("Slide"));
                    named_slider(response, "Loop cut slide", f64::from(self.loop_slide));
                    ui.small("Evenly spaced cuts. Slide moves the group by a fraction of one gap.");
                }
                ui.small("The cut follows opposite edges through a quad strip or ring.");
            }
            OperationKind::EdgeSlide => {
                let response = ui.add(
                    egui::Slider::new(&mut self.edge_slide_factor, -0.99..=0.99).text("Factor"),
                );
                named_slider(
                    response,
                    "Edge slide factor",
                    f64::from(self.edge_slide_factor),
                );
                ui.small("Zero keeps the source pose. Each sign moves toward one adjacent rail; the value is a fraction of that rail's length.");
                ui.small("Complete regular quad loops or chains ending at two boundaries. Neighboring loops slide together when their rails agree.");
                ui.small("IDs, UVs, materials and selection are preserved.");
            }
            OperationKind::Bevel | OperationKind::BevelAll => {
                ui.horizontal(|ui| {
                    let label = ui.label("Width (m)");
                    let response = ui
                        .add(
                            egui::DragValue::new(&mut self.bevel_width)
                                .speed(0.01)
                                .range(0.0001..=1000.0),
                        )
                        .labelled_by(label.id);
                    named_number(
                        response,
                        "Bevel width in meters",
                        f64::from(self.bevel_width),
                    );
                });
                let boundary_mode_enabled = operation == OperationKind::Bevel;
                if boundary_mode_enabled {
                    bevel_boundary_controls(ui, &mut self.bevel_boundary_mode);
                } else {
                    ui.small("All edges uses Closed only. Use Bevel selection for open meshes.");
                }
                let boundary_vertices = operation == OperationKind::Bevel
                    && mode == SelectionMode::Vertex
                    && self.bevel_boundary_mode == BevelBoundaryMode::BoundaryVertices;
                let legacy_vertex = operation == OperationKind::Bevel
                    && mode == SelectionMode::Vertex
                    && self.bevel_boundary_mode == BevelBoundaryMode::ClosedOnly;
                if legacy_vertex {
                    ui.small("Vertex chamfer uses one segment and profile 0.5.");
                } else {
                    crate::bevel_profile::controls(
                        ui,
                        &mut self.bevel_segments,
                        &mut self.bevel_profile,
                        &mut self.bevel_profile_curve,
                    );
                    if boundary_vertices {
                        named_checkbox(
                            ui.checkbox(&mut self.bevel_clamp_overlap, "Clamp overlap"),
                            "Clamp bevel overlap",
                            self.bevel_clamp_overlap,
                        );
                        ui.small("Boundary corners use the selected segments, profile and curve; miter mode does not apply.");
                    } else {
                        bevel_option_controls(
                            ui,
                            &mut self.bevel_miter,
                            &mut self.bevel_clamp_overlap,
                        );
                    }
                }
                if self.bevel_boundary_mode == BevelBoundaryMode::ClosedOnly {
                    ui.small("Requires convex closed geometry. Reduce width on overlap errors.");
                }
            }
        }
    }
}

impl EzeeApp {
    pub fn smoke_bevel_options(&mut self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.scene = Scene::default();
        self.cancel_operation();
        self.sync_draft();
        self.execute(Command::CreateCube {
            name: "Bevel miter and overlap clamp".into(),
            size: 2.0,
        });
        let object_id = ezee_core::ObjectId(1);
        self.execute(Command::UvBoxProject {
            object_id,
            tiles_per_meter: 1.0,
        });
        self.execute(Command::SelectEdges {
            object_id,
            edges: vec![
                ezee_core::EdgeRef::new(ezee_core::ComponentId(2), ezee_core::ComponentId(6))?,
                ezee_core::EdgeRef::new(ezee_core::ComponentId(5), ezee_core::ComponentId(6))?,
                ezee_core::EdgeRef::new(ezee_core::ComponentId(6), ezee_core::ComponentId(7))?,
            ],
        });
        self.modeling.bevel_width = 0.3;
        self.modeling.bevel_segments = 4;
        self.modeling.bevel_clamp_overlap = false;
        for miter in [MiterMode::Patch, MiterMode::Sharp] {
            self.mode = SelectionMode::Edge;
            self.modeling.bevel_miter = miter;
            self.activate_operation(OperationKind::Bevel);
            let source = self.scene.digest()?;
            let expected = self
                .modeling_preview
                .scene
                .as_ref()
                .ok_or("missing bevel miter preview")?
                .digest()?;
            self.cancel_operation();
            if self.scene.digest()? != source {
                return Err("bevel miter Cancel changed source".into());
            }
            self.activate_operation(OperationKind::Bevel);
            self.apply_operation();
            if self.scene.digest()? != expected {
                return Err("bevel miter Apply differs from preview".into());
            }
            self.scene.undo()?;
            if self.scene.digest()? != source {
                return Err("bevel miter Undo changed source".into());
            }
            self.sync_draft();
        }
        self.mode = SelectionMode::Object;
        self.modeling.bevel_miter = MiterMode::Patch;
        self.modeling.bevel_clamp_overlap = true;
        self.modeling.bevel_width = 4.0;
        self.activate_operation(OperationKind::BevelAll);
        let source = self.scene.digest()?;
        let expected = self
            .modeling_preview
            .scene
            .as_ref()
            .ok_or("missing clamped bevel preview")?
            .digest()?;
        if !self.modeling_preview.feedback.contains("clamped") {
            return Err("clamped bevel did not show effective width".into());
        }
        self.apply_operation();
        if self.scene.digest()? != expected || !self.status.contains("clamped") {
            return Err("clamped bevel Apply differs from preview or omits feedback".into());
        }
        self.scene.undo()?;
        if self.scene.digest()? != source {
            return Err("clamped bevel Undo changed source".into());
        }
        self.scene.redo()?;
        if self.scene.digest()? != expected {
            return Err("clamped bevel Redo differs from preview".into());
        }
        self.scene.undo()?;
        self.sync_draft();
        self.mode = SelectionMode::Object;
        self.activate_operation(OperationKind::BevelAll);
        // Undo retains allocation watermarks. A new branch therefore previews
        // fresh component IDs, which Save must commit exactly.
        let save_expected = self
            .modeling_preview
            .scene
            .as_ref()
            .ok_or("missing branched bevel preview")?
            .digest()?;
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("bevel-options.ezee");
        if !self.save_to(path.clone()) {
            return Err(format!(
                "Save did not include clamped bevel preview: {}",
                self.status
            )
            .into());
        }
        if self.scene.digest()? != save_expected {
            return Err("Save did not commit clamped bevel preview geometry".into());
        }
        if Scene::open(path)?.digest()? != save_expected {
            return Err("Save did not persist clamped bevel preview geometry".into());
        }
        self.scene.undo()?;
        self.sync_draft();
        self.mode = SelectionMode::Object;
        self.activate_operation(OperationKind::BevelAll);
        self.frame_all();
        self.status = "Patch/Sharp and overlap clamp: preview, effective width, Cancel, Apply, Save/reopen and Undo/Redo verified".into();
        Ok(())
    }

    pub fn smoke_bevel_profile(&mut self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.scene = Scene::default();
        self.cancel_operation();
        self.sync_draft();
        self.execute(Command::CreateCube {
            name: "Custom bevel profile".into(),
            size: 2.0,
        });
        let object_id = ezee_core::ObjectId(1);
        self.execute(Command::SelectEdges {
            object_id,
            edges: vec![
                ezee_core::EdgeRef::new(ezee_core::ComponentId(2), ezee_core::ComponentId(6))?,
                ezee_core::EdgeRef::new(ezee_core::ComponentId(5), ezee_core::ComponentId(6))?,
                ezee_core::EdgeRef::new(ezee_core::ComponentId(6), ezee_core::ComponentId(7))?,
            ],
        });
        self.mode = SelectionMode::Edge;
        self.modeling.bevel_miter = MiterMode::Auto;
        self.modeling.bevel_clamp_overlap = false;
        self.modeling.bevel_profile_curve = Some(crate::bevel_profile::rounded_profile(4, 0.5));
        self.modeling.bevel_segments = 4;
        self.activate_operation(OperationKind::Bevel);
        let before = self.scene.digest()?;
        let expected = self
            .modeling_preview
            .scene
            .as_ref()
            .ok_or("missing custom profile preview")?
            .digest()?;
        if self.modeling_preview.error.is_some() {
            return Err("custom profile preview rejected rounded curve".into());
        }
        self.apply_operation();
        if self.scene.digest()? != expected {
            return Err("custom profile Apply differs from preview".into());
        }
        self.scene.undo()?;
        if self.scene.digest()? != before {
            return Err("custom profile Undo differs from source".into());
        }
        self.scene.redo()?;
        if self.scene.digest()? != expected {
            return Err("custom profile Redo differs from preview".into());
        }
        self.scene.undo()?;
        self.sync_draft();
        self.execute(Command::AddBevelOptions {
            object_id,
            name: "Custom profile modifier".into(),
            width: 0.2,
            segments: 4,
            profile: 0.5,
            miter: MiterMode::Auto,
            clamp_overlap: false,
            profile_curve: Some(crate::bevel_profile::rounded_profile(4, 0.5)),
            edge_mask: self.scene.selection().edges.clone(),
            vertex_mask: Vec::new(),
            boundary_mode: BevelBoundaryMode::ClosedOnly,
        });
        let evaluated = self.scene.object(object_id)?.evaluated_mesh()?;
        if evaluated.validate()?.boundary_edges != 0 {
            return Err("custom profile modifier produced an open mesh".into());
        }
        self.scene.undo()?;
        self.sync_draft();
        self.mode = SelectionMode::Edge;
        self.modeling.bevel_width = 0.4;
        self.modeling.bevel_segments = 16;
        self.modeling.bevel_profile_curve = Some(crate::bevel_profile::rounded_profile(16, 0.5));
        self.activate_operation(OperationKind::Bevel);
        if self.modeling_preview.scene.is_none() {
            return Err("asymmetric custom profile preview failed".into());
        }
        self.frame_all();
        self.status =
            "Custom bevel profile: preview, Apply, Undo/Redo and modifier evaluation verified"
                .into();
        Ok(())
    }

    pub fn smoke_bevel_boundary(&mut self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let cases = [
            (
                "open interior edges",
                BevelBoundaryMode::OpenInteriorEdges,
                SelectionMode::Edge,
                false,
            ),
            (
                "open interior edges custom profile",
                BevelBoundaryMode::OpenInteriorEdges,
                SelectionMode::Edge,
                true,
            ),
            (
                "boundary corners",
                BevelBoundaryMode::BoundaryVertices,
                SelectionMode::Vertex,
                false,
            ),
            (
                "boundary corners custom profile",
                BevelBoundaryMode::BoundaryVertices,
                SelectionMode::Vertex,
                true,
            ),
        ];
        let original_profile = self.profile;
        for input_profile in 0..self.profiles.len() {
            self.profile = input_profile;
            for (label, boundary_mode, mode, custom_profile) in cases {
                self.scene = Scene::default();
                self.cancel_operation();
                self.sync_draft();
                if mode == SelectionMode::Edge {
                    self.scene.execute(Command::CreateCube {
                        name: format!("Bevel boundary fixture: {label}"),
                        size: 2.0,
                    })?;
                    self.scene.execute(Command::DeleteFaces {
                        object_id: ezee_core::ObjectId(1),
                        face_ids: vec![10, 12, 13, 14]
                            .into_iter()
                            .map(ezee_core::ComponentId)
                            .collect(),
                    })?;
                } else {
                    self.scene.execute(Command::CreatePlane {
                        name: format!("Bevel boundary fixture: {label}"),
                        width: 2.0,
                        length: 1.0,
                        segments_x: 2,
                        segments_y: 1,
                    })?;
                }
                let object_id = self
                    .scene
                    .selection()
                    .active_object
                    .ok_or("boundary bevel fixture has no active object")?;
                let mesh = &self.scene.object(object_id)?.mesh;
                let edges = mesh.edges()?;
                match mode {
                    SelectionMode::Edge => {
                        let edge = edges
                            .iter()
                            .find(|entry| entry.faces.len() == 2)
                            .ok_or("boundary bevel fixture has no interior edge")?
                            .edge;
                        self.scene.execute(Command::SelectEdges {
                            object_id,
                            edges: vec![edge],
                        })?;
                    }
                    SelectionMode::Vertex => {
                        let vertex = mesh
                            .vertices
                            .iter()
                            .find(|vertex| {
                                edges
                                    .iter()
                                    .filter(|entry| {
                                        entry.edge.from == vertex.id || entry.edge.to == vertex.id
                                    })
                                    .count()
                                    == 2
                            })
                            .ok_or("boundary bevel fixture has no corner vertex")?
                            .id;
                        self.scene.execute(Command::SelectVertices {
                            object_id,
                            vertex_ids: vec![vertex],
                        })?;
                    }
                    _ => unreachable!(),
                }
                self.mode = mode;
                self.modeling = OperationParameters::default();
                self.modeling.bevel_boundary_mode = boundary_mode;
                self.modeling.bevel_width = 0.15;
                self.modeling.bevel_segments = 3;
                self.modeling.bevel_profile = 0.5;
                self.modeling.bevel_clamp_overlap = true;
                self.modeling.bevel_profile_curve =
                    custom_profile.then(|| crate::bevel_profile::rounded_profile(3, 0.5));
                let source = self.scene.digest()?;
                self.action(crate::keymap::Action::Bevel);
                let preview = self
                    .modeling_preview
                    .scene
                    .as_ref()
                    .ok_or_else(|| format!("missing {label} preview"))?
                    .digest()?;
                if self.modeling_preview.error.is_some() || preview == source {
                    return Err(format!("{label} preview did not produce a candidate").into());
                }
                self.cancel_operation();
                if self.scene.digest()? != source {
                    return Err(format!("{label} Cancel changed source").into());
                }
                self.activate_operation(OperationKind::Bevel);
                self.apply_operation();
                if self.scene.digest()? != preview {
                    return Err(format!("{label} Apply differs from preview").into());
                }
                self.scene.undo()?;
                if self.scene.digest()? != source {
                    return Err(format!("{label} Undo changed source").into());
                }
                self.scene.redo()?;
                if self.scene.digest()? != preview {
                    return Err(format!("{label} Redo differs from preview").into());
                }
                self.scene.undo()?;
                self.sync_draft();
                self.mode = mode;
                self.activate_operation(OperationKind::Bevel);
                let save_expected = self
                    .modeling_preview
                    .scene
                    .as_ref()
                    .ok_or_else(|| format!("missing {label} save preview"))?
                    .digest()?;
                let directory = tempfile::tempdir()?;
                let unchanged = self.scene.summary()?;
                let journal = serde_json::to_value(self.scene.command_log_file()?)?;
                if self.save_to(directory.path().join("missing/bevel-boundary.ezee"))
                    || self.scene.summary()? != unchanged
                    || serde_json::to_value(self.scene.command_log_file()?)? != journal
                    || self.operation != Some(OperationKind::Bevel)
                {
                    return Err(
                        format!("{label} failed Save changed source, history or draft").into(),
                    );
                }
                let path = directory.path().join("bevel-boundary.ezee");
                if !self.save_to(path.clone()) {
                    return Err(format!("{label} Save failed: {}", self.status).into());
                }
                if self.scene.digest()? != save_expected
                    || Scene::open(path)?.digest()? != save_expected
                {
                    return Err(format!("{label} Save/reopen differs from preview").into());
                }
                self.scene.undo()?;
                self.sync_draft();
                self.mode = mode;
                self.activate_operation(OperationKind::Bevel);
            }
        }
        self.profile = original_profile;
        self.frame_all();
        self.status = "Open-boundary bevel: all input profiles, edge/corner modes, custom curves, preview, Apply, Cancel, Undo/Redo, Save/reopen and failed-Save rollback verified".into();
        Ok(())
    }

    pub fn smoke_object_combine(&mut self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let original_profile = self.profile;
        let fixture_dir = tempfile::tempdir()?;
        for profile in 0..self.profiles.len() {
            self.profile = profile;
            for copy in [false, true] {
                self.cancel_operation();
                self.scene = Scene::default();
                self.scene.execute(Command::CreateCube {
                    name: "Detach source".into(),
                    size: 2.0,
                })?;
                let source = self
                    .scene
                    .selection()
                    .active_object
                    .ok_or("detach fixture has no source")?;
                self.scene.execute(Command::SelectFaces {
                    object_id: source,
                    face_ids: vec![ezee_core::ComponentId(10)],
                })?;
                self.modeling = OperationParameters {
                    detach_name: "Detached face".into(),
                    detach_copy: copy,
                    ..Default::default()
                };
                self.smoke_object_combine_lifecycle(
                    OperationKind::Detach,
                    SelectionMode::Face,
                    Action::DetachFaces,
                    &fixture_dir
                        .path()
                        .join(format!("{profile}-detach-{copy}.ezee")),
                )?;
            }
            for (bake_evaluated, evaluation_target) in [
                (false, EvaluationTarget::Viewport),
                (true, EvaluationTarget::Viewport),
                (true, EvaluationTarget::Render),
            ] {
                self.cancel_operation();
                self.scene = Scene::default();
                self.scene.execute(Command::CreateCube {
                    name: "Attach target".into(),
                    size: 2.0,
                })?;
                let target = self
                    .scene
                    .selection()
                    .active_object
                    .ok_or("attach fixture has no target")?;
                self.scene.execute(Command::CreateCube {
                    name: "Attach source".into(),
                    size: 1.0,
                })?;
                let source = self
                    .scene
                    .selection()
                    .active_object
                    .ok_or("attach fixture has no source")?;
                self.scene.execute(Command::Transform {
                    object_id: source,
                    transform: ezee_core::Transform {
                        translation: [1.5, 0.0, 0.0],
                        ..Default::default()
                    },
                })?;
                if bake_evaluated {
                    self.scene.execute(Command::AddBevel {
                        object_id: source,
                        name: "Baked rounded source".into(),
                        width: 0.08,
                        segments: 3,
                        profile: 0.5,
                        edge_mask: Vec::new(),
                        vertex_mask: Vec::new(),
                    })?;
                    let ezee_core::Modifier::Bevel(mut bevel) =
                        self.scene.object(source)?.modifiers[0].clone()
                    else {
                        return Err("attach fixture has no bevel".into());
                    };
                    bevel.show_viewport = false;
                    self.scene.execute(Command::SetModifier {
                        object_id: source,
                        modifier: ezee_core::Modifier::Bevel(bevel),
                    })?;
                    for object_id in [target, source] {
                        self.scene.execute(Command::InsertTransformKeyframe {
                            object_id,
                            frame: 1.0,
                        })?;
                        let mut transform = self.scene.object(object_id)?.transform.clone();
                        transform.translation[2] = 0.5;
                        self.scene.execute(Command::Transform {
                            object_id,
                            transform,
                        })?;
                        self.scene.execute(Command::InsertTransformKeyframe {
                            object_id,
                            frame: 21.0,
                        })?;
                    }
                    self.scene.execute(Command::SetFrame { frame: 11.0 })?;
                }
                self.scene.execute(Command::SelectObject { id: target })?;
                self.modeling = OperationParameters {
                    attach_target: Some(target),
                    attach_sources: vec![source],
                    attach_bake_evaluated: bake_evaluated,
                    attach_evaluation_target: evaluation_target,
                    ..Default::default()
                };
                self.smoke_object_combine_lifecycle(
                    OperationKind::Attach,
                    SelectionMode::Object,
                    Action::AttachObjects,
                    &fixture_dir.path().join(format!(
                        "{profile}-attach-{bake_evaluated}-{evaluation_target:?}.ezee"
                    )),
                )?;
            }
        }
        self.profile = original_profile;
        self.document_path = None;
        self.path = "untitled.ezee".into();
        self.frame_all();
        self.status = format!("{} Detach/Attach cases: copy/move, source/baked viewport/render, preview, Cancel, Apply, Undo/Redo, Save/reopen, failed Save and agent guards verified", self.profiles.len() * 5);
        Ok(())
    }

    pub(crate) fn smoke_object_combine_lifecycle(
        &mut self,
        operation: OperationKind,
        mode: SelectionMode,
        action: Action,
        path: &std::path::Path,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.mode = mode;
        self.sync_draft();
        self.document_guard.saved(self.scene.digest()?);
        let before = self.scene.summary()?;
        let before_digest = self.scene.digest()?;
        let before_revision = self.scene.revision;
        let journal = serde_json::to_value(self.scene.command_log_file()?)?;
        self.action(action);
        let expected = self
            .modeling_preview
            .scene
            .as_ref()
            .ok_or_else(|| {
                format!(
                    "missing {operation:?} preview: {:?}",
                    self.modeling_preview.error
                )
            })?
            .digest()?;
        if self.operation != Some(operation)
            || expected == before_digest
            || self.modeling_preview.feedback.is_empty()
            || self.scene.summary()? != before
            || !self.has_pending_drafts()
            || !self.is_dirty()
            || serde_json::to_value(self.scene.command_log_file()?)? != journal
        {
            return Err(format!(
                "{operation:?} preview changed content/history or bypassed draft tracking"
            )
            .into());
        }
        let editor = crate::agent_bridge::EditorState {
            dirty: self.is_dirty(),
            pending_drafts: self.has_pending_drafts(),
            pending_document_action: false,
            active_render_jobs: 0,
        };
        let request = serde_json::json!({"jsonrpc":"2.0","id":1,"method":"command.execute","params":{
            "project_id":self.scene.project_id,"expected_revision":self.scene.revision,
            "commands":[{"command":"scene.rename","args":{"object_id":self.scene.selection().active_object,"name":"Blocked"}}]
        }}).to_string();
        let response: serde_json::Value = serde_json::from_str(&crate::agent_bridge::dispatch(
            &mut self.scene,
            &request,
            &editor,
        ))?;
        if response["error"]["data"]["code"] != "ui_busy" || self.scene.summary()? != before {
            return Err(format!("{operation:?} preview did not block agent writes").into());
        }
        self.cancel_operation();
        if self.has_pending_drafts()
            || self.is_dirty()
            || self.scene.summary()? != before
            || serde_json::to_value(self.scene.command_log_file()?)? != journal
        {
            return Err(
                format!("{operation:?} Cancel changed source/history or dirty state").into(),
            );
        }
        self.action(action);
        self.apply_operation();
        if self.operation.is_some()
            || self.modeling_preview.scene.is_some()
            || self.scene.revision != before_revision + 1
            || self.scene.digest()? != expected
        {
            return Err(format!(
                "{operation:?} Apply did not match preview in one transaction: {}",
                self.status
            )
            .into());
        }
        self.action(Action::Undo);
        if self.scene.digest()? != before_digest {
            return Err(format!("{operation:?} Undo did not restore source").into());
        }
        self.action(Action::Redo);
        if self.scene.digest()? != expected {
            return Err(format!("{operation:?} Redo did not restore preview").into());
        }
        self.action(Action::Undo);
        self.mode = mode;
        self.activate_operation(operation);
        // Undo retains allocation watermarks. Save must use the fresh candidate.
        let save_expected = self
            .modeling_preview
            .scene
            .as_ref()
            .ok_or("missing combine save preview")?
            .digest()?;
        let unchanged = self.scene.summary()?;
        let journal = serde_json::to_value(self.scene.command_log_file()?)?;
        if self.save_to(
            path.parent()
                .ok_or("missing combine fixture parent")?
                .join("missing-parent/failure.ezee"),
        ) || self.scene.summary()? != unchanged
            || serde_json::to_value(self.scene.command_log_file()?)? != journal
            || self.operation != Some(operation)
            || self
                .modeling_preview
                .scene
                .as_ref()
                .ok_or("failed Save lost preview")?
                .digest()?
                != save_expected
            || !self.scene.can_redo()
        {
            return Err(
                format!("{operation:?} failed Save consumed source, history or preview").into(),
            );
        }
        if !self.save_to(path.to_path_buf())
            || self.operation.is_some()
            || self.has_pending_drafts()
            || self.is_dirty()
            || self.scene.digest()? != save_expected
            || Scene::open(path)?.digest()? != save_expected
        {
            return Err(format!(
                "{operation:?} Save/reopen differed from preview: {}",
                self.status
            )
            .into());
        }
        self.scene.undo()?;
        self.sync_draft();
        self.mode = mode;
        self.activate_operation(operation);
        Ok(())
    }

    pub fn smoke_dissolve(&mut self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        // A two-by-one planar grid gives one interior edge shared by two
        // coplanar quads and a boundary vertex with a degree-two boundary fan.
        // Keep the two cases separate so each starts from the same source.
        for mode in [SelectionMode::Edge, SelectionMode::Vertex] {
            self.scene = Scene::default();
            self.cancel_operation();
            self.sync_draft();
            self.scene.execute(Command::CreatePlane {
                name: "Dissolve fixture".into(),
                width: 2.0,
                length: 1.0,
                segments_x: 2,
                segments_y: 1,
            })?;
            let object_id = self
                .scene
                .selection()
                .active_object
                .ok_or("dissolve fixture has no object")?;
            let mesh = &self.scene.object(object_id)?.mesh;
            match mode {
                SelectionMode::Edge => {
                    let edge = mesh
                        .edges()?
                        .into_iter()
                        .find(|entry| entry.faces.len() == 2)
                        .ok_or("dissolve fixture has no interior edge")?
                        .edge;
                    self.scene.execute(Command::SelectEdges {
                        object_id,
                        edges: vec![edge],
                    })?;
                }
                SelectionMode::Vertex => {
                    let vertex = mesh
                        .vertices
                        .iter()
                        .find(|vertex| {
                            let incident = mesh
                                .edges()
                                .map(|edges| {
                                    edges
                                        .iter()
                                        .filter(|entry| {
                                            entry.edge.from == vertex.id
                                                || entry.edge.to == vertex.id
                                        })
                                        .count()
                                })
                                .unwrap_or(0);
                            incident == 3
                        })
                        .ok_or("dissolve fixture has no boundary vertex")?
                        .id;
                    self.scene.execute(Command::SelectVertices {
                        object_id,
                        vertex_ids: vec![vertex],
                    })?;
                }
                _ => unreachable!(),
            }
            self.mode = mode;
            self.modeling = OperationParameters::default();
            self.document_guard.saved(self.scene.digest()?);
            let source = self.scene.digest()?;
            self.activate_operation(OperationKind::Dissolve);
            let preview = self
                .modeling_preview
                .scene
                .as_ref()
                .ok_or("missing dissolve preview")?
                .digest()?;
            if self.modeling_preview.error.is_some() || preview == source {
                return Err(
                    format!("dissolve {mode:?} preview did not produce a candidate").into(),
                );
            }
            self.cancel_operation();
            if self.scene.digest()? != source {
                return Err(format!("dissolve {mode:?} Cancel changed source").into());
            }
            self.activate_operation(OperationKind::Dissolve);
            self.apply_operation();
            if self.scene.digest()? != preview || self.mode != SelectionMode::Face {
                return Err(format!("dissolve {mode:?} Apply differs from preview").into());
            }
            self.scene.undo()?;
            if self.scene.digest()? != source {
                return Err(format!("dissolve {mode:?} Undo changed source").into());
            }
            self.scene.redo()?;
            if self.scene.digest()? != preview {
                return Err(format!("dissolve {mode:?} Redo differs from preview").into());
            }
            self.scene.undo()?;
            self.sync_draft();
            self.mode = mode;
            self.activate_operation(OperationKind::Dissolve);
            let save_candidate = self
                .modeling_preview
                .scene
                .as_ref()
                .ok_or("missing dissolve save preview")?
                .digest()?;
            let unchanged = self.scene.summary()?;
            let directory = tempfile::tempdir()?;
            if self.save_to(directory.path().join("missing/dissolve.ezee"))
                || self.scene.summary()? != unchanged
                || self.operation != Some(OperationKind::Dissolve)
            {
                return Err(format!(
                    "dissolve {mode:?} failed Save changed source or closed draft"
                )
                .into());
            }
            let path = directory.path().join("dissolve.ezee");
            if !self.save_to(path.clone())
                || self.scene.digest()? != save_candidate
                || Scene::open(path)?.digest()? != save_candidate
            {
                return Err(format!("dissolve {mode:?} Save/reopen differs from preview").into());
            }
            self.scene.undo()?;
            self.sync_draft();
            self.mode = mode;
            self.activate_operation(OperationKind::Dissolve);
        }
        self.frame_all();
        self.status =
            "Dissolve edges/vertices: preview, Cancel, Apply, Face selection, Undo/Redo and Save/reopen verified"
                .into();
        Ok(())
    }

    pub fn smoke_extrude_inset_options(
        &mut self,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.scene = Scene::default();
        self.sync_draft();
        self.execute(Command::CreateCube {
            name: "Individual extrusion and percentage inset".into(),
            size: 2.0,
        });
        let object_id = ezee_core::ObjectId(1);
        self.execute(Command::UvBoxProject {
            object_id,
            tiles_per_meter: 1.0,
        });
        let faces = self
            .scene
            .object(object_id)?
            .mesh
            .faces
            .iter()
            .take(2)
            .map(|face| face.id)
            .collect();
        self.execute(Command::SelectFaces {
            object_id,
            face_ids: faces,
        });
        self.mode = SelectionMode::Face;
        self.modeling.extrude = 0.35;
        self.modeling.extrude_individual = true;
        self.activate_operation(OperationKind::Extrude);
        let before = self.scene.digest()?;
        let expected = self
            .modeling_preview
            .scene
            .as_ref()
            .ok_or("missing individual extrude preview")?
            .digest()?;
        self.apply_operation();
        if self.scene.digest()? != expected {
            return Err("individual extrude Apply differs from preview".into());
        }
        self.scene.undo()?;
        if self.scene.digest()? != before {
            return Err("individual extrude Undo differs from source".into());
        }
        self.scene.redo()?;
        if self.scene.digest()? != expected {
            return Err("individual extrude Redo differs from preview".into());
        }
        self.sync_draft();
        self.modeling.inset = 0.25;
        self.modeling.inset_percentage = true;
        self.modeling.inset_individual = true;
        self.activate_operation(OperationKind::Inset);
        let before_inset = self.scene.digest()?;
        let expected_inset = self
            .modeling_preview
            .scene
            .as_ref()
            .ok_or("missing percentage inset preview")?
            .digest()?;
        self.apply_operation();
        if self.scene.digest()? != expected_inset {
            return Err("percentage inset Apply differs from preview".into());
        }
        self.scene.undo()?;
        if self.scene.digest()? != before_inset {
            return Err("percentage inset Undo differs from source".into());
        }
        self.scene.redo()?;
        if self.scene.digest()? != expected_inset {
            return Err("percentage inset Redo differs from preview".into());
        }
        self.scene.undo()?;
        self.sync_draft();
        self.activate_operation(OperationKind::Inset);
        self.frame_all();
        self.status =
            "Individual extrusion + percentage inset: previews, Apply, Undo and Redo verified"
                .into();
        Ok(())
    }

    pub fn smoke_multiple_loop_preview(
        &mut self,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.smoke_loop_preview_with_offset(false)
    }

    pub fn smoke_loop_offset_preview(
        &mut self,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.smoke_loop_preview_with_offset(true)
    }

    pub fn smoke_edge_slide_preview(
        &mut self,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.smoke_modeling_previews()?;
        self.scene = Scene::default();
        self.cancel_operation();
        self.sync_draft();
        self.execute(Command::CreateCube {
            name: "Slide existing loop".into(),
            size: 2.0,
        });
        let object_id = ezee_core::ObjectId(1);
        self.execute(Command::UvBoxProject {
            object_id,
            tiles_per_meter: 1.0,
        });
        self.execute(Command::LoopCut {
            object_id,
            edge: ezee_core::EdgeRef::new(ezee_core::ComponentId(1), ezee_core::ComponentId(2))?,
            position: 0.5,
        });
        self.mode = SelectionMode::Edge;
        self.modeling.edge_slide_factor = 0.4;
        self.action(crate::keymap::Action::EdgeSlide);
        let source = self.scene.digest()?;
        let expected = self
            .modeling_preview
            .scene
            .as_ref()
            .ok_or("missing edge-slide preview")?
            .digest()?;
        self.cancel_operation();
        if self.scene.digest()? != source {
            return Err("edge-slide Cancel changed source geometry".into());
        }
        self.activate_operation(OperationKind::EdgeSlide);
        self.apply_operation();
        if self.scene.digest()? != expected || self.mode != SelectionMode::Edge {
            return Err("edge-slide Apply differs from preview or changed component mode".into());
        }
        self.scene.undo()?;
        if self.scene.digest()? != source {
            return Err("edge-slide Undo did not restore source".into());
        }
        self.scene.redo()?;
        if self.scene.digest()? != expected {
            return Err("edge-slide Redo did not restore result".into());
        }
        self.scene.undo()?;
        self.sync_draft();
        self.activate_operation(OperationKind::EdgeSlide);
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("edge-slide.ezee");
        if !self.save_to(path.clone())
            || self.scene.digest()? != expected
            || Scene::open(path)?.digest()? != expected
            || self.operation.is_some()
        {
            return Err("Save did not include the edge-slide preview atomically".into());
        }
        self.scene.undo()?;
        self.sync_draft();
        self.activate_operation(OperationKind::EdgeSlide);
        self.frame_all();
        self.status = "48 preview/profile cases passed; edge-slide Cancel, Apply, Undo/Redo, Save and reopen verified".into();
        Ok(())
    }

    fn smoke_loop_preview_with_offset(
        &mut self,
        use_offset: bool,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.scene = Scene::default();
        self.sync_draft();
        self.execute(Command::CreateCube {
            name: "Multiple loop cuts".into(),
            size: 2.0,
        });
        let object_id = ezee_core::ObjectId(1);
        self.execute(Command::UvBoxProject {
            object_id,
            tiles_per_meter: 1.0,
        });
        self.execute(Command::SelectEdges {
            object_id,
            edges: vec![ezee_core::EdgeRef::new(
                ezee_core::ComponentId(1),
                ezee_core::ComponentId(2),
            )?],
        });
        self.mode = SelectionMode::Edge;
        self.modeling.loop_count = 4;
        self.modeling.loop_slide = 0.25;
        self.modeling.loop_use_offset = use_offset;
        self.modeling.loop_offset = 0.12;
        self.activate_operation(OperationKind::LoopCut);
        let before = self.scene.digest()?;
        let expected = self
            .modeling_preview
            .scene
            .as_ref()
            .ok_or("missing multiple-loop preview")?
            .digest()?;
        self.apply_operation();
        if self.scene.digest()? != expected
            || self
                .scene
                .object(object_id)?
                .mesh
                .validate()?
                .boundary_edges
                != 0
        {
            return Err("multiple-loop Apply did not match preview".into());
        }
        self.scene.undo()?;
        if self.scene.digest()? != before {
            return Err("multiple-loop Undo did not restore source".into());
        }
        self.scene.redo()?;
        if self.scene.digest()? != expected {
            return Err("multiple-loop Redo did not restore result".into());
        }
        self.scene.undo()?;
        self.sync_draft();
        self.activate_operation(OperationKind::LoopCut);
        self.frame_all();
        self.status = if use_offset {
            "Distance-offset loop cuts: preview, UVs, Apply, Undo and Redo verified"
        } else {
            "Multiple loop cuts: preview, UVs, Apply, Undo and Redo verified"
        }
        .into();
        Ok(())
    }

    /// Exercise the production pointer dispatcher and draft-safe document path,
    /// then leave a chosen multiple-cut preview visible for native capture.
    pub fn smoke_loop_hover(&mut self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.scene = Scene::default();
        self.sync_draft();
        self.execute(Command::CreateCube {
            name: "Loop hover placement".into(),
            size: 2.0,
        });
        let object_id = ezee_core::ObjectId(1);
        self.mode = SelectionMode::Edge;
        self.sync_transform_mode();
        self.modeling.loop_count = 4;
        self.modeling.loop_position = 0.5;
        self.modeling.loop_slide = 0.25;
        let source = self.scene.summary()?;
        let source_digest = self.scene.digest()?;
        let journal = serde_json::to_value(self.scene.command_log_file()?)?;
        self.document_guard.saved(source_digest.clone());
        self.frame_all();
        self.begin_loop_placement();
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let mut frame = |app: &mut Self, events: Vec<egui::Event>| {
            time += 1.0 / 60.0;
            let mut rect = egui::Rect::NOTHING;
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 600.0),
                    )),
                    focused: true,
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| {
                            let (response, _) = ui.allocate_painter(
                                ui.available_size(),
                                egui::Sense::click_and_drag(),
                            );
                            rect = response.rect;
                            app.update_loop_placement(&response);
                        });
                },
            );
            rect
        };
        frame(self, vec![]);
        let rect = frame(self, vec![]);
        let mesh = &self.scene.object(object_id)?.mesh;
        let point = mesh
            .edges()?
            .into_iter()
            .find_map(|entry| {
                let a = self.camera.project(
                    glam::Vec3::from(mesh.vertex(entry.edge.from).ok()?.position),
                    rect,
                )?;
                let b = self.camera.project(
                    glam::Vec3::from(mesh.vertex(entry.edge.to).ok()?.position),
                    rect,
                )?;
                let point = a.lerp(b, 0.5);
                (self.camera.pick_edge(&self.scene, rect, point, None)
                    == Some((object_id, entry.edge)))
                .then_some(point)
            })
            .ok_or("loop hover smoke has no visible seed")?;
        frame(self, vec![egui::Event::PointerMoved(point)]);
        if self.scene.summary()? != source
            || serde_json::to_value(self.scene.command_log_file()?)? != journal
            || self.modeling_preview.scene.is_none()
            || self.modeling_preview_pending()
            || self.is_dirty()
            || !self.has_pending_drafts()
        {
            return Err(
                "hover mutated source/history, became a save draft, or failed to guard agents"
                    .into(),
            );
        }
        let button = |pressed| egui::Event::PointerButton {
            pos: point,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(self, vec![button(true)]);
        frame(self, vec![button(false)]);
        let seed = self
            .loop_placement
            .as_ref()
            .and_then(|placement| placement.seed)
            .ok_or("loop hover first click did not choose a seed")?;
        if !self.modeling_preview_pending() || !self.is_dirty() || self.scene.summary()? != source {
            return Err(
                "chosen loop candidate was committed early or not tracked as a draft".into(),
            );
        }
        let expected = self
            .modeling_preview
            .scene
            .as_ref()
            .ok_or("missing chosen loop preview")?
            .digest()?;
        let directory = tempfile::tempdir()?;
        if self.save_to(directory.path().join("missing-parent/failed.ezee"))
            || self.scene.summary()? != source
            || self.operation.is_none()
        {
            return Err("failed loop candidate save changed the document or lost placement".into());
        }
        frame(
            self,
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        if self.loop_placement.is_some()
            || self.operation.is_some()
            || self.scene.digest()? != expected
        {
            return Err("loop Enter confirmation did not apply the exact preview".into());
        }
        self.scene.undo()?;
        if self.scene.digest()? != source_digest {
            return Err("loop placement undo failed".into());
        }
        self.scene.redo()?;
        if self.scene.digest()? != expected {
            return Err("loop placement redo failed".into());
        }
        self.scene.undo()?;
        self.sync_draft();
        self.activate_operation(OperationKind::LoopCut);
        self.loop_placement = Some(crate::loop_cut_interaction::Placement::for_capture(seed));
        self.refresh_modeling_preview();
        // Undo branches retain allocation watermarks. A fresh candidate has
        // fresh IDs and must be compared with its own exact saved preview.
        let saved_expected = self
            .modeling_preview
            .scene
            .as_ref()
            .ok_or("missing saved loop preview")?
            .digest()?;
        let saved_path = directory.path().join("chosen-loop.ezee");
        if !self.save_to(saved_path.clone())
            || self.scene.digest()? != saved_expected
            || Scene::open(saved_path)?.digest()? != saved_expected
            || self.operation.is_some()
        {
            return Err("Save did not include the chosen loop preview atomically".into());
        }
        self.scene.undo()?;
        self.sync_draft();
        self.document_guard.saved(source_digest);
        self.activate_operation(OperationKind::LoopCut);
        self.loop_placement = Some(crate::loop_cut_interaction::Placement::for_capture(seed));
        self.status =
            "Loop hover/click/Enter, transient preview, save guards, failed save, Apply, Undo/Redo and reopen verified".into();
        Ok(())
    }

    pub fn smoke_topology_preview(
        &mut self,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.smoke_modeling_previews()?;
        self.scene = Scene::default();
        self.sync_draft();
        let object_id = ezee_core::ObjectId(1);
        self.execute(Command::CreateCube {
            name: "Fill boundary preview".into(),
            size: 2.0,
        });
        self.execute(Command::DeleteFaces {
            object_id,
            face_ids: vec![ezee_core::ComponentId(10)],
        });
        self.execute(Command::UvBoxProject {
            object_id,
            tiles_per_meter: 1.0,
        });
        let edges = self
            .scene
            .object(object_id)?
            .mesh
            .edges()?
            .into_iter()
            .filter(|e| e.faces.len() == 1)
            .map(|e| e.edge)
            .collect();
        self.execute(Command::SelectEdges { object_id, edges });
        self.mode = SelectionMode::Edge;
        self.sync_transform_mode();
        self.modeling.fill_triangulate = true;
        self.activate_operation(OperationKind::FillHoles);
        self.frame_all();
        self.status = "48 preview/profile cases passed: Fill/Triangulate and Connect preview, Save, cancellation, history and agent guards".into();
        Ok(())
    }

    pub fn smoke_bridge_preview(&mut self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.smoke_modeling_previews()?;
        self.scene = Scene::default();
        self.sync_draft();
        let object_id = ezee_core::ObjectId(1);
        self.execute(Command::CreateCube {
            name: "Bridge two caps".into(),
            size: 2.0,
        });
        self.execute(Command::DeleteFaces {
            object_id,
            face_ids: vec![
                ezee_core::ComponentId(11),
                ezee_core::ComponentId(12),
                ezee_core::ComponentId(13),
                ezee_core::ComponentId(14),
            ],
        });
        self.execute(Command::UvBoxProject {
            object_id,
            tiles_per_meter: 1.0,
        });
        let edges = self
            .scene
            .object(object_id)?
            .mesh
            .edges()?
            .into_iter()
            .filter(|e| e.faces.len() == 1)
            .map(|e| e.edge)
            .collect();
        self.execute(Command::SelectEdges { object_id, edges });
        self.mode = SelectionMode::Edge;
        self.sync_transform_mode();
        self.modeling.bridge_spans = 4;
        self.modeling.bridge_twist = 0;
        self.modeling.bridge_taper = 0.7;
        self.activate_operation(OperationKind::Bridge);
        self.frame_all();
        self.status = "52 preview/profile cases passed; Bridge, both Connect tools and Weld include Apply, cancel, Save, history and agent guards".into();
        Ok(())
    }

    pub fn modeling_preview_pending(&self) -> bool {
        self.modeling_preview.enabled
            && self.modeling_command().is_ok()
            && !self.has_nonmodeling_drafts()
            && self.drag.is_none()
    }

    pub fn modeling_command(&self) -> Result<Command, String> {
        let operation = self.operation.ok_or("No modeling operation is active.")?;
        if operation == OperationKind::LoopCut {
            if let Some(placement) = &self.loop_placement {
                if !placement.locked() {
                    return Err("Click a visible source edge to choose it before applying.".into());
                }
                return placement
                    .seed
                    .map(|seed| self.modeling.loop_command(seed))
                    .ok_or_else(|| "Hover a visible source edge, then click to choose it.".into());
            }
        }
        self.modeling
            .command(operation, self.mode, self.scene.selection())
    }

    pub fn refresh_modeling_preview(&mut self) {
        let command = self
            .loop_placement
            .as_ref()
            .and_then(|placement| placement.seed)
            .filter(|_| self.operation == Some(OperationKind::LoopCut))
            .map(|seed| self.modeling.loop_command(seed))
            .or_else(|| self.modeling_command().ok());
        let blocked = self.has_nonmodeling_drafts() || self.drag.is_some();
        self.modeling_preview.update(&self.scene, command, blocked);
    }

    pub fn cancel_operation(&mut self) {
        self.operation = None;
        self.loop_placement = None;
        self.knife_placement = None;
        self.modeling_preview.clear();
        self.operation_error = None;
        self.operation_feedback.clear();
    }

    pub fn activate_operation(&mut self, operation: OperationKind) {
        if self.shape_editor.active().is_some() {
            self.status = "Finish target editing before modeling operations".into();
            return;
        }
        if self.drag.is_some() {
            self.status = "Finish or cancel the transform gesture before modeling".into();
            return;
        }
        self.autosave_before_risky_edit();
        self.sync_transform_mode();
        if operation == OperationKind::BevelAll {
            self.modeling.bevel_boundary_mode = BevelBoundaryMode::ClosedOnly;
        }
        if operation == OperationKind::Attach && self.operation != Some(OperationKind::Attach) {
            self.modeling.attach_target = self.scene.selection().active_object;
            let target = self.modeling.attach_target;
            self.modeling
                .attach_sources
                .retain(|id| Some(*id) != target && self.scene.objects().contains_key(id));
        }
        if operation.is_boolean() && !self.operation.is_some_and(OperationKind::is_boolean) {
            let target = self
                .scene
                .selection()
                .active_object
                .filter(|id| self.scene.objects().contains_key(id));
            self.modeling.boolean_target = target;
            self.modeling.boolean_operand = self
                .scene
                .objects()
                .keys()
                .copied()
                .find(|id| Some(*id) != target);
        }
        self.operation = Some(operation);
        self.loop_placement = None;
        self.modeling_preview.clear();
        self.operation_error = None;
        self.operation_feedback.clear();
        self.status = format!("{}: edit values, then Apply", operation.label());
        self.refresh_modeling_preview();
    }

    pub fn begin_loop_placement(&mut self) {
        if self.has_nonmodeling_drafts() || self.document_guard.pending.is_some() {
            self.status = "Apply or reset other drafts before placing a loop cut".into();
            return;
        }
        self.mode = SelectionMode::Edge;
        self.activate_operation(OperationKind::LoopCut);
        if self.operation == Some(OperationKind::LoopCut) {
            self.loop_placement = Some(crate::loop_cut_interaction::Placement::default());
            self.box_selection.cancel();
            self.modeling_preview.clear();
            self.status =
                "Loop cut: hover a source edge, click to choose, then slide and confirm".into();
        }
    }

    pub fn update_loop_placement(&mut self, response: &egui::Response) {
        let Some(placement) = &mut self.loop_placement else {
            return;
        };
        let center = self.modeling.loop_center(&self.scene, placement.seed);
        let seed = placement.seed;
        let update = placement.update(response, &self.scene, &self.camera, self.mode, center);
        match update {
            crate::loop_cut_interaction::Update::None => {}
            crate::loop_cut_interaction::Update::Cancel => {
                self.cancel_operation();
                self.status = "Loop placement cancelled; committed geometry unchanged".into();
            }
            crate::loop_cut_interaction::Update::Confirm => self.apply_operation(),
            crate::loop_cut_interaction::Update::Slide(center) => {
                self.modeling.set_loop_center(&self.scene, seed, center);
            }
        }
        self.refresh_modeling_preview();
    }

    pub fn apply_operation(&mut self) {
        let Some(operation) = self.operation else {
            return;
        };
        let blocked = self.has_nonmodeling_drafts() || self.document_guard.pending.is_some();
        let result = if self.loop_placement.is_some() {
            if blocked {
                Err(
                    "Apply or reset other drafts and resolve document dialogs before modeling."
                        .into(),
                )
            } else {
                self.modeling_command().and_then(|command| {
                    let name = command.name();
                    self.scene
                        .execute_batch_from(
                            self.scene.project_id,
                            self.scene.revision,
                            vec![command],
                            false,
                            ezee_core::CommandOrigin::new("native", name),
                        )
                        .map(|execution| (name, modeling_result_feedback(&execution.results)))
                        .map_err(|error| error.to_string())
                })
            }
        } else {
            self.modeling
                .apply(&mut self.scene, operation, self.mode, blocked)
        };
        match result {
            Ok((name, feedback)) => {
                self.repeat_operation
                    .record(&self.scene, operation, &self.modeling);
                self.sync_draft();
                if matches!(
                    operation,
                    OperationKind::Bevel
                        | OperationKind::BevelAll
                        | OperationKind::Dissolve
                        | OperationKind::Detach
                        | OperationKind::Bridge
                        | OperationKind::ConnectBoundaryEdges
                        | OperationKind::FillHoles
                        | OperationKind::Triangulate
                        | OperationKind::Quadrangulate
                ) {
                    self.mode = SelectionMode::Face;
                }
                if operation == OperationKind::Knife {
                    self.mode = SelectionMode::Edge;
                }
                self.status = if feedback.is_empty() {
                    name.into()
                } else {
                    format!("{name}: {feedback}")
                };
                self.cancel_operation();
            }
            Err(error) => {
                self.status = error.clone();
                self.operation_error = Some(error);
                self.operation_feedback.clear();
            }
        }
    }

    pub fn operation_panel(&mut self, ctx: &egui::Context) {
        let Some(operation) = self.operation else {
            finish_operation_focus(ctx, true);
            return;
        };
        let (opening, escape_closes) = begin_operation_focus(ctx);
        let mut open = true;
        let mut apply = false;
        let mut reset = false;
        let mut close = escape_closes;
        let mut chosen_operation = None;
        let mut place_loop = false;
        let mut numeric_loop = false;
        let previous_preview_key = self.modeling_preview.key.clone();
        let selection = self.scene.selection().clone();
        let attach_candidates: Vec<(ObjectId, String, bool)> = self
            .scene
            .objects()
            .values()
            .map(|object| (object.id, object.name.clone(), object.hidden))
            .collect();
        let selection_problem = self.modeling_command().err();
        let blocked = self.has_nonmodeling_drafts() || self.document_guard.pending.is_some();
        egui::Window::new("Operation")
            .id(operation_window_id())
            .open(&mut open)
            .default_pos(egui::pos2(220.0, 110.0))
            .default_width(310.0)
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for candidate in [
                        OperationKind::FillHoles,
                        OperationKind::Triangulate,
                        OperationKind::Quadrangulate,
                        OperationKind::Knife,
                        OperationKind::Extrude,
                        OperationKind::Inset,
                        OperationKind::LoopCut,
                        OperationKind::EdgeSlide,
                        OperationKind::Bevel,
                        OperationKind::BevelAll,
                        OperationKind::Dissolve,
                        OperationKind::Detach,
                        OperationKind::Attach,
                        OperationKind::BooleanUnionDisjoint,
                        OperationKind::BooleanBoxUnion,
                        OperationKind::BooleanBoxIntersection,
                        OperationKind::BooleanBoxDifference,
                        OperationKind::FreezeTransforms,
                        OperationKind::ResetTransforms,
                        OperationKind::Bridge,
                        OperationKind::ConnectEdges,
                        OperationKind::ConnectBoundaryEdges,
                        OperationKind::RollBoundaryEdge,
                        OperationKind::Weld,
                    ] {
                        if operation_choice(ui, operation == candidate, candidate, opening)
                            .clicked()
                        {
                            chosen_operation = Some(candidate);
                        }
                    }
                });
                ui.separator();
                ui.heading(operation.label());
                if let Some(object) = selection
                    .active_object
                    .and_then(|id| self.scene.object(id).ok())
                {
                    ui.label(format!(
                        "{} (#{}) / {:?} mode",
                        object.name, object.id.0, self.mode
                    ));
                } else {
                    ui.label("No active object");
                }
                ui.small(format!(
                    "{} vertices / {} edges / {} faces selected",
                    selection.vertices.len(),
                    selection.edges.len(),
                    selection.faces.len()
                ));
                ui.separator();
                parameter_scroll(ui, ctx.screen_rect().height(), |ui| {
                        let previous_parameters = self.modeling.clone();
                        self.modeling.controls(ui, operation, self.mode);
                        if operation == OperationKind::Attach {
                            ui.separator();
                            let selected_target = self.modeling.attach_target.or(selection.active_object);
                            let target_label = attach_candidates.iter().find(|(id, _, _)| Some(*id) == selected_target)
                                .map_or_else(|| "Choose target".to_owned(), |(id, name, hidden)| format!("{} (#{}){}", name, id.0, if *hidden { " [hidden]" } else { "" }));
                            let attach_target_combo = egui::ComboBox::from_label("Target object")
                                .selected_text(target_label)
                                .show_ui(ui, |ui| {
                                    for (id, name, hidden) in &attach_candidates {
                                        let label = format!("{} (#{}){}", name, id.0, if *hidden { " [hidden]" } else { "" });
                                        if focus_outline(ui.selectable_value(&mut self.modeling.attach_target, Some(*id), label)).changed() {
                                            self.modeling.attach_sources.retain(|source| source != id);
                                        }
                                    }
                                });
                            focus_outline(attach_target_combo.response);
                            ui.label("Source objects to attach");
                            for (id, name, hidden) in &attach_candidates {
                                if Some(*id) == self.modeling.attach_target.or(selection.active_object) { continue; }
                                let mut checked = self.modeling.attach_sources.contains(id);
                                let label = if *hidden {
                                    format!("{} (#{}) [hidden]", name, id.0)
                                } else {
                                    format!("{} (#{})", name, id.0)
                                };
                                if focus_outline(ui.checkbox(&mut checked, label)).changed() {
                                    if checked {
                                        self.modeling.attach_sources.push(*id);
                                    } else {
                                        self.modeling.attach_sources.retain(|source| source != id);
                                    }
                                    self.modeling.attach_sources.sort();
                                    self.modeling.attach_sources.dedup();
                                }
                            }
                            if self.modeling.attach_sources.is_empty() {
                                ui.small("Choose at least one source object.");
                            }
                        }
                        if operation.is_boolean() {
                            boolean_object_controls(
                                ui,
                                &attach_candidates,
                                &mut self.modeling.boolean_target,
                                &mut self.modeling.boolean_operand,
                                selection.active_object,
                            );
                        }
                        if operation == OperationKind::LoopCut {
                            if let Some(placement) = &self.loop_placement {
                                ui.small(placement.hint());
                                if let Some(seed) = placement.seed {
                                    ui.small(format!("Seed: object #{} / edge {}–{}{}", seed.object_id.0, seed.edge.from.0, seed.edge.to.0, if placement.locked() { " (chosen)" } else { " (hover)" }));
                                }
                                numeric_loop = named_button(
                                    ui.button("Use selected edge / numeric input"),
                                    "Use selected edge or numeric loop cut input",
                                )
                                .clicked();
                            } else {
                                place_loop = named_button(
                                    ui.button("Place in viewport"),
                                    "Place loop cut in viewport",
                                )
                                .clicked();
                            }
                        }
                        if previous_parameters != self.modeling {
                            self.operation_error = None;
                            self.operation_feedback.clear();
                        }
                    });
                if named_checkbox(
                    ui.checkbox(&mut self.modeling_preview.enabled, "Preview in viewport"),
                    "Preview modeling operation in viewport",
                    self.modeling_preview.enabled,
                ).changed() {
                    self.operation_error = None;
                }
                self.refresh_modeling_preview();
                operation_error_control(ui, "operation_preview_error", "Modeling preview error", self.modeling_preview.error.as_deref());
                if self.modeling_preview.error.is_some() {
                    ui.small("Showing committed geometry. Reduce the value or cancel this operation.");
                } else if let Some(scene) = &self.modeling_preview.scene {
                    if let Some(object) = scene.selection().active_object.and_then(|id| scene.object(id).ok()) {
                        ui.small(format!("Preview: {} vertices / {} faces", object.mesh.vertices.len(), object.mesh.faces.len()));
                    }
                }
                operation_status_control(ui, "operation_selection_hint", selection_problem.as_deref().unwrap_or_default());
                operation_error_control(ui, "operation_blocked", "Modeling operation blocked", blocked.then_some("Apply or reset other drafts and resolve document dialogs before modeling."));
                operation_error_control(ui, "operation_commit_error", "Modeling operation error", self.operation_error.as_deref());
                operation_status_control(ui, "operation_preview_feedback", &self.modeling_preview.feedback);
                operation_status_control(ui, "operation_feedback", &self.operation_feedback);
                ui.separator();
                let footer = commit_buttons(ui, !blocked && selection_problem.is_none() && self.modeling_preview.error.is_none());
                apply = footer.0;
                reset = footer.1;
                close |= footer.2;
                ui.small("Apply commits one undo step and closes the panel. Escape cancels.");
                ui.small("Save includes an active preview. Render and agents read committed geometry.");
                if self.loop_placement.is_some() {
                    ui.small("Click twice to choose and confirm. Right-click or changing the view cancels placement.");
                } else {
                    ui.small("Viewport selection and gizmos pause during preview; orbit/pan/zoom still work.");
                }
            });
        if !open || close {
            self.cancel_operation();
        } else if let Some(operation) = chosen_operation {
            self.activate_operation(operation);
        } else if place_loop {
            self.begin_loop_placement();
        } else if numeric_loop {
            self.loop_placement = None;
            self.modeling_preview.clear();
        } else if reset {
            self.modeling.reset(operation);
            self.operation_error = None;
            self.operation_feedback.clear();
        } else if apply {
            self.apply_operation();
        }
        finish_operation_focus(ctx, self.operation.is_none());
        self.refresh_modeling_preview();
        // Parameter controls run after the viewport. Draw the updated candidate next frame.
        if previous_preview_key != self.modeling_preview.key {
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ezee_core::{ComponentId, ComponentTargets, EdgeRef, ObjectId, Transform};

    fn keyboard_event(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn transform_channel_checkboxes_support_named_tab_space_states_and_empty_mask_alerts() {
        struct ChannelHarness {
            ctx: egui::Context,
            source: Scene,
            parameters: OperationParameters,
            preview: ModelingPreview,
            operation: OperationKind,
            opening: bool,
        }
        impl ChannelHarness {
            fn frame(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
                let ctx = self.ctx.clone();
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(700.0, 450.0),
                        )),
                        focused: true,
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            let opener = ui.button("Transform channel test opener");
                            if self.opening {
                                opener.request_focus();
                            }
                            self.parameters
                                .controls(ui, self.operation, SelectionMode::Object);
                            let command = self
                                .parameters
                                .command(
                                    self.operation,
                                    SelectionMode::Object,
                                    self.source.selection(),
                                )
                                .unwrap();
                            self.preview.update(&self.source, Some(command), false);
                            operation_error_control(
                                ui,
                                "transform_channel_preview_error",
                                "Modeling preview error",
                                self.preview.error.as_deref(),
                            );
                            let _ = commit_buttons(ui, self.preview.error.is_none());
                        });
                    },
                );
                self.opening = false;
                output
            }

            fn key(&mut self, key: egui::Key) -> egui::FullOutput {
                let _ = self.frame(vec![keyboard_event(key)]);
                self.frame(vec![egui::Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed: false,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }])
            }
        }
        for (operation, verb) in [
            (OperationKind::FreezeTransforms, "Freeze"),
            (OperationKind::ResetTransforms, "Reset"),
        ] {
            let mut source = selected_cube(SelectionMode::Object);
            source
                .execute(Command::Transform {
                    object_id: ObjectId(1),
                    transform: Transform {
                        translation: [1.0, 2.0, 3.0],
                        rotation_degrees: [10.0, 20.0, 30.0],
                        scale: [1.2, 0.8, 2.0],
                    },
                })
                .unwrap();
            let before = source.summary().unwrap();
            let journal = serde_json::to_value(source.command_log_file().unwrap()).unwrap();
            let mut h = ChannelHarness {
                ctx: egui::Context::default(),
                source,
                parameters: OperationParameters::default(),
                preview: ModelingPreview::default(),
                operation,
                opening: true,
            };
            h.ctx.enable_accesskit();
            let _ = h.frame(Vec::new());
            let output = h.frame(Vec::new());
            let tree = output.platform_output.accesskit_update.unwrap();
            let mut control_ids = Vec::new();
            for channel in ["Translation", "Rotation", "Scale"] {
                let label = format!("{verb} {channel}");
                let (id, node) = tree
                    .nodes
                    .iter()
                    .find(|(_, node)| node.label() == Some(label.as_str()))
                    .expect("named channel checkbox");
                assert_eq!(node.role(), egui::accesskit::Role::CheckBox);
                assert_eq!(node.toggled(), Some(egui::accesskit::Toggled::True));
                assert!(node.supports_action(egui::accesskit::Action::Focus));
                assert!(!node.is_disabled());
                control_ids.push(*id);
            }
            for (index, channel) in ["Translation", "Rotation", "Scale"].into_iter().enumerate() {
                let output = h.key(egui::Key::Tab);
                let label = format!("{verb} {channel}");
                let tree = output.platform_output.accesskit_update.as_ref().unwrap();
                assert_eq!(tree.focus, control_ids[index]);
                assert!(tree
                    .nodes
                    .iter()
                    .any(|(id, node)| *id == tree.focus && node.label() == Some(label.as_str())));
                assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
                    egui::epaint::Shape::Rect(rect) if rect.stroke.color == ACCENT && rect.stroke.width == 2.0)),
                    "{label} must have a visible keyboard focus outline");
                let output = h.key(egui::Key::Space);
                let tree = output.platform_output.accesskit_update.unwrap();
                assert_eq!(tree.focus, control_ids[index]);
                for (channel_index, id) in control_ids.iter().enumerate() {
                    let node = &tree
                        .nodes
                        .iter()
                        .find(|(node_id, _)| node_id == id)
                        .unwrap()
                        .1;
                    assert_eq!(
                        node.toggled(),
                        Some(if channel_index <= index {
                            egui::accesskit::Toggled::False
                        } else {
                            egui::accesskit::Toggled::True
                        })
                    );
                }
            }
            assert!(h.preview.scene.is_none());
            assert!(h
                .preview
                .error
                .as_deref()
                .is_some_and(|error| error.contains("at least one transform channel")));
            let output = h.frame(Vec::new());
            let tree = output.platform_output.accesskit_update.unwrap();
            let alert = &tree
                .nodes
                .iter()
                .find(|(_, node)| node.role() == egui::accesskit::Role::Alert)
                .unwrap()
                .1;
            assert!(alert
                .label()
                .is_some_and(|label| label.contains("at least one transform channel")));
            assert_eq!(alert.live(), Some(egui::accesskit::Live::Assertive));
            assert!(alert.is_live_atomic());
            assert!(!alert.supports_action(egui::accesskit::Action::Focus));
            let apply = &tree
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some("Apply modeling operation"))
                .unwrap()
                .1;
            assert!(apply.is_disabled());
            assert_eq!(h.source.summary().unwrap(), before);
            assert_eq!(
                serde_json::to_value(h.source.command_log_file().unwrap()).unwrap(),
                journal
            );
            // Space can recover the focused last checkbox without touching
            // committed geometry or moving focus to the alert/footer.
            let output = h.key(egui::Key::Space);
            assert!(h.preview.scene.is_some() && h.preview.error.is_none());
            let tree = output.platform_output.accesskit_update.unwrap();
            assert_eq!(tree.focus, control_ids[2]);
            assert_eq!(h.source.summary().unwrap(), before);
        }
    }

    fn operation_frame(
        ctx: &egui::Context,
        open: &mut bool,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        ctx.run(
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
                egui::CentralPanel::default().show(ctx, |ui| {
                    let _ = ui.button("Modeling toolbar");
                });
                let (opening, escape_closes) = if *open {
                    begin_operation_focus(ctx)
                } else {
                    finish_operation_focus(ctx, true);
                    (false, false)
                };
                if !*open {
                    return;
                }
                let mut window_open = true;
                let mut close = escape_closes;
                egui::Window::new("Operation")
                    .id(operation_window_id())
                    .open(&mut window_open)
                    .show(ctx, |ui| {
                        operation_choice(ui, true, OperationKind::Extrude, opening);
                        ui.separator();
                        OperationParameters::default().controls(
                            ui,
                            OperationKind::Extrude,
                            SelectionMode::Face,
                        );
                        let (_, _, cancel, _) = commit_buttons(ui, true);
                        close |= cancel;
                    });
                *open = window_open && !close;
                finish_operation_focus(ctx, !*open);
            },
        )
    }

    #[test]
    fn operation_opens_with_named_radio_focus_and_restores_a_live_background_opener() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut open = true;
        let mut opener = None;
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200.0, 850.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let response = ui.button("Modeling toolbar");
                    opener = Some(response.id);
                    response.request_focus();
                });
            },
        );
        let output = operation_frame(&ctx, &mut open, Vec::new());
        let tree = output.platform_output.accesskit_update.unwrap();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.label() == Some("Modeling operation: Extrude")
                && node.role() == egui::accesskit::Role::RadioButton
        }));
        assert_eq!(
            tree.nodes
                .iter()
                .find(|(id, _)| *id == tree.focus)
                .and_then(|(_, node)| node.label()),
            Some("Modeling operation: Extrude")
        );
        open = false;
        let output = operation_frame(&ctx, &mut open, Vec::new());
        assert_eq!(ctx.memory(|memory| memory.focused()), opener);
        let tree = output.platform_output.accesskit_update.unwrap();
        assert!(tree.nodes.iter().any(|(id, _)| *id == tree.focus));
    }

    #[test]
    fn operation_escape_ignores_unrelated_focus_and_popup_escape_is_first() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut open = true;
        let _ = operation_frame(&ctx, &mut open, Vec::new());
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200.0, 850.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.button("Unrelated editor control").request_focus();
                });
            },
        );
        let _ = operation_frame(&ctx, &mut open, Vec::new());
        let output = operation_frame(&ctx, &mut open, vec![keyboard_event(egui::Key::Escape)]);
        assert!(open);
        assert!(tree_has_focus_node(&output));

        open = false;
        let _ = operation_frame(&ctx, &mut open, Vec::new());
        open = true;
        let _ = operation_frame(&ctx, &mut open, Vec::new());
        let _ = operation_frame(&ctx, &mut open, Vec::new());
        // Exercise a production operation ComboBox, not a mocked popup flag.
        let mut found_combo = false;
        for _ in 0..12 {
            let _ = operation_frame(&ctx, &mut open, vec![keyboard_event(egui::Key::Tab)]);
            let output = operation_frame(&ctx, &mut open, Vec::new());
            let tree = output.platform_output.accesskit_update.as_ref().unwrap();
            if tree
                .nodes
                .iter()
                .any(|(id, node)| *id == tree.focus && node.label() == Some("Extrude direction"))
            {
                found_combo = true;
                break;
            }
        }
        assert!(found_combo);
        let _ = operation_frame(&ctx, &mut open, vec![keyboard_event(egui::Key::Enter)]);
        assert!(ctx.memory(|memory| memory.any_popup_open()));
        let output = operation_frame(&ctx, &mut open, vec![keyboard_event(egui::Key::Escape)]);
        assert!(open);
        assert!(tree_has_focus_node(&output));
        assert!(!ctx.memory(|memory| memory.any_popup_open()));
        let _ = operation_frame(&ctx, &mut open, vec![keyboard_event(egui::Key::Escape)]);
        assert!(!open);
    }

    fn tree_has_focus_node(output: &egui::FullOutput) -> bool {
        output
            .platform_output
            .accesskit_update
            .as_ref()
            .is_some_and(|tree| tree.nodes.iter().any(|(id, _)| *id == tree.focus))
    }

    #[test]
    fn operation_footer_skips_disabled_apply_and_reaches_reset_then_cancel_by_keyboard() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut parameters = OperationParameters {
            extrude: 2.7,
            ..Default::default()
        };
        let mut open = true;
        let mut reset_count = 0;
        let mut draw = |events: Vec<egui::Event>, focus_reset: bool| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(600.0, 500.0),
                    )),
                    events,
                    focused: true,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        if focus_reset {
                            ui.memory_mut(|memory| memory.request_focus(ui.next_auto_id()));
                        }
                        let (apply, reset, cancel, _) = commit_buttons(ui, false);
                        assert!(!apply);
                        if reset {
                            parameters.reset(OperationKind::Extrude);
                            reset_count += 1;
                        }
                        if cancel {
                            open = false;
                        }
                    });
                },
            )
        };
        let _ = draw(Vec::new(), false);
        let _ = draw(vec![keyboard_event(egui::Key::Tab)], false);
        let output = draw(Vec::new(), false);
        assert!(output
            .platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .iter()
            .any(
                |(_, node)| node.label() == Some("Apply modeling operation") && node.is_disabled()
            ));
        let _ = draw(vec![keyboard_event(egui::Key::Enter)], false);
        let _ = draw(vec![keyboard_event(egui::Key::Tab)], false);
        let _ = draw(Vec::new(), false);
        let _ = draw(vec![keyboard_event(egui::Key::Enter)], false);
        assert_eq!(reset_count, 1);
        assert_eq!(parameters.extrude, OperationParameters::default().extrude);
        assert!(!open);
    }

    #[test]
    fn operation_status_feedback_is_stable_polite_atomic_and_preserves_focus() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut saved_id = None;
        for (index, text) in [
            "",
            "Select a face before extruding.",
            "Effective bevel width 0.200000 m",
            "",
        ]
        .into_iter()
        .enumerate()
        {
            let mut status = None;
            let mut editor = None;
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(460.0, 300.0),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let button = ui.button("Keep keyboard focus");
                        if index == 0 {
                            button.request_focus();
                        }
                        editor = Some(button.id);
                        if index % 2 == 0 {
                            ui.label("Other preview details");
                        }
                        status =
                            Some(operation_status_control(ui, "test_operation_status", text).id);
                    });
                },
            );
            assert_eq!(ctx.memory(|memory| memory.focused()), editor);
            let id = status.unwrap();
            assert_eq!(*saved_id.get_or_insert(id), id);
            let tree = output.platform_output.accesskit_update.unwrap();
            let node = &tree
                .nodes
                .iter()
                .find(|(node_id, _)| *node_id == id.value().into())
                .unwrap()
                .1;
            assert_eq!(node.role(), egui::accesskit::Role::Status);
            assert_eq!(node.live(), Some(egui::accesskit::Live::Polite));
            assert!(node.is_live_atomic());
            assert_eq!(node.label(), Some(text));
            assert!(!node.supports_action(egui::accesskit::Action::Focus));
        }
    }

    #[test]
    fn operation_errors_have_stable_live_semantics_and_preserve_keyboard_focus() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut parameter = 0.2_f32;
        let mut error_id = None;
        let mut field_id = None;
        for (index, message) in [
            None,
            Some("Bevel width overlaps another edge"),
            Some("Bevel width overlaps another edge. Reduce the width to fit the selected source corners and then apply the operation again."),
            Some("Bevel width overlaps another edge. Reduce the width to fit the selected source corners and then apply the operation again."),
            None,
        ]
        .into_iter()
        .enumerate()
        {
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(370.0, 500.0),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let field = ui.add(egui::DragValue::new(&mut parameter));
                        field_id = Some(field.id);
                        if index == 0 {
                            field.request_focus();
                        }
                        // Other preview output can appear/disappear above the error.
                        if index % 2 == 0 {
                            ui.label("Preview mesh statistics");
                        }
                        let response = operation_error_control(
                            ui,
                            "test_preview_error",
                            "Modeling preview error",
                            message,
                        );
                        assert_eq!(*error_id.get_or_insert(response.id), response.id);
                    });
                },
            );
            assert_eq!(ctx.memory(|memory| memory.focused()), field_id);
            let tree = output.platform_output.accesskit_update.expect("error tree");
            let id = egui::accesskit::NodeId(error_id.unwrap().value());
            let node = tree.nodes.iter().find(|(node_id, _)| *node_id == id).map(|(_, node)| node).expect("stable error node");
            assert_eq!(node.role(), egui::accesskit::Role::Alert);
            assert_eq!(node.live(), Some(egui::accesskit::Live::Assertive));
            assert!(node.is_live_atomic());
            assert_eq!(node.label(), Some(message.map_or_else(String::new, |value| format!("Modeling preview error: {value}")).as_str()));
            assert!(!node.supports_action(egui::accesskit::Action::Focus));
        }
    }

    #[test]
    fn operation_footer_publishes_named_actions_and_focus_outline() {
        let context = egui::Context::default();
        context.enable_accesskit();
        let mut update = None;
        for _ in 0..2 {
            let output = context.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(700.0, 400.0),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let _ = commit_buttons(ui, true);
                    });
                },
            );
            if output.platform_output.accesskit_update.is_some() {
                update = output.platform_output.accesskit_update;
            }
        }
        let tree = update.expect("operation footer publishes an AccessKit tree");
        let labels: Vec<String> = tree
            .nodes
            .iter()
            .filter_map(|(_, node)| node.label().map(ToOwned::to_owned))
            .collect();
        for expected in [
            "Apply modeling operation",
            "Reset operation values",
            "Cancel and close operation",
        ] {
            assert!(
                labels.iter().any(|label| label == expected),
                "missing AccessKit label {expected:?}; labels={labels:?}"
            );
        }
    }

    fn boolean_accessibility_frame(
        context: &egui::Context,
        target: &mut Option<ObjectId>,
        operand: &mut Option<ObjectId>,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let candidates = vec![
            (ObjectId(1), "Boolean target".to_owned(), false),
            (ObjectId(2), "Boolean operand".to_owned(), false),
        ];
        context.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                events,
                focused: true,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    boolean_object_controls(ui, &candidates, target, operand, Some(ObjectId(1)));
                    operation_error_control(
                        ui,
                        "boolean_equal_error",
                        "Boolean union error",
                        Some("Boolean union target and operand must be distinct objects."),
                    );
                    operation_status_control(
                        ui,
                        "boolean_feedback",
                        "Retained target #1; removed operand #2",
                    );
                    let _ = commit_buttons(ui, true);
                });
            },
        )
    }

    #[test]
    fn boolean_operation_controls_publish_target_operand_feedback_and_commit_labels() {
        let context = egui::Context::default();
        context.enable_accesskit();
        let mut target = Some(ObjectId(1));
        let mut operand = Some(ObjectId(2));
        let mut output = None;
        for _ in 0..2 {
            let frame =
                boolean_accessibility_frame(&context, &mut target, &mut operand, Vec::new());
            if frame.platform_output.accesskit_update.is_some() {
                output = frame.platform_output.accesskit_update;
            }
        }
        let tree = output.expect("Boolean controls publish an AccessKit tree");
        let labels: Vec<String> = tree
            .nodes
            .iter()
            .filter_map(|(_, node)| node.label().map(ToOwned::to_owned))
            .collect();
        for expected in [
            "Target object",
            "Operand object",
            "Apply modeling operation",
            "Reset operation values",
            "Cancel and close operation",
            "Boolean union error: Boolean union target and operand must be distinct objects.",
            "Retained target #1; removed operand #2",
        ] {
            assert!(
                labels.iter().any(|label| label == expected),
                "missing AccessKit label {expected:?}; labels={labels:?}"
            );
        }
        let alert = tree
            .nodes
            .iter()
            .find(|(_, node)| node.role() == egui::accesskit::Role::Alert)
            .map(|(_, node)| node)
            .expect("Boolean equal-operand feedback is an alert");
        assert_eq!(
            alert.label(),
            Some("Boolean union error: Boolean union target and operand must be distinct objects.")
        );
        assert_eq!(alert.live(), Some(egui::accesskit::Live::Assertive));
    }

    #[test]
    fn boolean_operation_keyboard_traversal_reaches_selectors_and_footer_actions() {
        let context = egui::Context::default();
        context.enable_accesskit();
        let mut target = Some(ObjectId(1));
        let mut operand = Some(ObjectId(2));
        let mut focused_labels = Vec::new();
        for index in 0..20 {
            let output = boolean_accessibility_frame(
                &context,
                &mut target,
                &mut operand,
                (index > 0)
                    .then(|| keyboard_event(egui::Key::Tab))
                    .into_iter()
                    .collect(),
            );
            if let Some(tree) = output.platform_output.accesskit_update {
                if let Some(label) = tree
                    .nodes
                    .iter()
                    .find(|(id, _)| *id == tree.focus)
                    .and_then(|(_, node)| node.label())
                {
                    focused_labels.push(label.to_owned());
                }
            }
        }
        for expected in [
            "Target object",
            "Operand object",
            "Apply modeling operation",
            "Reset operation values",
            "Cancel and close operation",
        ] {
            assert!(
                focused_labels.iter().any(|label| label == expected),
                "keyboard traversal never focused {expected:?}; focused={focused_labels:?}"
            );
        }
    }

    #[test]
    fn operation_parameters_publish_named_extrude_controls() {
        let context = egui::Context::default();
        context.enable_accesskit();
        let mut parameters = OperationParameters::default();
        let mut update = None;
        for _ in 0..2 {
            let output = context.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(700.0, 500.0),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        parameters.controls(ui, OperationKind::Extrude, SelectionMode::Face);
                    });
                },
            );
            if output.platform_output.accesskit_update.is_some() {
                update = output.platform_output.accesskit_update;
            }
        }
        let tree = update.expect("operation controls publish an AccessKit tree");
        let labels: Vec<String> = tree
            .nodes
            .iter()
            .filter_map(|(_, node)| node.label().map(ToOwned::to_owned))
            .collect();
        for expected in [
            "Extrude distance in meters",
            "Extrude individual faces",
            "Extrude direction",
        ] {
            assert!(
                labels.iter().any(|label| label == expected),
                "missing AccessKit label {expected:?}; labels={labels:?}"
            );
        }
    }

    #[test]
    fn short_native_windows_keep_profile_footer_outside_parameter_scroll() {
        for height in [660.0, 768.0] {
            let context = egui::Context::default();
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1360.0, height));
            let mut parameters = OperationParameters {
                bevel_segments: 16,
                bevel_profile_curve: Some(crate::bevel_profile::rounded_profile(16, 0.5)),
                ..Default::default()
            };
            let mut footer = egui::Rect::NOTHING;
            let mut content_scrolls = false;
            for _ in 0..3 {
                let input = egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                };
                let _ = context.run(input, |ctx| {
                    egui::Window::new("Operation")
                        .default_pos(egui::pos2(220.0, 110.0))
                        .default_width(310.0)
                        .resizable(false)
                        .collapsible(false)
                        .show(ctx, |ui| {
                            // Reserve the production catalog, selection header,
                            // and title before rendering real profile controls.
                            ui.allocate_space(egui::vec2(310.0, 170.0));
                            let scroll = parameter_scroll(ui, height, |ui| {
                                parameters.controls(ui, OperationKind::Bevel, SelectionMode::Edge);
                            });
                            content_scrolls = scroll.content_size.y > scroll.inner_rect.height();
                            ui.checkbox(&mut true, "Preview in viewport");
                            ui.small("Preview: 104 vertices / 55 faces");
                            ui.label("Effective bevel width 0.400000 m");
                            ui.separator();
                            (_, _, _, footer) = commit_buttons(ui, true);
                            ui.small(
                                "Apply commits one undo step and closes the panel. Escape cancels.",
                            );
                        });
                });
            }
            assert!(content_scrolls, "17 points must scroll at height {height}");
            assert!(
                screen.contains_rect(footer),
                "footer {footer:?} outside screen {screen:?}"
            );
        }
    }

    fn selected_cube(mode: SelectionMode) -> Scene {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Operation fixture".into(),
                size: 2.0,
            })
            .unwrap();
        let object_id = scene.selection().active_object.unwrap();
        let mesh = &scene.object(object_id).unwrap().mesh;
        let selection = match mode {
            SelectionMode::Object => return scene,
            SelectionMode::Vertex => Command::SelectVertices {
                object_id,
                vertex_ids: vec![mesh.vertices[0].id],
            },
            SelectionMode::Edge => Command::SelectEdges {
                object_id,
                edges: vec![mesh.edges().unwrap()[0].edge],
            },
            SelectionMode::Face => Command::SelectFaces {
                object_id,
                face_ids: vec![mesh.faces[0].id],
            },
        };
        scene.execute(selection).unwrap();
        scene
    }

    fn attach_fixture(bake_evaluated: bool) -> (Scene, OperationParameters) {
        let mut scene = selected_cube(SelectionMode::Object);
        let target = scene.selection().active_object.unwrap();
        scene
            .execute(Command::CreateCube {
                name: "Attach source".into(),
                size: 1.0,
            })
            .unwrap();
        let source = scene.selection().active_object.unwrap();
        scene
            .execute(Command::Transform {
                object_id: source,
                transform: ezee_core::Transform {
                    translation: [2.0, 0.5, 0.0],
                    ..Default::default()
                },
            })
            .unwrap();
        scene
            .execute(Command::UvBoxProject {
                object_id: source,
                tiles_per_meter: 1.0,
            })
            .unwrap();
        if bake_evaluated {
            scene
                .execute(Command::AddBevel {
                    object_id: source,
                    name: "Baked source bevel".into(),
                    width: 0.08,
                    segments: 3,
                    profile: 0.5,
                    edge_mask: Vec::new(),
                    vertex_mask: Vec::new(),
                })
                .unwrap();
            let ezee_core::Modifier::Bevel(mut bevel) =
                scene.object(source).unwrap().modifiers[0].clone()
            else {
                panic!("missing source bevel")
            };
            bevel.show_viewport = false;
            scene
                .execute(Command::SetModifier {
                    object_id: source,
                    modifier: ezee_core::Modifier::Bevel(bevel),
                })
                .unwrap();
            for object_id in [target, source] {
                scene
                    .execute(Command::InsertTransformKeyframe {
                        object_id,
                        frame: 1.0,
                    })
                    .unwrap();
                let mut transform = scene.object(object_id).unwrap().transform.clone();
                transform.translation[2] = 1.0;
                scene
                    .execute(Command::Transform {
                        object_id,
                        transform,
                    })
                    .unwrap();
                scene
                    .execute(Command::InsertTransformKeyframe {
                        object_id,
                        frame: 11.0,
                    })
                    .unwrap();
            }
            scene.execute(Command::SetFrame { frame: 6.0 }).unwrap();
        }
        scene.execute(Command::SelectObject { id: target }).unwrap();
        (
            scene,
            OperationParameters {
                attach_target: Some(target),
                attach_sources: vec![source],
                attach_bake_evaluated: bake_evaluated,
                ..Default::default()
            },
        )
    }

    fn boolean_fixture() -> (Scene, OperationParameters, ObjectId, ObjectId) {
        let mut scene = selected_cube(SelectionMode::Object);
        let target = scene.selection().active_object.unwrap();
        scene
            .execute(Command::CreateCube {
                name: "Boolean operand".into(),
                size: 2.0,
            })
            .unwrap();
        let operand = scene.selection().active_object.unwrap();
        scene
            .execute(Command::TransformComponents {
                object_id: operand,
                targets: ComponentTargets {
                    vertices: (1..=8).map(ComponentId).collect(),
                    ..Default::default()
                },
                transform: Transform {
                    translation: [3.0, 0.0, 0.0],
                    ..Default::default()
                },
                space: ezee_core::TransformSpace::Local,
                pivot: None,
            })
            .unwrap();
        scene.execute(Command::SelectObject { id: target }).unwrap();
        (
            scene,
            OperationParameters {
                boolean_target: Some(target),
                boolean_operand: Some(operand),
                ..Default::default()
            },
            target,
            operand,
        )
    }

    #[test]
    fn box_boolean_panel_previews_apply_and_undo_all_three_operations() {
        for (operation, expected_volume) in [
            (OperationKind::BooleanBoxUnion, 12.0),
            (OperationKind::BooleanBoxIntersection, 4.0),
            (OperationKind::BooleanBoxDifference, 4.0),
        ] {
            let (mut source, parameters, target, operand) = boolean_fixture();
            source
                .execute(Command::TransformComponents {
                    object_id: operand,
                    targets: ComponentTargets {
                        vertices: (1..=8).map(ComponentId).collect(),
                        ..Default::default()
                    },
                    transform: Transform {
                        translation: [-2.0, 0.0, 0.0],
                        ..Default::default()
                    },
                    space: ezee_core::TransformSpace::Local,
                    pivot: None,
                })
                .unwrap();
            source
                .execute(Command::SelectObject { id: target })
                .unwrap();
            let before = source.summary().unwrap();
            let command = parameters
                .command(operation, SelectionMode::Object, source.selection())
                .unwrap();
            let mut preview = ModelingPreview::default();
            preview.update(&source, Some(command), false);
            assert!(preview.error.is_none(), "{:?}", preview.error);
            let expected = preview.scene.as_ref().unwrap().digest().unwrap();
            assert!(preview.feedback.contains("volume"));
            assert_eq!(source.summary().unwrap(), before);
            let (_, feedback) = parameters
                .apply(&mut source, operation, SelectionMode::Object, false)
                .unwrap();
            assert_eq!(feedback, preview.feedback);
            assert_eq!(source.digest().unwrap(), expected);
            let mesh =
                ezee_core::boolean_mesh_summary(&source.object(target).unwrap().mesh).unwrap();
            assert!((mesh.volume - expected_volume).abs() < 1.0e-8);
            assert_eq!(mesh.boundary_edges, 0);
            assert!(source.object(operand).is_err());
            source.undo().unwrap();
            assert_eq!(source.summary().unwrap()["digest"], before["digest"]);
            source.redo().unwrap();
            assert_eq!(source.digest().unwrap(), expected);
        }
    }

    #[test]
    fn boolean_union_disjoint_preview_apply_cancel_and_history_are_atomic() {
        let (mut source, parameters, target, operand) = boolean_fixture();
        let before = source.summary().unwrap();
        let before_digest = source.digest().unwrap();
        let journal = serde_json::to_value(source.command_log_file().unwrap()).unwrap();
        let command = parameters
            .command(
                OperationKind::BooleanUnionDisjoint,
                SelectionMode::Object,
                source.selection(),
            )
            .unwrap();
        assert!(matches!(
            command,
            Command::BooleanUnionDisjoint {
                target_object_id,
                operand_object_id
            } if target_object_id == target && operand_object_id == operand
        ));
        let mut preview = ModelingPreview::default();
        preview.update(&source, Some(command), false);
        let candidate = preview
            .scene
            .as_ref()
            .expect("boolean union preview should be available");
        let expected = candidate.digest().unwrap();
        assert!(preview.error.is_none());
        assert!(preview.feedback.contains("Retained target"));
        assert_eq!(source.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(source.command_log_file().unwrap()).unwrap(),
            journal
        );
        assert!(parameters
            .apply(
                &mut source,
                OperationKind::BooleanUnionDisjoint,
                SelectionMode::Object,
                true,
            )
            .is_err());
        assert_eq!(source.summary().unwrap(), before);
        let (_, feedback) = parameters
            .apply(
                &mut source,
                OperationKind::BooleanUnionDisjoint,
                SelectionMode::Object,
                false,
            )
            .unwrap();
        assert_eq!(feedback, preview.feedback);
        assert_eq!(source.digest().unwrap(), expected);
        assert!(source.object(operand).is_err());
        assert_eq!(source.selection().active_object, Some(target));
        source.undo().unwrap();
        assert_eq!(source.digest().unwrap(), before_digest);
        source.redo().unwrap();
        assert_eq!(source.digest().unwrap(), expected);
    }

    #[test]
    fn boolean_union_disjoint_rejects_missing_or_equal_operand_without_mutation() {
        let (source, mut parameters, target, operand) = boolean_fixture();
        let before = source.summary().unwrap();
        parameters.boolean_operand = None;
        assert!(parameters
            .command(
                OperationKind::BooleanUnionDisjoint,
                SelectionMode::Object,
                source.selection(),
            )
            .is_err());
        parameters.boolean_operand = Some(target);
        let error = parameters
            .command(
                OperationKind::BooleanUnionDisjoint,
                SelectionMode::Object,
                source.selection(),
            )
            .unwrap_err();
        assert!(error.contains("distinct"));
        parameters.boolean_operand = Some(operand);
        let mut preview = ModelingPreview::default();
        preview.update(
            &source,
            Some(
                parameters
                    .command(
                        OperationKind::BooleanUnionDisjoint,
                        SelectionMode::Object,
                        source.selection(),
                    )
                    .unwrap(),
            ),
            true,
        );
        assert!(preview.scene.is_none());
        assert!(preview.error.is_none());
        assert_eq!(source.summary().unwrap(), before);
    }

    fn assert_combine_lifecycle(
        mut source: Scene,
        parameters: OperationParameters,
        operation: OperationKind,
        mode: SelectionMode,
    ) {
        let before = source.summary().unwrap();
        let journal = serde_json::to_value(source.command_log_file().unwrap()).unwrap();
        let command = parameters
            .command(operation, mode, source.selection())
            .unwrap();
        let mut preview = ModelingPreview::default();
        preview.update(&source, Some(command.clone()), false);
        let candidate = preview
            .scene
            .as_ref()
            .unwrap_or_else(|| panic!("{operation:?}: {:?}", preview.error));
        let expected = candidate.digest().unwrap();
        assert_ne!(before["digest"], expected);
        let feedback = preview.feedback.clone();
        assert!(!feedback.is_empty());
        assert_eq!(source.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(source.command_log_file().unwrap()).unwrap(),
            journal
        );
        preview.clear();
        assert!(preview.scene.is_none());
        assert_eq!(source.summary().unwrap(), before);
        assert!(parameters
            .apply(&mut source, operation, mode, true)
            .is_err());
        assert_eq!(source.summary().unwrap(), before);
        let directory = tempfile::tempdir().unwrap();
        assert!(crate::session::save_document(
            &mut source,
            vec![command.clone()],
            &directory.path().join("missing/combine.ezee")
        )
        .is_err());
        assert_eq!(source.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(source.command_log_file().unwrap()).unwrap(),
            journal
        );
        let mut saved = source.clone();
        let path = directory.path().join("combine.ezee");
        crate::session::save_document(&mut saved, vec![command], &path).unwrap();
        assert_eq!(saved.digest().unwrap(), expected);
        assert_eq!(Scene::open(path).unwrap().digest().unwrap(), expected);
        let (_, applied_feedback) = parameters
            .apply(&mut source, operation, mode, false)
            .unwrap();
        assert_eq!(applied_feedback, feedback);
        assert_eq!(source.revision, before["revision"].as_u64().unwrap() + 1);
        assert_eq!(source.digest().unwrap(), expected);
        source.undo().unwrap();
        assert_eq!(source.digest().unwrap(), before["digest"]);
        source.redo().unwrap();
        assert_eq!(source.digest().unwrap(), expected);
    }

    #[test]
    fn detach_move_copy_and_full_detach_preview_history_save_are_atomic() {
        for copy in [false, true] {
            for all_faces in [false, true] {
                let mut scene = selected_cube(SelectionMode::Face);
                if all_faces {
                    let object_id = scene.selection().active_object.unwrap();
                    let face_ids = scene
                        .object(object_id)
                        .unwrap()
                        .mesh
                        .faces
                        .iter()
                        .map(|face| face.id)
                        .collect();
                    scene
                        .execute(Command::SelectFaces {
                            object_id,
                            face_ids,
                        })
                        .unwrap();
                }
                assert_combine_lifecycle(
                    scene,
                    OperationParameters {
                        detach_name: "Detached fixture".into(),
                        detach_copy: copy,
                        ..Default::default()
                    },
                    OperationKind::Detach,
                    SelectionMode::Face,
                );
            }
        }
    }

    #[test]
    fn attach_source_and_baked_viewport_render_preview_history_save_are_atomic() {
        for (bake, target) in [
            (false, EvaluationTarget::Viewport),
            (true, EvaluationTarget::Viewport),
            (true, EvaluationTarget::Render),
        ] {
            let (scene, mut parameters) = attach_fixture(bake);
            parameters.attach_evaluation_target = target;
            assert_combine_lifecycle(
                scene,
                parameters,
                OperationKind::Attach,
                SelectionMode::Object,
            );
        }
    }

    #[test]
    fn object_combine_routes_modes_targets_copy_and_reset_independently() {
        let scene = selected_cube(SelectionMode::Face);
        let selection = scene.selection();
        let mut parameters = OperationParameters::default();
        assert!(
            matches!(parameters.command(OperationKind::Detach, SelectionMode::Face, selection), Ok(Command::DetachFaces { copy: false, name, face_ids, .. }) if name == "Detached faces" && face_ids == selection.faces)
        );
        for mode in [
            SelectionMode::Object,
            SelectionMode::Vertex,
            SelectionMode::Edge,
        ] {
            assert!(parameters
                .command(OperationKind::Detach, mode, selection)
                .is_err());
        }
        parameters.detach_name = "Custom copy".into();
        parameters.detach_copy = true;
        parameters.attach_sources = vec![ObjectId(2)];
        assert!(
            matches!(parameters.command(OperationKind::Detach, SelectionMode::Face, selection), Ok(Command::DetachFaces { copy: true, name, .. }) if name == "Custom copy")
        );
        assert!(matches!(
            parameters.command(OperationKind::Attach, SelectionMode::Object, selection),
            Ok(Command::AttachObjects {
                target_object_id: ObjectId(1),
                bake_evaluated: false,
                evaluation_target: EvaluationTarget::Viewport,
                ..
            })
        ));
        parameters.attach_target = Some(ObjectId(3));
        parameters.attach_bake_evaluated = true;
        parameters.attach_evaluation_target = EvaluationTarget::Render;
        assert!(
            matches!(parameters.command(OperationKind::Attach, SelectionMode::Object, selection), Ok(Command::AttachObjects { target_object_id: ObjectId(3), object_ids, bake_evaluated: true, evaluation_target: EvaluationTarget::Render }) if object_ids == vec![ObjectId(2)])
        );
        for mode in [
            SelectionMode::Face,
            SelectionMode::Vertex,
            SelectionMode::Edge,
        ] {
            assert!(parameters
                .command(OperationKind::Attach, mode, selection)
                .is_err());
        }
        for operation in [OperationKind::Detach, OperationKind::Attach] {
            assert!(parameters
                .command(operation, SelectionMode::Object, &Selection::default())
                .is_err());
        }
        assert!(parameters
            .command(
                OperationKind::Detach,
                SelectionMode::Face,
                &Selection {
                    active_object: Some(ObjectId(1)),
                    ..Default::default()
                }
            )
            .is_err());
        parameters.reset(OperationKind::Detach);
        assert!(!parameters.detach_copy);
        assert_eq!(parameters.detach_name, "Detached faces");
        assert_eq!(parameters.attach_target, Some(ObjectId(3)));
        parameters.reset(OperationKind::Attach);
        assert_eq!(parameters.attach_target, None);
        assert!(parameters.attach_sources.is_empty());
        assert!(!parameters.attach_bake_evaluated);
        assert_eq!(
            parameters.attach_evaluation_target,
            EvaluationTarget::Viewport
        );
        assert!(parameters
            .command(OperationKind::Attach, SelectionMode::Object, selection)
            .is_err());
    }

    #[test]
    fn invalid_detach_draft_discards_preview_without_mutating_scene_or_history() {
        let mut source = selected_cube(SelectionMode::Face);
        let before = source.summary().unwrap();
        let journal = serde_json::to_value(source.command_log_file().unwrap()).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let mut parameters = OperationParameters::default();
        let mut preview = ModelingPreview::default();
        let valid = parameters
            .command(
                OperationKind::Detach,
                SelectionMode::Face,
                source.selection(),
            )
            .unwrap();
        preview.update(&source, Some(valid), false);
        assert!(preview.scene.is_some());
        parameters.detach_name = "   ".into();
        let invalid = parameters
            .command(
                OperationKind::Detach,
                SelectionMode::Face,
                source.selection(),
            )
            .unwrap();
        preview.update(&source, Some(invalid.clone()), false);
        assert!(preview.scene.is_none());
        assert!(preview.error.is_some());
        assert!(preview.feedback.is_empty());
        assert!(parameters
            .apply(
                &mut source,
                OperationKind::Detach,
                SelectionMode::Face,
                false
            )
            .is_err());
        assert!(crate::session::save_document(
            &mut source,
            vec![invalid],
            &directory.path().join("invalid.ezee")
        )
        .is_err());
        assert!(!directory.path().join("invalid.ezee").exists());
        assert_eq!(source.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(source.command_log_file().unwrap()).unwrap(),
            journal
        );
    }

    #[test]
    fn invalid_attach_ids_and_animated_source_clear_preview_and_preserve_redo() {
        let (mut source, mut parameters) = attach_fixture(true);
        let valid = parameters
            .command(
                OperationKind::Attach,
                SelectionMode::Object,
                source.selection(),
            )
            .unwrap();
        source.execute(valid).unwrap();
        source.undo().unwrap();
        let before = source.summary().unwrap();
        let journal = serde_json::to_value(source.command_log_file().unwrap()).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let mut preview = ModelingPreview::default();
        let source_id = parameters.attach_sources[0];
        for sources in [
            vec![ObjectId(u64::MAX)],
            vec![ObjectId(1)],
            vec![source_id, source_id],
            vec![source_id],
        ] {
            parameters.attach_sources = vec![source_id];
            parameters.attach_bake_evaluated = true;
            preview.update(
                &source,
                Some(
                    parameters
                        .command(
                            OperationKind::Attach,
                            SelectionMode::Object,
                            source.selection(),
                        )
                        .unwrap(),
                ),
                false,
            );
            assert!(preview.scene.is_some());
            parameters.attach_bake_evaluated = false;
            parameters.attach_sources = sources;
            let invalid = parameters
                .command(
                    OperationKind::Attach,
                    SelectionMode::Object,
                    source.selection(),
                )
                .unwrap();
            preview.update(&source, Some(invalid.clone()), false);
            assert!(preview.scene.is_none());
            assert!(preview.error.is_some());
            assert!(preview.feedback.is_empty());
            assert!(parameters
                .apply(
                    &mut source,
                    OperationKind::Attach,
                    SelectionMode::Object,
                    false
                )
                .is_err());
            assert!(crate::session::save_document(
                &mut source,
                vec![invalid],
                &directory.path().join("invalid.ezee")
            )
            .is_err());
            assert_eq!(source.summary().unwrap(), before);
            assert_eq!(
                serde_json::to_value(source.command_log_file().unwrap()).unwrap(),
                journal
            );
            assert!(source.can_redo());
        }
        parameters.attach_sources = vec![source_id];
        parameters.attach_bake_evaluated = true;
        parameters
            .apply(
                &mut source,
                OperationKind::Attach,
                SelectionMode::Object,
                false,
            )
            .unwrap();
        let target = source.object(ObjectId(1)).unwrap();
        assert!(target.modifiers.is_empty());
        assert!(target.transform_keyframes.is_empty());
        assert_eq!(target.transform.translation[2], 0.5);
    }

    #[test]
    fn attach_viewport_and_render_bakes_respect_source_modifier_visibility() {
        let (source, mut parameters) = attach_fixture(true);
        let mut preview = ModelingPreview::default();
        preview.update(
            &source,
            Some(
                parameters
                    .command(
                        OperationKind::Attach,
                        SelectionMode::Object,
                        source.selection(),
                    )
                    .unwrap(),
            ),
            false,
        );
        let viewport_count = preview
            .scene
            .as_ref()
            .unwrap()
            .object(ObjectId(1))
            .unwrap()
            .mesh
            .faces
            .len();
        parameters.attach_evaluation_target = EvaluationTarget::Render;
        preview.update(
            &source,
            Some(
                parameters
                    .command(
                        OperationKind::Attach,
                        SelectionMode::Object,
                        source.selection(),
                    )
                    .unwrap(),
            ),
            false,
        );
        let render_count = preview
            .scene
            .as_ref()
            .unwrap()
            .object(ObjectId(1))
            .unwrap()
            .mesh
            .faces
            .len();
        assert_eq!(viewport_count, 12);
        assert!(render_count > viewport_count);
    }

    fn selected_slide_loop() -> Scene {
        let mut scene = selected_cube(SelectionMode::Edge);
        let object_id = scene.selection().active_object.unwrap();
        let edge = scene.selection().edges[0];
        scene
            .execute(Command::UvBoxProject {
                object_id,
                tiles_per_meter: 1.0,
            })
            .unwrap();
        scene
            .execute(Command::LoopCut {
                object_id,
                edge,
                position: 0.5,
            })
            .unwrap();
        scene
    }

    fn selected_dissolve_plane(mode: SelectionMode) -> Scene {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreatePlane {
                name: "Dissolve fixture".into(),
                width: 2.0,
                length: 1.0,
                segments_x: 2,
                segments_y: 1,
            })
            .unwrap();
        let object_id = scene.selection().active_object.unwrap();
        let mesh = &scene.object(object_id).unwrap().mesh;
        match mode {
            SelectionMode::Edge => {
                let edge = mesh
                    .edges()
                    .unwrap()
                    .into_iter()
                    .find(|entry| entry.faces.len() == 2)
                    .unwrap()
                    .edge;
                scene
                    .execute(Command::SelectEdges {
                        object_id,
                        edges: vec![edge],
                    })
                    .unwrap();
            }
            SelectionMode::Vertex => {
                let vertex = mesh
                    .vertices
                    .iter()
                    .find(|vertex| {
                        mesh.edges()
                            .unwrap()
                            .iter()
                            .filter(|entry| {
                                entry.edge.from == vertex.id || entry.edge.to == vertex.id
                            })
                            .count()
                            == 3
                    })
                    .unwrap()
                    .id;
                scene
                    .execute(Command::SelectVertices {
                        object_id,
                        vertex_ids: vec![vertex],
                    })
                    .unwrap();
            }
            _ => panic!("dissolve fixture requires edge or vertex mode"),
        }
        scene
    }

    fn selected_boundary_bevel(mode: SelectionMode) -> Scene {
        if mode == SelectionMode::Edge {
            let mut scene = selected_cube(SelectionMode::Object);
            scene
                .execute(Command::DeleteFaces {
                    object_id: ObjectId(1),
                    face_ids: vec![10, 12, 13, 14].into_iter().map(ComponentId).collect(),
                })
                .unwrap();
            let edge = scene
                .object(ObjectId(1))
                .unwrap()
                .mesh
                .edges()
                .unwrap()
                .into_iter()
                .find(|entry| entry.faces.len() == 2)
                .unwrap()
                .edge;
            scene
                .execute(Command::SelectEdges {
                    object_id: ObjectId(1),
                    edges: vec![edge],
                })
                .unwrap();
            scene
        } else {
            let mut scene = selected_dissolve_plane(SelectionMode::Edge);
            let mesh = &scene.object(ObjectId(1)).unwrap().mesh;
            let edges = mesh.edges().unwrap();
            let vertex = mesh
                .vertices
                .iter()
                .find(|vertex| {
                    edges
                        .iter()
                        .filter(|entry| entry.edge.from == vertex.id || entry.edge.to == vertex.id)
                        .count()
                        == 2
                })
                .unwrap()
                .id;
            scene
                .execute(Command::SelectVertices {
                    object_id: ObjectId(1),
                    vertex_ids: vec![vertex],
                })
                .unwrap();
            scene
        }
    }

    fn selected_connect_edges() -> Scene {
        let mut scene = selected_cube(SelectionMode::Object);
        scene
            .execute(Command::UvBoxProject {
                object_id: ObjectId(1),
                tiles_per_meter: 1.0,
            })
            .unwrap();
        scene
            .execute(Command::SelectEdges {
                object_id: ObjectId(1),
                edges: (1..=4)
                    .map(|id| EdgeRef::new(ComponentId(id), ComponentId(id + 4)).unwrap())
                    .collect(),
            })
            .unwrap();
        scene
    }

    #[test]
    fn connect_edges_parameters_route_and_reset_without_expanding_selection() {
        let source = selected_connect_edges();
        let mut parameters = OperationParameters {
            connect_segments: 3,
            connect_slide: -0.3,
            ..Default::default()
        };
        assert!(matches!(
            parameters.command(OperationKind::ConnectEdges, SelectionMode::Edge, source.selection()),
            Ok(Command::ConnectEdges { object_id: ObjectId(1), edges, segments: 3, slide })
                if edges == source.selection().edges && slide == -0.3
        ));
        for mode in [
            SelectionMode::Object,
            SelectionMode::Vertex,
            SelectionMode::Face,
        ] {
            assert!(parameters
                .command(OperationKind::ConnectEdges, mode, source.selection())
                .is_err());
        }
        let mut incomplete = source.selection().clone();
        incomplete.edges.truncate(1);
        assert!(parameters
            .command(
                OperationKind::ConnectEdges,
                SelectionMode::Edge,
                &incomplete
            )
            .is_err());
        parameters.reset(OperationKind::ConnectEdges);
        assert_eq!(parameters.connect_segments, 1);
        assert_eq!(parameters.connect_slide, 0.0);
    }

    #[test]
    fn connect_edges_preview_history_and_save_preserve_source_until_commit() {
        let mut source = selected_connect_edges();
        let before = source.digest().unwrap();
        let parameters = OperationParameters {
            connect_segments: 2,
            connect_slide: 0.25,
            ..Default::default()
        };
        let command = parameters
            .command(
                OperationKind::ConnectEdges,
                SelectionMode::Edge,
                source.selection(),
            )
            .unwrap();
        let mut preview = ModelingPreview::default();
        preview.update(&source, Some(command.clone()), false);
        assert!(preview.error.is_none(), "{:?}", preview.error);
        let candidate = preview.scene.as_ref().unwrap();
        let expected = candidate.digest().unwrap();
        assert_eq!(source.digest().unwrap(), before);
        assert_eq!(candidate.object(ObjectId(1)).unwrap().mesh.faces.len(), 14);
        assert_eq!(candidate.selection().edges.len(), 8);
        assert!(candidate.selection().faces.is_empty());
        assert!(parameters
            .apply(
                &mut source,
                OperationKind::ConnectEdges,
                SelectionMode::Edge,
                true
            )
            .is_err());
        assert_eq!(source.digest().unwrap(), before);
        parameters
            .apply(
                &mut source,
                OperationKind::ConnectEdges,
                SelectionMode::Edge,
                false,
            )
            .unwrap();
        assert_eq!(source.digest().unwrap(), expected);
        source.undo().unwrap();
        assert_eq!(source.digest().unwrap(), before);
        source.redo().unwrap();
        assert_eq!(source.digest().unwrap(), expected);
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("connect-edges.ezee");
        let mut saved = selected_connect_edges();
        assert!(crate::session::save_document(
            &mut saved,
            vec![command.clone()],
            &directory.path().join("missing/project.ezee")
        )
        .is_err());
        assert_eq!(saved.digest().unwrap(), before);
        crate::session::save_document(&mut saved, vec![command], &path).unwrap();
        assert_eq!(Scene::open(path).unwrap().digest().unwrap(), expected);
    }

    #[test]
    fn invalid_connect_edges_parameters_clear_preview_and_preserve_history() {
        let mut source = selected_connect_edges();
        let before = source.digest().unwrap();
        let journal = serde_json::to_value(source.command_log_file().unwrap()).unwrap();
        let mut parameters = OperationParameters::default();
        let mut preview = ModelingPreview::default();
        let command = parameters
            .command(
                OperationKind::ConnectEdges,
                SelectionMode::Edge,
                source.selection(),
            )
            .unwrap();
        preview.update(&source, Some(command), false);
        assert!(preview.scene.is_some());
        parameters.connect_segments = 0;
        let command = parameters
            .command(
                OperationKind::ConnectEdges,
                SelectionMode::Edge,
                source.selection(),
            )
            .unwrap();
        preview.update(&source, Some(command.clone()), false);
        assert!(preview.scene.is_none());
        assert!(preview.error.is_some());
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("invalid.ezee");
        assert!(crate::session::save_document(&mut source, vec![command], &path).is_err());
        assert!(!path.exists());
        assert_eq!(source.digest().unwrap(), before);
        assert_eq!(
            serde_json::to_value(source.command_log_file().unwrap()).unwrap(),
            journal
        );
    }

    fn selected_connect_boundary_edges() -> Scene {
        let mut scene = selected_cube(SelectionMode::Object);
        let object_id = scene.selection().active_object.unwrap();
        scene
            .execute(Command::DeleteFaces {
                object_id,
                face_ids: (11..=14).map(ComponentId).collect(),
            })
            .unwrap();
        scene
            .execute(Command::UvBoxProject {
                object_id,
                tiles_per_meter: 1.0,
            })
            .unwrap();
        let mesh = &scene.object(object_id).unwrap().mesh;
        let boundary = mesh
            .edges()
            .unwrap()
            .into_iter()
            .filter(|entry| entry.faces.len() == 1)
            .map(|entry| entry.edge)
            .collect::<Vec<_>>();
        let lower = boundary
            .iter()
            .copied()
            .find(|edge| mesh.vertex(edge.from).unwrap().position[2] < 0.0)
            .unwrap();
        let upper = boundary
            .iter()
            .copied()
            .find(|edge| mesh.vertex(edge.from).unwrap().position[2] > 0.0)
            .unwrap();
        scene
            .execute(Command::SelectEdges {
                object_id,
                edges: vec![lower, upper],
            })
            .unwrap();
        scene
    }

    #[test]
    fn connect_boundary_edges_routes_exactly_two_edges_only_in_edge_mode() {
        let mut parameters = OperationParameters::default();
        let selection = selected_connect_boundary_edges().selection().clone();
        assert!(matches!(
            parameters.command(
                OperationKind::ConnectBoundaryEdges,
                SelectionMode::Edge,
                &selection,
            ),
            Ok(Command::ConnectBoundaryEdges { object_id: ObjectId(1), edges })
                if edges == selection.edges
        ));
        for mode in [
            SelectionMode::Object,
            SelectionMode::Vertex,
            SelectionMode::Face,
        ] {
            assert_eq!(
                parameters
                    .command(OperationKind::ConnectBoundaryEdges, mode, &selection)
                    .unwrap_err(),
                OperationKind::ConnectBoundaryEdges.selection_hint(),
            );
        }
        for count in [0, 1, 3] {
            let mut invalid = selection.clone();
            invalid.edges = selection
                .edges
                .iter()
                .copied()
                .cycle()
                .take(count)
                .collect();
            assert!(parameters
                .command(
                    OperationKind::ConnectBoundaryEdges,
                    SelectionMode::Edge,
                    &invalid,
                )
                .is_err());
        }
        let inactive = Selection {
            active_object: None,
            ..selection
        };
        assert!(parameters
            .command(
                OperationKind::ConnectBoundaryEdges,
                SelectionMode::Edge,
                &inactive,
            )
            .is_err());
        let previous = parameters.clone();
        parameters.reset(OperationKind::ConnectBoundaryEdges);
        assert_eq!(parameters, previous);
    }

    #[test]
    fn connect_boundary_edges_preview_apply_cancel_history_and_save_are_atomic() {
        let mut source = selected_connect_boundary_edges();
        let before = source.summary().unwrap();
        let before_digest = source.digest().unwrap();
        let journal = serde_json::to_value(source.command_log_file().unwrap()).unwrap();
        let parameters = OperationParameters::default();
        let command = parameters
            .command(
                OperationKind::ConnectBoundaryEdges,
                SelectionMode::Edge,
                source.selection(),
            )
            .unwrap();
        let mut preview = ModelingPreview::default();
        preview.update(&source, Some(command.clone()), false);
        assert!(preview.error.is_none(), "{:?}", preview.error);
        let candidate = preview.scene.as_ref().unwrap();
        let expected = candidate.digest().unwrap();
        assert_ne!(source.digest().unwrap(), expected);
        assert_eq!(candidate.object(ObjectId(1)).unwrap().mesh.faces.len(), 3);
        assert_eq!(candidate.selection().faces.len(), 1);
        assert_eq!(source.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(source.command_log_file().unwrap()).unwrap(),
            journal,
        );
        preview.clear();
        assert!(preview.scene.is_none());
        assert_eq!(source.summary().unwrap(), before);
        assert!(parameters
            .apply(
                &mut source,
                OperationKind::ConnectBoundaryEdges,
                SelectionMode::Edge,
                true,
            )
            .is_err());
        assert_eq!(source.summary().unwrap(), before);
        parameters
            .apply(
                &mut source,
                OperationKind::ConnectBoundaryEdges,
                SelectionMode::Edge,
                false,
            )
            .unwrap();
        assert_eq!(source.digest().unwrap(), expected);
        source.undo().unwrap();
        assert_eq!(source.digest().unwrap(), before_digest);
        source.redo().unwrap();
        assert_eq!(source.digest().unwrap(), expected);

        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("connect-boundary-edges.ezee");
        let mut saved = selected_connect_boundary_edges();
        crate::session::save_document(&mut saved, vec![command], &path).unwrap();
        assert_eq!(saved.digest().unwrap(), expected);
        assert_eq!(Scene::open(path).unwrap().digest().unwrap(), expected);
    }

    #[test]
    fn rolled_rim_side_is_named_focusable_and_keyboard_operable() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut params = OperationParameters::default();
        let draw = |params: &mut OperationParameters, events| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(700.0, 450.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        params.controls(ui, OperationKind::RollBoundaryEdge, SelectionMode::Edge)
                    });
                },
            )
            .platform_output
            .accesskit_update
            .unwrap()
        };
        let _ = draw(&mut params, Vec::new());
        let tree = draw(&mut params, Vec::new());
        for name in [
            "Rolled rim radius in meters",
            "Rolled rim segments",
            "Along face normal (+)",
            "Against face normal (−)",
        ] {
            let (_, node) = tree
                .nodes
                .iter()
                .find(|(_, n)| n.label() == Some(name))
                .unwrap_or_else(|| panic!("missing {name}"));
            assert!(node.supports_action(egui::accesskit::Action::Focus));
        }
        let (id, node) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some("Against face normal (−)"))
            .unwrap();
        assert_eq!(node.role(), egui::accesskit::Role::RadioButton);
        assert!(
            (0..8).any(|_| draw(&mut params, vec![keyboard_event(egui::Key::Tab)]).focus == *id)
        );
        let _ = draw(&mut params, vec![keyboard_event(egui::Key::Space)]);
        assert_eq!(params.rim_side, RolledRimSide::AgainstNormal);
    }

    #[test]
    fn rolled_rim_panel_previews_signed_radius_and_preserves_source_until_apply() {
        let op = OperationKind::RollBoundaryEdge;
        let mode = SelectionMode::Edge;
        let mut scene = Scene::default();
        scene
            .execute(Command::CreatePlane {
                name: "Sheet".into(),
                width: 2.0,
                length: 1.0,
                segments_x: 1,
                segments_y: 1,
            })
            .unwrap();
        let id = scene.selection().active_object.unwrap();
        let mesh = &scene.object(id).unwrap().mesh;
        let edges = mesh.edges().unwrap();
        let normal_z = mesh.normal(&mesh.faces[0]).unwrap().z;
        let mut parameters = OperationParameters {
            rim_radius: 0.25,
            rim_segments: 3,
            ..Default::default()
        };
        assert!(parameters.command(op, mode, scene.selection()).is_err());
        scene
            .execute(Command::SelectEdges {
                object_id: id,
                edges: vec![edges[0].edge, edges[1].edge],
            })
            .unwrap();
        assert!(parameters.command(op, mode, scene.selection()).is_err());
        scene
            .execute(Command::SelectEdges {
                object_id: id,
                edges: vec![edges[0].edge],
            })
            .unwrap();
        assert!(parameters
            .command(op, SelectionMode::Face, scene.selection())
            .is_err());
        let before = scene.digest().unwrap();
        let history = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let mut preview = ModelingPreview::default();
        let mut expected = String::new();
        for (side, sign) in [
            (RolledRimSide::AlongNormal, 1.0),
            (RolledRimSide::AgainstNormal, -1.0),
        ] {
            parameters.rim_side = side;
            let command = parameters.command(op, mode, scene.selection()).unwrap();
            preview.update(&scene, Some(command), false);
            assert!(preview.error.is_none(), "{:?}", preview.error);
            let candidate = preview.scene.as_ref().unwrap();
            let mesh = &candidate.object(id).unwrap().mesh;
            assert_eq!(mesh.faces.len(), 4); // source polygon plus three editable quads
            let [lip] = candidate.selection().edges.as_slice() else {
                panic!("new lip edge must be selected")
            };
            for vertex in [lip.from, lip.to] {
                assert!(
                    (mesh.vertex(vertex).unwrap().position[2] * normal_z - sign * 0.25).abs()
                        < 1e-6
                );
            }
            expected = candidate.digest().unwrap();
        }
        preview.clear();
        assert!(preview.scene.is_none());
        assert_eq!(scene.digest().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            history
        );
        parameters.apply(&mut scene, op, mode, false).unwrap();
        assert_eq!(scene.digest().unwrap(), expected);
        scene.undo().unwrap();
        assert_eq!(scene.digest().unwrap(), before);
        scene.redo().unwrap();
        assert_eq!(scene.digest().unwrap(), expected);

        // The selected lip now belongs to a mesh with several faces. A second
        // roll is unsupported and must not leave a misleading preview or edit.
        let command = parameters.command(op, mode, scene.selection()).unwrap();
        preview.update(&scene, Some(command), false);
        assert!(preview.scene.is_none() && preview.error.is_some());
        assert!(parameters.apply(&mut scene, op, mode, false).is_err());
        assert_eq!(scene.digest().unwrap(), expected);
        parameters.reset(op);
        assert_eq!(parameters, OperationParameters::default());
    }

    #[test]
    fn invalid_connect_boundary_edges_preview_and_save_preserve_source() {
        let parameters = OperationParameters::default();
        let mut source = selected_connect_boundary_edges();
        let command = parameters
            .command(
                OperationKind::ConnectBoundaryEdges,
                SelectionMode::Edge,
                source.selection(),
            )
            .unwrap();
        let mut preview = ModelingPreview::default();
        preview.update(&source, Some(command), false);
        assert!(preview.scene.is_some());

        let mesh = &source.object(ObjectId(1)).unwrap().mesh;
        let face = &mesh.faces[0];
        let adjacent = vec![
            EdgeRef::new(face.vertices[0], face.vertices[1]).unwrap(),
            EdgeRef::new(face.vertices[1], face.vertices[2]).unwrap(),
        ];
        source
            .execute(Command::SelectEdges {
                object_id: ObjectId(1),
                edges: adjacent,
            })
            .unwrap();
        let before = source.summary().unwrap();
        let journal = serde_json::to_value(source.command_log_file().unwrap()).unwrap();
        let command = parameters
            .command(
                OperationKind::ConnectBoundaryEdges,
                SelectionMode::Edge,
                source.selection(),
            )
            .unwrap();
        preview.update(&source, Some(command.clone()), false);
        assert!(
            preview.scene.is_none(),
            "invalid selection must clear a prior valid preview"
        );
        assert!(preview.error.is_some());
        assert!(parameters
            .apply(
                &mut source,
                OperationKind::ConnectBoundaryEdges,
                SelectionMode::Edge,
                false,
            )
            .is_err());
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("invalid-connect-boundary-edges.ezee");
        assert!(crate::session::save_document(&mut source, vec![command], &path).is_err());
        assert!(!path.exists());
        assert_eq!(source.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(source.command_log_file().unwrap()).unwrap(),
            journal,
        );
    }

    #[test]
    fn dissolve_preview_apply_cancel_history_and_save_are_atomic() {
        for mode in [SelectionMode::Edge, SelectionMode::Vertex] {
            let mut source = selected_dissolve_plane(mode);
            let before = source.digest().unwrap();
            let parameters = OperationParameters::default();
            let command = parameters
                .command(OperationKind::Dissolve, mode, source.selection())
                .unwrap();
            let mut preview = ModelingPreview::default();
            preview.update(&source, Some(command.clone()), false);
            let expected = preview.scene.as_ref().unwrap().digest().unwrap();
            assert_ne!(expected, before);
            assert!(preview.error.is_none());
            preview.clear();
            assert_eq!(source.digest().unwrap(), before);
            assert!(parameters
                .apply(&mut source, OperationKind::Dissolve, mode, true)
                .is_err());
            assert_eq!(source.digest().unwrap(), before);
            parameters
                .apply(&mut source, OperationKind::Dissolve, mode, false)
                .unwrap();
            assert_eq!(source.digest().unwrap(), expected);
            source.undo().unwrap();
            assert_eq!(source.digest().unwrap(), before);
            source.redo().unwrap();
            assert_eq!(source.digest().unwrap(), expected);
            let directory = tempfile::tempdir().unwrap();
            let path = directory.path().join("dissolve.ezee");
            let mut saved = selected_dissolve_plane(mode);
            crate::session::save_document(&mut saved, vec![command], &path).unwrap();
            assert_eq!(saved.digest().unwrap(), expected);
            assert_eq!(Scene::open(path).unwrap().digest().unwrap(), expected);
        }
    }

    #[test]
    fn dissolve_routes_only_active_nonempty_edge_or_vertex_selection() {
        let mut parameters = OperationParameters::default();
        let selection = ezee_core::Selection {
            active_object: Some(ObjectId(1)),
            vertices: vec![ComponentId(2)],
            edges: vec![EdgeRef::new(ComponentId(1), ComponentId(2)).unwrap()],
            faces: vec![ComponentId(7)],
        };
        assert!(matches!(
            parameters.command(OperationKind::Dissolve, SelectionMode::Edge, &selection),
            Ok(Command::DissolveEdges { edges, .. }) if edges == selection.edges
        ));
        assert!(matches!(
            parameters.command(OperationKind::Dissolve, SelectionMode::Vertex, &selection),
            Ok(Command::DissolveVertices { vertex_ids, .. }) if vertex_ids == selection.vertices
        ));
        for mode in [SelectionMode::Object, SelectionMode::Face] {
            assert!(parameters
                .command(OperationKind::Dissolve, mode, &selection)
                .is_err());
        }
        for mode in [SelectionMode::Vertex, SelectionMode::Edge] {
            assert!(parameters
                .command(OperationKind::Dissolve, mode, &Selection::default())
                .is_err());
            let empty = Selection {
                active_object: Some(ObjectId(1)),
                ..Default::default()
            };
            assert!(parameters
                .command(OperationKind::Dissolve, mode, &empty)
                .is_err());
        }
        let prior = parameters.clone();
        parameters.reset(OperationKind::Dissolve);
        assert_eq!(parameters, prior);
    }

    #[test]
    fn invalid_dissolve_preview_and_failed_save_keep_document_unchanged() {
        for mode in [SelectionMode::Edge, SelectionMode::Vertex] {
            let mut source = selected_cube(mode);
            let parameters = OperationParameters::default();
            let command = parameters
                .command(OperationKind::Dissolve, mode, source.selection())
                .unwrap();
            let before = source.summary().unwrap();
            let journal = serde_json::to_value(source.command_log_file().unwrap()).unwrap();
            let mut preview = ModelingPreview::default();
            preview.update(&source, Some(command.clone()), false);
            assert!(preview.scene.is_none());
            assert!(preview.error.is_some());
            assert_eq!(source.summary().unwrap(), before);
            assert!(parameters
                .apply(&mut source, OperationKind::Dissolve, mode, false)
                .is_err());
            let directory = tempfile::tempdir().unwrap();
            assert!(crate::session::save_document(
                &mut source,
                vec![command],
                &directory.path().join("invalid-dissolve.ezee"),
            )
            .is_err());
            assert_eq!(source.summary().unwrap(), before);
            assert_eq!(
                serde_json::to_value(source.command_log_file().unwrap()).unwrap(),
                journal
            );
        }
        let mut valid = selected_dissolve_plane(SelectionMode::Edge);
        let command = OperationParameters::default()
            .command(
                OperationKind::Dissolve,
                SelectionMode::Edge,
                valid.selection(),
            )
            .unwrap();
        let before = valid.summary().unwrap();
        let directory = tempfile::tempdir().unwrap();
        assert!(crate::session::save_document(
            &mut valid,
            vec![command],
            &directory.path().join("missing/dissolve.ezee"),
        )
        .is_err());
        assert_eq!(valid.summary().unwrap(), before);
    }

    #[test]
    fn custom_bevel_profile_preview_save_apply_and_invalid_drafts_are_atomic() {
        for (operation, mode) in [
            (OperationKind::Bevel, SelectionMode::Edge),
            (OperationKind::BevelAll, SelectionMode::Object),
        ] {
            let mut source = selected_cube(mode);
            let before = source.summary().unwrap();
            let mut parameters = OperationParameters {
                bevel_width: 0.2,
                bevel_segments: 2,
                bevel_profile_curve: Some(vec![[1.0, 0.0], [0.2, 0.35], [0.0, 1.0]]),
                ..Default::default()
            };
            let command = parameters
                .command(operation, mode, source.selection())
                .unwrap();
            assert!(matches!(
                command,
                Command::BevelOptions {
                    profile_curve: Some(_),
                    ..
                } | Command::BevelEdgesOptions {
                    profile_curve: Some(_),
                    ..
                }
            ));
            let mut preview = ModelingPreview::default();
            preview.update(&source, Some(command.clone()), false);
            let expected = preview.scene.as_ref().unwrap().digest().unwrap();
            assert_eq!(source.summary().unwrap(), before);
            preview.clear();
            assert_eq!(source.summary().unwrap(), before);
            let directory = tempfile::tempdir().unwrap();
            let mut saved = source.clone();
            let path = directory.path().join("custom-profile.ezee");
            crate::session::save_document(&mut saved, vec![command], &path).unwrap();
            assert_eq!(saved.digest().unwrap(), expected);
            assert_eq!(Scene::open(path).unwrap().digest().unwrap(), expected);
            parameters
                .apply(&mut source, operation, mode, false)
                .unwrap();
            assert_eq!(source.digest().unwrap(), expected);
            source.undo().unwrap();
            assert_eq!(source.digest().unwrap(), before["digest"]);
            source.redo().unwrap();
            assert_eq!(source.digest().unwrap(), expected);
            source.undo().unwrap();
            parameters.bevel_profile_curve = Some(vec![[1.0, 0.0], [0.8, 0.8], [0.0, 1.0]]);
            let invalid = parameters
                .command(operation, mode, source.selection())
                .unwrap();
            preview.update(&source, Some(invalid.clone()), false);
            assert!(preview.scene.is_none());
            assert!(preview.error.as_ref().unwrap().contains("profile_curve"));
            let unchanged = source.summary().unwrap();
            assert!(crate::session::save_document(
                &mut source,
                vec![invalid],
                &directory.path().join("invalid.ezee")
            )
            .is_err());
            assert_eq!(source.summary().unwrap(), unchanged);
            parameters.reset(operation);
            assert!(parameters.bevel_profile_curve.is_none());
        }
    }

    #[test]
    fn bevel_options_preview_feedback_matches_apply_save_history_and_reopen() {
        for (operation, mode, miter, width) in [
            (
                OperationKind::Bevel,
                SelectionMode::Edge,
                MiterMode::Sharp,
                0.2,
            ),
            (
                OperationKind::BevelAll,
                SelectionMode::Object,
                MiterMode::Patch,
                4.0,
            ),
        ] {
            let mut source = selected_cube(mode);
            let before = source.summary().unwrap();
            let journal = serde_json::to_value(source.command_log_file().unwrap()).unwrap();
            let parameters = OperationParameters {
                bevel_width: width,
                bevel_miter: miter,
                bevel_clamp_overlap: true,
                ..Default::default()
            };
            let command = parameters
                .command(operation, mode, source.selection())
                .unwrap();
            let mut preview = ModelingPreview::default();
            preview.update(&source, Some(command.clone()), false);
            let expected = preview.scene.as_ref().unwrap().digest().unwrap();
            let feedback = preview.feedback.clone();
            assert!(!feedback.is_empty());
            assert_eq!(feedback.contains("clamped"), width == 4.0);
            assert_eq!(source.summary().unwrap(), before);
            assert_eq!(
                serde_json::to_value(source.command_log_file().unwrap()).unwrap(),
                journal
            );
            preview.clear();
            assert!(preview.feedback.is_empty());
            assert_eq!(source.summary().unwrap(), before);
            let mut saved = source.clone();
            let directory = tempfile::tempdir().unwrap();
            assert!(crate::session::save_document(
                &mut saved,
                vec![command.clone()],
                &directory.path().join("missing/bevel.ezee")
            )
            .is_err());
            assert_eq!(saved.summary().unwrap(), before);
            let path = directory.path().join("bevel.ezee");
            crate::session::save_document(&mut saved, vec![command], &path).unwrap();
            assert_eq!(saved.digest().unwrap(), expected);
            assert_eq!(Scene::open(path).unwrap().digest().unwrap(), expected);
            let (_, applied_feedback) = parameters
                .apply(&mut source, operation, mode, false)
                .unwrap();
            assert_eq!(applied_feedback, feedback);
            assert_eq!(source.digest().unwrap(), expected);
            source.undo().unwrap();
            assert_eq!(source.digest().unwrap(), before["digest"]);
            source.redo().unwrap();
            assert_eq!(source.digest().unwrap(), expected);
        }
    }

    #[test]
    fn boundary_bevel_routes_open_edges_and_corners_without_changing_closed_defaults() {
        let selection = Selection {
            active_object: Some(ObjectId(1)),
            vertices: vec![ComponentId(2)],
            edges: vec![EdgeRef::new(ComponentId(2), ComponentId(6)).unwrap()],
            ..Default::default()
        };
        let curve = Some(vec![[1.0, 0.0], [0.3, 0.4], [0.0, 1.0]]);
        let mut parameters = OperationParameters {
            bevel_width: 0.2,
            bevel_segments: 3,
            bevel_profile_curve: curve.clone(),
            bevel_clamp_overlap: true,
            bevel_boundary_mode: BevelBoundaryMode::OpenInteriorEdges,
            ..Default::default()
        };
        assert!(matches!(
            parameters.command(OperationKind::Bevel, SelectionMode::Edge, &selection),
            Ok(Command::BevelEdgesOpen { segments: 3, clamp_overlap: true, profile_curve: Some(points), .. })
                if points == curve.clone().unwrap()
        ));
        assert!(parameters
            .command(OperationKind::Bevel, SelectionMode::Vertex, &selection)
            .is_err());
        parameters.bevel_boundary_mode = BevelBoundaryMode::BoundaryVertices;
        assert!(matches!(
            parameters.command(OperationKind::Bevel, SelectionMode::Vertex, &selection),
            Ok(Command::BevelBoundaryVertices { segments: 3, clamp_overlap: true, profile_curve: Some(points), .. })
                if points == curve.clone().unwrap()
        ));
        assert!(parameters
            .command(OperationKind::Bevel, SelectionMode::Edge, &selection)
            .is_err());
        parameters.reset(OperationKind::Bevel);
        assert_eq!(
            parameters.bevel_boundary_mode,
            BevelBoundaryMode::ClosedOnly
        );
        assert!(matches!(
            parameters.command(OperationKind::Bevel, SelectionMode::Edge, &selection),
            Ok(Command::BevelEdges { .. })
        ));
    }

    #[test]
    fn boundary_bevel_preview_apply_history_save_and_invalid_drafts_are_atomic() {
        for (boundary_mode, mode) in [
            (BevelBoundaryMode::OpenInteriorEdges, SelectionMode::Edge),
            (BevelBoundaryMode::BoundaryVertices, SelectionMode::Vertex),
        ] {
            let mut source = selected_boundary_bevel(mode);
            let before = source.summary().unwrap();
            let journal = serde_json::to_value(source.command_log_file().unwrap()).unwrap();
            let mut parameters = OperationParameters {
                bevel_width: 0.15,
                bevel_segments: 3,
                bevel_boundary_mode: boundary_mode,
                bevel_clamp_overlap: true,
                bevel_profile_curve: Some(crate::bevel_profile::rounded_profile(3, 0.5)),
                ..Default::default()
            };
            let command = parameters
                .command(OperationKind::Bevel, mode, source.selection())
                .unwrap();
            let mut preview = ModelingPreview::default();
            preview.update(&source, Some(command.clone()), false);
            let expected = preview
                .scene
                .as_ref()
                .unwrap_or_else(|| panic!("{boundary_mode:?} preview: {:?}", preview.error))
                .digest()
                .unwrap();
            assert!(!preview.feedback.is_empty());
            preview.clear();
            assert_eq!(source.summary().unwrap(), before);
            let directory = tempfile::tempdir().unwrap();
            assert!(crate::session::save_document(
                &mut source,
                vec![command.clone()],
                &directory.path().join("missing/bevel.ezee"),
            )
            .is_err());
            assert_eq!(source.summary().unwrap(), before);
            assert_eq!(
                serde_json::to_value(source.command_log_file().unwrap()).unwrap(),
                journal
            );
            let mut saved = source.clone();
            let path = directory.path().join("bevel.ezee");
            crate::session::save_document(&mut saved, vec![command], &path).unwrap();
            assert_eq!(saved.digest().unwrap(), expected);
            assert_eq!(Scene::open(path).unwrap().digest().unwrap(), expected);
            parameters
                .apply(&mut source, OperationKind::Bevel, mode, false)
                .unwrap();
            assert_eq!(source.digest().unwrap(), expected);
            source.undo().unwrap();
            assert_eq!(source.digest().unwrap(), before["digest"]);
            source.redo().unwrap();
            assert_eq!(source.digest().unwrap(), expected);
            source.undo().unwrap();
            let unchanged = source.summary().unwrap();
            parameters.bevel_profile_curve = Some(vec![[1.0, 0.0], [0.8, 0.8], [0.0, 1.0]]);
            let invalid = parameters
                .command(OperationKind::Bevel, mode, source.selection())
                .unwrap();
            preview.update(&source, Some(invalid.clone()), false);
            assert!(preview.scene.is_none());
            assert!(preview.error.is_some());
            assert!(crate::session::save_document(
                &mut source,
                vec![invalid],
                &directory.path().join("invalid.ezee"),
            )
            .is_err());
            assert_eq!(source.summary().unwrap(), unchanged);
            assert!(source.can_redo());
            assert!(parameters
                .command(
                    OperationKind::BevelAll,
                    SelectionMode::Object,
                    source.selection()
                )
                .is_err());
        }
    }

    #[test]
    fn boundary_bevel_modifier_drafts_persist_and_apply_the_evaluated_mesh() {
        for (boundary_mode, mode) in [
            (BevelBoundaryMode::OpenInteriorEdges, SelectionMode::Edge),
            (BevelBoundaryMode::BoundaryVertices, SelectionMode::Vertex),
        ] {
            let mut source = selected_boundary_bevel(mode);
            let curve = crate::bevel_profile::rounded_profile(3, 0.5);
            let command = crate::selected_bevel_modifier_boundary_command(
                mode,
                source.selection(),
                0.15,
                3,
                0.5,
                MiterMode::Auto,
                true,
                Some(&curve),
                boundary_mode,
            )
            .unwrap();
            source
                .execute(command)
                .unwrap_or_else(|error| panic!("{boundary_mode:?} modifier: {error}"));
            let ezee_core::Modifier::Bevel(mut draft) =
                source.object(ObjectId(1)).unwrap().modifiers[0].clone()
            else {
                panic!("expected boundary bevel modifier")
            };
            assert_eq!(draft.boundary_mode, boundary_mode);
            assert_eq!(draft.profile_curve.as_ref(), Some(&curve));
            draft.width = 0.2;
            let command = Command::SetModifier {
                object_id: ObjectId(1),
                modifier: ezee_core::Modifier::Bevel(draft.clone()),
            };
            let before = source.summary().unwrap();
            let directory = tempfile::tempdir().unwrap();
            assert!(crate::session::save_document(
                &mut source,
                vec![command.clone()],
                &directory.path().join("missing/modifier.ezee"),
            )
            .is_err());
            assert_eq!(source.summary().unwrap(), before);
            let path = directory.path().join("modifier.ezee");
            crate::session::save_document(&mut source, vec![command], &path).unwrap();
            let reopened = Scene::open(path).unwrap();
            assert_eq!(reopened.objects(), source.objects());
            let evaluated = serde_json::to_value(
                source
                    .object(ObjectId(1))
                    .unwrap()
                    .evaluated_mesh()
                    .unwrap(),
            )
            .unwrap();
            source
                .execute(Command::ApplyModifier {
                    object_id: ObjectId(1),
                    modifier_id: draft.id,
                    target: ezee_core::EvaluationTarget::Viewport,
                })
                .unwrap();
            assert_eq!(
                serde_json::to_value(&source.object(ObjectId(1)).unwrap().mesh).unwrap(),
                evaluated
            );
            source.undo().unwrap();
            let unchanged = source.summary().unwrap();
            draft.boundary_mode = if boundary_mode == BevelBoundaryMode::OpenInteriorEdges {
                BevelBoundaryMode::BoundaryVertices
            } else {
                BevelBoundaryMode::OpenInteriorEdges
            };
            assert!(source
                .execute(Command::SetModifier {
                    object_id: ObjectId(1),
                    modifier: ezee_core::Modifier::Bevel(draft),
                })
                .is_err());
            assert_eq!(source.summary().unwrap(), unchanged);
            assert!(source.can_redo());
        }
    }

    #[test]
    fn bevel_option_defaults_vertex_routing_invalid_preview_and_reset_are_consistent() {
        let source = selected_cube(SelectionMode::Edge);
        let mut parameters = OperationParameters::default();
        assert!(matches!(
            parameters.command(
                OperationKind::Bevel,
                SelectionMode::Edge,
                source.selection()
            ),
            Ok(Command::BevelEdges { .. })
        ));
        parameters.bevel_miter = MiterMode::Patch;
        parameters.bevel_clamp_overlap = true;
        assert!(matches!(
            parameters.command(
                OperationKind::Bevel,
                SelectionMode::Edge,
                source.selection()
            ),
            Ok(Command::BevelEdgesOptions {
                miter: MiterMode::Patch,
                clamp_overlap: true,
                ..
            })
        ));
        let vertices = selected_cube(SelectionMode::Vertex);
        assert!(matches!(
            parameters.command(
                OperationKind::Bevel,
                SelectionMode::Vertex,
                vertices.selection()
            ),
            Ok(Command::BevelVertices {
                segments: 1,
                profile: 0.5,
                ..
            })
        ));
        let before = source.summary().unwrap();
        let mut preview = ModelingPreview::default();
        preview.update(
            &source,
            Some(
                parameters
                    .command(
                        OperationKind::Bevel,
                        SelectionMode::Edge,
                        source.selection(),
                    )
                    .unwrap(),
            ),
            false,
        );
        assert!(preview.scene.is_some());
        assert!(!preview.feedback.is_empty());
        parameters.bevel_width = 0.0;
        preview.update(
            &source,
            Some(
                parameters
                    .command(
                        OperationKind::Bevel,
                        SelectionMode::Edge,
                        source.selection(),
                    )
                    .unwrap(),
            ),
            false,
        );
        assert!(preview.scene.is_none());
        assert!(preview.error.is_some());
        assert!(preview.feedback.is_empty());
        assert_eq!(source.summary().unwrap(), before);
        parameters.inset = 0.37;
        parameters.reset(OperationKind::BevelAll);
        assert_eq!(parameters.bevel_miter, MiterMode::Auto);
        assert!(!parameters.bevel_clamp_overlap);
        assert_eq!(parameters.inset, 0.37);
        assert!(matches!(
            parameters.command(
                OperationKind::BevelAll,
                SelectionMode::Object,
                source.selection()
            ),
            Ok(Command::Bevel { .. })
        ));
    }

    #[test]
    fn edge_slide_preview_apply_cancel_history_and_reopen_preserve_source_contract() {
        for factor in [-0.65, 0.0, 0.65] {
            let mut scene = selected_slide_loop();
            let source = scene.summary().unwrap();
            let selection = scene.selection().clone();
            let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
            let parameters = OperationParameters {
                edge_slide_factor: factor,
                ..Default::default()
            };
            let command = parameters
                .command(OperationKind::EdgeSlide, SelectionMode::Edge, &selection)
                .unwrap();
            assert!(
                matches!(&command, Command::SlideEdges { factor: value, edges, .. }
                if *value == factor && *edges == selection.edges)
            );
            let mut preview = ModelingPreview::default();
            preview.update(&scene, Some(command), false);
            let candidate = preview.scene.as_ref().expect("valid edge-slide preview");
            let expected = candidate.digest().unwrap();
            let candidate_mesh = candidate.object(ObjectId(1)).unwrap().mesh.clone();
            assert_eq!(candidate.selection(), &selection);
            assert_eq!(scene.summary().unwrap(), source);
            preview.clear();
            assert_eq!(
                serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
                journal
            );
            assert!(parameters
                .apply(
                    &mut scene,
                    OperationKind::EdgeSlide,
                    SelectionMode::Edge,
                    true
                )
                .is_err());
            assert_eq!(scene.summary().unwrap(), source);
            parameters
                .apply(
                    &mut scene,
                    OperationKind::EdgeSlide,
                    SelectionMode::Edge,
                    false,
                )
                .unwrap();
            assert_eq!(scene.digest().unwrap(), expected);
            assert_eq!(
                serde_json::to_value(&scene.object(ObjectId(1)).unwrap().mesh).unwrap(),
                serde_json::to_value(candidate_mesh).unwrap()
            );
            assert_eq!(scene.selection(), &selection);
            assert_eq!(scene.revision, source["revision"].as_u64().unwrap() + 1);
            scene.undo().unwrap();
            assert_eq!(scene.digest().unwrap(), source["digest"]);
            scene.redo().unwrap();
            assert_eq!(scene.digest().unwrap(), expected);
            let directory = tempfile::tempdir().unwrap();
            let path = directory.path().join("slide.ezee");
            scene.save(&path).unwrap();
            assert_eq!(Scene::open(path).unwrap().digest().unwrap(), expected);
        }
    }

    #[test]
    fn edge_slide_invalid_candidates_clear_preview_without_mutating_scene() {
        let mut scene = selected_slide_loop();
        let source = scene.summary().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let mut parameters = OperationParameters {
            edge_slide_factor: 0.35,
            ..Default::default()
        };
        let mut preview = ModelingPreview::default();
        preview.update(
            &scene,
            parameters
                .command(
                    OperationKind::EdgeSlide,
                    SelectionMode::Edge,
                    scene.selection(),
                )
                .ok(),
            false,
        );
        assert!(preview.scene.is_some());
        for factor in [-1.0, 1.0, f32::NAN, f32::INFINITY] {
            parameters.edge_slide_factor = factor;
            preview.update(
                &scene,
                parameters
                    .command(
                        OperationKind::EdgeSlide,
                        SelectionMode::Edge,
                        scene.selection(),
                    )
                    .ok(),
                false,
            );
            assert!(preview.scene.is_none());
            assert!(preview.error.is_some());
            assert!(parameters
                .apply(
                    &mut scene,
                    OperationKind::EdgeSlide,
                    SelectionMode::Edge,
                    false
                )
                .is_err());
            assert_eq!(scene.summary().unwrap(), source);
            assert_eq!(
                serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
                journal
            );
        }
        parameters.edge_slide_factor = 0.35;
        let mut incomplete = scene.selection().clone();
        incomplete.edges.pop();
        preview.update(
            &scene,
            parameters
                .command(OperationKind::EdgeSlide, SelectionMode::Edge, &incomplete)
                .ok(),
            false,
        );
        assert!(preview.scene.is_none());
        assert!(preview.error.is_some());
        assert!(parameters
            .command(
                OperationKind::EdgeSlide,
                SelectionMode::Face,
                scene.selection()
            )
            .is_err());
        assert!(parameters
            .command(
                OperationKind::EdgeSlide,
                SelectionMode::Edge,
                &Selection::default()
            )
            .is_err());
        assert_eq!(scene.summary().unwrap(), source);
        parameters.loop_offset = 0.17;
        parameters.reset(OperationKind::EdgeSlide);
        assert_eq!(parameters.edge_slide_factor, 0.0);
        assert_eq!(parameters.loop_offset, 0.17);
    }

    #[test]
    fn advanced_extrude_and_inset_preview_apply_and_cancel_preserve_history() {
        for (operation, parameters) in [
            (
                OperationKind::Extrude,
                OperationParameters {
                    extrude_individual: true,
                    ..OperationParameters::default()
                },
            ),
            (
                OperationKind::Extrude,
                OperationParameters {
                    extrude_use_direction: true,
                    extrude_direction: [1.0, 0.0, 1.0],
                    ..OperationParameters::default()
                },
            ),
            (
                OperationKind::Inset,
                OperationParameters {
                    inset_percentage: true,
                    ..OperationParameters::default()
                },
            ),
            (
                OperationKind::Inset,
                OperationParameters {
                    inset_percentage: true,
                    inset_individual: false,
                    ..OperationParameters::default()
                },
            ),
        ] {
            let mut source = selected_cube(SelectionMode::Face);
            let before = source.summary().unwrap();
            let journal = serde_json::to_value(source.command_log_file().unwrap()).unwrap();
            let command = parameters
                .command(operation, SelectionMode::Face, source.selection())
                .unwrap();
            assert!(matches!(
                command,
                Command::ExtrudeOptions { .. } | Command::InsetOptions { .. }
            ));
            let mut preview = ModelingPreview::default();
            preview.update(&source, Some(command), false);
            let expected = preview
                .scene
                .as_ref()
                .expect("valid advanced preview")
                .digest()
                .unwrap();
            assert_eq!(source.summary().unwrap(), before);
            preview.clear();
            assert_eq!(
                serde_json::to_value(source.command_log_file().unwrap()).unwrap(),
                journal
            );
            parameters
                .apply(&mut source, operation, SelectionMode::Face, false)
                .unwrap();
            assert_eq!(source.digest().unwrap(), expected);
            source.undo().unwrap();
            assert_eq!(source.digest().unwrap(), before["digest"]);
            source.redo().unwrap();
            assert_eq!(source.digest().unwrap(), expected);
        }
    }

    #[test]
    fn invalid_advanced_options_clear_preview_and_reset_restores_legacy_commands() {
        let source = selected_cube(SelectionMode::Face);
        let mut parameters = OperationParameters {
            extrude_use_direction: true,
            extrude_direction: [0.0; 3],
            inset_percentage: true,
            inset_individual: false,
            inset: 1.0,
            ..OperationParameters::default()
        };
        let before = source.summary().unwrap();
        let mut preview = ModelingPreview::default();
        for operation in [OperationKind::Extrude, OperationKind::Inset] {
            preview.update(
                &source,
                parameters
                    .command(operation, SelectionMode::Face, source.selection())
                    .ok(),
                false,
            );
            assert!(preview.scene.is_none());
            assert!(preview.error.is_some());
            assert_eq!(source.summary().unwrap(), before);
        }
        parameters.reset(OperationKind::Extrude);
        assert!(parameters.inset_percentage);
        assert!(matches!(
            parameters
                .command(
                    OperationKind::Extrude,
                    SelectionMode::Face,
                    source.selection()
                )
                .unwrap(),
            Command::Extrude { .. }
        ));
        parameters.reset(OperationKind::Inset);
        assert!(matches!(
            parameters
                .command(
                    OperationKind::Inset,
                    SelectionMode::Face,
                    source.selection()
                )
                .unwrap(),
            Command::Inset { .. }
        ));
    }

    #[test]
    fn multiple_loop_preview_apply_history_and_invalid_parameters_are_consistent() {
        let mut scene = selected_cube(SelectionMode::Edge);
        let source = scene.summary().unwrap();
        let mut parameters = OperationParameters {
            loop_count: 3,
            loop_slide: 0.4,
            ..OperationParameters::default()
        };
        let command = parameters
            .command(
                OperationKind::LoopCut,
                SelectionMode::Edge,
                scene.selection(),
            )
            .unwrap();
        assert!(
            matches!(command, Command::LoopCutMultiple { count: 3, slide, .. } if slide == 0.4)
        );
        let mut preview = ModelingPreview::default();
        preview.update(&scene, Some(command), false);
        let expected = preview.scene.as_ref().unwrap().digest().unwrap();
        assert_eq!(scene.summary().unwrap(), source);
        parameters
            .apply(
                &mut scene,
                OperationKind::LoopCut,
                SelectionMode::Edge,
                false,
            )
            .unwrap();
        assert_eq!(scene.digest().unwrap(), expected);
        assert_eq!(scene.object(ObjectId(1)).unwrap().mesh.vertices.len(), 20);
        scene.undo().unwrap();
        assert_eq!(scene.digest().unwrap(), source["digest"]);
        scene.redo().unwrap();
        assert_eq!(scene.digest().unwrap(), expected);
        scene.undo().unwrap();
        let source = scene.summary().unwrap();
        for (count, slide) in [(0, 0.0), (65, 0.0), (3, f32::NAN), (3, 1.0)] {
            parameters.loop_count = count;
            parameters.loop_slide = slide;
            let command = parameters
                .command(
                    OperationKind::LoopCut,
                    SelectionMode::Edge,
                    scene.selection(),
                )
                .unwrap();
            preview.update(&scene, Some(command), false);
            assert!(preview.scene.is_none());
            assert!(preview.error.is_some());
            assert!(parameters
                .apply(
                    &mut scene,
                    OperationKind::LoopCut,
                    SelectionMode::Edge,
                    false
                )
                .is_err());
            assert_eq!(scene.summary().unwrap(), source);
        }
        parameters.extrude = 1.25;
        parameters.reset(OperationKind::LoopCut);
        assert_eq!(parameters.loop_count, 1);
        assert_eq!(parameters.loop_slide, 0.0);
        assert_eq!(parameters.loop_position, 0.5);
        assert_eq!(parameters.extrude, 1.25);
    }

    #[test]
    fn distance_offset_loop_preview_uses_absolute_local_meters_and_preserves_legacy_defaults() {
        let scene = selected_cube(SelectionMode::Edge);
        let mut parameters = OperationParameters {
            loop_count: 3,
            loop_use_offset: true,
            loop_offset: 0.2,
            ..OperationParameters::default()
        };
        let seed = crate::loop_cut_interaction::Seed {
            object_id: ObjectId(1),
            edge: scene.selection().edges[0],
        };
        let command = parameters.loop_command(seed);
        assert!(
            matches!(command, Command::LoopCutOffset { count: 3, offset, .. } if offset == 0.2)
        );
        let mut preview = ModelingPreview::default();
        preview.update(&scene, Some(command), false);
        let expected = preview
            .scene
            .as_ref()
            .expect("offset preview")
            .digest()
            .unwrap();
        parameters.loop_use_offset = false;
        assert!(
            matches!(parameters.loop_command(seed), Command::LoopCutMultiple { count: 3, slide, .. } if slide == 0.0)
        );
        let mut offset_scene = scene.clone();
        offset_scene
            .execute(Command::LoopCutOffset {
                object_id: ObjectId(1),
                edge: seed.edge,
                count: 3,
                offset: 0.2,
            })
            .unwrap();
        assert_eq!(offset_scene.digest().unwrap(), expected);
        assert_ne!(offset_scene.digest().unwrap(), scene.digest().unwrap());
    }

    #[test]
    fn distance_offset_preview_apply_cancel_boundary_errors_and_reset_are_consistent() {
        for count in [1, 4] {
            let mut scene = selected_cube(SelectionMode::Edge);
            let before = scene.summary().unwrap();
            let log = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
            let mut parameters = OperationParameters {
                loop_count: count,
                loop_use_offset: true,
                loop_offset: -0.12,
                ..OperationParameters::default()
            };
            let command = parameters
                .command(
                    OperationKind::LoopCut,
                    SelectionMode::Edge,
                    scene.selection(),
                )
                .unwrap();
            let mut preview = ModelingPreview::default();
            preview.update(&scene, Some(command.clone()), false);
            let expected = preview.scene.as_ref().unwrap().digest().unwrap();
            preview.clear();
            assert_eq!(scene.summary().unwrap(), before);
            assert_eq!(
                serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
                log
            );
            parameters
                .apply(
                    &mut scene,
                    OperationKind::LoopCut,
                    SelectionMode::Edge,
                    false,
                )
                .unwrap();
            assert_eq!(scene.digest().unwrap(), expected);
            scene.undo().unwrap();
            assert_eq!(scene.digest().unwrap(), before["digest"]);
            scene.redo().unwrap();
            assert_eq!(scene.digest().unwrap(), expected);
            scene.undo().unwrap();
            let before_invalid = scene.summary().unwrap();
            for offset in [10.0, -10.0, f32::NAN, f32::INFINITY] {
                parameters.loop_offset = offset;
                let command = parameters
                    .command(
                        OperationKind::LoopCut,
                        SelectionMode::Edge,
                        scene.selection(),
                    )
                    .unwrap();
                preview.update(&scene, Some(command), false);
                assert!(preview.scene.is_none());
                assert!(preview.error.is_some());
                assert!(parameters
                    .apply(
                        &mut scene,
                        OperationKind::LoopCut,
                        SelectionMode::Edge,
                        false
                    )
                    .is_err());
                assert_eq!(scene.summary().unwrap(), before_invalid);
            }
            parameters.reset(OperationKind::LoopCut);
            assert!(!parameters.loop_use_offset);
            assert_eq!(parameters.loop_offset, 0.0);
            assert_eq!(parameters.loop_count, 1);
            assert_eq!(parameters.loop_position, 0.5);
            assert_eq!(parameters.loop_slide, 0.0);
        }
    }

    #[test]
    fn knife_operation_preview_cancel_apply_save_and_failed_write_are_atomic() {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreatePlane {
                name: "Knife native".into(),
                width: 2.0,
                length: 2.0,
                segments_x: 1,
                segments_y: 1,
            })
            .unwrap();
        let parameters = OperationParameters {
            knife_cuts: vec![KnifeCut {
                face_id: ComponentId(5),
                start: KnifePoint::Edge {
                    edge: EdgeRef::new(ComponentId(1), ComponentId(3)).unwrap(),
                    position: 0.5,
                },
                end: KnifePoint::Edge {
                    edge: EdgeRef::new(ComponentId(2), ComponentId(4)).unwrap(),
                    position: 0.5,
                },
            }],
            ..Default::default()
        };
        let before = scene.summary().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let command = parameters
            .command(OperationKind::Knife, SelectionMode::Face, scene.selection())
            .unwrap();
        let mut preview = ModelingPreview::default();
        preview.update(&scene, Some(command.clone()), false);
        let expected = preview.scene.as_ref().unwrap().digest().unwrap();
        assert_eq!(scene.summary().unwrap(), before);
        preview.clear();
        assert_eq!(scene.summary().unwrap(), before);
        let directory = tempfile::tempdir().unwrap();
        assert!(crate::session::save_document(
            &mut scene,
            vec![command.clone()],
            &directory.path().join("missing/knife.ezee")
        )
        .is_err());
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        assert!(parameters
            .apply(&mut scene, OperationKind::Knife, SelectionMode::Face, true)
            .is_err());
        parameters
            .apply(&mut scene, OperationKind::Knife, SelectionMode::Face, false)
            .unwrap();
        assert_eq!(scene.digest().unwrap(), expected);
        assert_eq!(scene.selection().edges.len(), 1);
        assert!(scene.selection().faces.is_empty());
        scene.undo().unwrap();
        assert_eq!(scene.digest().unwrap(), before["digest"].as_str().unwrap());
        scene.redo().unwrap();
        assert_eq!(scene.digest().unwrap(), expected);
        scene.undo().unwrap();
        // Undo retains the component allocation watermark. A fresh branch
        // previews and saves new IDs rather than reusing the first cut's IDs.
        let before_save = scene.summary().unwrap();
        preview.update(&scene, Some(command.clone()), false);
        let save_expected = preview.scene.as_ref().unwrap().digest().unwrap();
        assert_ne!(save_expected, expected);
        assert_eq!(scene.summary().unwrap(), before_save);
        let path = directory.path().join("knife.ezee");
        crate::session::save_document(&mut scene, vec![command], &path).unwrap();
        assert_eq!(scene.digest().unwrap(), save_expected);
        assert_eq!(Scene::open(path).unwrap().digest().unwrap(), save_expected);
        assert_eq!(
            scene
                .command_log_file()
                .unwrap()
                .replay()
                .unwrap()
                .digest()
                .unwrap(),
            save_expected
        );
    }

    #[test]
    fn knife_operation_invalid_cuts_clear_preview_and_never_publish_and_reset_clears_scope() {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreatePlane {
                name: "Knife invalid".into(),
                width: 2.,
                length: 2.,
                segments_x: 1,
                segments_y: 1,
            })
            .unwrap();
        let mut parameters = OperationParameters {
            knife_cuts: vec![KnifeCut {
                face_id: ComponentId(5),
                start: KnifePoint::Vertex {
                    vertex_id: ComponentId(1),
                },
                end: KnifePoint::Vertex {
                    vertex_id: ComponentId(4),
                },
            }],
            ..Default::default()
        };
        let source = scene.summary().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let mut preview = ModelingPreview::default();
        preview.update(
            &scene,
            Some(
                parameters
                    .command(OperationKind::Knife, SelectionMode::Face, scene.selection())
                    .unwrap(),
            ),
            false,
        );
        assert!(preview.scene.is_some());
        parameters.knife_cuts.push(KnifeCut {
            face_id: ComponentId(5),
            start: KnifePoint::Vertex {
                vertex_id: ComponentId(2),
            },
            end: KnifePoint::Vertex {
                vertex_id: ComponentId(3),
            },
        });
        let crossed = parameters
            .command(OperationKind::Knife, SelectionMode::Face, scene.selection())
            .unwrap();
        preview.update(&scene, Some(crossed), false);
        let mesh = &preview
            .scene
            .as_ref()
            .unwrap()
            .object(ezee_core::ObjectId(1))
            .unwrap()
            .mesh;
        assert_eq!(mesh.vertices.len(), 5);
        assert_eq!(mesh.faces.len(), 4);
        assert_eq!(scene.summary().unwrap(), source);
        // Intersections are valid. A repeated source chord remains ambiguous
        // and must clear the previous valid candidate without publishing it.
        parameters.knife_cuts.push(parameters.knife_cuts[0].clone());
        let command = parameters
            .command(OperationKind::Knife, SelectionMode::Face, scene.selection())
            .unwrap();
        preview.update(&scene, Some(command.clone()), false);
        assert!(
            preview.scene.is_none()
                && preview
                    .error
                    .as_deref()
                    .is_some_and(|error| error.contains("duplicate"))
        );
        assert!(parameters
            .apply(&mut scene, OperationKind::Knife, SelectionMode::Face, false)
            .is_err());
        let directory = tempfile::tempdir().unwrap();
        assert!(crate::session::save_document(
            &mut scene,
            vec![command],
            &directory.path().join("invalid-knife.ezee")
        )
        .is_err());
        assert_eq!(scene.summary().unwrap(), source);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        parameters.reset(OperationKind::Knife);
        assert!(parameters.knife_cuts.is_empty());
        for mode in [
            SelectionMode::Object,
            SelectionMode::Vertex,
            SelectionMode::Edge,
            SelectionMode::Face,
        ] {
            assert!(parameters
                .command(OperationKind::Knife, mode, scene.selection())
                .is_err());
        }
    }

    #[test]
    fn knife_operation_controls_publish_named_explicit_endpoint_inputs() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut parameters = OperationParameters {
            knife_cuts: vec![KnifeCut {
                face_id: ComponentId(5),
                start: KnifePoint::Vertex {
                    vertex_id: ComponentId(1),
                },
                end: KnifePoint::Edge {
                    edge: EdgeRef::new(ComponentId(2), ComponentId(4)).unwrap(),
                    position: 0.5,
                },
            }],
            ..Default::default()
        };
        let mut tree = None;
        for _ in 0..2 {
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1000., 1200.),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        parameters.controls(ui, OperationKind::Knife, SelectionMode::Face)
                    });
                },
            );
            if output.platform_output.accesskit_update.is_some() {
                tree = output.platform_output.accesskit_update;
            }
        }
        let tree = tree.expect("Knife controls publish an AccessKit tree");
        let labels: Vec<_> = tree
            .nodes
            .iter()
            .filter_map(|(_, node)| node.label())
            .collect();
        for expected in [
            "Knife cut 1 source face ID",
            "Knife cut 1 Start vertex ID",
            "Knife cut 1 End edge position",
            "Remove knife cut 1",
            "Add explicit knife cut",
            "Clear all knife cuts",
        ] {
            assert!(
                labels.contains(&expected),
                "Missing Knife control {expected}: {labels:?}"
            );
        }
        assert_eq!(OperationKind::Knife.label(), "Knife / Cut");
        assert_eq!(parameters.knife_cuts.len(), 1);
    }

    #[test]
    fn quadrangulate_preview_cancel_apply_history_and_save_are_atomic() {
        let mut scene = selected_cube(SelectionMode::Face);
        scene
            .execute(Command::TriangulateFaces {
                object_id: ObjectId(1),
                face_ids: scene.selection().faces.clone(),
            })
            .unwrap();
        let source = scene.clone();
        let before = source.summary().unwrap();
        let journal = serde_json::to_value(source.command_log_file().unwrap()).unwrap();
        let parameters = OperationParameters::default();
        let operation = OperationKind::Quadrangulate;
        let command = parameters
            .command(operation, SelectionMode::Face, scene.selection())
            .unwrap();
        assert!(
            matches!(&command, Command::QuadrangulateFaces { face_ids, .. } if face_ids.len() == 2)
        );
        let mut preview = ModelingPreview::default();
        preview.update(&scene, Some(command.clone()), false);
        let expected = preview.scene.as_ref().unwrap().digest().unwrap();
        assert_ne!(expected, source.digest().unwrap());
        assert_eq!(scene.summary().unwrap(), before);
        preview.clear();
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        assert!(parameters
            .apply(&mut scene, operation, SelectionMode::Face, true)
            .is_err());
        assert_eq!(scene.summary().unwrap(), before);
        let directory = tempfile::tempdir().unwrap();
        assert!(crate::session::save_document(
            &mut scene,
            vec![command.clone()],
            &directory.path().join("missing/quads.ezee")
        )
        .is_err());
        assert_eq!(scene.summary().unwrap(), before);
        parameters
            .apply(&mut scene, operation, SelectionMode::Face, false)
            .unwrap();
        assert_eq!(scene.digest().unwrap(), expected);
        assert_eq!(scene.selection().faces.len(), 1);
        scene.undo().unwrap();
        assert_eq!(scene.digest().unwrap(), before["digest"]);
        scene.redo().unwrap();
        assert_eq!(scene.digest().unwrap(), expected);
        let path = directory.path().join("quads.ezee");
        let mut saved = source;
        crate::session::save_document(&mut saved, vec![command], &path).unwrap();
        assert_eq!(Scene::open(path).unwrap().digest().unwrap(), expected);
        assert_eq!(
            saved
                .command_log_file()
                .unwrap()
                .replay()
                .unwrap()
                .digest()
                .unwrap(),
            expected
        );
    }

    #[test]
    fn quadrangulate_requires_face_scope_and_invalid_candidates_never_publish() {
        let parameters = OperationParameters::default();
        let operation = OperationKind::Quadrangulate;
        assert_eq!(operation.label(), "Tris to Quads");
        let mut selection = Selection {
            active_object: Some(ObjectId(1)),
            faces: vec![ComponentId(9), ComponentId(10)],
            ..Default::default()
        };
        for mode in [
            SelectionMode::Object,
            SelectionMode::Vertex,
            SelectionMode::Edge,
        ] {
            assert!(parameters.command(operation, mode, &selection).is_err());
        }
        for faces in [vec![], vec![ComponentId(9)]] {
            selection.faces = faces;
            assert!(parameters
                .command(operation, SelectionMode::Face, &selection)
                .is_err());
        }
        let mut scene = selected_cube(SelectionMode::Face);
        scene
            .execute(Command::SelectFaces {
                object_id: ObjectId(1),
                face_ids: vec![ComponentId(9), ComponentId(10)],
            })
            .unwrap();
        let command = parameters
            .command(operation, SelectionMode::Face, scene.selection())
            .unwrap();
        let before = scene.summary().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let mut preview = ModelingPreview::default();
        preview.update(&scene, Some(command.clone()), false);
        assert!(preview.scene.is_none() && preview.error.is_some());
        assert!(parameters
            .apply(&mut scene, operation, SelectionMode::Face, false)
            .is_err());
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("invalid-quads.ezee");
        assert!(crate::session::save_document(&mut scene, vec![command], &path).is_err());
        assert!(!path.exists());
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        let mut reset = parameters.clone();
        reset.reset(operation);
        assert_eq!(reset, parameters);
    }

    #[test]
    fn topology_previews_validate_then_commit_one_undo_step() {
        for operation in [OperationKind::FillHoles, OperationKind::Triangulate] {
            let mut scene = selected_cube(SelectionMode::Face);
            let object_id = ObjectId(1);
            let mode = if operation == OperationKind::FillHoles {
                scene
                    .execute(Command::DeleteFaces {
                        object_id,
                        face_ids: vec![ComponentId(10)],
                    })
                    .unwrap();
                let edges = scene
                    .object(object_id)
                    .unwrap()
                    .mesh
                    .edges()
                    .unwrap()
                    .into_iter()
                    .filter(|e| e.faces.len() == 1)
                    .map(|e| e.edge)
                    .collect();
                scene
                    .execute(Command::SelectEdges { object_id, edges })
                    .unwrap();
                SelectionMode::Edge
            } else {
                SelectionMode::Face
            };
            let source = scene.summary().unwrap();
            let parameters = OperationParameters::default();
            let command = parameters
                .command(operation, mode, scene.selection())
                .unwrap();
            let mut preview = ModelingPreview::default();
            preview.update(&scene, Some(command), false);
            let expected = preview.scene.as_ref().unwrap().digest().unwrap();
            assert_eq!(scene.summary().unwrap(), source);
            preview.clear();
            assert_eq!(scene.summary().unwrap(), source);
            assert!(parameters.apply(&mut scene, operation, mode, true).is_err());
            assert_eq!(scene.summary().unwrap(), source);
            let before = scene.digest().unwrap();
            let revision = scene.revision;
            parameters
                .apply(&mut scene, operation, mode, false)
                .unwrap();
            assert_eq!(scene.digest().unwrap(), expected);
            assert_eq!(scene.revision, revision + 1);
            scene.undo().unwrap();
            assert_eq!(scene.digest().unwrap(), before);
            scene.redo().unwrap();
            assert_eq!(scene.digest().unwrap(), expected);
        }
    }

    #[test]
    fn each_operation_changes_geometry_in_one_undoable_transaction() {
        for (operation, mode) in [
            (OperationKind::Extrude, SelectionMode::Face),
            (OperationKind::Inset, SelectionMode::Face),
            (OperationKind::LoopCut, SelectionMode::Edge),
            (OperationKind::Bevel, SelectionMode::Edge),
            (OperationKind::Bevel, SelectionMode::Vertex),
            (OperationKind::BevelAll, SelectionMode::Object),
        ] {
            let mut scene = selected_cube(mode);
            let before = scene.digest().unwrap();
            let revision = scene.revision;
            let prior_undo_label = scene.undo_label().map(str::to_owned);
            let object_id = scene.selection().active_object.unwrap();
            let vertex_count = scene.object(object_id).unwrap().mesh.vertices.len();
            let parameters = OperationParameters::default();
            let (name, _) = parameters
                .apply(&mut scene, operation, mode, false)
                .unwrap();

            assert_eq!(scene.revision, revision + 1, "{operation:?}/{mode:?}");
            assert_eq!(scene.undo_label(), Some(name));
            let mesh = &scene.object(object_id).unwrap().mesh;
            assert!(mesh.vertices.len() > vertex_count, "{operation:?}/{mode:?}");
            assert_eq!(mesh.validate().unwrap().boundary_edges, 0);
            let applied = scene.digest().unwrap();
            scene.undo().unwrap();
            assert_eq!(scene.digest().unwrap(), before, "{operation:?}/{mode:?}");
            assert_eq!(scene.undo_label(), prior_undo_label.as_deref());
            scene.redo().unwrap();
            assert_eq!(scene.digest().unwrap(), applied, "{operation:?}/{mode:?}");
        }
    }

    #[test]
    fn blocked_invalid_and_failed_operations_preserve_content_revision_and_redo() {
        let mut scene = selected_cube(SelectionMode::Face);
        let parameters = OperationParameters {
            inset: 100.0,
            ..OperationParameters::default()
        };
        parameters
            .apply(
                &mut scene,
                OperationKind::Extrude,
                SelectionMode::Face,
                false,
            )
            .unwrap();
        scene.undo().unwrap();
        let before = serde_json::to_value(&scene).unwrap();
        let prior_undo_label = scene.undo_label().map(str::to_owned);

        for (operation, mode, blocked) in [
            (OperationKind::Extrude, SelectionMode::Face, true),
            (OperationKind::Extrude, SelectionMode::Edge, false),
            (OperationKind::Inset, SelectionMode::Face, false),
        ] {
            assert!(parameters
                .apply(&mut scene, operation, mode, blocked)
                .is_err());
            assert_eq!(serde_json::to_value(&scene).unwrap(), before);
            assert_eq!(scene.undo_label(), prior_undo_label.as_deref());
            assert!(scene.can_redo());
        }
        scene.redo().unwrap();
        assert_eq!(scene.undo_label(), Some("mesh.extrude"));
    }

    #[test]
    fn operation_parameters_build_selection_aware_commands() {
        let mut parameters = OperationParameters {
            extrude: 0.75,
            ..OperationParameters::default()
        };
        let face_selection = Selection {
            active_object: Some(ObjectId(1)),
            faces: vec![ComponentId(10)],
            ..Selection::default()
        };
        assert!(matches!(
            parameters.command(OperationKind::Extrude, SelectionMode::Face, &face_selection),
            Ok(Command::Extrude { distance, face_ids, .. })
                if distance == 0.75 && face_ids == vec![ComponentId(10)]
        ));
        assert!(parameters
            .command(OperationKind::Extrude, SelectionMode::Edge, &face_selection)
            .is_err());

        parameters.loop_position = 0.25;
        let edge_selection = Selection {
            active_object: Some(ObjectId(1)),
            edges: vec![EdgeRef::new(ComponentId(2), ComponentId(6)).unwrap()],
            ..Selection::default()
        };
        assert!(matches!(
            parameters.command(OperationKind::LoopCut, SelectionMode::Edge, &edge_selection),
            Ok(Command::LoopCut { position, .. }) if position == 0.25
        ));
    }

    #[test]
    fn modeling_preview_is_disposable_and_invalid_candidates_are_cleared() {
        let source = selected_cube(SelectionMode::Face);
        let before = source.digest().unwrap();
        let revision = source.revision;
        let journal = serde_json::to_value(source.command_log_file().unwrap()).unwrap();
        let parameters = OperationParameters::default();
        let command = parameters
            .command(
                OperationKind::Extrude,
                SelectionMode::Face,
                source.selection(),
            )
            .unwrap();
        let mut preview = ModelingPreview::default();
        preview.update(&source, Some(command), false);
        let candidate = preview.scene.as_ref().expect("valid preview");
        assert!(candidate.object(ObjectId(1)).unwrap().mesh.vertices.len() > 8);
        assert_eq!(candidate.revision, revision);
        assert_eq!(source.digest().unwrap(), before);
        assert_eq!(
            serde_json::to_value(source.command_log_file().unwrap()).unwrap(),
            journal
        );

        let invalid = OperationParameters {
            inset: 100.0,
            ..parameters
        }
        .command(
            OperationKind::Inset,
            SelectionMode::Face,
            source.selection(),
        )
        .unwrap();
        preview.update(&source, Some(invalid), false);
        assert!(preview.scene.is_none());
        assert!(preview.error.is_some());
        assert_eq!(source.digest().unwrap(), before);
        preview.update(&source, None, false);
        assert!(preview.scene.is_none());
        assert!(preview.error.is_none());
    }

    #[test]
    fn every_modeling_preview_matches_apply_without_reserving_ids_or_touching_history() {
        for (operation, mode) in [
            (OperationKind::Extrude, SelectionMode::Face),
            (OperationKind::Inset, SelectionMode::Face),
            (OperationKind::LoopCut, SelectionMode::Edge),
            (OperationKind::Bevel, SelectionMode::Edge),
            (OperationKind::Bevel, SelectionMode::Vertex),
            (OperationKind::BevelAll, SelectionMode::Object),
        ] {
            let mut source = selected_cube(mode);
            // A redo branch and allocation watermarks must survive preview/cancel.
            source
                .execute(Command::CreateCube {
                    name: "Undone".into(),
                    size: 1.0,
                })
                .unwrap();
            source.undo().unwrap();
            let before = source.summary().unwrap();
            let journal = serde_json::to_value(source.command_log_file().unwrap()).unwrap();
            let parameters = OperationParameters::default();
            let command = parameters
                .command(operation, mode, source.selection())
                .unwrap();
            let mut preview = ModelingPreview::default();
            preview.update(&source, Some(command.clone()), false);
            let expected = serde_json::to_value(
                &preview
                    .scene
                    .as_ref()
                    .expect("valid preview")
                    .object(ObjectId(1))
                    .unwrap()
                    .mesh,
            )
            .unwrap();
            let expected_digest = preview.scene.as_ref().unwrap().digest().unwrap();
            preview.clear();
            assert_eq!(source.summary().unwrap(), before, "{operation:?}/{mode:?}");
            assert_eq!(
                serde_json::to_value(source.command_log_file().unwrap()).unwrap(),
                journal
            );
            assert!(source.can_redo());
            preview.update(&source, Some(command), false);
            parameters
                .apply(&mut source, operation, mode, false)
                .unwrap();
            assert_eq!(
                serde_json::to_value(&source.object(ObjectId(1)).unwrap().mesh).unwrap(),
                expected
            );
            assert_eq!(source.digest().unwrap(), expected_digest);
            source.undo().unwrap();
            assert_eq!(source.digest().unwrap(), before["digest"]);
            source.redo().unwrap();
            assert_eq!(source.digest().unwrap(), expected_digest);
        }
    }

    #[test]
    fn previews_refresh_after_parameter_project_and_modifier_changes_and_honor_blocking() {
        let source = selected_cube(SelectionMode::Face);
        let mut parameters = OperationParameters::default();
        let mut preview = ModelingPreview::default();
        let command = |source: &Scene, parameters: &OperationParameters| {
            parameters
                .command(
                    OperationKind::Extrude,
                    SelectionMode::Face,
                    source.selection(),
                )
                .ok()
        };
        preview.update(&source, command(&source, &parameters), false);
        let initial = preview.scene.as_ref().unwrap().digest().unwrap();
        parameters.extrude = 0.8;
        preview.update(&source, command(&source, &parameters), false);
        assert_ne!(preview.scene.as_ref().unwrap().digest().unwrap(), initial);
        let second = selected_cube(SelectionMode::Face);
        assert_eq!(second.revision, source.revision);
        preview.update(&second, command(&second, &parameters), false);
        assert_eq!(
            preview.scene.as_ref().unwrap().project_id,
            second.project_id
        );
        preview.update(&second, command(&second, &parameters), true);
        assert!(preview.scene.is_none());
        preview.update(&second, command(&second, &parameters), false);
        assert!(preview.scene.is_some());
        preview.enabled = false;
        preview.update(&second, command(&second, &parameters), false);
        assert!(preview.scene.is_none());
        preview.enabled = true;
        let mut modified = second;
        modified
            .execute(Command::AddBevel {
                object_id: ObjectId(1),
                name: "Wide bevel".into(),
                width: 0.2,
                segments: 1,
                profile: 0.5,
                edge_mask: vec![],
                vertex_mask: vec![],
            })
            .unwrap();
        // A thin cap cannot support the existing modifier. Preview follows the
        // same validation failure and does not mutate the modifier or source.
        parameters.extrude = 0.01;
        let before = modified.summary().unwrap();
        preview.update(&modified, command(&modified, &parameters), false);
        assert!(preview.scene.is_none());
        assert!(preview.error.is_some());
        assert_eq!(modified.summary().unwrap(), before);
    }

    #[test]
    fn reset_only_changes_the_active_operation_parameters() {
        let mut parameters = OperationParameters {
            extrude: 1.5,
            inset: 0.9,
            loop_position: 0.2,
            bevel_width: 0.4,
            bevel_segments: 8,
            bevel_profile: 0.7,
            ..OperationParameters::default()
        };
        parameters.reset(OperationKind::Bevel);
        assert_eq!(parameters.bevel_width, 0.1);
        assert_eq!(parameters.bevel_segments, 4);
        assert_eq!(parameters.bevel_profile, 0.5);
        assert_eq!(parameters.extrude, 1.5);
        assert_eq!(parameters.inset, 0.9);
        assert_eq!(parameters.loop_position, 0.2);
    }
}
