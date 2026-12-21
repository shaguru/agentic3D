//! Opt-in loopback transport. Only the native event loop owns the live Scene.
use ezee_core::{protocol, Scene};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    io::{self, BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const PROTOCOL: &str = "ezee-local-1";
const MAX_PACKET: usize = 8 * 1024 * 1024;
const MAX_CLIENTS: usize = 8;
const PARTIAL_PACKET_TIMEOUT: Duration = Duration::from_secs(5);

type EventSenders = Arc<Mutex<Vec<(u64, bool, SyncSender<String>)>>>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConnectionInfo {
    schema_version: u32,
    transport: String,
    protocol: String,
    host: String,
    port: u16,
    token: String,
    pid: u32,
}

pub struct Call {
    pub client_id: u64,
    pub line: String,
    pub reply: SyncSender<String>,
}

pub struct AgentBridge {
    incoming: Receiver<Call>,
    stop: Arc<AtomicBool>,
    clients: Arc<AtomicUsize>,
    event_senders: EventSenders,
    listener: Option<JoinHandle<()>>,
    descriptor: PathBuf,
    descriptor_bytes: Vec<u8>,
}

/// Own the per-client render-event subscription and writer thread.
///
/// `serve_client` has several fallible socket operations. Keeping cleanup in a
/// guard prevents a malformed packet, a disconnect, or a write failure from
/// leaking the event sender and its thread before the normal loop reaches its
/// footer.
struct ClientEventRegistration {
    event_senders: EventSenders,
    event_id: u64,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for ClientEventRegistration {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Ok(mut senders) = self.event_senders.lock() {
            senders.retain(|(id, _, _)| *id != self.event_id);
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl AgentBridge {
    pub fn bind(path: &Path, wake: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        listener.set_nonblocking(true)?;
        let info = ConnectionInfo {
            schema_version: 1,
            transport: "tcp-loopback".into(),
            protocol: PROTOCOL.into(),
            host: "127.0.0.1".into(),
            port: listener.local_addr()?.port(),
            token: uuid::Uuid::new_v4().to_string(),
            pid: std::process::id(),
        };
        let descriptor = std::path::absolute(path)?;
        if let Some(parent) = descriptor.parent() {
            fs::create_dir_all(parent)?;
        }
        let descriptor_bytes = serde_json::to_vec_pretty(&info)?;
        // Refuse collisions, including stale descriptors. Never overwrite
        // another editor's discovery file or accept a caller-supplied token.
        // Publish complete bytes atomically; NamedTempFile uses mode 0600 on Unix.
        let mut file =
            tempfile::NamedTempFile::new_in(descriptor.parent().expect("absolute parent"))?;
        file.write_all(&descriptor_bytes)?;
        file.as_file().sync_all()?;
        file.persist_noclobber(&descriptor)
            .map_err(|error| error.error)?;
        let (sender, incoming) = mpsc::sync_channel(16);
        let stop = Arc::new(AtomicBool::new(false));
        let clients = Arc::new(AtomicUsize::new(0));
        let event_senders = Arc::new(Mutex::new(Vec::new()));
        let next_event_id = Arc::new(AtomicU64::new(1));
        let stop_thread = stop.clone();
        let clients_thread = clients.clone();
        let event_senders_thread = event_senders.clone();
        let next_event_id_thread = next_event_id.clone();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(wake);
        let listener = thread::spawn(move || {
            let mut workers: Vec<JoinHandle<()>> = Vec::new();
            while !stop_thread.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        if clients_thread.load(Ordering::Acquire) >= MAX_CLIENTS {
                            continue;
                        }
                        clients_thread.fetch_add(1, Ordering::AcqRel);
                        let clients = clients_thread.clone();
                        let stop = stop_thread.clone();
                        let sender = sender.clone();
                        let event_senders = event_senders_thread.clone();
                        let next_event_id = next_event_id_thread.clone();
                        let token = info.token.clone();
                        let wake = wake.clone();
                        workers.push(thread::spawn(move || {
                            let _ = serve_client(
                                stream,
                                &token,
                                &stop,
                                sender,
                                wake,
                                event_senders,
                                next_event_id,
                            );
                            clients.fetch_sub(1, Ordering::AcqRel);
                        }));
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(15));
                    }
                    Err(_) => break,
                }
                let mut index = 0;
                while index < workers.len() {
                    if workers[index].is_finished() {
                        let _ = workers.swap_remove(index).join();
                    } else {
                        index += 1;
                    }
                }
            }
            for worker in workers {
                let _ = worker.join();
            }
        });
        Ok(Self {
            incoming,
            stop,
            clients,
            event_senders,
            listener: Some(listener),
            descriptor,
            descriptor_bytes,
        })
    }

    pub fn next(&self) -> Option<Call> {
        self.incoming.try_recv().ok()
    }

    pub fn clients(&self) -> usize {
        self.clients.load(Ordering::Acquire)
    }

    pub fn set_render_events(&self, client_id: u64, enabled: bool) {
        if let Ok(mut senders) = self.event_senders.lock() {
            if let Some((_, subscribed, _)) = senders.iter_mut().find(|(id, _, _)| *id == client_id)
            {
                *subscribed = enabled;
            }
        }
    }

    pub fn subscribed_clients(&self) -> usize {
        self.event_senders
            .lock()
            .map(|senders| {
                senders
                    .iter()
                    .filter(|(_, subscribed, _)| *subscribed)
                    .count()
            })
            .unwrap_or(0)
    }

    /// Broadcast a JSON-RPC notification to authenticated bridge clients.
    /// Full client queues are allowed to skip an intermediate progress event;
    /// the next state transition or status poll remains authoritative.
    pub fn broadcast_render_event(&self, event: &ezee_core::RenderJobEvent) {
        let line = serde_json::to_string(&protocol::render_job_progress_notification(event))
            .expect("render progress notification is serializable");
        let Ok(mut senders) = self.event_senders.lock() else {
            return;
        };
        senders.retain(|(_, subscribed, sender)| {
            !*subscribed
                || !matches!(
                    sender.try_send(line.clone()),
                    Err(TrySendError::Disconnected(_))
                )
        });
    }
}

impl Drop for AgentBridge {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(listener) = self.listener.take() {
            let _ = listener.join();
        }
        if fs::read(&self.descriptor).is_ok_and(|bytes| bytes == self.descriptor_bytes) {
            let _ = fs::remove_file(&self.descriptor);
        }
    }
}

fn read_packet(
    reader: &mut BufReader<TcpStream>,
    stop: &AtomicBool,
    initial_timeout: Option<Duration>,
) -> io::Result<Option<String>> {
    let mut packet = Vec::new();
    let mut deadline = initial_timeout.map(|timeout| Instant::now() + timeout);
    loop {
        if stop.load(Ordering::Acquire) || deadline.is_some_and(|end| Instant::now() > end) {
            return Ok(None);
        }
        let buffer = match reader.fill_buf() {
            Ok(buffer) => buffer,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                thread::sleep(Duration::from_millis(1));
                continue;
            }
            Err(error) => return Err(error),
        };
        if buffer.is_empty() {
            return Ok(None);
        }
        let newline = buffer.iter().position(|byte| *byte == b'\n');
        let count = newline.map_or(buffer.len(), |index| index + 1);
        if packet.len() + count > MAX_PACKET {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "agent packet exceeds 8 MiB",
            ));
        }
        packet.extend_from_slice(&buffer[..count]);
        reader.consume(count);
        if newline.is_some() {
            return String::from_utf8(packet)
                .map(Some)
                .map_err(io::Error::other);
        }
        deadline = Some(Instant::now() + PARTIAL_PACKET_TIMEOUT);
    }
}

fn serve_client(
    stream: TcpStream,
    token: &str,
    stop: &AtomicBool,
    sender: SyncSender<Call>,
    wake: Arc<dyn Fn() + Send + Sync>,
    event_senders: EventSenders,
    next_event_id: Arc<AtomicU64>,
) -> io::Result<()> {
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(Duration::from_millis(100)))?;
    let writer = Arc::new(Mutex::new(stream.try_clone()?));
    writer
        .lock()
        .map_err(|_| io::Error::other("bridge writer poisoned"))?
        .set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut reader = BufReader::new(stream);
    let Some(line) = read_packet(&mut reader, stop, Some(PARTIAL_PACKET_TIMEOUT))? else {
        return Ok(());
    };
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Hello {
        protocol: String,
        token: String,
    }
    let authenticated = serde_json::from_str::<Hello>(&line)
        .is_ok_and(|hello| hello.protocol == PROTOCOL && hello.token == token);
    if !authenticated {
        let mut writer = writer
            .lock()
            .map_err(|_| io::Error::other("bridge writer poisoned"))?;
        writer.write_all(b"{\"ok\":false,\"error\":\"authentication_failed\"}\n")?;
        return Ok(());
    }
    {
        let mut writer = writer
            .lock()
            .map_err(|_| io::Error::other("bridge writer poisoned"))?;
        writeln!(writer, "{}", json!({"ok":true,"protocol":PROTOCOL}))?;
    }
    let (event_sender, event_receiver) = mpsc::sync_channel(128);
    let event_id = next_event_id.fetch_add(1, Ordering::Relaxed);
    event_senders
        .lock()
        .map_err(|_| io::Error::other("bridge event registry poisoned"))?
        .push((event_id, false, event_sender));
    let event_writer = writer.clone();
    let event_stop = Arc::new(AtomicBool::new(false));
    let event_stop_thread = event_stop.clone();
    let event_thread = thread::spawn(move || {
        while !event_stop_thread.load(Ordering::Acquire) {
            let event = match event_receiver.recv_timeout(Duration::from_millis(100)) {
                Ok(event) => event,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            };
            let Ok(mut writer) = event_writer.lock() else {
                break;
            };
            if writeln!(writer, "{event}").is_err() || writer.flush().is_err() {
                break;
            }
        }
    });
    let _event_registration = ClientEventRegistration {
        event_senders: event_senders.clone(),
        event_id,
        stop: event_stop,
        thread: Some(event_thread),
    };
    'client: while let Some(line) = read_packet(&mut reader, stop, None)? {
        let (reply, response) = mpsc::sync_channel(1);
        match sender.try_send(Call {
            client_id: event_id,
            line: line.clone(),
            reply,
        }) {
            Ok(()) => wake(),
            Err(TrySendError::Full(_)) => {
                let mut writer = writer
                    .lock()
                    .map_err(|_| io::Error::other("bridge writer poisoned"))?;
                writeln!(
                    writer,
                    "{}",
                    reject(
                        &line,
                        "editor_busy",
                        "Editor request queue is full; inspect before retrying."
                    )
                )?;
                continue;
            }
            Err(TrySendError::Disconnected(_)) => break 'client,
        }
        loop {
            if stop.load(Ordering::Acquire) {
                break 'client;
            }
            match response.recv_timeout(Duration::from_millis(100)) {
                Ok(response) => {
                    let mut writer = writer
                        .lock()
                        .map_err(|_| io::Error::other("bridge writer poisoned"))?;
                    writeln!(writer, "{response}")?;
                    writer.flush()?;
                    break;
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break 'client,
            }
        }
    }
    Ok(())
}

pub fn reject(line: &str, code: &str, message: &str) -> String {
    let id = serde_json::from_str::<Value>(line)
        .ok()
        .and_then(|value| value.get("id").cloned())
        .unwrap_or(Value::Null);
    json!({"jsonrpc":"2.0","id":id,"error":{"code":-32000,
        "message":message,"data":{"code":code,"message":message}}})
    .to_string()
}

#[derive(Clone, Debug, Serialize)]
pub struct EditorState {
    pub dirty: bool,
    pub pending_drafts: bool,
    pub pending_document_action: bool,
    pub active_render_jobs: usize,
}

/// Run on the UI owner thread. Rendering is dispatched separately on a snapshot.
pub fn dispatch(scene: &mut Scene, line: &str, editor: &EditorState) -> String {
    dispatch_with_jobs(scene, line, editor, &ezee_core::RenderJobManager::default())
}

pub fn dispatch_with_jobs(
    scene: &mut Scene,
    line: &str,
    editor: &EditorState,
    render_jobs: &ezee_core::RenderJobManager,
) -> String {
    let request = serde_json::from_str::<protocol::Request>(line).ok();
    if let Some(request) = request
        .as_ref()
        .filter(|r| r.jsonrpc == "2.0" && (r.id.is_string() || r.id.is_number()))
    {
        let writes = matches!(
            request.method.as_str(),
            "command.execute"
                | "history.undo"
                | "history.redo"
                | "project.save"
                | "project.open"
                | "project.import_gltf"
                | "project.import_obj"
                | "command.log.save"
                | "command.log.replay"
        ) && !(matches!(
            request.method.as_str(),
            "command.execute" | "command.log.replay"
        ) && request.params.get("dry_run") == Some(&Value::Bool(true)));
        if writes && (editor.pending_drafts || editor.pending_document_action) {
            return reject(line, "ui_busy", "Apply or reset pending UI drafts and resolve document dialogs before agent writes.");
        }
        if request.method == "project.open" && editor.dirty {
            return reject(
                line,
                "document_dirty",
                "Save the current editor document before opening another project.",
            );
        }
    }
    let mut response =
        serde_json::to_value(protocol::handle_line_with_jobs(scene, line, render_jobs))
            .expect("serializable response");
    if let (Some(request), Some(result)) = (request, response.get_mut("result")) {
        if matches!(
            request.method.as_str(),
            "scene.inspect" | "scene.summary" | "scene.snapshot" | "protocol.describe"
        ) {
            result["editor"] = json!({"dirty":editor.dirty,"pending_drafts":editor.pending_drafts,
                "pending_document_action":editor.pending_document_action,"project_path":scene.project_path(),
                "active_render_jobs":editor.active_render_jobs,"shared_document":true,"render_uses_snapshot":true});
        }
        if request.method == "protocol.describe" {
            result["transport"] = json!("json-rpc-2.0-tcp-loopback");
        }
    }
    response.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ezee_core::Command;

    fn scene() -> Scene {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Bridge".into(),
                size: 2.0,
            })
            .unwrap();
        scene
    }

    struct TestConnection {
        stream: TcpStream,
        reader: BufReader<TcpStream>,
    }

    impl TestConnection {
        fn connect(path: &Path) -> Self {
            let descriptor: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
            let address = ("127.0.0.1", descriptor["port"].as_u64().unwrap() as u16);
            let mut stream = TcpStream::connect(address).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            writeln!(
                stream,
                "{}",
                json!({"protocol": PROTOCOL, "token": descriptor["token"]})
            )
            .unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut hello = String::new();
            reader.read_line(&mut hello).unwrap();
            assert_eq!(serde_json::from_str::<Value>(&hello).unwrap()["ok"], true);
            Self { stream, reader }
        }

        fn call(
            &mut self,
            bridge: &AgentBridge,
            scene: &mut Scene,
            state: &EditorState,
            request: Value,
        ) -> Value {
            writeln!(self.stream, "{request}").unwrap();
            let deadline = Instant::now() + Duration::from_secs(3);
            let call = loop {
                if let Some(call) = bridge.next() {
                    break call;
                }
                assert!(
                    Instant::now() < deadline,
                    "UI owner did not receive request"
                );
                thread::sleep(Duration::from_millis(5));
            };
            call.reply.send(dispatch(scene, &call.line, state)).unwrap();
            let mut response = String::new();
            self.reader.read_line(&mut response).unwrap();
            let response: Value = serde_json::from_str(&response).unwrap();
            assert_eq!(response["id"], request["id"]);
            response
        }
    }

    #[test]
    fn malformed_authenticated_packet_releases_event_registration_and_client_slot() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("agent.json");
        let bridge = AgentBridge::bind(&path, || {}).unwrap();
        let mut client = TestConnection::connect(&path);
        let deadline = Instant::now() + Duration::from_secs(3);
        while bridge.event_senders.lock().unwrap().is_empty() {
            assert!(
                Instant::now() < deadline,
                "client event registration did not appear"
            );
            thread::sleep(Duration::from_millis(5));
        }
        // After authentication this read error used to bypass the footer that
        // removed the subscription and stopped its writer thread.
        client.stream.write_all(b"\xff\n").unwrap();
        while bridge.clients() != 0 || !bridge.event_senders.lock().unwrap().is_empty() {
            assert!(
                Instant::now() < deadline,
                "malformed client registration or thread leaked"
            );
            thread::sleep(Duration::from_millis(5));
        }
        let mut eof = String::new();
        assert_eq!(client.reader.read_line(&mut eof).unwrap(), 0);
        assert!(
            bridge.next().is_none(),
            "malformed input reached the UI owner"
        );
    }

    #[test]
    fn socket_clients_recover_after_native_draft_conflict_and_replay_only_committed_edits() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("agent.json");
        let bridge = AgentBridge::bind(&path, || {}).unwrap();
        let mut first = TestConnection::connect(&path);
        let mut second = TestConnection::connect(&path);
        // Match reopening the native file: exact content, fresh session history.
        let mut scene: Scene =
            serde_json::from_value(serde_json::to_value(scene()).unwrap()).unwrap();
        let base_journal_entries = scene.command_log_file().unwrap().entries.len();
        let mut state = EditorState {
            dirty: false,
            pending_drafts: false,
            pending_document_action: false,
            active_render_jobs: 0,
        };
        let mut next_id = 0;
        let mut request = |method: &str, params: Value| {
            next_id += 1;
            json!({"jsonrpc":"2.0","id":next_id,"method":method,"params":params})
        };
        let original = first.call(
            &bridge,
            &mut scene,
            &state,
            request("scene.inspect", json!({})),
        );
        let same = second.call(
            &bridge,
            &mut scene,
            &state,
            request("scene.inspect", json!({})),
        );
        assert_eq!(original["result"], same["result"]);
        let original_content = serde_json::to_value(&scene).unwrap();
        let original_log = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let guard = json!({"project_id":scene.project_id,"expected_revision":scene.revision});
        let mut edit = json!({"project_id":guard["project_id"],"expected_revision":guard["expected_revision"],
            "commands":[{"command":"scene.rename","args":{"object_id":1,"name":"Agent edit"}}],
            "origin":{"client":"socket-agent","action":"conflict-recovery"}});
        let mut preview = crate::operation_panel::ModelingPreview::default();
        preview.update(
            &scene,
            Some(Command::Transform {
                object_id: ezee_core::ObjectId(1),
                transform: ezee_core::Transform {
                    translation: [10.0, 0.0, 0.0],
                    ..Default::default()
                },
            }),
            false,
        );
        assert_ne!(
            preview.scene.as_ref().unwrap().digest().unwrap(),
            scene.digest().unwrap()
        );

        for (drafts, dialog) in [(true, false), (false, true), (true, true)] {
            state.pending_drafts = drafts;
            state.pending_document_action = dialog;
            let read = first.call(
                &bridge,
                &mut scene,
                &state,
                request("scene.snapshot", json!({"target":"source"})),
            );
            assert_eq!(
                read["result"]["summary"]["digest"],
                original["result"]["digest"]
            );
            assert_eq!(read["result"]["editor"]["pending_drafts"], drafts);
            assert_eq!(read["result"]["editor"]["pending_document_action"], dialog);
            let blocked = first.call(
                &bridge,
                &mut scene,
                &state,
                request("command.execute", edit.clone()),
            );
            assert_eq!(blocked["error"]["data"]["code"], "ui_busy");
            edit["dry_run"] = json!(true);
            let dry = second.call(
                &bridge,
                &mut scene,
                &state,
                request("command.execute", edit.clone()),
            );
            assert!(dry.get("error").is_none(), "{dry}");
            assert_eq!(dry["result"]["dry_run"], true);
            assert_eq!(dry["result"]["revision"], original["result"]["revision"]);
            edit["dry_run"] = json!(false);
            assert_eq!(serde_json::to_value(&scene).unwrap(), original_content);
            assert_eq!(
                serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
                original_log
            );
        }
        state.pending_drafts = false;
        state.pending_document_action = false;
        // The owner commits the human draft before an agent can retry. Clearing
        // ui_busy alone must not make the original optimistic guard current.
        scene
            .execute_batch_from(
                scene.project_id,
                scene.revision,
                vec![Command::Rename {
                    object_id: ezee_core::ObjectId(1),
                    name: "Owner committed edit".into(),
                }],
                false,
                ezee_core::CommandOrigin::new("native-owner", "commit-draft"),
            )
            .unwrap();
        state.dirty = true;
        let after_owner = serde_json::to_value(&scene).unwrap();
        let owner_log = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let stale = first.call(
            &bridge,
            &mut scene,
            &state,
            request("command.execute", edit.clone()),
        );
        assert_eq!(stale["error"]["data"]["code"], "revision_conflict");
        assert_eq!(serde_json::to_value(&scene).unwrap(), after_owner);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            owner_log
        );
        let rediscovered = first.call(
            &bridge,
            &mut scene,
            &state,
            request("scene.snapshot", json!({"target":"source"})),
        );
        edit["expected_revision"] = rediscovered["result"]["summary"]["revision"].clone();
        let applied = first.call(
            &bridge,
            &mut scene,
            &state,
            request("command.execute", edit),
        );
        assert!(applied.get("error").is_none(), "{applied}");
        let committed = scene.digest().unwrap();
        assert_eq!(
            scene.object(ezee_core::ObjectId(1)).unwrap().name,
            "Agent edit"
        );
        for method in ["history.undo", "history.redo"] {
            let history_guard =
                json!({"project_id":scene.project_id,"expected_revision":scene.revision});
            let response = second.call(&bridge, &mut scene, &state, request(method, history_guard));
            assert!(response.get("error").is_none(), "{response}");
        }
        assert_eq!(scene.digest().unwrap(), committed);
        let journal_response = first.call(
            &bridge,
            &mut scene,
            &state,
            request("command.log", json!({})),
        );
        let journal: ezee_core::CommandLogFile =
            serde_json::from_value(journal_response["result"].clone()).unwrap();
        assert_eq!(
            journal.entries.len(),
            base_journal_entries + 4,
            "rejected edits and dry runs must not be journaled"
        );
        assert_eq!(
            journal.entries[base_journal_entries].origin.client,
            "native-owner"
        );
        assert_eq!(
            journal.entries[base_journal_entries + 1].origin.client,
            "socket-agent"
        );
        let replayed = journal.replay().unwrap();
        assert_eq!(
            serde_json::to_value(&replayed).unwrap(),
            serde_json::to_value(&scene).unwrap()
        );
        assert_eq!(replayed.digest().unwrap(), committed);
    }

    #[test]
    fn compact_reads_during_native_previews_and_dialogs_use_committed_scene_and_keep_history() {
        let mut scene = scene();
        let before = scene.summary().unwrap();
        let history = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let mut preview = crate::operation_panel::ModelingPreview::default();
        preview.update(
            &scene,
            Some(Command::Transform {
                object_id: ezee_core::ObjectId(1),
                transform: ezee_core::Transform {
                    translation: [100.0, 20.0, -50.0],
                    ..Default::default()
                },
            }),
            false,
        );
        assert_ne!(
            preview.scene.as_ref().unwrap().digest().unwrap(),
            scene.digest().unwrap()
        );
        for method in ["scene.summary", "scene.snapshot"] {
            let line = json!({"jsonrpc":"2.0","id":1,"method":method,"params":{}}).to_string();
            let expected = serde_json::to_value(protocol::handle_line(&mut scene, &line)).unwrap();
            assert!(expected.get("error").is_none(), "{expected}");
            for (drafts, dialog) in [(true, false), (false, true), (true, true)] {
                let editor = EditorState {
                    dirty: true,
                    pending_drafts: drafts,
                    pending_document_action: dialog,
                    active_render_jobs: 1,
                };
                let mut response: Value =
                    serde_json::from_str(&dispatch(&mut scene, &line, &editor)).unwrap();
                assert!(response.get("error").is_none(), "{response}");
                assert_eq!(response["result"]["editor"]["pending_drafts"], drafts);
                assert_eq!(
                    response["result"]["editor"]["pending_document_action"],
                    dialog
                );
                assert_eq!(response["result"]["editor"]["shared_document"], true);
                response["result"].as_object_mut().unwrap().remove("editor");
                assert_eq!(
                    response, expected,
                    "{method} included uncommitted preview state"
                );
                assert_eq!(scene.summary().unwrap(), before);
                assert_eq!(
                    serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
                    history
                );
            }
        }
    }

    #[test]
    fn journal_replay_respects_draft_and_dialog_guards_and_keeps_reads_and_dry_runs() {
        // Reopen an exact snapshot to begin a fresh session history.
        let mut base: Scene =
            serde_json::from_value(serde_json::to_value(scene()).unwrap()).unwrap();
        let mut source = base.clone();
        source
            .execute(Command::Rename {
                object_id: ezee_core::ObjectId(1),
                name: "Journal edit".into(),
            })
            .unwrap();
        let journal = source.command_log_file().unwrap();
        let before = base.summary().unwrap();
        let mut state = EditorState {
            dirty: false,
            pending_drafts: true,
            pending_document_action: false,
            active_render_jobs: 0,
        };
        let mut request = json!({"jsonrpc":"2.0","id":1,"method":"command.log.replay","params":{
            "project_id":base.project_id,"expected_revision":base.revision,"log":journal}});
        for dialog in [false, true] {
            state.pending_drafts = !dialog;
            state.pending_document_action = dialog;
            let response: Value =
                serde_json::from_str(&dispatch(&mut base, &request.to_string(), &state)).unwrap();
            assert_eq!(response["error"]["data"]["code"], "ui_busy");
            request["params"]["dry_run"] = json!(true);
            let preview: Value =
                serde_json::from_str(&dispatch(&mut base, &request.to_string(), &state)).unwrap();
            assert!(preview.get("error").is_none(), "{preview}");
            assert_eq!(preview["result"]["revision"], before["revision"]);
            assert_eq!(base.summary().unwrap(), before);
            request["params"]["dry_run"] = json!(false);
            let read = json!({"jsonrpc":"2.0","id":2,"method":"command.log"});
            let response: Value =
                serde_json::from_str(&dispatch(&mut base, &read.to_string(), &state)).unwrap();
            assert_eq!(response["result"]["entries"], json!([]));
        }
        state.pending_drafts = false;
        state.pending_document_action = false;
        let applied: Value =
            serde_json::from_str(&dispatch(&mut base, &request.to_string(), &state)).unwrap();
        assert!(applied.get("error").is_none(), "{applied}");
        assert_eq!(base.summary().unwrap(), source.summary().unwrap());
    }

    #[test]
    fn draft_and_dialog_guards_preserve_live_content_and_allow_reads_and_dry_runs() {
        let mut scene = scene();
        let before = scene.summary().unwrap();
        let mut state = EditorState {
            dirty: true,
            pending_drafts: true,
            pending_document_action: false,
            active_render_jobs: 0,
        };
        let inspect = json!({"jsonrpc":"2.0","id":1,"method":"scene.inspect"}).to_string();
        let read: Value = serde_json::from_str(&dispatch(&mut scene, &inspect, &state)).unwrap();
        assert_eq!(read["result"]["editor"]["shared_document"], true);
        assert_eq!(read["result"]["editor"]["pending_drafts"], true);
        for method in [
            "command.execute",
            "history.undo",
            "history.redo",
            "project.save",
            "project.open",
            "project.import_gltf",
            "project.import_obj",
            "command.log.save",
        ] {
            let line = json!({"jsonrpc":"2.0","id":2,"method":method,"params":{}}).to_string();
            let rejected: Value =
                serde_json::from_str(&dispatch(&mut scene, &line, &state)).unwrap();
            assert_eq!(rejected["error"]["data"]["code"], "ui_busy");
        }
        let line = json!({"jsonrpc":"2.0","id":3,"method":"command.execute","params":{
            "project_id":scene.project_id,"expected_revision":scene.revision,"dry_run":true,
            "commands":[{"command":"scene.create_cube","args":{"name":"Preview","size":2.0}}]}})
        .to_string();
        let preview: Value = serde_json::from_str(&dispatch(&mut scene, &line, &state)).unwrap();
        assert!(preview.get("error").is_none());
        state.pending_drafts = false;
        state.pending_document_action = true;
        let undo = json!({"jsonrpc":"2.0","id":4,"method":"history.undo","params":{}}).to_string();
        assert_eq!(
            serde_json::from_str::<Value>(&dispatch(&mut scene, &undo, &state)).unwrap()["error"]
                ["data"]["code"],
            "ui_busy"
        );
        state.pending_document_action = false;
        let open = json!({"jsonrpc":"2.0","id":5,"method":"project.open","params":{}}).to_string();
        assert_eq!(
            serde_json::from_str::<Value>(&dispatch(&mut scene, &open, &state)).unwrap()["error"]
                ["data"]["code"],
            "document_dirty"
        );
        assert_eq!(scene.summary().unwrap(), before);
    }

    #[test]
    fn real_socket_authentication_owner_dispatch_collision_and_shutdown() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("agent.json");
        let bridge = AgentBridge::bind(&path, || {}).unwrap();
        assert!(AgentBridge::bind(&path, || {}).is_err());
        let descriptor: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let address = ("127.0.0.1", descriptor["port"].as_u64().unwrap() as u16);
        let mut wrong = TcpStream::connect(address).unwrap();
        wrong
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        writeln!(wrong, "{}", json!({"protocol": PROTOCOL, "token":"wrong"})).unwrap();
        let mut rejected = String::new();
        BufReader::new(wrong).read_line(&mut rejected).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&rejected).unwrap()["ok"],
            false
        );
        let mut stream = TcpStream::connect(address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        writeln!(
            stream,
            "{}",
            json!({"protocol": PROTOCOL, "token": descriptor["token"]})
        )
        .unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut hello = String::new();
        reader.read_line(&mut hello).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&hello).unwrap()["ok"], true);
        writeln!(
            stream,
            "{}",
            json!({"jsonrpc":"2.0","id":1,"method":"scene.inspect"})
        )
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        let call = loop {
            if let Some(call) = bridge.next() {
                break call;
            }
            assert!(
                Instant::now() < deadline,
                "UI queue did not receive request"
            );
            thread::sleep(Duration::from_millis(5));
        };
        let mut scene = scene();
        call.reply
            .send(dispatch(
                &mut scene,
                &call.line,
                &EditorState {
                    dirty: false,
                    pending_drafts: false,
                    pending_document_action: false,
                    active_render_jobs: 0,
                },
            ))
            .unwrap();
        let mut response = String::new();
        reader.read_line(&mut response).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&response).unwrap()["result"]["objects"][0]["name"],
            "Bridge"
        );
        writeln!(
            stream,
            "{}",
            json!({"jsonrpc":"2.0","id":2,"method":"render.job.subscribe","params":{}})
        )
        .unwrap();
        let subscription = loop {
            if let Some(call) = bridge.next() {
                break call;
            }
            assert!(
                Instant::now() < deadline,
                "UI queue did not receive subscription"
            );
            thread::sleep(Duration::from_millis(5));
        };
        bridge.set_render_events(subscription.client_id, true);
        subscription
            .reply
            .send(dispatch(
                &mut scene,
                &subscription.line,
                &EditorState {
                    dirty: false,
                    pending_drafts: false,
                    pending_document_action: false,
                    active_render_jobs: 0,
                },
            ))
            .unwrap();
        let mut subscription_response = String::new();
        reader.read_line(&mut subscription_response).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&subscription_response).unwrap()["result"]["subscribed"],
            true
        );
        bridge.broadcast_render_event(&ezee_core::RenderJobEvent {
            status: ezee_core::RenderJobStatus {
                job_id: uuid::Uuid::new_v4(),
                kind: ezee_core::RenderJobKind::Still,
                project_id: scene.project_id,
                revision: scene.revision,
                state: ezee_core::RenderJobState::Running,
                camera: scene.render_settings.camera.clone(),
                samples: 1,
                width: 2,
                completed_rows: 1,
                total_rows: 2,
                completed_frames: 0,
                total_frames: 1,
                progress: 0.5,
                cancel_requested: false,
                result: None,
                error: None,
            },
        });
        let mut notification = String::new();
        reader.read_line(&mut notification).unwrap();
        let notification: Value = serde_json::from_str(&notification).unwrap();
        assert_eq!(notification["method"], "render.job.progress");
        assert_eq!(notification["params"]["status"]["progress"], 0.5);
        drop(bridge);
        assert!(!path.exists());
        let mut eof = String::new();
        assert_eq!(reader.read_line(&mut eof).unwrap(), 0);
    }
}
