use crate::{egui, focus_outline, named_button, named_number, named_text};
use ezee_core::{EzeeError, ObjImportConversion, ObjImportOptions, ObjUpAxis, Result, Scene};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct ImportPanel {
    pub open: bool,
    pub path: String,
    pub feedback: String,
    pub warnings: Vec<String>,
    pub obj_options: ObjImportOptions,
    pub conversion: Option<ObjImportConversion>,
    was_open: bool,
    focused_control: Option<egui::Id>,
}

impl ImportPanel {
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
                    == egui::LayerId::new(egui::Order::Middle, egui::Id::new("import_model"))
            })
    }

    fn live_message(ui: &mut egui::Ui, id: &str, message: &str, alert: bool) -> egui::Response {
        let color = if alert {
            egui::Color32::LIGHT_RED
        } else {
            egui::Color32::from_rgb(105, 219, 192)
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

    pub fn show(&mut self, ctx: &egui::Context, ready: bool) -> Option<PathBuf> {
        if !self.open {
            self.was_open = false;
            self.focused_control = None;
            return None;
        }
        let opening = !self.was_open;
        if opening {
            self.was_open = true;
        }
        let window_id = egui::Id::new("import_model");
        let layer_id = egui::LayerId::new(egui::Order::Middle, window_id);
        let escape_closes = self.owns_keyboard_focus(ctx)
            && !ctx.memory(|memory| memory.any_popup_open())
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let mut requested = None;
        let mut cancel = escape_closes;
        let mut open = self.open;
        egui::Window::new("Import model")
            .id(window_id)
            .open(&mut open)
            .resizable(true)
            .default_width(520.0)
            .show(ctx, |ui| {
                ui.label("Append an OBJ or glTF (.gltf / .glb) model to this document.");
                ui.label("Import creates one undo step. Save the result as .ezee to keep editing it.");
                let label = ui.label("Model path");
                let previous = self.path.clone();
                let path_response = ui
                    .add(egui::TextEdit::singleline(&mut self.path).desired_width(f32::INFINITY))
                    .labelled_by(label.id);
                let path_response = named_text(path_response, "Model path", &previous, &self.path);
                if opening {
                    path_response.request_focus();
                }
                let is_obj = Path::new(self.path.trim())
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("obj"));
                obj_option_controls(ui, &mut self.obj_options, is_obj && ready);
                if !is_obj {
                    ui.small("OBJ source options apply only to .obj files. glTF uses standard meters and its supported Y-up conversion; these values do not affect glTF.");
                }
                let option_error = is_obj
                    .then(|| self.obj_options.validate().err())
                    .flatten()
                    .map(|error| error.to_string());
                Self::live_message(
                        ui,
                        "import_blocked",
                        if ready { "" } else { "Apply or reset pending edits and resolve document dialogs before importing." },
                        true,
                    );
                Self::live_message(ui, "obj_options_error", option_error.as_deref().unwrap_or(""), true);
                if named_button(
                    ui.add_enabled(
                        ready && !self.path.trim().is_empty() && option_error.is_none(),
                        egui::Button::new("Import into scene"),
                    ),
                    "Import model into scene",
                )
                .clicked()
                {
                    requested = Some(PathBuf::from(self.path.trim()));
                }
                Self::live_message(
                        ui,
                        "import_feedback",
                        &self.feedback,
                        self.feedback.starts_with("Import failed"),
                    );
                if let Some(conversion) = &self.conversion {
                    Self::live_message(
                        ui,
                        "obj_conversion_summary",
                        &conversion_summary(conversion),
                        false,
                    );
                }
                Self::live_message(
                    ui,
                    "import_warning_count",
                    &if self.warnings.is_empty() { String::new() } else {
                        format!("{} import warning(s). Review the list below.", self.warnings.len())
                    },
                    false,
                );
                egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                    for warning in &self.warnings {
                        ui.label(warning);
                    }
                });
                ui.separator();
                ui.small("OBJ defaults to meters/Z-up; choose explicit source units/up-axis above to bake a proper rotation and positive scale. MTL textures are not loaded. glTF and GLB share the supported import features.");
                ui.horizontal(|ui| {
                    cancel |= named_button(ui.button("Cancel"), "Cancel model import").clicked();
                });
                ui.small("Escape cancels without changing the document.");
            });
        self.open = open && !cancel;
        self.focused_control = ctx.memory(|memory| memory.focused()).filter(|id| {
            ctx.read_response(*id)
                .is_some_and(|response| response.layer_id == layer_id)
        });
        if !self.open {
            requested = None;
            self.was_open = false;
            self.focused_control = None;
        }
        requested
    }
}

fn obj_option_controls(ui: &mut egui::Ui, options: &mut ObjImportOptions, enabled: bool) {
    ui.group(|ui| {
        ui.label("OBJ source coordinates");
        ui.add_enabled_ui(enabled, |ui| {
            ui.horizontal(|ui| {
                let label = ui.label("Meters per source unit");
                // egui 0.31 DragValue registers keyboard focus before checking
                // whether its UI is enabled. A disabled DragValue consumes Tab
                // and immediately surrenders that focus, trapping traversal
                // before Cancel. Keep the named numeric value discoverable
                // without constructing an editor while these options are off.
                let response = if enabled {
                    ui.add(
                        egui::DragValue::new(&mut options.meters_per_unit)
                            .speed(0.001)
                            .max_decimals(10),
                    )
                } else {
                    ui.add(egui::Label::new(options.meters_per_unit.to_string()))
                };
                named_number(
                    response.labelled_by(label.id),
                    "OBJ meters per source unit",
                    f64::from(options.meters_per_unit),
                );
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Source up axis");
                for (axis, label) in [(ObjUpAxis::X, "X"), (ObjUpAxis::Y, "Y"), (ObjUpAxis::Z, "Z")] {
                    let response = ui.selectable_value(&mut options.up_axis, axis, label);
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::RadioButton,
                            response.enabled(),
                            options.up_axis == axis,
                            format!("OBJ source up axis {label}"),
                        )
                    });
                    focus_outline(response);
                }
            });
            ui.small("Meters 1 · centimeters 0.01 · millimeters 0.001 · inches 0.0254. No unit or axis guessing.");
        });
    });
}

pub fn conversion_summary(conversion: &ObjImportConversion) -> String {
    format!(
        "OBJ conversion {}: {:?}-up, {} meters/source unit to right-handed Z-up meters. Source bounds: min {:?}, max {:?}. Imported bounds: min {:?}, max {:?}.",
        if conversion.applied { "applied" } else { "identity" },
        conversion.up_axis,
        conversion.meters_per_unit,
        conversion.bounds_before.min,
        conversion.bounds_before.max,
        conversion.bounds_after.min,
        conversion.bounds_after.max,
    )
}

pub struct ImportSummary {
    pub object_count: usize,
    pub warnings: Vec<String>,
    pub conversion: Option<ObjImportConversion>,
}

#[cfg(test)]
pub fn import_model(scene: &mut Scene, path: &Path) -> Result<(usize, Vec<String>)> {
    let summary = import_model_with_options(scene, path, &ObjImportOptions::default())?;
    Ok((summary.object_count, summary.warnings))
}

pub fn import_model_with_options(
    scene: &mut Scene,
    path: &Path,
    options: &ObjImportOptions,
) -> Result<ImportSummary> {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("obj") => {
            let report = scene.import_obj_with_options(path, options)?;
            Ok(ImportSummary {
                object_count: report.object_count,
                warnings: report.warnings,
                conversion: Some(report.conversion),
            })
        }
        Some("gltf" | "glb") => {
            let report = scene.import_gltf(path)?;
            Ok(ImportSummary {
                object_count: report.object_count,
                warnings: report.warnings,
                conversion: None,
            })
        }
        _ => Err(EzeeError::InvalidArgument(
            "Import supports .obj, .gltf and .glb files; use Open for .ezee projects".into(),
        )),
    }
}

impl crate::EzeeApp {
    pub(crate) fn smoke_obj_import_options(
        &mut self,
    ) -> std::result::Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.cancel_operation();
        self.scene = Scene::default();
        self.sync_draft();
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("centimeters-y-up.obj");
        let source = concat!(
            "o Centimeter Y-up panel\n",
            "v -100 0 0\nv 100 0 0\nv 100 200 0\nv -100 200 0\n",
            "vt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nvn 0 0 1\n",
            "f 1/1/1 2/2/1 3/3/1 4/4/1\n",
        );
        std::fs::write(&path, source)?;
        let (legacy, legacy_report) = Scene::from_obj(&path)?;
        let (explicit_default, default_report) =
            Scene::from_obj_with_options(&path, &ObjImportOptions::default())?;
        if legacy.objects() != explicit_default.objects()
            || legacy_report.warnings != default_report.warnings
            || default_report.conversion.applied
        {
            return Err("Default OBJ import changed its existing geometry or warnings".into());
        }
        self.import_panel.obj_options = ObjImportOptions {
            meters_per_unit: 0.01,
            up_axis: ObjUpAxis::Y,
        };
        let before = self.scene.digest()?;
        if !self.import_model(path.clone()) {
            return Err(self.status.clone().into());
        }
        let conversion = self
            .import_panel
            .conversion
            .clone()
            .ok_or("Missing OBJ conversion report")?;
        let mesh = &self.scene.object(ezee_core::ObjectId(1))?.mesh;
        if mesh
            .vertices
            .iter()
            .map(|vertex| vertex.position)
            .collect::<Vec<_>>()
            != vec![[-1., 0., 0.], [1., 0., 0.], [1., 0., 2.], [-1., 0., 2.]]
            || mesh
                .corner_normals
                .values()
                .flatten()
                .any(|normal| *normal != [0., -1., 0.])
            || conversion.bounds_before.min != [-100., 0., 0.]
            || conversion.bounds_before.max != [100., 200., 0.]
            || conversion.bounds_after.min != [-1., 0., 0.]
            || conversion.bounds_after.max != [1., 0., 2.]
        {
            return Err(
                "OBJ units/up-axis conversion differs from expected native geometry".into(),
            );
        }
        let after = self.scene.digest()?;
        self.action(crate::Action::Undo);
        if self.scene.digest()? != before {
            return Err("OBJ conversion was not one undo step".into());
        }
        self.action(crate::Action::Redo);
        if self.scene.digest()? != after {
            return Err("OBJ conversion Redo differs".into());
        }
        let summary = self.scene.summary()?;
        let journal = serde_json::to_value(self.scene.command_log_file()?)?;
        self.import_panel.obj_options.meters_per_unit = 0.;
        if self.import_model(directory.path().join("never-read.obj"))
            || self.scene.summary()? != summary
            || serde_json::to_value(self.scene.command_log_file()?)? != journal
            || self.import_panel.conversion.is_some()
        {
            return Err(
                "Invalid OBJ options changed document/history or retained stale conversion".into(),
            );
        }
        self.import_panel.obj_options.meters_per_unit = 0.01;
        if self.save_to(directory.path().join("missing/converted.ezee"))
            || self.scene.summary()? != summary
        {
            return Err("Failed OBJ result Save changed the source document".into());
        }
        let saved = directory.path().join("converted.ezee");
        if !self.save_to(saved.clone()) || Scene::open(saved)?.digest()? != after {
            return Err("Converted OBJ did not survive native Save/reopen".into());
        }
        let log = self.scene.command_log_file()?;
        std::fs::remove_file(&path)?;
        if log.replay()?.digest()? != after {
            return Err("Converted OBJ journal needs its original source".into());
        }
        if let Some(capture) = &self.options.smoke {
            let source_path = capture.with_extension("source.obj");
            std::fs::write(&source_path, source)?;
            self.import_panel.path = source_path.to_string_lossy().into_owned();
            std::fs::write(
                capture.with_extension("obj-import-options.json"),
                serde_json::to_vec_pretty(&serde_json::json!({
                    "workflow": "obj_import_options",
                    "conversion": conversion,
                    "default_parity": true,
                    "invalid_options_rollback": true,
                    "one_step_undo_redo": true,
                    "save_reopen": true,
                    "replay_without_source": true,
                    "digest": after,
                }))?,
            )?;
        }
        self.import_panel.open = true;
        self.import_panel.conversion = Some(conversion);
        self.import_panel.warnings = vec![
            "Source units were explicitly centimeters with Y up; no units or axis were inferred"
                .into(),
        ];
        self.import_panel.feedback = "Imported 1 object with explicit centimeters/Y-up conversion; default parity, rollback, history, Save/reopen and source-free replay verified".into();
        self.document_path = None;
        self.path = "untitled.ezee".into();
        self.status = self.import_panel.feedback.clone();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_panel_publishes_named_path_and_action_controls() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut panel = ImportPanel {
            open: true,
            path: "assets/model.obj".into(),
            ..Default::default()
        };
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                ..Default::default()
            },
            |ctx| {
                panel.show(ctx, true);
            },
        );
        let tree = output
            .platform_output
            .accesskit_update
            .expect("import controls publish an AccessKit tree");
        let labels: Vec<String> = tree
            .nodes
            .iter()
            .filter_map(|(_, node)| node.label().map(ToOwned::to_owned))
            .collect();
        for expected in [
            "Model path",
            "OBJ meters per source unit",
            "OBJ source up axis X",
            "OBJ source up axis Y",
            "OBJ source up axis Z",
            "Import model into scene",
            "Cancel model import",
        ] {
            assert!(
                labels.iter().any(|label| label == expected),
                "missing import label {expected:?}; labels={labels:?}"
            );
        }
        let path = tree
            .nodes
            .iter()
            .find(|(_, node)| {
                node.label() == Some("Model path")
                    && node.role() == egui::accesskit::Role::TextInput
            })
            .map(|(_, node)| node)
            .expect("model path node");
        assert_eq!(path.role(), egui::accesskit::Role::TextInput);
        assert_eq!(path.value(), Some("assets/model.obj"));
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
        panel: &mut ImportPanel,
        ready: bool,
        events: Vec<egui::Event>,
        focus_background: bool,
    ) -> (egui::FullOutput, Option<PathBuf>) {
        let mut requested = None;
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(960.0, 720.0),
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
                requested = panel.show(ctx, ready);
            },
        );
        (output, requested)
    }

    fn focused_label(output: &egui::FullOutput) -> Option<&str> {
        let tree = output.platform_output.accesskit_update.as_ref()?;
        tree.nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .and_then(|(_, node)| node.label())
    }

    #[test]
    fn import_keyboard_navigation_can_request_import_and_cancel_a_blocked_dialog() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut panel = ImportPanel {
            open: true,
            path: "  assets/model.obj  ".into(),
            ..Default::default()
        };
        let _ = frame(&ctx, &mut panel, true, Vec::new(), false);
        let (output, _) = frame(&ctx, &mut panel, true, Vec::new(), false);
        assert_eq!(focused_label(&output), Some("Model path"));
        let mut reached_import = false;
        for _ in 0..8 {
            let _ = frame(&ctx, &mut panel, true, vec![key(egui::Key::Tab)], false);
            let (output, _) = frame(&ctx, &mut panel, true, Vec::new(), false);
            if focused_label(&output) == Some("Import model into scene") {
                reached_import = true;
                break;
            }
        }
        assert!(
            reached_import,
            "Tab reaches Import after explicit OBJ options"
        );
        let (_, requested) = frame(&ctx, &mut panel, true, vec![key(egui::Key::Enter)], false);
        assert_eq!(requested, Some(PathBuf::from("assets/model.obj")));
        assert!(
            panel.open,
            "Feedback remains visible after an import request"
        );

        panel.open = false;
        let _ = frame(&ctx, &mut panel, false, Vec::new(), false);
        panel.open = true;
        let _ = frame(&ctx, &mut panel, false, Vec::new(), false);
        let _ = frame(&ctx, &mut panel, false, Vec::new(), false);
        let _ = frame(&ctx, &mut panel, false, vec![key(egui::Key::Tab)], false);
        let (output, requested) = frame(&ctx, &mut panel, false, Vec::new(), false);
        assert!(requested.is_none());
        assert_eq!(focused_label(&output), Some("Cancel model import"));
        let (_, requested) = frame(&ctx, &mut panel, false, vec![key(egui::Key::Enter)], false);
        assert!(requested.is_none());
        assert!(!panel.open);
        let (output, _) = frame(&ctx, &mut panel, false, Vec::new(), false);
        let tree = output.platform_output.accesskit_update.unwrap();
        assert!(tree.nodes.iter().any(|(id, _)| *id == tree.focus));
    }

    #[test]
    fn disabled_obj_options_do_not_trap_keyboard_focus() {
        for (path, ready, next_control) in [
            ("blocked.obj", false, "Cancel model import"),
            ("", false, "Cancel model import"),
            ("", true, "Cancel model import"),
            ("standard.gltf", false, "Cancel model import"),
            ("standard.gltf", true, "Import model into scene"),
            ("standard.GLB", false, "Cancel model import"),
            ("standard.GLB", true, "Import model into scene"),
        ] {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let mut panel = ImportPanel {
                open: true,
                path: path.into(),
                obj_options: ObjImportOptions {
                    meters_per_unit: 0.0254,
                    up_axis: ObjUpAxis::Y,
                },
                ..Default::default()
            };
            let options = panel.obj_options;
            let _ = frame(&ctx, &mut panel, ready, Vec::new(), false);
            let (output, _) = frame(&ctx, &mut panel, ready, Vec::new(), false);
            assert_eq!(focused_label(&output), Some("Model path"));
            let tree = output.platform_output.accesskit_update.unwrap();
            let number = tree
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some("OBJ meters per source unit"))
                .map(|(_, node)| node)
                .expect("disabled source unit remains named and discoverable");
            assert!(number.is_disabled());
            assert_eq!(
                number.numeric_value(),
                Some(f64::from(options.meters_per_unit))
            );
            assert!(!number.supports_action(egui::accesskit::Action::Focus));

            let _ = frame(&ctx, &mut panel, ready, vec![key(egui::Key::Tab)], false);
            let (output, requested) = frame(&ctx, &mut panel, ready, Vec::new(), false);
            assert!(requested.is_none());
            assert_eq!(
                focused_label(&output),
                Some(next_control),
                "Tab must skip disabled OBJ options for path {path:?}, ready={ready}"
            );
            assert_eq!(panel.obj_options, options);
        }
    }

    #[test]
    fn import_escape_only_closes_the_dialog_that_owns_keyboard_focus() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut panel = ImportPanel {
            open: true,
            path: "assets/model.obj".into(),
            ..Default::default()
        };
        let _ = frame(&ctx, &mut panel, true, Vec::new(), false);
        let _ = frame(&ctx, &mut panel, true, Vec::new(), true);
        let (_, requested) = frame(&ctx, &mut panel, true, vec![key(egui::Key::Escape)], false);
        assert!(requested.is_none());
        assert!(
            panel.open,
            "Escape in another control must leave Import open"
        );
        panel.open = false;
        let _ = frame(&ctx, &mut panel, true, Vec::new(), false);
        panel.open = true;
        let _ = frame(&ctx, &mut panel, true, Vec::new(), false);
        let (_, requested) = frame(&ctx, &mut panel, true, vec![key(egui::Key::Escape)], false);
        assert!(requested.is_none());
        assert!(!panel.open);
        let (output, _) = frame(&ctx, &mut panel, true, Vec::new(), false);
        let tree = output.platform_output.accesskit_update.unwrap();
        assert!(tree.nodes.iter().any(|(id, _)| *id == tree.focus));
    }

    #[test]
    fn import_feedback_nodes_stay_stable_and_do_not_move_focus() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut panel = ImportPanel {
            open: true,
            path: "assets/model.obj".into(),
            ..Default::default()
        };
        let _ = frame(&ctx, &mut panel, true, Vec::new(), false);
        let mut feedback_id = None;
        let mut blocked_id = None;
        for (ready, message) in [
            (true, "Choose a model to import."),
            (false, "Import failed; scene preserved: file does not exist"),
            (true, "Imported 1 object(s); 1 warning(s)"),
            (true, "Imported 1 object(s); 1 warning(s)"),
            (true, ""),
        ] {
            panel.feedback = message.into();
            let focus = ctx.memory(|memory| memory.focused());
            let (output, requested) = frame(&ctx, &mut panel, ready, Vec::new(), false);
            assert!(requested.is_none());
            assert_eq!(ctx.memory(|memory| memory.focused()), focus);
            let tree = output.platform_output.accesskit_update.unwrap();
            // Each live region has a persistent ID even when other messages are
            // inserted, wrapped, cleared, or change between error and success.
            let feedback = tree
                .nodes
                .iter()
                .find(|(id, node)| {
                    feedback_id.map_or_else(
                        || {
                            node.label() == Some(message)
                                && node.role() == egui::accesskit::Role::Status
                        },
                        |feedback_id| *id == feedback_id,
                    )
                })
                .unwrap();
            assert_eq!(*feedback_id.get_or_insert(feedback.0), feedback.0);
            assert_eq!(feedback.1.label(), Some(message));
            assert_eq!(
                feedback.1.role(),
                if message.starts_with("Import failed") {
                    egui::accesskit::Role::Alert
                } else {
                    egui::accesskit::Role::Status
                }
            );
            assert!(feedback.1.is_live_atomic());
            assert!(!feedback.1.supports_action(egui::accesskit::Action::Focus));
            let blocked = tree.nodes.iter().find(|(_, node)| {
                node.role() == egui::accesskit::Role::Alert
                    && node.label() == Some(if ready { "" } else { "Apply or reset pending edits and resolve document dialogs before importing." })
            }).unwrap();
            assert_eq!(*blocked_id.get_or_insert(blocked.0), blocked.0);
            assert_eq!(blocked.1.live(), Some(egui::accesskit::Live::Assertive));
        }
    }

    #[test]
    fn native_import_appends_undoes_and_preserves_scene_on_failure() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("panel.obj");
        std::fs::write(&path, "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
        let mut scene = Scene::default();
        scene
            .execute(ezee_core::Command::CreateCube {
                name: "Keep".into(),
                size: 2.0,
            })
            .unwrap();
        let before = scene.digest().unwrap();
        assert_eq!(import_model(&mut scene, &path).unwrap().0, 1);
        assert_eq!(scene.objects().len(), 2);
        scene.undo().unwrap();
        assert_eq!(scene.digest().unwrap(), before);
        std::fs::write(&path, "v 0 0 0\nf 0 1 2\n").unwrap();
        let state = scene.summary().unwrap();
        assert!(import_model(&mut scene, &path).is_err());
        assert_eq!(scene.summary().unwrap(), state);
        assert!(import_model(&mut scene, Path::new("file.unsupported")).is_err());
    }

    #[test]
    fn obj_options_publish_named_keyboard_controls_and_block_invalid_import() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut panel = ImportPanel {
            open: true,
            path: "model.obj".into(),
            ..Default::default()
        };
        let _ = frame(&ctx, &mut panel, true, Vec::new(), false);
        let mut reached_axis = false;
        for _ in 0..8 {
            let _ = frame(&ctx, &mut panel, true, vec![key(egui::Key::Tab)], false);
            let (output, _) = frame(&ctx, &mut panel, true, Vec::new(), false);
            if focused_label(&output) == Some("OBJ source up axis Y") {
                reached_axis = true;
                let _ = frame(&ctx, &mut panel, true, vec![key(egui::Key::Enter)], false);
                break;
            }
        }
        assert!(reached_axis);
        assert_eq!(panel.obj_options.up_axis, ObjUpAxis::Y);
        panel.obj_options.meters_per_unit = 0.;
        let (output, requested) = frame(&ctx, &mut panel, true, Vec::new(), false);
        assert!(requested.is_none());
        let tree = output.platform_output.accesskit_update.unwrap();
        assert!(
            tree.nodes
                .iter()
                .any(|(_, node)| node.label() == Some("Import model into scene")
                    && node.is_disabled())
        );
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.role() == egui::accesskit::Role::Alert
                && node
                    .label()
                    .is_some_and(|label| label.contains("meters_per_unit must be finite"))
        }));
        panel.path = "standard.gltf".into();
        let (output, _) = frame(&ctx, &mut panel, true, Vec::new(), false);
        let tree = output.platform_output.accesskit_update.unwrap();
        assert!(tree.nodes.iter().any(|(_, node)| node.label()
            == Some("OBJ meters per source unit")
            && node.is_disabled()));
        assert!(tree.nodes.iter().any(
            |(_, node)| node.label() == Some("Import model into scene") && !node.is_disabled()
        ));
        assert_eq!(
            panel.obj_options.meters_per_unit, 0.,
            "glTF does not silently reset OBJ settings"
        );
    }

    #[test]
    fn obj_native_wrapper_reports_conversion_and_gltf_ignores_obj_options() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("units.obj");
        std::fs::write(
            &path,
            "v 0 0 0\nv 100 0 0\nv 0 200 0\nvn 0 0 1\nf 1//1 2//1 3//1\n",
        )
        .unwrap();
        let mut scene = Scene::default();
        let summary = import_model_with_options(
            &mut scene,
            &path,
            &ObjImportOptions {
                meters_per_unit: 0.01,
                up_axis: ObjUpAxis::Y,
            },
        )
        .unwrap();
        let conversion = summary.conversion.unwrap();
        assert_eq!(conversion.bounds_after.max, [1., 0., 2.]);
        assert!(conversion_summary(&conversion).contains("right-handed Z-up meters"));
        let gltf = directory.path().join("standard.gltf");
        scene.export_gltf(&gltf).unwrap();
        let mut legacy = Scene::default();
        let mut explicit = legacy.clone();
        import_model(&mut legacy, &gltf).unwrap();
        let summary = import_model_with_options(
            &mut explicit,
            &gltf,
            &ObjImportOptions {
                meters_per_unit: 0.,
                up_axis: ObjUpAxis::X,
            },
        )
        .unwrap();
        assert!(summary.conversion.is_none());
        assert_eq!(legacy.objects(), explicit.objects());
        assert_eq!(legacy.summary().unwrap(), explicit.summary().unwrap());
    }
}
