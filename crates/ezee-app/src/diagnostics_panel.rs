use crate::{focus_outline, interaction::SelectionMode, named_button, EzeeApp, ACCENT};
use eframe::egui;
use ezee_core::{
    Command, DiagnosticSeverity, DiagnosticsTarget, MeshDiagnostic, MeshDiagnosticsResponse,
    ObjectId, Scene,
};

#[derive(Default)]
pub struct DiagnosticsPanel {
    pub open: bool,
    target: DiagnosticsTarget,
    key: Option<(uuid::Uuid, u64, ObjectId, DiagnosticsTarget, u32)>,
    report: Option<MeshDiagnosticsResponse>,
    error: Option<String>,
    was_open: bool,
    focused_control: Option<egui::Id>,
}

impl DiagnosticsPanel {
    pub(crate) fn owns_keyboard_focus(&self, ctx: &egui::Context) -> bool {
        if !self.open {
            return false;
        }
        // Escape clears the current focus before the window renders.
        ctx.memory(|memory| memory.focused())
            .or_else(|| {
                self.focused_control
                    .filter(|id| ctx.memory(|memory| memory.had_focus_last_frame(*id)))
            })
            .and_then(|id| ctx.read_response(id))
            .is_some_and(|response| {
                response.layer_id
                    == egui::LayerId::new(egui::Order::Middle, egui::Id::new("mesh_diagnostics"))
            })
    }

    pub fn update(&mut self, scene: &Scene) {
        let Some(object_id) = scene.selection().active_object else {
            self.report = None;
            self.error = None;
            self.key = None;
            return;
        };
        let frame = (self.target != DiagnosticsTarget::Source).then_some(scene.current_frame);
        let key = (
            scene.project_id,
            scene.revision,
            object_id,
            self.target,
            frame.unwrap_or(0.0).to_bits(),
        );
        if self.key == Some(key) {
            return;
        }
        self.key = Some(key);
        match scene.mesh_diagnostics(object_id, self.target, frame) {
            Ok(report) => {
                self.report = Some(report);
                self.error = None;
            }
            Err(error) => {
                self.report = None;
                self.error = Some(error.to_string());
            }
        }
    }
}

fn selection(issue: &MeshDiagnostic, object_id: ObjectId) -> Option<(SelectionMode, Command)> {
    if !issue.edges.is_empty() {
        Some((
            SelectionMode::Edge,
            Command::SelectEdges {
                object_id,
                edges: issue.edges.clone(),
            },
        ))
    } else if !issue.face_ids.is_empty() {
        Some((
            SelectionMode::Face,
            Command::SelectFaces {
                object_id,
                face_ids: issue.face_ids.clone(),
            },
        ))
    } else if !issue.vertex_ids.is_empty() {
        Some((
            SelectionMode::Vertex,
            Command::SelectVertices {
                object_id,
                vertex_ids: issue.vertex_ids.clone(),
            },
        ))
    } else {
        None
    }
}

fn finding_selection(
    report: &MeshDiagnosticsResponse,
    issue: &MeshDiagnostic,
    blocked: bool,
) -> Option<(SelectionMode, Command)> {
    if blocked || report.target != DiagnosticsTarget::Source {
        return None;
    }
    selection(issue, report.object_id?)
}

fn target_controls(ui: &mut egui::Ui, target: &mut DiagnosticsTarget, focus_first: bool) -> bool {
    ui.horizontal(|ui| {
        for (index, (value, label)) in [
            (DiagnosticsTarget::Source, "Source cage"),
            (DiagnosticsTarget::Viewport, "Viewport"),
            (DiagnosticsTarget::Render, "Render"),
        ]
        .into_iter()
        .enumerate()
        {
            let response = ui.selectable_value(target, value, label);
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::RadioButton,
                    response.enabled(),
                    *target == value,
                    format!("Diagnostics target: {label}"),
                )
            });
            let response = focus_outline(response);
            if focus_first && index == 0 {
                response.request_focus();
            }
        }
        named_button(ui.button("Refresh"), "Refresh mesh diagnostics").clicked()
    })
    .inner
}

fn live_message(ui: &mut egui::Ui, id: &str, message: &str, alert: bool) -> egui::Response {
    let color = if alert {
        egui::Color32::LIGHT_RED
    } else {
        ACCENT
    };
    let text: egui::WidgetText = egui::RichText::new(message).color(color).into();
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
        node.set_role(if alert {
            egui::accesskit::Role::Alert
        } else {
            egui::accesskit::Role::Status
        });
        node.set_label(message);
        node.clear_value();
        node.set_live(if alert {
            egui::accesskit::Live::Assertive
        } else {
            egui::accesskit::Live::Polite
        });
        node.set_live_atomic();
    });
    response
}

impl DiagnosticsPanel {
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        scene: &Scene,
        blocked: bool,
    ) -> Option<(SelectionMode, Command)> {
        if !self.open {
            self.was_open = false;
            self.focused_control = None;
            return None;
        }
        let opening = !self.was_open;
        if opening {
            self.was_open = true;
        }
        self.update(scene);
        let mut open = true;
        let window_id = egui::Id::new("mesh_diagnostics");
        let layer_id = egui::LayerId::new(egui::Order::Middle, window_id);
        let mut close = self.owns_keyboard_focus(ctx)
            && !ctx.memory(|memory| memory.any_popup_open())
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let mut selected = None;
        egui::Window::new("Mesh diagnostics")
            .id(window_id)
            .open(&mut open)
            .default_pos(egui::pos2(230.0, 110.0))
            .default_width(490.0)
            .default_height(440.0)
            .show(ctx, |ui| {
                if target_controls(ui, &mut self.target, opening) {
                    self.key = None;
                }
                ui.horizontal(|ui| {
                    close |= named_button(ui.button("Close"), "Close mesh diagnostics").clicked();
                });
                ui.small("Inspects committed geometry. Source IDs remain editable; evaluated IDs are derived.");
                live_message(ui, "diagnostics_error", self.error.as_deref().unwrap_or_default(), true);
                let status = if self.error.is_some() {
                    String::new()
                } else if let Some(report) = &self.report {
                    if report.target != self.target {
                        "Updating report…".into()
                    } else {
                        format!("{} errors · {} warnings", report.diagnostics.error_count(), report.diagnostics.warning_count())
                    }
                } else {
                    "Select an object to inspect.".into()
                };
                live_message(ui, "diagnostics_status", &status, false);
                let Some(report) = &self.report else {
                    return;
                };
                // A target click is applied on the next frame, never label an old report as new.
                if report.target != self.target {
                    return;
                }
                let diagnostics = &report.diagnostics;
                ui.label(format!("Planar tools: {} · Renderable: {}", if diagnostics.valid_editable { "valid" } else { "unsupported" }, if diagnostics.valid_renderable { "valid" } else { "invalid" }));
                let stats = &diagnostics.stats;
                ui.small(format!("{} vertices · {} edges · {} faces · {} boundary edges", stats.vertices, stats.edges, stats.faces, stats.boundary_edges));
                if let Some(frame) = report.frame {
                    ui.small(format!("Evaluated frame: {frame}"));
                }
                if named_button(ui.button("Copy report JSON"), "Copy diagnostics report JSON").clicked() {
                    if let Ok(json) = serde_json::to_string_pretty(report) {
                        ctx.copy_text(json);
                    }
                }
                if blocked {
                    ui.small("Apply/reset drafts and resolve document dialogs before selecting a finding.");
                }
                ui.separator();
                egui::ScrollArea::vertical().max_height(330.0).show(ui, |ui| {
                    if diagnostics.issues.is_empty() {
                        ui.label("No topology findings.");
                    }
                    for (index, issue) in diagnostics.issues.iter().take(200).enumerate() {
                        let color = if issue.severity == DiagnosticSeverity::Error { egui::Color32::LIGHT_RED } else { egui::Color32::YELLOW };
                        ui.colored_label(color, format!("{} · {}", issue.code, issue.message));
                        ui.small(&issue.suggestion);
                        ui.small(format!("Vertices {:?} · Faces {:?}", issue.vertex_ids.iter().map(|id| id.0).collect::<Vec<_>>(), issue.face_ids.iter().map(|id| id.0).collect::<Vec<_>>()));
                        let selection = finding_selection(report, issue, blocked);
                        if named_button(
                            ui.add_enabled(
                                selection.is_some(),
                                egui::Button::new("Select affected components"),
                            ),
                            &format!("Select finding {}: {}. {}", index + 1, issue.code, issue.message),
                        )
                        .clicked()
                        {
                            selected = selection;
                        }
                        ui.separator();
                    }
                    if diagnostics.issues.len() > 200 {
                        ui.small("Showing the first 200 findings. Copy JSON for the complete report.");
                    }
                });
                ui.small("Global surface intersections are not checked. Diagnostics never repair geometry automatically.");
                ui.small("Escape closes this window without changing the document.");
            });
        self.open = open && !close;
        self.focused_control = ctx.memory(|memory| memory.focused()).filter(|id| {
            ctx.read_response(*id)
                .is_some_and(|response| response.layer_id == layer_id)
        });
        if !self.open {
            self.was_open = false;
            self.focused_control = None;
        }
        selected.filter(|_| self.open)
    }
}

impl EzeeApp {
    pub fn diagnostics_panel(&mut self, ctx: &egui::Context) {
        let blocked = self.has_pending_drafts() || self.document_guard.pending.is_some();
        if let Some((mode, command)) = self.diagnostics.show(ctx, &self.scene, blocked) {
            self.execute(command);
            self.mode = mode;
            self.frame_selected();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_controls_publish_named_targets_and_actions() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut target = DiagnosticsTarget::Source;
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(700.0, 400.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    target_controls(ui, &mut target, false);
                });
            },
        );
        let tree = output
            .platform_output
            .accesskit_update
            .expect("diagnostics controls publish an AccessKit tree");
        let labels: Vec<String> = tree
            .nodes
            .iter()
            .filter_map(|(_, node)| node.label().map(ToOwned::to_owned))
            .collect();
        for expected in [
            "Diagnostics target: Source cage",
            "Diagnostics target: Viewport",
            "Diagnostics target: Render",
            "Refresh mesh diagnostics",
        ] {
            assert!(
                labels.iter().any(|label| label == expected),
                "missing diagnostics label {expected:?}; labels={labels:?}"
            );
        }
    }

    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn frame(
        ctx: &egui::Context,
        panel: &mut DiagnosticsPanel,
        scene: &Scene,
        blocked: bool,
        events: Vec<egui::Event>,
        focus_background: bool,
    ) -> (egui::FullOutput, Option<(SelectionMode, Command)>) {
        let mut selected = None;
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
                egui::CentralPanel::default().show(ctx, |ui| {
                    let response = ui.button("Background control");
                    if focus_background {
                        response.request_focus();
                    }
                });
                selected = panel.show(ctx, scene, blocked);
            },
        );
        (output, selected)
    }

    fn focused_label(output: &egui::FullOutput) -> Option<&str> {
        let tree = output.platform_output.accesskit_update.as_ref()?;
        tree.nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .and_then(|(_, node)| node.label())
    }

    fn assert_valid_focus(output: &egui::FullOutput) {
        let tree = output.platform_output.accesskit_update.as_ref().unwrap();
        assert!(
            tree.nodes.iter().any(|(id, _)| *id == tree.focus),
            "keyboard focus must point to an emitted AccessKit node"
        );
    }

    #[test]
    fn diagnostics_keyboard_close_and_escape_preserve_scene_and_valid_focus() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let scene = Scene::default();
        let before = scene.summary().unwrap();
        let mut panel = DiagnosticsPanel {
            open: true,
            ..Default::default()
        };
        let _ = frame(&ctx, &mut panel, &scene, false, Vec::new(), false);
        let (output, _) = frame(&ctx, &mut panel, &scene, false, Vec::new(), false);
        assert_eq!(
            focused_label(&output),
            Some("Diagnostics target: Source cage")
        );
        let mut found_close = false;
        for _ in 0..8 {
            let _ = frame(
                &ctx,
                &mut panel,
                &scene,
                false,
                vec![key(egui::Key::Tab)],
                false,
            );
            let (output, selected) = frame(&ctx, &mut panel, &scene, false, Vec::new(), false);
            assert!(selected.is_none());
            if focused_label(&output) == Some("Close mesh diagnostics") {
                found_close = true;
                break;
            }
        }
        assert!(
            found_close,
            "Close remains reachable when no object is selected"
        );
        let (output, selected) = frame(
            &ctx,
            &mut panel,
            &scene,
            false,
            vec![key(egui::Key::Enter)],
            false,
        );
        assert!(selected.is_none());
        assert!(!panel.open);
        assert_valid_focus(&output);
        let (output, _) = frame(&ctx, &mut panel, &scene, false, Vec::new(), false);
        assert_valid_focus(&output);

        panel.open = true;
        let _ = frame(&ctx, &mut panel, &scene, false, Vec::new(), false);
        let (output, selected) = frame(
            &ctx,
            &mut panel,
            &scene,
            false,
            vec![key(egui::Key::Escape)],
            false,
        );
        assert!(selected.is_none());
        assert!(!panel.open);
        assert_valid_focus(&output);
        let (output, _) = frame(&ctx, &mut panel, &scene, false, Vec::new(), false);
        assert_valid_focus(&output);
        assert_eq!(scene.summary().unwrap(), before);
    }

    #[test]
    fn diagnostics_escape_ignores_background_focus_and_findings_have_specific_names() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Open cube".into(),
                size: 2.0,
            })
            .unwrap();
        scene
            .execute(Command::DeleteFaces {
                object_id: ObjectId(1),
                face_ids: vec![ezee_core::ComponentId(10)],
            })
            .unwrap();
        let mut panel = DiagnosticsPanel {
            open: true,
            ..Default::default()
        };
        let _ = frame(&ctx, &mut panel, &scene, false, Vec::new(), false);
        let _ = frame(&ctx, &mut panel, &scene, false, Vec::new(), true);
        let (output, selected) = frame(
            &ctx,
            &mut panel,
            &scene,
            false,
            vec![key(egui::Key::Escape)],
            false,
        );
        assert!(selected.is_none());
        assert!(panel.open);
        assert_valid_focus(&output);
        let tree = output.platform_output.accesskit_update.unwrap();
        let finding_names: Vec<_> = tree
            .nodes
            .iter()
            .filter_map(|(_, node)| node.label())
            .filter(|label| label.starts_with("Select finding "))
            .collect();
        assert!(!finding_names.is_empty());
        assert!(finding_names
            .iter()
            .all(|label| label.contains("boundary_edge")));
        let unique: std::collections::BTreeSet<_> = finding_names.iter().collect();
        assert_eq!(unique.len(), finding_names.len());
        for (id, node) in &tree.nodes {
            if node
                .label()
                .is_some_and(|label| label.starts_with("Select finding "))
            {
                assert_eq!(node.role(), egui::accesskit::Role::Button);
                assert!(node.supports_action(egui::accesskit::Action::Click));
                assert_ne!(*id, tree.focus);
            }
        }
    }

    #[test]
    fn diagnostics_report_feedback_is_stable_live_and_does_not_move_focus() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut scene = Scene::default();
        let mut panel = DiagnosticsPanel {
            open: true,
            ..Default::default()
        };
        let _ = frame(&ctx, &mut panel, &scene, false, Vec::new(), false);
        let mut status_id = None;
        let mut error_id = None;
        for stage in 0..4 {
            if stage == 1 {
                scene
                    .execute(Command::CreateCube {
                        name: "Cube".into(),
                        size: 2.0,
                    })
                    .unwrap();
            } else if stage == 2 {
                scene
                    .execute(Command::DeleteFaces {
                        object_id: ObjectId(1),
                        face_ids: vec![ezee_core::ComponentId(10)],
                    })
                    .unwrap();
            }
            let focus = ctx.memory(|memory| memory.focused());
            let (output, selected) = frame(&ctx, &mut panel, &scene, false, Vec::new(), false);
            assert!(selected.is_none());
            assert_eq!(ctx.memory(|memory| memory.focused()), focus);
            let tree = output.platform_output.accesskit_update.unwrap();
            let (id, node) = tree
                .nodes
                .iter()
                .find(|(_, node)| node.role() == egui::accesskit::Role::Status)
                .unwrap();
            assert_eq!(*status_id.get_or_insert(*id), *id);
            assert_eq!(node.live(), Some(egui::accesskit::Live::Polite));
            assert!(node.is_live_atomic());
            assert!(!node.supports_action(egui::accesskit::Action::Focus));
            let (id, node) = tree
                .nodes
                .iter()
                .find(|(_, node)| node.role() == egui::accesskit::Role::Alert)
                .unwrap();
            assert_eq!(*error_id.get_or_insert(*id), *id);
            assert_eq!(node.live(), Some(egui::accesskit::Live::Assertive));
        }
    }

    #[test]
    fn report_refresh_tracks_committed_revision_without_touching_history() {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Cube".into(),
                size: 2.0,
            })
            .unwrap();
        let mut panel = DiagnosticsPanel::default();
        let before = scene.summary().unwrap();
        panel.update(&scene);
        assert_eq!(scene.summary().unwrap(), before);
        assert!(panel.report.as_ref().unwrap().diagnostics.issues.is_empty());
        scene
            .execute(Command::DeleteFaces {
                object_id: ObjectId(1),
                face_ids: vec![ezee_core::ComponentId(10)],
            })
            .unwrap();
        panel.update(&scene);
        let issue = &panel.report.as_ref().unwrap().diagnostics.issues[0];
        assert_eq!(issue.code, "boundary_edge");
        let (mode, command) = selection(issue, ObjectId(1)).unwrap();
        assert_eq!(mode, SelectionMode::Edge);
        scene.execute(command).unwrap();
        assert_eq!(scene.selection().edges, issue.edges);
    }

    #[test]
    fn evaluated_findings_and_pending_drafts_cannot_select_source_ids() {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Cube".into(),
                size: 2.0,
            })
            .unwrap();
        scene
            .execute(Command::DeleteFaces {
                object_id: ObjectId(1),
                face_ids: vec![ezee_core::ComponentId(10)],
            })
            .unwrap();
        let source = scene
            .mesh_diagnostics(ObjectId(1), DiagnosticsTarget::Source, None)
            .unwrap();
        assert!(finding_selection(&source, &source.diagnostics.issues[0], false).is_some());
        assert!(finding_selection(&source, &source.diagnostics.issues[0], true).is_none());
        for target in [DiagnosticsTarget::Viewport, DiagnosticsTarget::Render] {
            let report = scene.mesh_diagnostics(ObjectId(1), target, None).unwrap();
            assert!(finding_selection(&report, &report.diagnostics.issues[0], false).is_none());
        }
    }
}
