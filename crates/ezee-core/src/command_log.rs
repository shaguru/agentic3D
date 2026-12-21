//! Session command journals. Project snapshots exclude history and journal data.
use crate::{Command, EzeeError, Result, Scene, COMMAND_REGISTRY_VERSION, CURRENT_SCHEMA_VERSION};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{io::Write, path::Path};

pub const COMMAND_LOG_FORMAT: &str = "ezee.command-log";
pub const COMMAND_LOG_VERSION: u32 = 1;

/// Attribution supplied by the caller, not an authenticated identity.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommandOrigin {
    pub client: String,
    pub action: String,
}

impl CommandOrigin {
    pub fn new(client: impl Into<String>, action: impl Into<String>) -> Self {
        Self {
            client: client.into(),
            action: action.into(),
        }
    }

    pub(crate) fn validate(&self) -> Result<()> {
        for (name, value, limit) in [("client", &self.client, 128), ("action", &self.action, 256)] {
            if value.trim().is_empty() || value.len() > limit || value.chars().any(char::is_control)
            {
                return Err(EzeeError::InvalidArgument(format!(
                    "origin.{name} must contain 1–{limit} bytes without control characters"
                )));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum CommandLogOperation {
    Execute { commands: Vec<Command> },
    Undo,
    Redo,
}

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommandLogEntry {
    pub sequence: u64,
    pub origin: CommandOrigin,
    pub revision_before: u64,
    pub revision_after: u64,
    pub digest_before: String,
    pub digest_after: String,
    /// Hashes of the complete persisted state, including allocation watermarks.
    pub state_before: String,
    pub state_after: String,
    pub operation: CommandLogOperation,
}

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommandLogFile {
    pub format: String,
    pub version: u32,
    pub application_version: String,
    pub project_schema_version: u32,
    pub command_registry_version: u32,
    /// Full starting project snapshot, with no undo stack or nested journal.
    pub base: Value,
    pub entries: Vec<CommandLogEntry>,
    pub final_revision: u64,
    pub final_digest: String,
    pub final_state: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CommandLogReplay {
    #[schemars(with = "String")]
    pub project_id: uuid::Uuid,
    /// Live revision (unchanged during a dry run).
    pub revision: u64,
    pub digest: String,
    pub dry_run: bool,
    pub entries: usize,
    pub predicted_revision: u64,
    pub predicted_digest: String,
}

impl CommandLogFile {
    /// Reconstruct a separate scene, verifying every event before returning it.
    pub fn replay(&self) -> Result<Scene> {
        self.validate_versions()?;
        let mut scene: Scene = serde_json::from_value(self.base.clone())?;
        scene.validate()?;
        for (index, entry) in self.entries.iter().enumerate() {
            if entry.sequence != index as u64
                || entry.revision_before != scene.revision
                || entry.revision_before.checked_add(1) != Some(entry.revision_after)
                || entry.digest_before != scene.digest()?
                || entry.state_before != scene.state_digest()?
            {
                return Err(log_error(format!(
                    "entry {index} does not match its starting state"
                )));
            }
            match &entry.operation {
                CommandLogOperation::Execute { commands } => {
                    scene.execute_batch_from(
                        scene.project_id,
                        scene.revision,
                        commands.clone(),
                        false,
                        entry.origin.clone(),
                    )?;
                }
                CommandLogOperation::Undo => {
                    scene.undo_from(entry.origin.clone())?;
                }
                CommandLogOperation::Redo => {
                    scene.redo_from(entry.origin.clone())?;
                }
            }
            if entry.revision_after != scene.revision
                || entry.digest_after != scene.digest()?
                || entry.state_after != scene.state_digest()?
            {
                return Err(log_error(format!(
                    "entry {index} produced a different result"
                )));
            }
        }
        if self.final_revision != scene.revision
            || self.final_digest != scene.digest()?
            || self.final_state != scene.state_digest()?
        {
            return Err(log_error("final state does not match the journal"));
        }
        Ok(scene)
    }

    fn validate_versions(&self) -> Result<()> {
        if self.format != COMMAND_LOG_FORMAT || self.version != COMMAND_LOG_VERSION {
            return Err(log_error("unsupported command-log format or version"));
        }
        if self.project_schema_version != CURRENT_SCHEMA_VERSION
            || self.base.get("schema_version").and_then(Value::as_u64)
                != Some(u64::from(CURRENT_SCHEMA_VERSION))
            || self.command_registry_version != COMMAND_REGISTRY_VERSION
            || self.application_version != env!("CARGO_PKG_VERSION")
        {
            return Err(log_error("command log requires matching application, project schema, and command registry versions"));
        }
        Ok(())
    }

    /// Atomic export, refusing an existing target unless explicitly requested.
    pub fn save(&self, path: impl AsRef<Path>, overwrite: bool) -> Result<()> {
        let path = path.as_ref();
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        // Materialize through `Value` so the on-disk JSON is byte/number
        // compatible with the JSON-RPC `command.log` response.
        let value = serde_json::to_value(self)?;
        serde_json::to_writer_pretty(&mut tmp, &value)?;
        tmp.flush()?;
        tmp.as_file().sync_all()?;
        if overwrite {
            tmp.persist(path)
        } else {
            tmp.persist_noclobber(path)
        }
        .map_err(|e| EzeeError::Io(e.error))?;
        Ok(())
    }
}

impl Scene {
    /// Session journal; a reopened project begins a new journal with no events.
    pub fn command_log_file(&self) -> Result<CommandLogFile> {
        let base = match &self.command_log_base {
            Some(base) => base.clone(),
            None => match &self.command_log_base_scene {
                Some(base) => serde_json::to_value(base.as_ref())?,
                None => serde_json::to_value(self)?,
            },
        };
        Ok(CommandLogFile {
            format: COMMAND_LOG_FORMAT.into(),
            version: COMMAND_LOG_VERSION,
            application_version: env!("CARGO_PKG_VERSION").into(),
            project_schema_version: CURRENT_SCHEMA_VERSION,
            command_registry_version: COMMAND_REGISTRY_VERSION,
            base,
            entries: self.command_log.clone(),
            final_revision: self.revision,
            final_digest: self.digest()?,
            final_state: self.state_digest()?,
        })
    }

    pub fn save_command_log(
        &self,
        path: impl AsRef<Path>,
        overwrite: bool,
    ) -> Result<CommandLogFile> {
        let log = self.command_log_file()?;
        log.save(path, overwrite)?;
        Ok(log)
    }

    /// Apply only to the exact starting snapshot with an empty session history.
    /// Candidate evaluation is atomic; transaction boundaries and undo survive.
    pub fn replay_command_log(
        &mut self,
        log: &CommandLogFile,
        dry_run: bool,
    ) -> Result<CommandLogReplay> {
        log.validate_versions()?;
        let base: Scene = serde_json::from_value(log.base.clone())?;
        base.validate()?;
        if self.can_undo()
            || self.can_redo()
            || !self.command_log.is_empty()
            || self.state_digest()? != base.state_digest()?
        {
            return Err(log_error("replay target must be the exact starting project snapshot in a fresh session; use CLI replay to reconstruct a separate project"));
        }
        let mut candidate = log.replay()?;
        candidate.set_replay_path(self.project_path());
        let result = CommandLogReplay {
            project_id: self.project_id,
            revision: if dry_run {
                self.revision
            } else {
                candidate.revision
            },
            digest: if dry_run {
                self.digest()?
            } else {
                candidate.digest()?
            },
            dry_run,
            entries: log.entries.len(),
            predicted_revision: candidate.revision,
            predicted_digest: candidate.digest()?,
        };
        if !dry_run {
            *self = candidate;
        }
        Ok(result)
    }
}

fn log_error(message: impl Into<String>) -> EzeeError {
    EzeeError::CommandLog(message.into())
}
