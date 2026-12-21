//! Asynchronous render jobs shared by headless and live-editor transports.
//!
//! The renderer already exposes atomic row/frame counters and cancellation.
//! This module gives agents a small, transport-neutral job contract around
//! those primitives without sharing mutable scene state with a worker.
use crate::{ErrorInfo, EzeeError, RenderControl, RenderSettings, Result, Scene};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RenderJobKind {
    Still,
    FrameRange,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RenderJobState {
    Queued,
    Running,
    Cancelling,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct RenderJobStatus {
    #[schemars(with = "String")]
    pub job_id: Uuid,
    pub kind: RenderJobKind,
    #[schemars(with = "String")]
    pub project_id: Uuid,
    pub revision: u64,
    pub state: RenderJobState,
    /// Effective values for this snapshot, including per-request overrides.
    pub camera: crate::RenderCamera,
    pub samples: u32,
    pub width: u32,
    pub completed_rows: u32,
    pub total_rows: u32,
    pub completed_frames: u32,
    pub total_frames: u32,
    pub progress: f32,
    pub cancel_requested: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorInfo>,
}

/// A transport-neutral progress event. Long-lived transports may subscribe to
/// these events and forward them as JSON-RPC notifications. Polling status
/// remains valid and is intentionally unchanged for small clients.
#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct RenderJobEvent {
    pub status: RenderJobStatus,
}

/// Owned event subscription. Dropping it stops the monitor even when no job
/// was active, which keeps repeated subscribe/unsubscribe cycles bounded.
pub struct RenderJobEvents {
    receiver: Receiver<RenderJobEvent>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

impl RenderJobEvents {
    pub fn recv_timeout(
        &self,
        timeout: Duration,
    ) -> std::result::Result<RenderJobEvent, mpsc::RecvTimeoutError> {
        self.receiver.recv_timeout(timeout)
    }

    pub fn try_recv(&self) -> std::result::Result<RenderJobEvent, mpsc::TryRecvError> {
        self.receiver.try_recv()
    }
}

impl Drop for RenderJobEvents {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

struct JobRecord {
    status: Mutex<RenderJobStatus>,
    control: Arc<RenderControl>,
}

#[derive(Clone, Default)]
pub struct RenderJobManager {
    jobs: Arc<Mutex<BTreeMap<Uuid, Arc<JobRecord>>>>,
}

impl RenderJobManager {
    const MAX_RETAINED_JOBS: usize = 128;
    const MAX_ACTIVE_JOBS: usize = 8;

    fn insert(
        &self,
        kind: RenderJobKind,
        scene: &Scene,
        settings: &RenderSettings,
        total_frames: u32,
    ) -> Result<(RenderJobStatus, Arc<JobRecord>)> {
        let id = Uuid::new_v4();
        let receipt = RenderJobStatus {
            job_id: id,
            kind,
            project_id: scene.project_id,
            revision: scene.revision,
            state: RenderJobState::Queued,
            completed_rows: 0,
            total_rows: settings.height,
            camera: settings.camera.clone(),
            samples: settings.samples,
            width: settings.width,
            completed_frames: 0,
            total_frames,
            progress: 0.0,
            cancel_requested: false,
            result: None,
            error: None,
        };
        let record = Arc::new(JobRecord {
            status: Mutex::new(receipt.clone()),
            control: Arc::new(RenderControl::default()),
        });
        let mut jobs = self.jobs.lock().expect("render job map poisoned");
        let active = jobs
            .values()
            .filter(|record| {
                record.status.lock().ok().is_some_and(|status| {
                    matches!(
                        status.state,
                        RenderJobState::Queued | RenderJobState::Running
                    )
                })
            })
            .count();
        if active >= Self::MAX_ACTIVE_JOBS {
            return Err(EzeeError::InvalidArgument(format!(
                "render job limit reached: at most {} jobs may run concurrently",
                Self::MAX_ACTIVE_JOBS
            )));
        }
        if jobs.len() >= Self::MAX_RETAINED_JOBS {
            let finished = jobs
                .iter()
                .filter_map(|(id, record)| {
                    let state = record.status.lock().ok()?.state;
                    matches!(
                        state,
                        RenderJobState::Completed
                            | RenderJobState::Failed
                            | RenderJobState::Cancelled
                    )
                    .then_some(*id)
                })
                .collect::<Vec<_>>();
            for old in finished {
                jobs.remove(&old);
                if jobs.len() < Self::MAX_RETAINED_JOBS {
                    break;
                }
            }
        }
        jobs.insert(id, record.clone());
        Ok((receipt, record))
    }

    fn record(&self, id: Uuid) -> Result<Arc<JobRecord>> {
        self.jobs
            .lock()
            .expect("render job map poisoned")
            .get(&id)
            .cloned()
            .ok_or_else(|| EzeeError::InvalidArgument(format!("render job not found: {id}")))
    }

    fn snapshot_record(record: &JobRecord) -> RenderJobStatus {
        let mut status = record
            .status
            .lock()
            .expect("render job status poisoned")
            .clone();
        status.completed_rows = record
            .control
            .completed_rows
            .load(std::sync::atomic::Ordering::Relaxed);
        status.completed_frames = record
            .control
            .completed_frames
            .load(std::sync::atomic::Ordering::Relaxed);
        status.cancel_requested = record
            .control
            .cancelled
            .load(std::sync::atomic::Ordering::Relaxed);
        status.progress = if status.total_frames > 1 {
            status.completed_frames as f32 / status.total_frames as f32
        } else {
            status.completed_rows as f32 / status.total_rows.max(1) as f32
        }
        .clamp(0.0, 1.0);
        if status.cancel_requested
            && matches!(
                status.state,
                RenderJobState::Queued | RenderJobState::Running
            )
        {
            status.state = RenderJobState::Cancelling;
        }
        status
    }

    /// Subscribe to coalesced progress events for every retained job.
    ///
    /// The receiver gets an initial snapshot for jobs that already exist and
    /// then receives state changes plus roughly one event per percentage point
    /// of progress. The worker exits when the receiver is dropped. Events are
    /// deliberately independent of request/response state so transports can
    /// forward them without changing scene ownership.
    pub fn subscribe(&self) -> RenderJobEvents {
        let (sender, receiver) = mpsc::channel();
        let jobs = self.jobs.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();
        let worker = thread::Builder::new()
            .name("ezee-render-events".into())
            .spawn(move || {
                let mut previous = BTreeMap::<Uuid, RenderJobStatus>::new();
                while !worker_stop.load(Ordering::Acquire) {
                    let records = jobs
                        .lock()
                        .expect("render job map poisoned")
                        .iter()
                        .map(|(id, record)| (*id, record.clone()))
                        .collect::<Vec<_>>();
                    let mut present = BTreeMap::new();
                    for (id, record) in records {
                        let status = Self::snapshot_record(&record);
                        let emit = previous.get(&id).is_none_or(|old| {
                            old.state != status.state
                                || old.cancel_requested != status.cancel_requested
                                || old.result.is_some() != status.result.is_some()
                                || old.error.is_some() != status.error.is_some()
                                || (status.progress >= 1.0 && old.progress < 1.0)
                                || status.progress - old.progress >= 0.01
                        });
                        if emit
                            && sender
                                .send(RenderJobEvent {
                                    status: status.clone(),
                                })
                                .is_err()
                        {
                            return;
                        }
                        present.insert(id, status);
                    }
                    previous.retain(|id, _| present.contains_key(id));
                    previous.extend(present);
                    thread::sleep(Duration::from_millis(50));
                }
            })
            .expect("render event worker should start");
        RenderJobEvents {
            receiver,
            stop,
            worker: Some(worker),
        }
    }

    fn set_running(record: &JobRecord) {
        if let Ok(mut status) = record.status.lock() {
            status.state = RenderJobState::Running;
        }
    }

    fn finish(record: &JobRecord, outcome: Result<Value>) {
        if let Ok(mut status) = record.status.lock() {
            match outcome {
                Ok(result) => {
                    status.state = RenderJobState::Completed;
                    status.result = Some(result);
                    status.error = None;
                    status.progress = 1.0;
                    status.completed_rows = status.total_rows;
                    status.completed_frames = status.total_frames;
                }
                Err(error) if matches!(error, EzeeError::RenderCancelled) => {
                    status.state = RenderJobState::Cancelled;
                    status.error = Some(error.info());
                    status.progress = if status.total_frames > 0 {
                        status.completed_frames as f32 / status.total_frames as f32
                    } else {
                        status.completed_rows as f32 / status.total_rows.max(1) as f32
                    };
                }
                Err(error) => {
                    status.state = RenderJobState::Failed;
                    status.error = Some(error.info());
                }
            }
        }
    }

    fn spawn<F>(&self, record: Arc<JobRecord>, work: F) -> Result<()>
    where
        F: FnOnce(Arc<JobRecord>) -> Result<Value> + Send + 'static,
    {
        thread::Builder::new()
            .name("ezee-render-job".into())
            .spawn(move || {
                Self::set_running(&record);
                let outcome = work(record.clone());
                Self::finish(&record, outcome);
            })
            .map(|_| ())
            .map_err(EzeeError::Io)
    }

    /// Start one still render using a cloned, immutable scene snapshot.
    pub fn start_still(
        &self,
        scene: Scene,
        settings: RenderSettings,
        frame: f32,
        path: String,
        overwrite: bool,
    ) -> Result<Uuid> {
        Ok(self
            .start_still_receipt(scene, settings, frame, path, overwrite)?
            .job_id)
    }

    pub(crate) fn start_still_receipt(
        &self,
        scene: Scene,
        settings: RenderSettings,
        frame: f32,
        path: String,
        overwrite: bool,
    ) -> Result<RenderJobStatus> {
        settings.validate()?;
        scene.validate()?;
        crate::RenderOutputFormat::from_path(Path::new(&path))?;
        if !frame.is_finite() || !(0.0..=1_000_000.0).contains(&frame) {
            return Err(EzeeError::InvalidArgument(
                "animation frame is out of range".into(),
            ));
        }
        let (receipt, record) = self.insert(RenderJobKind::Still, &scene, &settings, 1)?;
        let path_for_thread = path;
        if let Err(error) = self.spawn(record, move |record| {
            Ok(serde_json::to_value(crate::render_to_path_at(
                &scene,
                &settings,
                frame,
                Path::new(&path_for_thread),
                overwrite,
                &record.control,
            )?)?)
        }) {
            let record = self.record(receipt.job_id)?;
            Self::finish(&record, Err(error));
            return Err(EzeeError::InvalidArgument(
                "could not start render job".into(),
            ));
        }
        Ok(receipt)
    }

    /// Start a numbered frame-range render using a cloned scene snapshot.
    #[allow(clippy::too_many_arguments)]
    pub fn start_range(
        &self,
        scene: Scene,
        settings: RenderSettings,
        output_dir: String,
        start: f32,
        end: f32,
        step: f32,
        overwrite: bool,
    ) -> Result<Uuid> {
        self.start_range_with_format(
            scene,
            settings,
            output_dir,
            start,
            end,
            step,
            overwrite,
            crate::RenderOutputFormat::Png,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn start_range_with_format(
        &self,
        scene: Scene,
        settings: RenderSettings,
        output_dir: String,
        start: f32,
        end: f32,
        step: f32,
        overwrite: bool,
        format: crate::RenderOutputFormat,
    ) -> Result<Uuid> {
        Ok(self
            .start_range_with_format_receipt(
                scene, settings, output_dir, start, end, step, overwrite, format,
            )?
            .job_id)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn start_range_with_format_receipt(
        &self,
        scene: Scene,
        settings: RenderSettings,
        output_dir: String,
        start: f32,
        end: f32,
        step: f32,
        overwrite: bool,
        format: crate::RenderOutputFormat,
    ) -> Result<RenderJobStatus> {
        settings.validate()?;
        scene.validate()?;
        let total_frames = frame_count(start, end, step)?;
        let (receipt, record) =
            self.insert(RenderJobKind::FrameRange, &scene, &settings, total_frames)?;
        let output_dir_for_thread = output_dir;
        if let Err(error) = self.spawn(record, move |record| {
            std::fs::create_dir_all(&output_dir_for_thread)?;
            let frames = crate::render_range_to_directory(
                &scene,
                &settings,
                start,
                end,
                step,
                Path::new(&output_dir_for_thread),
                format,
                overwrite,
                &record.control,
            )?;
            Ok(json!({
                "output_dir": output_dir_for_thread,
                "start": start,
                "end": end,
                "step": step,
                "frames": frames,
            }))
        }) {
            let record = self.record(receipt.job_id)?;
            Self::finish(&record, Err(error));
            return Err(EzeeError::InvalidArgument(
                "could not start render job".into(),
            ));
        }
        Ok(receipt)
    }

    pub fn status(&self, id: Uuid) -> Result<RenderJobStatus> {
        let record = self.record(id)?;
        Ok(Self::snapshot_record(&record))
    }

    pub fn cancel(&self, id: Uuid) -> Result<RenderJobStatus> {
        let record = self.record(id)?;
        record
            .control
            .cancelled
            .store(true, std::sync::atomic::Ordering::Release);
        self.status(id)
    }

    pub fn active_count(&self) -> usize {
        self.jobs
            .lock()
            .expect("render job map poisoned")
            .values()
            .filter(|record| {
                record.status.lock().ok().is_some_and(|status| {
                    matches!(
                        status.state,
                        RenderJobState::Queued | RenderJobState::Running
                    )
                })
            })
            .count()
    }
}

fn frame_count(start: f32, end: f32, step: f32) -> Result<u32> {
    if !start.is_finite()
        || !end.is_finite()
        || !step.is_finite()
        || start < 0.0
        || end < start
        || end > 1_000_000.0
        || step <= 0.0
    {
        return Err(EzeeError::InvalidArgument(
            "frame range needs finite start/end in [0,1000000], end >= start, and a positive step"
                .into(),
        ));
    }
    let intervals = ((end - start) / step).floor();
    if !intervals.is_finite() || intervals >= 10_000.0 {
        return Err(EzeeError::InvalidArgument(
            "frame range is limited to 10000 frames per request".into(),
        ));
    }
    let count = intervals as u32 + 1;
    Ok(count)
}
