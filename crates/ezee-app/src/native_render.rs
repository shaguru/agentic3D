//! One bounded native still-render task. Workers prepare pixels and temporary
//! output; only the UI thread may publish a completed file or preview.
use crate::{egui, named_button};
use ezee_core::{RenderCamera, RenderControl, RenderImage, Scene};
use image::ImageEncoder;
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU8, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError},
        Arc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use tempfile::NamedTempFile;
use uuid::Uuid;

const PREPARING: u8 = 0;
const TRACING: u8 = 1;
const ENCODING: u8 = 2;
const READY: u8 = 3;

#[derive(Clone, Debug)]
pub(crate) enum NativeRenderKind {
    Preview,
    Png { path: PathBuf, overwrite: bool },
    Exr { path: PathBuf, overwrite: bool },
}

#[derive(Clone, Debug)]
pub(crate) struct NativeRenderInfo {
    pub(crate) job_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) revision: u64,
    pub(crate) frame: f32,
    pub(crate) camera: RenderCamera,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) samples: u32,
    pub(crate) max_bounces: u32,
    pub(crate) seed: u64,
    pub(crate) output: Option<PathBuf>,
    /// Computed on the immutable worker snapshot, never on the UI thread.
    pub(crate) snapshot_digest: Option<String>,
}

pub(crate) enum NativeRenderOutcome {
    Completed {
        image: RenderImage,
        info: NativeRenderInfo,
        output: Option<PathBuf>,
    },
    Cancelled {
        info: NativeRenderInfo,
        reason: String,
    },
    Failed {
        info: NativeRenderInfo,
        error: String,
    },
    Discarded {
        info: NativeRenderInfo,
        reason: String,
    },
}

impl NativeRenderOutcome {
    pub(crate) fn info(&self) -> &NativeRenderInfo {
        match self {
            Self::Completed { info, .. }
            | Self::Cancelled { info, .. }
            | Self::Failed { info, .. }
            | Self::Discarded { info, .. } => info,
        }
    }
}

struct Prepared {
    image: RenderImage,
    output: Option<NamedTempFile>,
}

enum WorkerEvent {
    SnapshotDigest(String),
    Finished(Result<Prepared, String>),
}

struct Pending {
    info: NativeRenderInfo,
    kind: NativeRenderKind,
    epoch: u64,
    control: Arc<RenderControl>,
    phase: Arc<AtomicU8>,
    receiver: Receiver<WorkerEvent>,
    worker: JoinHandle<()>,
    finished: Option<Result<Prepared, String>>,
    cancel_reason: Option<String>,
    discard_reason: Option<String>,
    repaint: egui::Context,
}

struct SmokeProbe {
    _directory: tempfile::TempDir,
    output: PathBuf,
    summary: serde_json::Value,
    journal: serde_json::Value,
    job: NativeRenderInfo,
    started: Instant,
    ui_updates: u32,
    progress_updates: u32,
    last_rows: u32,
    cancel_rows: u32,
    cancel_requested: bool,
    ready: bool,
}

#[derive(Default)]
pub(crate) struct NativeRenderTasks {
    epoch: u64,
    pending: Option<Pending>,
    smoke: Option<SmokeProbe>,
}

impl NativeRenderTasks {
    pub(crate) fn active_count(&self) -> usize {
        usize::from(self.pending.is_some())
    }

    pub(crate) fn is_active(&self) -> bool {
        self.pending.is_some()
    }

    pub(crate) fn smoke_running(&self) -> bool {
        self.smoke.as_ref().is_some_and(|probe| !probe.ready)
    }

    pub(crate) fn smoke_ready(&self) -> bool {
        self.smoke.as_ref().is_some_and(|probe| probe.ready)
    }

    #[cfg(test)]
    pub(crate) fn info(&self) -> Option<&NativeRenderInfo> {
        self.pending.as_ref().map(|pending| &pending.info)
    }

    /// Real core-renderer row progress; output staging remains active at 100%.
    pub(crate) fn progress(&self) -> Option<(u32, u32)> {
        self.pending.as_ref().map(|pending| {
            (
                pending
                    .control
                    .completed_rows
                    .load(Ordering::Relaxed)
                    .min(pending.info.height),
                pending.info.height,
            )
        })
    }

    pub(crate) fn start(
        &mut self,
        scene: &Scene,
        kind: NativeRenderKind,
        ctx: &egui::Context,
    ) -> Result<NativeRenderInfo, String> {
        self.launch(scene, kind, ctx, |scene, control| {
            ezee_core::render_with_control_at(
                scene,
                &scene.render_settings,
                scene.current_frame,
                control,
            )
            .map_err(|error| error.to_string())
        })
    }

    fn launch<F>(
        &mut self,
        scene: &Scene,
        mut kind: NativeRenderKind,
        ctx: &egui::Context,
        render: F,
    ) -> Result<NativeRenderInfo, String>
    where
        F: FnOnce(&Scene, &RenderControl) -> Result<RenderImage, String> + Send + 'static,
    {
        if self.is_active() {
            return Err(
                "A native render is already active; cancel it or wait for completion".into(),
            );
        }
        scene
            .render_settings
            .validate()
            .map_err(|error| error.to_string())?;
        if !scene.current_frame.is_finite() || !(0.0..=1_000_000.0).contains(&scene.current_frame) {
            return Err("Native render frame must be finite and in [0,1000000]".into());
        }
        let expected_extension = match &kind {
            NativeRenderKind::Preview => None,
            NativeRenderKind::Png { .. } => Some("png"),
            NativeRenderKind::Exr { .. } => Some("exr"),
        };
        let output = match &mut kind {
            NativeRenderKind::Preview => None,
            NativeRenderKind::Png { path, .. } | NativeRenderKind::Exr { path, .. } => {
                if !path.extension().is_some_and(|extension| {
                    extension.eq_ignore_ascii_case(expected_extension.unwrap())
                }) {
                    return Err("Render output must use a .png or .exr extension".into());
                }
                if !path.is_absolute() {
                    *path = std::env::current_dir()
                        .map_err(|error| error.to_string())?
                        .join(&*path);
                }
                Some(path.clone())
            }
        };
        let settings = &scene.render_settings;
        let info = NativeRenderInfo {
            job_id: Uuid::new_v4(),
            project_id: scene.project_id,
            revision: scene.revision,
            frame: scene.current_frame,
            camera: settings.camera.clone(),
            width: settings.width,
            height: settings.height,
            samples: settings.samples,
            max_bounces: settings.max_bounces,
            seed: settings.seed,
            output,
            snapshot_digest: None,
        };
        let snapshot = scene.clone();
        let control = Arc::new(RenderControl::default());
        let phase = Arc::new(AtomicU8::new(PREPARING));
        let (sender, receiver) = mpsc::sync_channel(2);
        let worker_control = control.clone();
        let worker_phase = phase.clone();
        let worker_kind = kind.clone();
        let repaint = ctx.clone();
        let worker = thread::Builder::new()
            .name("ezee-native-render".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    prepare(
                        snapshot,
                        worker_kind,
                        &worker_control,
                        &worker_phase,
                        &sender,
                        &repaint,
                        render,
                    )
                }))
                .unwrap_or_else(|_| Err("Native render worker panicked".into()));
                // The receiver owns publication. Dropping it also drops a late
                // prepared temporary file, without ever touching the target.
                let _ = sender.send(WorkerEvent::Finished(result));
                repaint.request_repaint();
            })
            .map_err(|error| format!("Could not start native render worker: {error}"))?;
        self.pending = Some(Pending {
            info: info.clone(),
            kind,
            epoch: self.epoch,
            control,
            phase,
            receiver,
            worker,
            finished: None,
            cancel_reason: None,
            discard_reason: None,
            repaint: ctx.clone(),
        });
        ctx.request_repaint();
        Ok(info)
    }

    /// Cancellation never waits for the worker. The slot remains occupied until
    /// it exits, including while a cancelled PNG encoder or file sync unwinds.
    pub(crate) fn cancel(&mut self, reason: &str) -> bool {
        let Some(pending) = self.pending.as_mut() else {
            return false;
        };
        let newly_cancelled = pending.cancel_reason.is_none();
        if newly_cancelled {
            pending.cancel_reason = Some(reason.to_owned());
        }
        pending.control.cancelled.store(true, Ordering::Release);
        pending.repaint.request_repaint();
        newly_cancelled
    }

    /// Call on document replacement, closing, and GPU/resource generation loss.
    /// Retain the old receiver until its worker exits so a second cannot pile up.
    pub(crate) fn invalidate(&mut self, reason: &str) {
        self.epoch = self.epoch.wrapping_add(1);
        if let Some(pending) = self.pending.as_mut() {
            pending
                .discard_reason
                .get_or_insert_with(|| reason.to_owned());
        }
        self.cancel(reason);
    }

    pub(crate) fn poll(&mut self, scene: &Scene) -> Option<NativeRenderOutcome> {
        let pending = self.pending.as_mut()?;
        if pending.info.project_id != scene.project_id
            || pending.info.revision != scene.revision
            || pending.info.frame.to_bits() != scene.current_frame.to_bits()
            || pending.epoch != self.epoch
        {
            pending
                .discard_reason
                .get_or_insert_with(|| "The source document or resource generation changed".into());
            pending.control.cancelled.store(true, Ordering::Release);
        }
        pending
            .repaint
            .request_repaint_after(Duration::from_millis(16));
        if pending.finished.is_none() {
            loop {
                match pending.receiver.try_recv() {
                    Ok(WorkerEvent::SnapshotDigest(digest)) => {
                        pending.info.snapshot_digest = Some(digest);
                    }
                    Ok(WorkerEvent::Finished(result)) => {
                        pending.finished = Some(result);
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        pending.finished = Some(Err(
                            "Native render worker disconnected before returning a result".into(),
                        ));
                        break;
                    }
                }
            }
        }
        // Never join a live worker on the UI thread. Keep the task slot until
        // its final message and thread termination are both observed.
        if pending.finished.is_none() || !pending.worker.is_finished() {
            return None;
        }
        let mut pending = self.pending.take().expect("completed native render");
        let _ = pending.worker.join();
        let result = pending.finished.take().expect("finished worker result");
        if let Some(reason) = pending.discard_reason {
            return Some(NativeRenderOutcome::Discarded {
                info: pending.info,
                reason,
            });
        }
        if pending.control.cancelled.load(Ordering::Acquire) {
            return Some(NativeRenderOutcome::Cancelled {
                info: pending.info,
                reason: pending
                    .cancel_reason
                    .unwrap_or_else(|| "Native render cancelled".into()),
            });
        }
        let prepared = match result {
            Ok(prepared) => prepared,
            Err(error) => {
                return Some(NativeRenderOutcome::Failed {
                    info: pending.info,
                    error,
                });
            }
        };
        let output = pending.info.output.clone();
        if let Some(temp) = prepared.output {
            let (path, overwrite) = match pending.kind {
                NativeRenderKind::Png { path, overwrite }
                | NativeRenderKind::Exr { path, overwrite } => (path, overwrite),
                NativeRenderKind::Preview => unreachable!("preview workers do not prepare files"),
            };
            // Linearization point: all cancellation and stale checks precede
            // this atomic rename on the same UI thread that accepts Cancel.
            // Encoding, flushing, and syncing already happened on the worker.
            let published = if overwrite {
                temp.persist(&path)
            } else {
                temp.persist_noclobber(&path)
            };
            if let Err(error) = published {
                return Some(NativeRenderOutcome::Failed {
                    info: pending.info,
                    error: format!("Could not publish render output: {}", error.error),
                });
            }
        }
        Some(NativeRenderOutcome::Completed {
            image: prepared.image,
            info: pending.info,
            output,
        })
    }

    /// Named, keyboard-focusable controls; returns true only for a new Cancel.
    pub(crate) fn controls(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(pending) = self.pending.as_ref() else {
            return false;
        };
        let (rows, total) = self.progress().unwrap();
        let phase = if pending.control.cancelled.load(Ordering::Acquire) {
            "Cancelling"
        } else {
            match pending.phase.load(Ordering::Acquire) {
                PREPARING => "Preparing scene",
                TRACING => "Tracing",
                ENCODING => "Preparing image",
                _ => "Awaiting publication",
            }
        };
        ui.separator();
        ui.label(format!("Native render · {phase}"));
        ui.add(
            egui::ProgressBar::new(rows as f32 / total.max(1) as f32).text(format!(
                "Native render progress: {rows}/{total} rows · {phase}"
            )),
        );
        ui.small(format!(
            "{}×{} · {} samples · frame {} · revision {} · seed {} · {} bounces",
            pending.info.width,
            pending.info.height,
            pending.info.samples,
            pending.info.frame,
            pending.info.revision,
            pending.info.seed,
            pending.info.max_bounces,
        ));
        ui.small(format!(
            "Camera {:?} → {:?} · lens radius {} · axial focus {}",
            pending.info.camera.position,
            pending.info.camera.target,
            pending.info.camera.aperture_radius,
            pending.info.camera.focus_distance,
        ));
        ui.small(format!(
            "Project {} · job {}",
            pending.info.project_id, pending.info.job_id
        ));
        if let Some(path) = &pending.info.output {
            ui.small(format!("Output: {}", path.display()));
        }
        if let Some(digest) = &pending.info.snapshot_digest {
            ui.small(format!("Snapshot: {digest}"));
        }
        let cancel = named_button(
            ui.add_enabled(
                !pending.control.cancelled.load(Ordering::Acquire),
                egui::Button::new("Cancel render"),
            ),
            "Cancel native render",
        )
        .clicked();
        ui.small("Document edits discard this snapshot. Image output publishes only after successful completion.");
        if cancel {
            return self.cancel("Cancelled by the user");
        }
        false
    }

    /// Explicitly blocking harness helper. Production actions only start/poll.
    pub(crate) fn wait_for_smoke(
        &mut self,
        scene: &Scene,
        timeout: Duration,
    ) -> Result<NativeRenderOutcome, String> {
        let started = Instant::now();
        loop {
            if let Some(outcome) = self.poll(scene) {
                return Ok(outcome);
            }
            if !self.is_active() {
                return Err("No native render task is active".into());
            }
            if started.elapsed() >= timeout {
                self.cancel("Smoke render wait timed out");
                return Err("Timed out waiting for native render worker".into());
            }
            thread::sleep(Duration::from_millis(2));
        }
    }
}

impl Drop for NativeRenderTasks {
    fn drop(&mut self) {
        self.cancel("Native editor is closing");
        // Dropping the receiver destroys any queued temporary file. A worker
        // still preparing one receives cancellation and cannot publish it.
    }
}

fn cancelled(control: &RenderControl) -> Result<(), String> {
    if control.cancelled.load(Ordering::Acquire) {
        Err("Native render cancelled".into())
    } else {
        Ok(())
    }
}

fn prepare<F>(
    scene: Scene,
    kind: NativeRenderKind,
    control: &RenderControl,
    phase: &AtomicU8,
    sender: &SyncSender<WorkerEvent>,
    repaint: &egui::Context,
    render: F,
) -> Result<Prepared, String>
where
    F: FnOnce(&Scene, &RenderControl) -> Result<RenderImage, String>,
{
    cancelled(control)?;
    let digest = scene.digest().map_err(|error| error.to_string())?;
    cancelled(control)?;
    sender
        .send(WorkerEvent::SnapshotDigest(digest))
        .map_err(|_| "Native render owner closed".to_string())?;
    phase.store(TRACING, Ordering::Release);
    repaint.request_repaint();
    if let NativeRenderKind::Exr { path, .. } = &kind {
        let linear = ezee_core::render_linear_with_control_at(
            &scene,
            &scene.render_settings,
            scene.current_frame,
            control,
        )
        .map_err(|error| error.to_string())?;
        cancelled(control)?;
        control.completed_frames.store(1, Ordering::Relaxed);
        phase.store(ENCODING, Ordering::Release);
        repaint.request_repaint();
        let output = prepare_exr(&linear, path, control)?;
        cancelled(control)?;
        let image = linear
            .to_display_image()
            .map_err(|error| error.to_string())?;
        cancelled(control)?;
        phase.store(READY, Ordering::Release);
        return Ok(Prepared {
            image,
            output: Some(output),
        });
    }
    let image = render(&scene, control)?;
    cancelled(control)?;
    control.completed_frames.store(1, Ordering::Relaxed);
    let output = match kind {
        NativeRenderKind::Preview => None,
        NativeRenderKind::Png { path, .. } => {
            phase.store(ENCODING, Ordering::Release);
            repaint.request_repaint();
            Some(prepare_png(&image, &path, control)?)
        }
        NativeRenderKind::Exr { .. } => unreachable!("linear rendering handled above"),
    };
    cancelled(control)?;
    phase.store(READY, Ordering::Release);
    Ok(Prepared { image, output })
}

fn prepare_exr(
    image: &ezee_core::LinearRenderImage,
    path: &Path,
    control: &RenderControl,
) -> Result<NamedTempFile, String> {
    cancelled(control)?;
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp = NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
    image
        .encode_exr(temp.as_file_mut(), control)
        .map_err(|error| error.to_string())?;
    cancelled(control)?;
    temp.flush().map_err(|error| error.to_string())?;
    temp.as_file()
        .sync_all()
        .map_err(|error| error.to_string())?;
    cancelled(control)?;
    Ok(temp)
}

struct CancelWriter<'a, W> {
    writer: W,
    control: &'a RenderControl,
}

impl<W: Write> Write for CancelWriter<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.control.cancelled.load(Ordering::Acquire) {
            return Err(io::Error::other(
                "Native render cancelled during PNG encoding",
            ));
        }
        self.writer.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.control.cancelled.load(Ordering::Acquire) {
            return Err(io::Error::other(
                "Native render cancelled during PNG encoding",
            ));
        }
        self.writer.flush()
    }
}

fn prepare_png(
    image: &RenderImage,
    path: &Path,
    control: &RenderControl,
) -> Result<NamedTempFile, String> {
    cancelled(control)?;
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp = NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
    let writer = CancelWriter {
        writer: temp.as_file_mut(),
        control,
    };
    image::codecs::png::PngEncoder::new(writer)
        .write_image(
            &image.pixels,
            image.width,
            image.height,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|error| error.to_string())?;
    cancelled(control)?;
    temp.flush().map_err(|error| error.to_string())?;
    temp.as_file()
        .sync_all()
        .map_err(|error| error.to_string())?;
    cancelled(control)?;
    Ok(temp)
}

impl crate::EzeeApp {
    /// Blocking setup checks are explicit smoke harness operations, never the
    /// production Render buttons. The final image is the worker's actual output.
    pub(crate) fn smoke_native_render_jobs(
        &mut self,
        ctx: &egui::Context,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.native_render.smoke = None;
        self.native_render
            .invalidate("Starting native render smoke");
        if self.native_render.is_active() {
            let _ = self
                .native_render
                .wait_for_smoke(&self.scene, Duration::from_secs(30))?;
        }
        self.scene = Scene::default();
        self.cancel_operation();
        self.scene.execute(ezee_core::Command::CreateCube {
            name: "Native worker render".into(),
            size: 2.0,
        })?;
        let mut settings = self.scene.render_settings.clone();
        settings.width = 96;
        settings.height = 64;
        settings.samples = 4;
        settings.camera.aperture_radius = 0.1;
        self.scene
            .execute(ezee_core::Command::SetRenderSettings { settings })?;
        self.sync_draft();
        let before = self.scene.summary()?;
        let journal = serde_json::to_value(self.scene.command_log_file()?)?;
        let directory = tempfile::tempdir()?;
        let output = directory.path().join("native-render.png");
        std::fs::write(&output, b"existing PNG sentinel")?;
        self.native_render.start(
            &self.scene,
            NativeRenderKind::Png {
                path: output.clone(),
                overwrite: true,
            },
            ctx,
        )?;
        if self.native_render.active_count() != 1
            || self
                .native_render
                .start(&self.scene, NativeRenderKind::Preview, ctx)
                .is_ok()
        {
            return Err("Native render did not retain its bounded worker slot".into());
        }
        self.native_render.cancel("Smoke cancellation");
        let cancelled = self
            .native_render
            .wait_for_smoke(&self.scene, Duration::from_secs(30))?;
        if !matches!(cancelled, NativeRenderOutcome::Cancelled { .. })
            || std::fs::read(&output)? != b"existing PNG sentinel"
        {
            return Err("Cancelled native render replaced its PNG destination".into());
        }
        self.native_render.start(
            &self.scene,
            NativeRenderKind::Png {
                path: output.clone(),
                overwrite: true,
            },
            ctx,
        )?;
        let completed = self
            .native_render
            .wait_for_smoke(&self.scene, Duration::from_secs(30))?;
        let NativeRenderOutcome::Completed {
            image,
            info,
            output: published,
        } = completed
        else {
            return Err("Native PNG worker failed its completion smoke".into());
        };
        if published.as_ref() != Some(&output)
            || info.snapshot_digest.as_deref() != before["digest"].as_str()
            || info.camera != self.scene.render_settings.camera
            || image::load_from_memory(&std::fs::read(&output)?)?
                .into_rgba8()
                .into_raw()
                != image.pixels
        {
            return Err("Native PNG output or immutable snapshot metadata differs".into());
        }
        self.set_render_preview(ctx, &image);
        let exr_output = directory.path().join("native-render.exr");
        self.native_render.start(
            &self.scene,
            NativeRenderKind::Exr {
                path: exr_output.clone(),
                overwrite: true,
            },
            ctx,
        )?;
        let completed = self
            .native_render
            .wait_for_smoke(&self.scene, Duration::from_secs(30))?;
        let NativeRenderOutcome::Completed {
            image: exr_preview,
            output: Some(published),
            ..
        } = completed
        else {
            return Err("Native linear EXR worker failed its completion smoke".into());
        };
        if published != exr_output
            || std::fs::read(&published)?[..4] != [0x76, 0x2f, 0x31, 0x01]
            || exr_preview.pixels != image.pixels
        {
            return Err("Native EXR output or display preview differs".into());
        }
        if let Some(capture) = &self.options.smoke {
            std::fs::copy(&published, capture.with_extension("exr"))?;
        }
        self.native_render
            .start(&self.scene, NativeRenderKind::Preview, ctx)?;
        self.native_render.invalidate("Smoke resource replacement");
        if !matches!(
            self.native_render
                .wait_for_smoke(&self.scene, Duration::from_secs(30))?,
            NativeRenderOutcome::Discarded { .. }
        ) {
            return Err("Old-resource native render was not discarded".into());
        }
        self.native_render.start(
            &self.scene,
            NativeRenderKind::Png {
                path: directory.path().join("missing/output.png"),
                overwrite: true,
            },
            ctx,
        )?;
        if !matches!(
            self.native_render
                .wait_for_smoke(&self.scene, Duration::from_secs(30))?,
            NativeRenderOutcome::Failed { .. }
        ) {
            return Err("Invalid native output path did not report failure".into());
        }
        if self.scene.summary()? != before
            || serde_json::to_value(self.scene.command_log_file()?)? != journal
        {
            return Err("Native render tasks changed document/history".into());
        }
        // Leave an actual high-sample core render running across native event
        // loop updates. The tick hook must observe live row movement and UI
        // frames before cancellation; setup checks alone cannot mark this done.
        let mut settings = self.scene.render_settings.clone();
        settings.width = 512;
        settings.height = 256;
        settings.samples = 128;
        self.scene
            .execute(ezee_core::Command::SetRenderSettings { settings })?;
        self.sync_draft();
        let output = exr_output;
        let job = self.native_render.start(
            &self.scene,
            NativeRenderKind::Exr {
                path: output.clone(),
                overwrite: true,
            },
            ctx,
        )?;
        // The earlier completed EXR is now the protected destination.
        let protected_pixels = std::fs::read(&output)?;
        std::fs::write(directory.path().join("protected.png"), protected_pixels)?;
        self.native_render.smoke = Some(SmokeProbe {
            output,
            summary: self.scene.summary()?,
            journal: serde_json::to_value(self.scene.command_log_file()?)?,
            job,
            started: Instant::now(),
            ui_updates: 0,
            progress_updates: 0,
            last_rows: 0,
            cancel_rows: 0,
            cancel_requested: false,
            ready: false,
            _directory: directory,
        });
        self.status = "Native render smoke: waiting for live row progress across UI frames".into();
        ctx.request_repaint();
        Ok(())
    }

    /// Invoke once per real App::update, before normal task polling. Only an
    /// observed live-worker/UI/cancel cycle can make smoke_ready() true.
    pub(crate) fn native_render_smoke_tick(&mut self, ctx: &egui::Context) -> Result<bool, String> {
        let Some(mut probe) = self.native_render.smoke.take() else {
            return Err("Native render smoke probe was not initialized".into());
        };
        let result = (|| {
            if probe.ready {
                return Ok(true);
            }
            if probe.started.elapsed() > Duration::from_secs(120) {
                self.native_render.cancel("Native render smoke timed out");
                return Err(
                    "Native render smoke timed out before its live cancellation gate".into(),
                );
            }
            if !probe.cancel_requested {
                if !self.native_render.is_active() {
                    return Err("Native render smoke lost its active worker".into());
                }
                probe.ui_updates += 1;
                let (rows, total) = self.native_render.progress().unwrap();
                if rows > probe.last_rows && rows < total {
                    probe.progress_updates += 1;
                    probe.last_rows = rows;
                }
                if probe.ui_updates >= 3 && probe.progress_updates >= 2 && rows < total {
                    probe.cancel_rows = rows;
                    probe.cancel_requested = self
                        .native_render
                        .cancel("Live native event-loop smoke cancellation");
                    if !probe.cancel_requested {
                        return Err("Native smoke could not request cancellation".into());
                    }
                }
            }
            if let Some(outcome) = self.native_render.poll(&self.scene) {
                if !probe.cancel_requested {
                    return Err(
                        "Render completed before live UI/progress smoke gates were observed".into(),
                    );
                }
                if !matches!(outcome, NativeRenderOutcome::Cancelled { .. }) {
                    return Err("Live native smoke did not terminate as Cancelled".into());
                }
                let protected = probe._directory.path().join("protected.png");
                if std::fs::read(&probe.output).map_err(|error| error.to_string())?
                    != std::fs::read(protected).map_err(|error| error.to_string())?
                    || self.scene.summary().map_err(|error| error.to_string())? != probe.summary
                    || serde_json::to_value(
                        self.scene
                            .command_log_file()
                            .map_err(|error| error.to_string())?,
                    )
                    .map_err(|error| error.to_string())?
                        != probe.journal
                {
                    return Err("Live native cancellation changed output/document/history".into());
                }
                if self.native_render.is_active() {
                    return Err("Cancelled native worker did not release its slot".into());
                }
                let capture = self
                    .options
                    .smoke
                    .as_ref()
                    .ok_or_else(|| "Native render smoke requires a capture path".to_string())?;
                let info = outcome.info();
                let report = serde_json::json!({
                    "workflow": "native_render_jobs",
                    "job_id": probe.job.job_id,
                    "project_id": probe.job.project_id,
                    "revision": probe.job.revision,
                    "frame": probe.job.frame,
                    "camera": probe.job.camera,
                    "width": probe.job.width,
                    "height": probe.job.height,
                    "samples": probe.job.samples,
                    "source_digest": info.snapshot_digest,
                    "ui_updates_while_worker_active": probe.ui_updates,
                    "distinct_live_row_progress_updates": probe.progress_updates,
                    "completed_rows_at_cancel": probe.cancel_rows,
                    "elapsed_seconds": probe.started.elapsed().as_secs_f64(),
                    "cancelled": true,
                    "existing_output_preserved": true,
                    "document_and_history_preserved": true,
                    "bounded_worker_slot_released": true,
                    "small_completed_png_pixels_verified": true,
                    "small_completed_exr_and_display_preview_verified": true,
                    "live_cancel_format": "exr",
                    "resource_epoch_discard_verified": true,
                    "output_failure_recovery_verified": true,
                });
                std::fs::write(
                    capture.with_extension("native-render-jobs.json"),
                    serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?,
                )
                .map_err(|error| error.to_string())?;
                probe.ready = true;
                self.status = format!(
                    "Native render verified: {} live UI updates, {} row changes, cancellation at row {}/{}; EXR/document/history preserved",
                    probe.ui_updates,
                    probe.progress_updates,
                    probe.cancel_rows,
                    probe.job.height
                );
                return Ok(true);
            }
            ctx.request_repaint_after(Duration::from_millis(16));
            Ok(false)
        })();
        self.native_render.smoke = Some(probe);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ezee_core::Command;

    const WAIT: Duration = Duration::from_secs(10);

    fn fixture() -> Scene {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Worker fixture".into(),
                size: 2.0,
            })
            .unwrap();
        let mut settings = scene.render_settings.clone();
        settings.width = 24;
        settings.height = 16;
        settings.samples = 2;
        settings.camera.aperture_radius = 0.15;
        scene
            .execute(Command::SetRenderSettings { settings })
            .unwrap();
        scene
    }

    fn ready_without_polling(tasks: &NativeRenderTasks) {
        let started = Instant::now();
        while !tasks.pending.as_ref().unwrap().worker.is_finished() {
            assert!(started.elapsed() < WAIT, "worker preparation timed out");
            thread::sleep(Duration::from_millis(1));
        }
    }

    /// The worker calls the real core renderer after a deterministic gate. A
    /// zero-row wait lets tests inspect the UI before the first row finishes.
    fn gated(
        tasks: &mut NativeRenderTasks,
        scene: &Scene,
        kind: NativeRenderKind,
        ctx: &egui::Context,
    ) -> (Receiver<()>, SyncSender<()>) {
        let (started_tx, started_rx) = mpsc::sync_channel(1);
        let (release_tx, release_rx) = mpsc::sync_channel(1);
        tasks
            .launch(scene, kind, ctx, move |scene, control| {
                started_tx.send(()).unwrap();
                release_rx.recv_timeout(WAIT).unwrap();
                ezee_core::render_with_control_at(
                    scene,
                    &scene.render_settings,
                    scene.current_frame,
                    control,
                )
                .map_err(|error| error.to_string())
            })
            .unwrap();
        (started_rx, release_tx)
    }

    #[test]
    fn start_returns_while_worker_is_live_and_named_ui_remains_interactive() {
        let scene = fixture();
        let before = scene.summary().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut tasks = NativeRenderTasks::default();
        let (started, release) = gated(&mut tasks, &scene, NativeRenderKind::Preview, &ctx);
        started.recv_timeout(WAIT).unwrap();
        assert!(tasks.is_active());
        assert!(!tasks.pending.as_ref().unwrap().worker.is_finished());
        assert_eq!(tasks.progress(), Some((0, 16)));
        assert!(tasks.poll(&scene).is_none());
        assert_eq!(tasks.info().unwrap().camera, scene.render_settings.camera);
        assert_eq!(
            tasks.info().unwrap().snapshot_digest,
            Some(scene.digest().unwrap())
        );
        assert!(tasks
            .start(&scene, NativeRenderKind::Preview, &ctx)
            .is_err());
        let mut other_control = false;
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 800.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    assert!(!tasks.controls(ui));
                    ui.checkbox(&mut other_control, "Unrelated live UI control");
                });
            },
        );
        let tree = output.platform_output.accesskit_update.unwrap();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.label() == Some("Cancel native render")
                && node.role() == egui::accesskit::Role::Button
        }));
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.label()
                .is_some_and(|label| label.starts_with("Native render progress: 0/16"))
                && node.role() == egui::accesskit::Role::ProgressIndicator
        }));
        for expected in [
            "24×16 · 2 samples",
            "Camera [5.0, -7.0, 5.0]",
            "lens radius 0.15",
        ] {
            assert!(
                tree.nodes.iter().any(|(_, node)| {
                    [node.label(), node.value()]
                        .into_iter()
                        .flatten()
                        .any(|text| text.contains(expected))
                }),
                "missing startup metadata: {expected}"
            );
        }
        let cancel_id = egui::Id::new("keyboard-cancel-probe");
        let mut cancel_rect = egui::Rect::NOTHING;
        let mut draw = |tasks: &mut NativeRenderTasks,
                        events: Vec<egui::Event>,
                        cancel_rect: &mut egui::Rect| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1000.0, 800.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.push_id(cancel_id, |ui| {
                            tasks.controls(ui);
                            // This unrelated button proves input still runs
                            // while the worker is deliberately held alive.
                            let response = ui.button("Unrelated action");
                            *cancel_rect = response.rect;
                            if response.clicked() {
                                other_control = true;
                            }
                        });
                    });
                },
            )
        };
        let _ = draw(&mut tasks, Vec::new(), &mut cancel_rect);
        let pos = cancel_rect.center();
        let _ = draw(
            &mut tasks,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            &mut cancel_rect,
        );
        assert!(
            other_control,
            "unrelated UI action must run while worker is live"
        );
        assert!(tasks.cancel("Test cancellation"));
        assert!(!tasks.cancel("Second cancellation"));
        assert_eq!(tasks.active_count(), 1);
        release.send(()).unwrap();
        let outcome = tasks.wait_for_smoke(&scene, WAIT).unwrap();
        assert!(matches!(outcome, NativeRenderOutcome::Cancelled { .. }));
        assert_eq!(tasks.active_count(), 0);
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
    }

    #[test]
    fn real_worker_pixels_metadata_and_atomic_png_match_the_core_renderer() {
        let scene = fixture();
        let expected = scene.render().unwrap();
        let before = scene.summary().unwrap();
        let directory = tempfile::tempdir().unwrap();
        let output = directory.path().join("output.png");
        std::fs::write(&output, b"existing output").unwrap();
        let mut tasks = NativeRenderTasks::default();
        let immediate = tasks
            .start(
                &scene,
                NativeRenderKind::Png {
                    path: output.clone(),
                    overwrite: true,
                },
                &egui::Context::default(),
            )
            .unwrap();
        assert_eq!(immediate.project_id, scene.project_id);
        assert_eq!(immediate.frame, scene.current_frame);
        assert_eq!(immediate.width, 24);
        assert_eq!(immediate.height, 16);
        assert_eq!(immediate.samples, 2);
        assert_eq!(immediate.camera, scene.render_settings.camera);
        ready_without_polling(&tasks);
        assert_eq!(std::fs::read(&output).unwrap(), b"existing output");
        assert_eq!(tasks.progress(), Some((16, 16)));
        let outcome = tasks.wait_for_smoke(&scene, WAIT).unwrap();
        let NativeRenderOutcome::Completed {
            image,
            info,
            output: published,
        } = outcome
        else {
            panic!("worker must complete");
        };
        assert_eq!(published.as_ref(), Some(&output));
        assert_eq!(image.pixels, expected.pixels);
        assert_eq!(image.digest, expected.digest);
        assert_eq!(info.snapshot_digest, Some(scene.digest().unwrap()));
        assert_eq!(info.camera, scene.render_settings.camera);
        assert_eq!(
            image::load_from_memory(&std::fs::read(&output).unwrap())
                .unwrap()
                .into_rgba8()
                .into_raw(),
            image.pixels
        );
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    #[test]
    fn linear_worker_exr_decodes_exact_samples_and_keeps_the_png_preview() {
        let scene = fixture();
        let before = scene.summary().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let expected =
            ezee_core::render_linear_scene_at(&scene, &scene.render_settings, scene.current_frame)
                .unwrap();
        let directory = tempfile::tempdir().unwrap();
        let output = directory.path().join("linear.EXR");
        std::fs::write(&output, b"protected EXR").unwrap();
        let mut tasks = NativeRenderTasks::default();
        tasks
            .start(
                &scene,
                NativeRenderKind::Exr {
                    path: output.clone(),
                    overwrite: true,
                },
                &egui::Context::default(),
            )
            .unwrap();
        ready_without_polling(&tasks);
        assert_eq!(std::fs::read(&output).unwrap(), b"protected EXR");
        let NativeRenderOutcome::Completed {
            image,
            info,
            output: published,
        } = tasks.wait_for_smoke(&scene, WAIT).unwrap()
        else {
            panic!("EXR must complete")
        };
        assert_eq!(published.as_ref(), Some(&output));
        let decoded = image::load_from_memory_with_format(
            &std::fs::read(&output).unwrap(),
            image::ImageFormat::OpenExr,
        )
        .unwrap()
        .into_rgb32f();
        assert_eq!(decoded.dimensions(), (expected.width, expected.height));
        assert_eq!(
            decoded.into_raw(),
            expected
                .pixels
                .iter()
                .flatten()
                .copied()
                .collect::<Vec<_>>()
        );
        assert_eq!(image.pixels, expected.to_display_image().unwrap().pixels);
        assert_eq!(info.snapshot_digest, Some(scene.digest().unwrap()));
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    #[test]
    fn exr_final_publication_guards_preserve_outputs_and_release_the_slot() {
        for outcome_kind in 0..7 {
            let mut scene = fixture();
            let directory = tempfile::tempdir().unwrap();
            let output = directory.path().join("protected.exr");
            std::fs::write(&output, b"protected destination").unwrap();
            let mut tasks = NativeRenderTasks::default();
            tasks
                .start(
                    &scene,
                    NativeRenderKind::Exr {
                        path: output.clone(),
                        overwrite: outcome_kind != 6,
                    },
                    &egui::Context::default(),
                )
                .unwrap();
            ready_without_polling(&tasks);
            match outcome_kind {
                0 => {
                    tasks.cancel("Cancel after encoding");
                }
                1 => scene.revision += 1,
                2 => scene.current_frame += 1.0,
                3 => scene = Scene::default(),
                4 => tasks.invalidate("Resource replacement"),
                5 => {
                    drop(tasks);
                    assert_eq!(std::fs::read(&output).unwrap(), b"protected destination");
                    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
                    continue;
                }
                _ => {}
            }
            let result = tasks.wait_for_smoke(&scene, WAIT).unwrap();
            assert!(match outcome_kind {
                0 => matches!(result, NativeRenderOutcome::Cancelled { .. }),
                1..=4 => matches!(result, NativeRenderOutcome::Discarded { .. }),
                _ => matches!(result, NativeRenderOutcome::Failed { .. }),
            });
            assert!(!tasks.is_active());
            assert_eq!(std::fs::read(&output).unwrap(), b"protected destination");
            assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
        }
        let scene = fixture();
        let mut tasks = NativeRenderTasks::default();
        assert!(tasks
            .start(
                &scene,
                NativeRenderKind::Exr {
                    path: "wrong.png".into(),
                    overwrite: true
                },
                &egui::Context::default()
            )
            .is_err());
        assert!(!tasks.is_active());
    }

    #[test]
    fn cancellation_after_staging_never_creates_or_replaces_output() {
        for existing in [false, true] {
            let scene = fixture();
            let directory = tempfile::tempdir().unwrap();
            let output = directory.path().join("cancelled.png");
            if existing {
                std::fs::write(&output, b"retain original").unwrap();
            }
            let mut tasks = NativeRenderTasks::default();
            tasks
                .start(
                    &scene,
                    NativeRenderKind::Png {
                        path: output.clone(),
                        overwrite: true,
                    },
                    &egui::Context::default(),
                )
                .unwrap();
            ready_without_polling(&tasks);
            assert_eq!(
                tasks
                    .pending
                    .as_ref()
                    .unwrap()
                    .phase
                    .load(Ordering::Acquire),
                READY
            );
            tasks.cancel("Cancel before publication");
            assert!(matches!(
                tasks.wait_for_smoke(&scene, WAIT).unwrap(),
                NativeRenderOutcome::Cancelled { .. }
            ));
            if existing {
                assert_eq!(std::fs::read(&output).unwrap(), b"retain original");
            } else {
                assert!(!output.exists());
            }
            assert_eq!(
                std::fs::read_dir(directory.path()).unwrap().count(),
                usize::from(existing)
            );
        }
    }

    #[test]
    fn document_revision_frame_identity_and_resource_epoch_discard_late_results() {
        for change in 0..4 {
            let mut scene = fixture();
            let directory = tempfile::tempdir().unwrap();
            let output = directory.path().join("stale.png");
            std::fs::write(&output, b"retain original").unwrap();
            let mut tasks = NativeRenderTasks::default();
            tasks
                .start(
                    &scene,
                    NativeRenderKind::Png {
                        path: output.clone(),
                        overwrite: true,
                    },
                    &egui::Context::default(),
                )
                .unwrap();
            let original = tasks.info().unwrap().clone();
            ready_without_polling(&tasks);
            match change {
                0 => scene.revision += 1,
                1 => scene.current_frame = 12.0,
                2 => scene = Scene::default(),
                _ => tasks.invalidate("Resource replacement"),
            }
            let outcome = tasks.wait_for_smoke(&scene, WAIT).unwrap();
            assert!(matches!(outcome, NativeRenderOutcome::Discarded { .. }));
            assert_eq!(outcome.info().job_id, original.job_id);
            assert_eq!(outcome.info().project_id, original.project_id);
            assert_eq!(std::fs::read(&output).unwrap(), b"retain original");
            assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
        }
    }

    #[test]
    fn output_errors_preserve_existing_files_release_slot_and_allow_retry() {
        let scene = fixture();
        let ctx = egui::Context::default();
        let directory = tempfile::tempdir().unwrap();
        let existing = directory.path().join("existing.png");
        std::fs::write(&existing, b"retain original").unwrap();
        for (path, overwrite) in [
            (existing.clone(), false),
            (directory.path().join("missing/output.png"), true),
            (directory.path().to_owned(), true),
        ] {
            let mut tasks = NativeRenderTasks::default();
            let started = tasks.start(&scene, NativeRenderKind::Png { path, overwrite }, &ctx);
            if started.is_ok() {
                assert!(matches!(
                    tasks.wait_for_smoke(&scene, WAIT).unwrap(),
                    NativeRenderOutcome::Failed { .. }
                ));
            }
            assert!(!tasks.is_active());
            assert_eq!(std::fs::read(&existing).unwrap(), b"retain original");
            tasks
                .start(&scene, NativeRenderKind::Preview, &ctx)
                .unwrap();
            assert!(matches!(
                tasks.wait_for_smoke(&scene, WAIT).unwrap(),
                NativeRenderOutcome::Completed { .. }
            ));
        }
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    #[test]
    fn worker_panics_and_disconnections_report_failure_and_allow_retry() {
        let scene = fixture();
        let ctx = egui::Context::default();
        let mut tasks = NativeRenderTasks::default();
        tasks
            .launch(&scene, NativeRenderKind::Preview, &ctx, |_, _| {
                panic!("Injected worker panic")
            })
            .unwrap();
        assert!(matches!(
            tasks.wait_for_smoke(&scene, WAIT).unwrap(),
            NativeRenderOutcome::Failed { error, .. } if error.contains("panicked")
        ));
        let (started, release) = gated(&mut tasks, &scene, NativeRenderKind::Preview, &ctx);
        started.recv_timeout(WAIT).unwrap();
        let (sender, receiver) = mpsc::sync_channel(1);
        drop(sender);
        tasks.pending.as_mut().unwrap().receiver = receiver;
        release.send(()).unwrap();
        assert!(matches!(
            tasks.wait_for_smoke(&scene, WAIT).unwrap(),
            NativeRenderOutcome::Failed { error, .. } if error.contains("disconnected")
        ));
        tasks
            .start(&scene, NativeRenderKind::Preview, &ctx)
            .unwrap();
        assert!(matches!(
            tasks.wait_for_smoke(&scene, WAIT).unwrap(),
            NativeRenderOutcome::Completed { .. }
        ));
    }

    #[test]
    fn cancelled_encoder_stops_writes_and_drops_its_temporary_file() {
        struct CancelAfterWrite<'a> {
            file: &'a mut std::fs::File,
            control: &'a RenderControl,
        }
        impl Write for CancelAfterWrite<'_> {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                let written = self.file.write(bytes)?;
                self.control.cancelled.store(true, Ordering::Release);
                Ok(written)
            }
            fn flush(&mut self) -> io::Result<()> {
                self.file.flush()
            }
        }
        let scene = fixture();
        let image = scene.render().unwrap();
        let directory = tempfile::tempdir().unwrap();
        let output = directory.path().join("existing.png");
        std::fs::write(&output, b"retain original").unwrap();
        let control = RenderControl::default();
        {
            let mut temp = NamedTempFile::new_in(directory.path()).unwrap();
            let writer = CancelWriter {
                writer: CancelAfterWrite {
                    file: temp.as_file_mut(),
                    control: &control,
                },
                control: &control,
            };
            assert!(image::codecs::png::PngEncoder::new(writer)
                .write_image(
                    &image.pixels,
                    image.width,
                    image.height,
                    image::ExtendedColorType::Rgba8
                )
                .is_err());
            assert!(control.cancelled.load(Ordering::Acquire));
        }
        assert_eq!(std::fs::read(&output).unwrap(), b"retain original");
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    #[test]
    fn dropping_owner_discards_prepared_output_without_publication() {
        let scene = fixture();
        let directory = tempfile::tempdir().unwrap();
        let output = directory.path().join("closed.png");
        std::fs::write(&output, b"retain original").unwrap();
        let mut tasks = NativeRenderTasks::default();
        tasks
            .start(
                &scene,
                NativeRenderKind::Png {
                    path: output.clone(),
                    overwrite: true,
                },
                &egui::Context::default(),
            )
            .unwrap();
        ready_without_polling(&tasks);
        drop(tasks);
        assert_eq!(std::fs::read(&output).unwrap(), b"retain original");
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
    }
}
