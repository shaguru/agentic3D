//! Native model export. Workers prepare disposable output; only the UI thread
//! publishes it after source/readiness/destination checks.
use crate::{egui, focus_outline, named_button, named_text};
use ezee_core::{GltfExportReport, Scene};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread::{self, JoinHandle},
    time::{Duration, SystemTime},
};
use tempfile::TempPath;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ExportFormat {
    Gltf,
    #[default]
    Glb,
}

impl ExportFormat {
    fn suffix(self) -> &'static str {
        match self {
            Self::Gltf => "gltf",
            Self::Glb => "glb",
        }
    }

    fn from_path(path: &Path) -> Option<Self> {
        let extension = path.extension()?;
        if extension.eq_ignore_ascii_case("gltf") {
            Some(Self::Gltf)
        } else if extension.eq_ignore_ascii_case("glb") {
            Some(Self::Glb)
        } else {
            None
        }
    }
}

#[derive(Clone, PartialEq)]
struct SourceStamp {
    project_id: uuid::Uuid,
    revision: u64,
    frame: u32,
    render_settings: ezee_core::RenderSettings,
    animation_settings: ezee_core::AnimationSettings,
    project_path: Option<PathBuf>,
}

impl SourceStamp {
    fn capture(scene: &Scene) -> Self {
        Self {
            project_id: scene.project_id,
            revision: scene.revision,
            frame: scene.current_frame.to_bits(),
            render_settings: scene.render_settings.clone(),
            animation_settings: scene.animation_settings.clone(),
            project_path: scene.project_path().map(Path::to_path_buf),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FileStamp {
    size: u64,
    modified: Option<SystemTime>,
    created: Option<SystemTime>,
    readonly: bool,
}

fn destination_stamp(path: &Path) -> Result<Option<FileStamp>, String> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("Cannot inspect export destination: {error}")),
    };
    let mut linked = metadata.file_type().is_symlink();
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        linked |= metadata.file_attributes() & 0x400 != 0; // FILE_ATTRIBUTE_REPARSE_POINT
    }
    if linked || !metadata.is_file() {
        return Err("Export destination must be a regular file; directories, links and reparse points cannot be replaced".into());
    }
    Ok(Some(FileStamp {
        size: metadata.len(),
        modified: metadata.modified().ok(),
        created: metadata.created().ok(),
        readonly: metadata.permissions().readonly(),
    }))
}

fn same_path(first: &Path, second: &Path) -> bool {
    #[cfg(windows)]
    {
        first
            .to_string_lossy()
            .eq_ignore_ascii_case(&second.to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        first == second
    }
}

/// Friendly text only. Filesystem identity/publication keeps canonical paths.
fn display_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{unc}");
    }
    if let Some(dos) = text.strip_prefix(r"\\?\") {
        let bytes = dos.as_bytes();
        if bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && bytes[2] == b'\\'
        {
            return dos.to_owned();
        }
    }
    text.into_owned()
}

fn resolve_destination(text: &str, format: ExportFormat, scene: &Scene) -> Result<PathBuf, String> {
    let text = text.trim();
    if text.is_empty() || text.chars().any(char::is_control) {
        return Err("Enter an export file path without control characters".into());
    }
    if text.ends_with(['/', '\\']) {
        return Err("Enter an export file name after the folder path".into());
    }
    let mut path = PathBuf::from(text);
    match path.extension() {
        None => {
            path.set_extension(format.suffix());
        }
        Some(_) if ExportFormat::from_path(&path).is_some() => {}
        _ => {
            return Err("Model export supports .gltf and .glb; choose a supported extension".into())
        }
    }
    let name = path
        .file_name()
        .ok_or("Enter a model file name")?
        .to_owned();
    #[cfg(windows)]
    {
        let name = name.to_string_lossy();
        if name.contains(['<', '>', ':', '"', '|', '?', '*']) || name.ends_with(['.', ' ']) {
            return Err(
                "Export file name contains an unsupported Windows character or trailing dot/space"
                    .into(),
            );
        }
        let base = name.split('.').next().unwrap_or("").to_ascii_uppercase();
        if matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || ((base.starts_with("COM") || base.starts_with("LPT"))
                && base.len() == 4
                && matches!(base.as_bytes()[3], b'1'..=b'9'))
        {
            return Err("Choose a file name that is not a reserved Windows device".into());
        }
    }
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let parent = fs::canonicalize(parent)
        .map_err(|error| format!("Choose an existing export folder: {error}"))?;
    let absolute = parent.join(name);
    destination_stamp(&absolute)?;
    if let Some(project) = scene.project_path() {
        let project = fs::canonicalize(project).unwrap_or_else(|_| project.to_path_buf());
        if same_path(&absolute, &project) {
            return Err("Choose an export path different from the native source project".into());
        }
    }
    Ok(absolute)
}

#[derive(Clone)]
struct OverwriteReview {
    path: PathBuf,
    destination: FileStamp,
    source: SourceStamp,
}

struct PreparedExport {
    temporary: TempPath,
    report: GltfExportReport,
    digest: String,
}

struct PendingExport {
    source: SourceStamp,
    destination: PathBuf,
    previous: Option<FileStamp>,
    receiver: Receiver<Result<PreparedExport, String>>,
    worker: JoinHandle<()>,
    finished: Option<Result<PreparedExport, String>>,
    cancelled: Option<String>,
}

#[derive(Default)]
pub(crate) struct ExportPanel {
    pub open: bool,
    pub path: String,
    pub format: ExportFormat,
    pub feedback: String,
    pub warnings: Vec<String>,
    last_snapshot_digest: Option<String>,
    review: Option<OverwriteReview>,
    pending: Option<PendingExport>,
    was_open: bool,
    focused_control: Option<egui::Id>,
}

impl ExportPanel {
    pub(crate) fn open_for_project(&mut self, project: Option<&Path>) {
        if self.path.is_empty() {
            self.path = display_path(
                &project
                    .map(|path| path.with_extension(self.format.suffix()))
                    .unwrap_or_else(|| PathBuf::from(format!("exported.{}", self.format.suffix()))),
            );
        }
        self.open = true;
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.pending.is_some()
    }

    /// Prevent publication immediately. Core conversion is not interruptible;
    /// retain the single worker slot until it exits, without joining a live job.
    pub(crate) fn cancel(&mut self, reason: &str) -> bool {
        self.review = None;
        let Some(pending) = self.pending.as_mut() else {
            return false;
        };
        if pending.cancelled.is_some() {
            return false;
        }
        pending.cancelled = Some(reason.to_owned());
        self.feedback = format!("Cancelling model export; destination will be preserved: {reason}");
        true
    }

    pub(crate) fn owns_keyboard_focus(&self, ctx: &egui::Context) -> bool {
        if !self.open {
            return false;
        }
        ctx.memory(|memory| memory.focused())
            .or_else(|| {
                self.focused_control
                    .filter(|id| ctx.memory(|memory| memory.had_focus_last_frame(*id)))
            })
            .and_then(|id| ctx.read_response(id))
            .is_some_and(|response| {
                response.layer_id
                    == egui::LayerId::new(egui::Order::Middle, egui::Id::new("export_model"))
            })
    }

    fn review_is_current(&self, scene: &Scene, path: &Path) -> bool {
        self.review.as_ref().is_some_and(|review| {
            review.path == path
                && review.source == SourceStamp::capture(scene)
                && destination_stamp(path).ok().flatten().as_ref() == Some(&review.destination)
        })
    }

    /// Used by the production dialog and explicit smoke harnesses. Existing
    /// output first enters review; only a second explicit Replace may launch.
    pub(crate) fn request_export(
        &mut self,
        ctx: &egui::Context,
        scene: &Scene,
        ready: bool,
        replace_reviewed: bool,
    ) -> Result<(), String> {
        if !ready {
            return Err(
                "Apply or reset pending edits and resolve document dialogs before exporting".into(),
            );
        }
        if self.is_busy() {
            return Err("Wait for the current export worker to finish".into());
        }
        let path = resolve_destination(&self.path, self.format, scene)?;
        let previous = destination_stamp(&path)?;
        if let Some(stamp) = previous.as_ref() {
            if !replace_reviewed || !self.review_is_current(scene, &path) {
                self.review = Some(OverwriteReview {
                    path: path.clone(),
                    destination: stamp.clone(),
                    source: SourceStamp::capture(scene),
                });
                self.feedback = format!("A file already exists at {} ({} bytes). Review the path, then choose Replace existing file.", display_path(&path), stamp.size);
                self.warnings.clear();
                return Ok(());
            }
        } else if replace_reviewed {
            return Err(
                "The reviewed destination changed. Review the path and export again".into(),
            );
        }
        let snapshot = scene.clone();
        let source = SourceStamp::capture(scene);
        let worker_path = path.clone();
        let repaint = ctx.clone();
        let (sender, receiver) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("ezee-model-export".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    prepare_export(snapshot, &worker_path)
                }))
                .unwrap_or_else(|_| Err("Model export worker panicked".into()));
                // A dropped receiver destroys staged output. This thread never
                // publishes to the human-selected destination, even on app exit.
                let _ = sender.send(result);
                repaint.request_repaint();
            })
            .map_err(|error| format!("Could not start model export worker: {error}"))?;
        self.pending = Some(PendingExport {
            source,
            destination: path.clone(),
            previous,
            receiver,
            worker,
            finished: None,
            cancelled: None,
        });
        self.review = None;
        self.warnings.clear();
        self.last_snapshot_digest = None;
        self.feedback = format!(
            "Preparing {} at frame {}…",
            display_path(&path),
            scene.current_frame
        );
        ctx.request_repaint();
        Ok(())
    }

    fn poll(&mut self, scene: &Scene, ready: bool) -> Option<String> {
        let pending = self.pending.as_mut()?;
        if !ready {
            pending.cancelled.get_or_insert_with(|| {
                "Pending edits or a document dialog made the source unavailable".into()
            });
        } else if pending.source != SourceStamp::capture(scene) {
            pending.cancelled.get_or_insert_with(|| {
                "The source project, revision, frame or settings changed".into()
            });
        }
        if pending.finished.is_none() {
            pending.finished = match pending.receiver.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => {
                    Some(Err("Model export worker disconnected".into()))
                }
            };
        }
        if pending.finished.is_none() || !pending.worker.is_finished() {
            return None;
        }
        let mut pending = self.pending.take().expect("finished export worker");
        let _ = pending.worker.join();
        let result = pending.finished.take().expect("export worker result");
        self.warnings.clear();
        if let Some(reason) = pending.cancelled {
            self.feedback = format!("Export cancelled; destination preserved: {reason}");
        } else {
            self.feedback = match result.and_then(|mut prepared| {
                if destination_stamp(&pending.destination)? != pending.previous {
                    return Err(
                        "The destination changed while exporting; review it and export again"
                            .into(),
                    );
                }
                let publication = if pending.previous.is_some() {
                    prepared.temporary.persist(&pending.destination)
                } else {
                    prepared.temporary.persist_noclobber(&pending.destination)
                };
                publication
                    .map_err(|error| format!("Could not publish model export: {}", error.error))?;
                prepared.report.path = display_path(&pending.destination);
                Ok((prepared.report, prepared.digest))
            }) {
                Ok((report, digest)) => {
                    self.warnings = report.warnings;
                    self.last_snapshot_digest = Some(digest);
                    format!("Exported {}: {} object(s), {} mesh(es), {} material(s), {} animation(s), {} camera(s), {} light(s); {} warning(s). Frame {}.",
                        report.path, report.object_count, report.mesh_count, report.material_count,
                        report.animation_count, report.camera_count, report.light_count, self.warnings.len(),
                        f32::from_bits(pending.source.frame))
                }
                Err(error) => format!("Export failed; destination preserved: {error}"),
            };
        }
        Some(self.feedback.clone())
    }

    /// Call every UI update, including when closed, so cancelled workers drain.
    /// User cancel/close input is handled before any completed file publishes.
    pub(crate) fn show(
        &mut self,
        ctx: &egui::Context,
        scene: &Scene,
        ready: bool,
    ) -> Option<String> {
        let before = self.feedback.clone();
        if !self.open {
            if self.was_open {
                self.cancel("Export panel closed");
            }
            self.was_open = false;
            self.focused_control = None;
        } else {
            let opening = !self.was_open;
            self.was_open = true;
            let window_id = egui::Id::new("export_model");
            let layer = egui::LayerId::new(egui::Order::Middle, window_id);
            let mut close = self.owns_keyboard_focus(ctx)
                && !ctx.memory(|memory| memory.any_popup_open())
                && ctx
                    .input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
            let mut open = self.open;
            let mut submit = false;
            let mut replace = false;
            egui::Window::new("Export model").id(window_id).open(&mut open)
                .default_width(560.0).resizable(true).show(ctx, |ui| {
                ui.label("Export the committed scene as glTF or binary GLB.");
                ui.small("Visible render geometry and supported animation are exported. Save .ezee to preserve the editable project.");
                ui.add_enabled_ui(!self.is_busy(), |ui| {
                    let label = ui.label("Export path");
                    let previous = self.path.clone();
                    let response = ui.add(egui::TextEdit::singleline(&mut self.path).desired_width(f32::INFINITY)).labelled_by(label.id);
                    let response = named_text(response, "Model export path", &previous, &self.path);
                    if opening { response.request_focus(); }
                    if previous != self.path {
                        self.review = None;
                        if let Some(format) = ExportFormat::from_path(Path::new(self.path.trim())) { self.format = format; }
                    }
                    ui.horizontal(|ui| {
                        ui.label("Format");
                        for (format, label, name) in [
                            (ExportFormat::Gltf, "glTF (.gltf)", "Model export format glTF"),
                            (ExportFormat::Glb, "Binary GLB (.glb)", "Model export format GLB"),
                        ] {
                            let response = ui.selectable_value(&mut self.format, format, label);
                            response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, response.enabled(), self.format == format, name));
                            let changed = response.changed();
                            focus_outline(response);
                            if changed {
                                self.review = None;
                                let path = Path::new(self.path.trim());
                                if ExportFormat::from_path(path).is_some() {
                                    self.path = display_path(&path.with_extension(format.suffix()));
                                }
                            }
                        }
                    });
                });
                let resolved = resolve_destination(&self.path, self.format, scene);
                let current_review = resolved.as_ref().is_ok_and(|path| self.review_is_current(scene, path));
                if self.review.is_some() && !current_review { self.review = None; }
                live_message(ui, "export_path_feedback", &match &resolved {
                    Ok(path) => format!("Destination: {}", display_path(path)),
                    Err(error) => error.clone(),
                }, resolved.is_err());
                live_message(ui, "export_readiness", if ready { "" } else {
                    "Apply or reset pending edits and resolve document dialogs before exporting."
                }, true);
                if self.is_busy() {
                    let cancelling = self.pending.as_ref().is_some_and(|pending| pending.cancelled.is_some());
                    ui.label(if cancelling { "Cancelling model export; waiting for conversion to finish." }
                        else { "Preparing model on a worker. Scene edits discard this export." });
                    ui.small("Cancel prevents publication; conversion finishes before another export can start.");
                    if named_button(ui.add_enabled(!cancelling, egui::Button::new("Cancel export")), "Cancel model export").clicked() { self.cancel("Cancelled by the user"); }
                } else {
                    if current_review {
                        live_message(ui, "export_replace_warning", "An existing file will be replaced only after successful export. Confirm the destination above.", true);
                    }
                    let name = if current_review { "Replace existing model export" } else { "Export model to file" };
                    submit = named_button(ui.add_enabled(ready && resolved.is_ok(), egui::Button::new(
                        if current_review { "Replace existing file" } else { "Export model" })), name).clicked();
                    replace = current_review;
                }
                live_message(ui, "export_feedback", &self.feedback, self.feedback.starts_with("Export failed"));
                live_message(ui, "export_warning_count", &if self.warnings.is_empty() { String::new() } else {
                    format!("{} export warning(s). Review the list below.", self.warnings.len())
                }, false);
                egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                    for warning in &self.warnings { ui.label(warning); }
                });
                ui.separator();
                close |= named_button(ui.button("Close"), "Close model export").clicked();
                ui.small("Tab / Shift+Tab move focus. Enter or Space activates a focused button. Escape closes and cancels publication.");
            });
            self.open = open && !close;
            self.focused_control = ctx.memory(|memory| memory.focused()).filter(|id| {
                ctx.read_response(*id)
                    .is_some_and(|response| response.layer_id == layer)
            });
            if !self.open {
                self.cancel("Export panel closed");
                self.was_open = false;
                self.focused_control = None;
            } else if submit {
                if let Err(error) = self.request_export(ctx, scene, ready, replace) {
                    self.feedback = format!("Export failed; destination preserved: {error}");
                    self.warnings.clear();
                }
            }
        }
        let completed = self.poll(scene, ready);
        if self.is_busy() {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        completed.or_else(|| (self.feedback != before).then(|| self.feedback.clone()))
    }

    /// Blocking only in the explicit native smoke harness. Uses the same
    /// request/worker/publication path as the human dialog.
    pub(crate) fn smoke_export(
        &mut self,
        ctx: &egui::Context,
        scene: &Scene,
        output_base: &Path,
    ) -> Result<serde_json::Value, String> {
        if self.is_busy() {
            return Err("Finish the current export before smoke setup".into());
        }
        let before = serde_json::to_value(scene).map_err(|error| error.to_string())?;
        let journal = serde_json::to_value(
            scene
                .command_log_file()
                .map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;
        let mut files = Vec::new();
        self.open = true;
        for format in [ExportFormat::Gltf, ExportFormat::Glb] {
            let path = output_base.with_extension(format.suffix());
            self.path = display_path(&path);
            self.format = format;
            self.request_export(ctx, scene, true, false)?;
            let overwrite_review = self.review.is_some();
            if overwrite_review {
                self.request_export(ctx, scene, true, true)?;
            }
            self.wait_for_smoke(scene)?;
            if !self.feedback.starts_with("Exported ") {
                return Err(self.feedback.clone());
            }
            let path = resolve_destination(&self.path, self.format, scene)?;
            let bytes = fs::read(&path).map_err(|error| error.to_string())?;
            // Always exercise review and replacement, including a fresh smoke
            // run whose destinations did not exist before the first export.
            self.request_export(ctx, scene, true, false)?;
            if self.is_busy() || self.review.is_none() {
                return Err("Existing model output did not enter explicit overwrite review".into());
            }
            if fs::read(&path).map_err(|error| error.to_string())? != bytes {
                return Err("Overwrite review changed the existing model output".into());
            }
            self.request_export(ctx, scene, true, true)?;
            self.wait_for_smoke(scene)?;
            if !self.feedback.starts_with("Exported ") {
                return Err(self.feedback.clone());
            }
            if fs::read(&path).map_err(|error| error.to_string())? != bytes {
                return Err(
                    "Unchanged native export did not produce deterministic replacement bytes"
                        .into(),
                );
            }
            if format == ExportFormat::Glb {
                if bytes.len() < 20
                    || &bytes[..4] != b"glTF"
                    || u32::from_le_bytes(bytes[4..8].try_into().unwrap()) != 2
                    || u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize != bytes.len()
                {
                    return Err("Native GLB export has invalid independent framing".into());
                }
            } else {
                let root: serde_json::Value =
                    serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
                if root
                    .pointer("/asset/version")
                    .and_then(serde_json::Value::as_str)
                    != Some("2.0")
                {
                    return Err("Native JSON export has invalid asset version".into());
                }
            }
            files.push(serde_json::json!({"path": path, "bytes": bytes.len(),
                "format": format.suffix(), "initial_destination_existed": overwrite_review,
                "overwrite_review": true, "review_preserved_destination": true,
                "explicit_replacement": true, "replacement_bytes_match": true,
                "snapshot_digest": self.last_snapshot_digest,
                "display_path": display_path(&path),
                "feedback": self.feedback, "warnings": self.warnings}));
        }
        if serde_json::to_value(scene).map_err(|error| error.to_string())? != before
            || serde_json::to_value(
                scene
                    .command_log_file()
                    .map_err(|error| error.to_string())?,
            )
            .map_err(|error| error.to_string())?
                != journal
        {
            return Err("Native export changed the source scene or journal".into());
        }
        Ok(
            serde_json::json!({"workflow": "native_model_export", "files": files,
            "project_id": scene.project_id, "revision": scene.revision, "frame": scene.current_frame,
            "scene_and_history_unchanged": true, "worker_publication": true,
            "explicit_replacement_both_formats": true}),
        )
    }

    fn wait_for_smoke(&mut self, scene: &Scene) -> Result<(), String> {
        let started = std::time::Instant::now();
        while self.is_busy() {
            self.poll(scene, true);
            if started.elapsed() > Duration::from_secs(60) {
                self.cancel("Smoke export timed out");
                return Err("Native model export smoke timed out".into());
            }
            thread::sleep(Duration::from_millis(2));
        }
        Ok(())
    }
}

fn prepare_export(scene: Scene, destination: &Path) -> Result<PreparedExport, String> {
    let digest = scene.digest().map_err(|error| error.to_string())?;
    let suffix = format!(
        ".{}",
        ExportFormat::from_path(destination)
            .ok_or("Unsupported export format")?
            .suffix()
    );
    let temporary = tempfile::Builder::new()
        .prefix(".ezee-model-export-")
        .suffix(&suffix)
        .tempfile_in(
            destination
                .parent()
                .ok_or("Export requires a destination folder")?,
        )
        .map_err(|error| error.to_string())?
        .into_temp_path();
    // Core export already flushes/syncs and atomically replaces its output.
    // Here that output is disposable; final publication belongs to poll().
    let report = scene
        .export_gltf(&temporary)
        .map_err(|error| error.to_string())?;
    Ok(PreparedExport {
        temporary,
        report,
        digest,
    })
}

fn live_message(ui: &mut egui::Ui, id: &str, message: &str, alert: bool) {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use ezee_core::{Command, ObjectId, Transform};

    #[test]
    fn displayed_windows_paths_are_readable_without_changing_identity() {
        for (path, expected) in [
            (r"\\?\I:\EZEE builds\model.glb", r"I:\EZEE builds\model.glb"),
            (
                r"\\?\UNC\server\share\model.glb",
                r"\\server\share\model.glb",
            ),
            (r"I:\EZEE builds\model.glb", r"I:\EZEE builds\model.glb"),
            (r"\\server\share\model.glb", r"\\server\share\model.glb"),
            (
                r"\\?\Volume{identity}\model.glb",
                r"\\?\Volume{identity}\model.glb",
            ),
            ("relative/model.glb", "relative/model.glb"),
        ] {
            let original = PathBuf::from(path);
            assert_eq!(display_path(&original), expected);
            assert_eq!(original, PathBuf::from(path));
        }
    }

    fn scene() -> Scene {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Native export cube".into(),
                size: 2.0,
            })
            .unwrap();
        scene
    }

    fn panel(path: &Path) -> ExportPanel {
        ExportPanel {
            open: true,
            path: path.to_string_lossy().into_owned(),
            ..Default::default()
        }
    }

    #[test]
    fn real_worker_exports_both_formats_without_scene_or_journal_changes() {
        let ctx = egui::Context::default();
        let directory = tempfile::tempdir().unwrap();
        let scene = scene();
        let before = serde_json::to_value(&scene).unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let mut panel = ExportPanel::default();
        let report = panel
            .smoke_export(&ctx, &scene, &directory.path().join("native"))
            .unwrap();
        assert_eq!(report["files"].as_array().unwrap().len(), 2);
        assert_eq!(report["explicit_replacement_both_formats"], true);
        for row in report["files"].as_array().unwrap() {
            assert_eq!(row["overwrite_review"], true);
            assert_eq!(row["review_preserved_destination"], true);
            assert_eq!(row["replacement_bytes_match"], true);
        }
        for suffix in ["gltf", "glb"] {
            let path = directory.path().join(format!("native.{suffix}"));
            let (reimported, _) = Scene::from_gltf(path).unwrap();
            assert_eq!(reimported.objects().len(), 1);
        }
        assert_eq!(serde_json::to_value(&scene).unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        assert!(!panel.is_busy());
        assert!(panel.feedback.contains("1 object(s), 1 mesh(es)"));
        assert!(!panel.feedback.contains("snapshot "));
        assert!(!panel.feedback.contains(r"\\?\"));
        assert_eq!(
            panel.last_snapshot_digest.as_deref().map(str::len),
            Some(64)
        );
        for row in report["files"].as_array().unwrap() {
            assert_eq!(row["snapshot_digest"].as_str().unwrap().len(), 64);
        }
    }

    #[test]
    fn existing_output_requires_distinct_review_then_explicit_replacement() {
        let ctx = egui::Context::default();
        let directory = tempfile::tempdir().unwrap();
        let output = directory.path().join("replace.glb");
        fs::write(&output, b"preserved until explicit replacement").unwrap();
        let scene = scene();
        let mut panel = panel(&output);
        panel.request_export(&ctx, &scene, true, false).unwrap();
        assert!(!panel.is_busy());
        assert!(panel.review.is_some());
        assert!(panel.feedback.contains("Replace existing file"));
        assert_eq!(
            fs::read(&output).unwrap(),
            b"preserved until explicit replacement"
        );
        panel.request_export(&ctx, &scene, true, true).unwrap();
        panel.wait_for_smoke(&scene).unwrap();
        assert!(panel.feedback.starts_with("Exported "));
        assert_eq!(&fs::read(&output).unwrap()[..4], b"glTF");
    }

    #[test]
    fn overwrite_review_expires_when_source_path_or_destination_changes() {
        let ctx = egui::Context::default();
        let directory = tempfile::tempdir().unwrap();
        let first = directory.path().join("first.glb");
        let second = directory.path().join("second.glb");
        fs::write(&first, b"first").unwrap();
        fs::write(&second, b"second").unwrap();
        let mut scene = scene();
        let mut panel = panel(&first);
        panel.request_export(&ctx, &scene, true, false).unwrap();
        panel.path = second.to_string_lossy().into_owned();
        panel.request_export(&ctx, &scene, true, true).unwrap();
        assert!(!panel.is_busy(), "path change requires fresh review");
        assert_eq!(
            panel.review.as_ref().unwrap().path,
            fs::canonicalize(&second).unwrap()
        );
        scene
            .execute(Command::Transform {
                object_id: ObjectId(1),
                transform: Transform {
                    translation: [1.0, 0.0, 0.0],
                    ..Default::default()
                },
            })
            .unwrap();
        panel.request_export(&ctx, &scene, true, true).unwrap();
        assert!(!panel.is_busy(), "source change requires fresh review");
        fs::write(&second, b"external newer output").unwrap();
        panel.request_export(&ctx, &scene, true, true).unwrap();
        assert!(!panel.is_busy(), "changed output requires fresh review");
        assert_eq!(fs::read(&second).unwrap(), b"external newer output");
    }

    #[test]
    fn cancel_and_source_or_readiness_changes_never_publish_prepared_output() {
        let ctx = egui::Context::default();
        let directory = tempfile::tempdir().unwrap();
        for case in [
            "cancel",
            "revision",
            "project",
            "frame",
            "settings",
            "animation",
            "save-as",
            "readiness",
        ] {
            let mut scene = scene();
            let output = directory.path().join(format!("{case}.glb"));
            fs::write(&output, b"protected output").unwrap();
            let mut panel = panel(&output);
            panel.request_export(&ctx, &scene, true, false).unwrap();
            panel.request_export(&ctx, &scene, true, true).unwrap();
            match case {
                "cancel" => {
                    assert!(panel.cancel("Test cancel"));
                }
                "revision" => {
                    scene.revision += 1;
                }
                "project" => {
                    scene.project_id = uuid::Uuid::new_v4();
                }
                "frame" => {
                    scene.current_frame = 12.0;
                }
                "settings" => {
                    scene.render_settings.width += 1;
                }
                "animation" => {
                    scene.animation_settings.frame_rate = 30.0;
                }
                "save-as" => {
                    scene
                        .save_as(directory.path().join("moved-source.ezee"))
                        .unwrap();
                }
                "readiness" => {
                    panel.poll(&scene, false);
                }
                _ => unreachable!(),
            }
            panel.wait_for_smoke(&scene).unwrap();
            assert!(
                panel.feedback.starts_with("Export cancelled"),
                "{case}: {}",
                panel.feedback
            );
            assert_eq!(fs::read(&output).unwrap(), b"protected output");
            assert_eq!(
                fs::read_dir(directory.path())
                    .unwrap()
                    .filter(|entry| entry
                        .as_ref()
                        .unwrap()
                        .file_name()
                        .to_string_lossy()
                        .starts_with(".ezee-model-export-"))
                    .count(),
                0
            );
        }
    }

    #[test]
    fn a_destination_created_or_changed_during_export_is_preserved() {
        let ctx = egui::Context::default();
        let directory = tempfile::tempdir().unwrap();
        let scene = scene();
        for existed in [false, true] {
            let output = directory.path().join(format!("race-{existed}.glb"));
            if existed {
                fs::write(&output, b"old reviewed file").unwrap();
            }
            let mut panel = panel(&output);
            panel.request_export(&ctx, &scene, true, false).unwrap();
            if existed {
                panel.request_export(&ctx, &scene, true, true).unwrap();
            }
            fs::write(&output, b"external edit during conversion").unwrap();
            panel.wait_for_smoke(&scene).unwrap();
            assert!(panel.feedback.starts_with("Export failed"));
            assert!(panel.feedback.contains("destination changed"));
            assert_eq!(
                fs::read(&output).unwrap(),
                b"external edit during conversion"
            );
        }
    }

    #[test]
    fn suffix_path_validation_and_readiness_are_explicit() {
        let directory = tempfile::tempdir().unwrap();
        let mut scene = scene();
        assert_eq!(
            resolve_destination(
                &directory.path().join("bare").to_string_lossy(),
                ExportFormat::Glb,
                &scene
            )
            .unwrap(),
            fs::canonicalize(directory.path()).unwrap().join("bare.glb")
        );
        assert!(resolve_destination(
            &directory.path().join("exact.GLTF").to_string_lossy(),
            ExportFormat::Glb,
            &scene
        )
        .unwrap()
        .ends_with("exact.GLTF"));
        for invalid in [
            String::new(),
            "invalid.png".into(),
            "\0bad.glb".into(),
            directory
                .path()
                .join("missing-folder/model.glb")
                .to_string_lossy()
                .into_owned(),
        ] {
            assert!(resolve_destination(&invalid, ExportFormat::Glb, &scene).is_err());
        }
        let folder = directory.path().join("folder.glb");
        fs::create_dir(&folder).unwrap();
        assert!(resolve_destination(&folder.to_string_lossy(), ExportFormat::Glb, &scene).is_err());
        // Even a native project saved with an unusual suffix cannot be its own export.
        let native = directory.path().join("native.glb");
        scene.save_as(&native).unwrap();
        assert!(
            resolve_destination(&native.to_string_lossy(), ExportFormat::Glb, &scene)
                .unwrap_err()
                .contains("native source project")
        );
        let mut panel = panel(&directory.path().join("blocked.glb"));
        assert!(panel
            .request_export(&egui::Context::default(), &scene, false, false)
            .is_err());
        assert!(!panel.is_busy());
        assert!(!directory.path().join("blocked.glb").exists());
    }

    #[test]
    fn core_export_failure_keeps_destination_and_cleans_worker_files() {
        let ctx = egui::Context::default();
        let directory = tempfile::tempdir().unwrap();
        let mut scene = scene();
        scene.render_settings.width = 0;
        let output = directory.path().join("failure.glb");
        fs::write(&output, b"protected").unwrap();
        let mut panel = panel(&output);
        panel.request_export(&ctx, &scene, true, false).unwrap();
        panel.request_export(&ctx, &scene, true, true).unwrap();
        panel.wait_for_smoke(&scene).unwrap();
        assert!(panel.feedback.starts_with("Export failed"));
        assert_eq!(fs::read(&output).unwrap(), b"protected");
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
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
        panel: &mut ExportPanel,
        scene: &Scene,
        ready: bool,
        events: Vec<egui::Event>,
        background: bool,
    ) -> egui::FullOutput {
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
                    let control = ui.button("Background control");
                    if background {
                        control.request_focus();
                    }
                });
                panel.show(ctx, scene, ready);
            },
        )
    }

    fn focused_label(output: &egui::FullOutput) -> Option<&str> {
        let tree = output.platform_output.accesskit_update.as_ref()?;
        tree.nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .and_then(|(_, node)| node.label())
    }

    #[test]
    fn panel_exposes_named_controls_status_and_keyboard_export_flow() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let directory = tempfile::tempdir().unwrap();
        let scene = scene();
        let output_path = directory.path().join("keyboard.glb");
        let mut panel = panel(&output_path);
        let first = frame(&ctx, &mut panel, &scene, true, Vec::new(), false);
        let labels: Vec<_> = first
            .platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .into_iter()
            .filter_map(|(_, node)| node.label().map(str::to_owned))
            .collect();
        for label in [
            "Model export path",
            "Model export format glTF",
            "Model export format GLB",
            "Export model to file",
            "Close model export",
        ] {
            assert!(
                labels.iter().any(|actual| actual == label),
                "missing {label}"
            );
        }
        let output = frame(&ctx, &mut panel, &scene, true, Vec::new(), false);
        assert_eq!(focused_label(&output), Some("Model export path"));
        let mut reached = false;
        for _ in 0..8 {
            frame(
                &ctx,
                &mut panel,
                &scene,
                true,
                vec![key(egui::Key::Tab)],
                false,
            );
            let output = frame(&ctx, &mut panel, &scene, true, Vec::new(), false);
            if focused_label(&output) == Some("Export model to file") {
                reached = true;
                break;
            }
        }
        assert!(reached, "Tab reaches the named export button");
        frame(
            &ctx,
            &mut panel,
            &scene,
            true,
            vec![key(egui::Key::Enter)],
            false,
        );
        panel.wait_for_smoke(&scene).unwrap();
        assert!(output_path.exists());
        assert!(panel.open, "completion feedback remains visible");
    }

    #[test]
    fn escape_is_focus_scoped_and_closing_cancels_before_publication() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let directory = tempfile::tempdir().unwrap();
        let scene = scene();
        let output = directory.path().join("closed.glb");
        let mut panel = panel(&output);
        frame(&ctx, &mut panel, &scene, true, Vec::new(), false);
        frame(&ctx, &mut panel, &scene, true, Vec::new(), true);
        frame(
            &ctx,
            &mut panel,
            &scene,
            true,
            vec![key(egui::Key::Escape)],
            false,
        );
        assert!(panel.open, "Escape in the background leaves Export open");
        panel.request_export(&ctx, &scene, true, false).unwrap();
        panel.open = false;
        frame(&ctx, &mut panel, &scene, true, Vec::new(), false);
        panel.wait_for_smoke(&scene).unwrap();
        assert!(!output.exists());
        panel.open = true;
        frame(&ctx, &mut panel, &scene, true, Vec::new(), false);
        frame(&ctx, &mut panel, &scene, true, Vec::new(), false);
        frame(
            &ctx,
            &mut panel,
            &scene,
            true,
            vec![key(egui::Key::Escape)],
            false,
        );
        assert!(!panel.open);
    }
}
