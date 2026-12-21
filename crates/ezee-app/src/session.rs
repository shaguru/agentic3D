//! Native session state: persisted preferences and explicit document replacement.
use crate::keymap::{BindingOverride, MouseNavigationConfig};
use crate::snapping::SnapSettings;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs, io,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const DEFAULT_AUTOSAVE_INTERVAL_SECONDS: u64 = 120;
const MIN_AUTOSAVE_INTERVAL_SECONDS: u64 = 5;
const MAX_AUTOSAVE_INTERVAL_SECONDS: u64 = 3600;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    pub schema_version: u32,
    pub keymap_preset: String,
    #[serde(default = "default_autosave_enabled")]
    pub autosave_enabled: bool,
    #[serde(default = "default_autosave_interval_seconds")]
    pub autosave_interval_seconds: u64,
    /// Optional in schema-1 files written before snapping preferences existed.
    #[serde(default)]
    pub snap: SnapSettings,
}

fn default_autosave_enabled() -> bool {
    true
}

fn default_autosave_interval_seconds() -> u64 {
    DEFAULT_AUTOSAVE_INTERVAL_SECONDS
}

impl Preferences {
    pub fn new(keymap_preset: &str) -> Self {
        Self {
            schema_version: 1,
            keymap_preset: keymap_preset.into(),
            autosave_enabled: default_autosave_enabled(),
            autosave_interval_seconds: default_autosave_interval_seconds(),
            snap: SnapSettings::default(),
        }
    }

    pub fn with_autosave(mut self, enabled: bool, interval_seconds: u64) -> Self {
        self.autosave_enabled = enabled;
        self.autosave_interval_seconds = interval_seconds;
        self
    }

    pub fn with_snap(mut self, snap: SnapSettings) -> Self {
        self.snap = snap;
        self
    }

    pub fn load(path: &Path) -> io::Result<Option<Self>> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let prefs: Self = serde_json::from_slice(&bytes)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        prefs.validate(io::ErrorKind::InvalidData)?;
        Ok(Some(prefs))
    }

    fn validate(&self, kind: io::ErrorKind) -> io::Result<()> {
        if self.schema_version != 1
            || !["max", "blender", "maya", "ezee"].contains(&self.keymap_preset.as_str())
            || !(MIN_AUTOSAVE_INTERVAL_SECONDS..=MAX_AUTOSAVE_INTERVAL_SECONDS)
                .contains(&self.autosave_interval_seconds)
        {
            return Err(io::Error::new(
                kind,
                "unsupported settings version, keymap preset or autosave interval",
            ));
        }
        self.snap
            .validate()
            .map_err(|error| io::Error::new(kind, error))
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        // Validate before creating directories, backups or temporary files.
        self.validate(io::ErrorKind::InvalidInput)?;
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        tmp.write_all(&serde_json::to_vec_pretty(self).map_err(io::Error::other)?)?;
        tmp.as_file().sync_all()?;
        if path.exists() {
            let mut backup = path.as_os_str().to_os_string();
            backup.push(".bak");
            fs::copy(path, Path::new(&backup))?;
        }
        tmp.persist(path).map_err(|e| e.error)?;
        Ok(())
    }
}

pub fn preferences_path() -> Option<PathBuf> {
    if cfg!(target_os = "windows") {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|p| p.join("EZEE3D/settings.json"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
            .map(|p| p.join("ezee3d/settings.json"))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryMetadata {
    pub schema_version: u32,
    pub project_id: String,
    pub source_path: Option<String>,
    pub digest: String,
    pub saved_at_unix_seconds: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoveryCandidate {
    pub project_path: PathBuf,
    pub metadata_path: PathBuf,
    pub metadata: RecoveryMetadata,
}

#[derive(Debug)]
pub struct AutosaveManager {
    enabled: bool,
    interval: Duration,
    directory: Option<PathBuf>,
    last_attempt: Instant,
    last_digest: Option<String>,
}

impl AutosaveManager {
    pub fn new(enabled: bool, interval_seconds: u64, preferences_path: Option<&Path>) -> Self {
        let settings_path = preferences_path.map(Path::to_path_buf);
        Self {
            enabled,
            interval: Duration::from_secs(
                interval_seconds
                    .clamp(MIN_AUTOSAVE_INTERVAL_SECONDS, MAX_AUTOSAVE_INTERVAL_SECONDS),
            ),
            directory: settings_path
                .as_deref()
                .and_then(Path::parent)
                .map(|parent| parent.join("recovery")),
            last_attempt: Instant::now(),
            last_digest: None,
        }
    }

    pub fn settings(&self) -> (bool, u64) {
        (self.enabled, self.interval.as_secs())
    }

    pub fn configure(&mut self, enabled: bool, interval_seconds: u64) {
        self.enabled = enabled;
        self.interval = Duration::from_secs(
            interval_seconds.clamp(MIN_AUTOSAVE_INTERVAL_SECONDS, MAX_AUTOSAVE_INTERVAL_SECONDS),
        );
    }

    pub fn directory(&self) -> Option<&Path> {
        self.directory.as_deref()
    }

    pub fn due(&self, dirty: bool, now: Instant) -> bool {
        self.enabled && dirty && now.duration_since(self.last_attempt) >= self.interval
    }

    pub fn tick(
        &mut self,
        scene: &ezee_core::Scene,
        source_path: Option<&Path>,
        dirty: bool,
    ) -> io::Result<Option<RecoveryCandidate>> {
        let now = Instant::now();
        if !self.due(dirty, now) {
            return Ok(None);
        }
        self.last_attempt = now;
        self.write(scene, source_path)
    }

    pub fn write_now(
        &mut self,
        scene: &ezee_core::Scene,
        source_path: Option<&Path>,
    ) -> io::Result<RecoveryCandidate> {
        self.last_attempt = Instant::now();
        self.write(scene, source_path)?.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "autosave recovery directory is unavailable",
            )
        })
    }

    fn write(
        &mut self,
        scene: &ezee_core::Scene,
        source_path: Option<&Path>,
    ) -> io::Result<Option<RecoveryCandidate>> {
        let Some(directory) = self.directory.as_deref() else {
            return Ok(None);
        };
        let digest = scene.digest().map_err(io::Error::other)?;
        if self.last_digest.as_deref() == Some(digest.as_str()) {
            return Ok(None);
        }
        // A cleanly saved source can outlive its recovery copy (for example
        // after a previous process was killed between the project write and
        // recovery cleanup). In that case the recovery copy is redundant and
        // must not be offered as a crash candidate.
        if source_has_digest(source_path, scene, &digest) {
            self.last_digest = Some(digest);
            self.clear_scene(scene)?;
            return Ok(None);
        }
        fs::create_dir_all(directory)?;
        let stem = format!("{}.autosave", scene.project_id);
        let project_path = directory.join(format!("{stem}.ezee"));
        let metadata_path = directory.join(format!("{stem}.json"));
        scene.save(&project_path).map_err(io::Error::other)?;
        remove_recovery_backup(&project_path)?;
        let metadata = RecoveryMetadata {
            schema_version: 1,
            project_id: scene.project_id.to_string(),
            source_path: source_path.map(|path| path.to_string_lossy().into_owned()),
            digest,
            saved_at_unix_seconds: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        };
        let bytes = serde_json::to_vec_pretty(&metadata).map_err(io::Error::other)?;
        let mut tmp = tempfile::NamedTempFile::new_in(directory)?;
        tmp.write_all(&bytes)?;
        tmp.as_file().sync_all()?;
        tmp.persist(&metadata_path).map_err(|error| error.error)?;
        self.last_digest = Some(metadata.digest.clone());
        Ok(Some(RecoveryCandidate {
            project_path,
            metadata_path,
            metadata,
        }))
    }

    pub fn clear_scene(&self, scene: &ezee_core::Scene) -> io::Result<()> {
        let Some(directory) = self.directory.as_deref() else {
            return Ok(());
        };
        let stem = format!("{}.autosave", scene.project_id);
        for path in [
            directory.join(format!("{stem}.ezee")),
            directory.join(format!("{stem}.json")),
        ] {
            match fs::remove_file(path) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        remove_recovery_backup(&directory.join(format!("{stem}.ezee")))?;
        Ok(())
    }
}

fn recovery_backup_path(project_path: &Path) -> PathBuf {
    let mut backup = project_path.as_os_str().to_os_string();
    backup.push(".bak");
    PathBuf::from(backup)
}

fn remove_recovery_backup(project_path: &Path) -> io::Result<()> {
    match fs::remove_file(recovery_backup_path(project_path)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn source_has_digest(source_path: Option<&Path>, scene: &ezee_core::Scene, digest: &str) -> bool {
    let Some(source_path) = source_path.filter(|path| path.exists()) else {
        return false;
    };
    let Ok(source) = ezee_core::Scene::open(source_path) else {
        return false;
    };
    source.project_id == scene.project_id && source.digest().ok().as_deref() == Some(digest)
}

pub fn discover_recovery(directory: Option<&Path>) -> io::Result<Vec<RecoveryCandidate>> {
    let Some(directory) = directory else {
        return Ok(Vec::new());
    };
    let mut candidates = Vec::new();
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(candidates),
        Err(error) => return Err(error),
    };
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        let is_metadata = path.extension().and_then(|extension| extension.to_str()) == Some("json")
            && path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(".autosave.json"));
        if !is_metadata {
            continue;
        }
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(_) => continue,
        };
        let metadata: RecoveryMetadata = match serde_json::from_slice::<RecoveryMetadata>(&bytes) {
            Ok(metadata) if metadata.schema_version == 1 => metadata,
            _ => continue,
        };
        let project_path = path.with_extension("ezee");
        if !project_path.exists() {
            continue;
        }
        let Ok(scene) = ezee_core::Scene::open(&project_path) else {
            continue;
        };
        if scene.project_id.to_string() != metadata.project_id
            || scene.digest().ok().as_deref() != Some(metadata.digest.as_str())
        {
            continue;
        }
        // A matching saved source means this pair is stale, even though the
        // recovery file itself is internally consistent. Do not show a
        // recovery prompt after a successful save followed by a crash.
        if source_has_digest(
            metadata.source_path.as_deref().map(Path::new),
            &scene,
            &metadata.digest,
        ) {
            continue;
        }
        candidates.push(RecoveryCandidate {
            project_path,
            metadata_path: path,
            metadata,
        });
    }
    candidates.sort_by(|left, right| {
        right
            .metadata
            .saved_at_unix_seconds
            .cmp(&left.metadata.saved_at_unix_seconds)
    });
    Ok(candidates)
}

pub fn remove_recovery(candidate: &RecoveryCandidate) -> io::Result<()> {
    for path in [&candidate.project_path, &candidate.metadata_path] {
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    remove_recovery_backup(&candidate.project_path)?;
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeymapOverrides {
    pub schema_version: u32,
    pub profiles: BTreeMap<String, Vec<BindingOverride>>,
    #[serde(default)]
    pub mouse_navigation: BTreeMap<String, MouseNavigationConfig>,
}

impl Default for KeymapOverrides {
    fn default() -> Self {
        Self {
            schema_version: 1,
            profiles: BTreeMap::new(),
            mouse_navigation: BTreeMap::new(),
        }
    }
}

impl KeymapOverrides {
    pub fn load(path: &Path) -> io::Result<Option<Self>> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let overrides: Self = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
        if overrides.schema_version != 1 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unsupported keymap override version",
            ));
        }
        for (profile, config) in &overrides.mouse_navigation {
            config.validate().map_err(|error| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("invalid mouse navigation for {profile}: {error}"),
                )
            })?;
        }
        Ok(Some(overrides))
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if self.schema_version != 1 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unsupported keymap override version",
            ));
        }
        for (profile, config) in &self.mouse_navigation {
            config.validate().map_err(|error| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("invalid mouse navigation for {profile}: {error}"),
                )
            })?;
        }
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        tmp.write_all(&serde_json::to_vec_pretty(self).map_err(io::Error::other)?)?;
        tmp.as_file().sync_all()?;
        if path.exists() {
            let mut backup = path.as_os_str().to_os_string();
            backup.push(".bak");
            fs::copy(path, Path::new(&backup))?;
        }
        tmp.persist(path).map_err(|error| error.error)?;
        Ok(())
    }
}

pub fn keymap_overrides_path(preferences: &Path) -> PathBuf {
    preferences.with_file_name("keymap-overrides.json")
}

pub fn keymap_exchange_path(preferences: &Path) -> PathBuf {
    preferences.with_file_name("keymap-export.json")
}

/// Session-local native editor layout. The scene/project format deliberately
/// does not contain this state: a workspace is a human-facing arrangement of
/// panels and can be changed without dirtying the document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceLayout {
    pub schema_version: u32,
    pub outliner_visible: bool,
    pub properties_visible: bool,
    pub timeline_visible: bool,
    pub outliner_width: f32,
    pub properties_width: f32,
    pub timeline_height: f32,
}

impl Default for WorkspaceLayout {
    fn default() -> Self {
        Self {
            schema_version: 1,
            outliner_visible: true,
            properties_visible: true,
            timeline_visible: true,
            outliner_width: 205.0,
            properties_width: 290.0,
            timeline_height: 210.0,
        }
    }
}

impl WorkspaceLayout {
    pub fn validate(&self) -> io::Result<()> {
        let valid_width = |value: f32| value.is_finite() && (150.0..=900.0).contains(&value);
        let valid_height = |value: f32| value.is_finite() && (86.0..=720.0).contains(&value);
        if self.schema_version != 1
            || !valid_width(self.outliner_width)
            || !valid_width(self.properties_width)
            || !valid_height(self.timeline_height)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unsupported or invalid workspace layout",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workspaces {
    pub schema_version: u32,
    pub layouts: BTreeMap<String, WorkspaceLayout>,
}

impl Default for Workspaces {
    fn default() -> Self {
        let mut layouts = BTreeMap::new();
        layouts.insert("Modeling".into(), WorkspaceLayout::default());
        layouts.insert(
            "Animation".into(),
            WorkspaceLayout {
                properties_visible: true,
                timeline_visible: true,
                timeline_height: 300.0,
                ..WorkspaceLayout::default()
            },
        );
        layouts.insert(
            "Focused".into(),
            WorkspaceLayout {
                outliner_visible: false,
                properties_visible: false,
                timeline_visible: false,
                ..WorkspaceLayout::default()
            },
        );
        Self {
            schema_version: 1,
            layouts,
        }
    }
}

impl Workspaces {
    pub fn validate(&self) -> io::Result<()> {
        if self.schema_version != 1 || self.layouts.is_empty() || self.layouts.len() > 32 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unsupported or invalid workspace collection",
            ));
        }
        for (name, layout) in &self.layouts {
            if name.is_empty() || name.len() > 64 || name.chars().any(char::is_control) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "workspace names must be non-empty and printable",
                ));
            }
            layout.validate()?;
        }
        Ok(())
    }

    pub fn load(path: &Path) -> io::Result<Option<Self>> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let workspaces: Self = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
        workspaces.validate()?;
        Ok(Some(workspaces))
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        self.validate()?;
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        tmp.write_all(&serde_json::to_vec_pretty(self).map_err(io::Error::other)?)?;
        tmp.as_file().sync_all()?;
        if path.exists() {
            let mut backup = path.as_os_str().to_os_string();
            backup.push(".bak");
            fs::copy(path, Path::new(&backup))?;
        }
        tmp.persist(path).map_err(|error| error.error)?;
        Ok(())
    }
}

pub fn workspaces_path(preferences: &Path) -> PathBuf {
    preferences.with_file_name("workspaces.json")
}

/// Validate and save a candidate including numeric drafts. A failed draft or
/// disk write leaves live document content and history untouched.
pub fn save_document(
    scene: &mut ezee_core::Scene,
    commands: Vec<ezee_core::Command>,
    path: &Path,
) -> ezee_core::Result<()> {
    let mut candidate = scene.clone();
    if !commands.is_empty() {
        candidate.execute_batch_from(
            candidate.project_id,
            candidate.revision,
            commands,
            false,
            ezee_core::CommandOrigin::new("native", "document.save_drafts"),
        )?;
    }
    candidate.save_as(path)?;
    *scene = candidate;
    Ok(())
}

pub fn same_path(left: &Path, right: &Path) -> bool {
    let resolved = |path: &Path| {
        fs::canonicalize(path).unwrap_or_else(|_| {
            if path.is_absolute() {
                path.to_owned()
            } else {
                std::env::current_dir().unwrap_or_default().join(path)
            }
        })
    };
    let left = resolved(left);
    let right = resolved(right);
    if cfg!(target_os = "windows") {
        left.to_string_lossy()
            .eq_ignore_ascii_case(&right.to_string_lossy())
    } else {
        left == right
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PendingAction {
    Open(PathBuf),
    Close,
}

#[derive(Default)]
pub struct DocumentGuard {
    saved_digest: Option<String>,
    pub pending: Option<PendingAction>,
    pub close_allowed: bool,
}

impl DocumentGuard {
    pub fn saved(&mut self, digest: String) {
        self.saved_digest = Some(digest);
    }

    pub fn dirty(&self, digest: &str, has_drafts: bool) -> bool {
        has_drafts || self.saved_digest.as_deref() != Some(digest)
    }

    /// Return immediate actions only for a clean document. Dirty actions must
    /// be resolved explicitly; repeated OS close requests cannot replace one.
    pub fn request(&mut self, action: PendingAction, dirty: bool) -> Option<PendingAction> {
        if self.pending.is_some() {
            return None;
        }
        if dirty {
            self.pending = Some(action);
            None
        } else {
            Some(action)
        }
    }

    pub fn cancel(&mut self) {
        self.pending = None;
    }
    pub fn accept(&mut self) -> Option<PendingAction> {
        self.pending.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_round_trip_and_keep_a_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested/settings.json");
        assert_eq!(Preferences::load(&path).unwrap(), None);
        for preset in ["max", "blender", "maya", "ezee"] {
            Preferences::new(preset).save(&path).unwrap();
            assert_eq!(
                Preferences::load(&path).unwrap(),
                Some(Preferences::new(preset))
            );
        }
        assert_eq!(
            Preferences::load(&path.with_extension("json.bak")).unwrap(),
            Some(Preferences::new("maya"))
        );
        let configured = Preferences::new("ezee").with_autosave(false, 30);
        configured.save(&path).unwrap();
        assert_eq!(Preferences::load(&path).unwrap(), Some(configured));
    }

    #[test]
    fn snap_preferences_round_trip_all_controls_and_preserve_other_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested/settings.json");
        let snap = SnapSettings {
            enabled: true,
            move_increment: 0.25,
            rotation_increment: 15.0,
            scale_increment: 0.05,
            vertex_enabled: true,
            vertex_radius: 20.0,
            edge_enabled: true,
            edge_radius: 28.0,
            surface_enabled: true,
            surface_radius: 24.0,
            grid_enabled: true,
            grid_step: 0.5,
        };
        let original = Preferences::new("blender")
            .with_autosave(false, 30)
            .with_snap(snap);
        original.save(&path).unwrap();
        assert_eq!(Preferences::load(&path).unwrap(), Some(original.clone()));
        let updated = Preferences::new("maya")
            .with_autosave(true, 60)
            .with_snap(SnapSettings {
                edge_enabled: false,
                grid_step: 0.125,
                ..snap
            });
        updated.save(&path).unwrap();
        assert_eq!(Preferences::load(&path).unwrap(), Some(updated));
        assert_eq!(
            Preferences::load(&path.with_extension("json.bak")).unwrap(),
            Some(original)
        );
    }

    #[test]
    fn old_and_partial_schema_one_snap_preferences_migrate_without_rewriting() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        for (bytes, expected) in [
            (
                r#"{"schema_version":1,"keymap_preset":"max"}"#,
                Preferences::new("max"),
            ),
            (
                r#"{"schema_version":1,"keymap_preset":"maya","autosave_enabled":false,"autosave_interval_seconds":30}"#,
                Preferences::new("maya").with_autosave(false, 30),
            ),
            (
                r#"{"schema_version":1,"keymap_preset":"blender","snap":{"vertex_enabled":true,"grid_step":0.25}}"#,
                Preferences::new("blender").with_snap(SnapSettings {
                    vertex_enabled: true,
                    grid_step: 0.25,
                    ..Default::default()
                }),
            ),
        ] {
            fs::write(&path, bytes).unwrap();
            assert_eq!(Preferences::load(&path).unwrap(), Some(expected));
            assert_eq!(fs::read_to_string(&path).unwrap(), bytes);
            assert!(!path.with_extension("json.bak").exists());
        }
    }

    #[test]
    fn invalid_snap_numbers_reject_load_and_save_without_touching_valid_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        Preferences::new("max").save(&path).unwrap();
        let valid = Preferences::new("maya")
            .with_autosave(false, 45)
            .with_snap(SnapSettings {
                edge_enabled: true,
                grid_step: 0.5,
                ..Default::default()
            });
        valid.save(&path).unwrap();
        let saved_bytes = fs::read(&path).unwrap();
        let backup_path = path.with_extension("json.bak");
        let backup_bytes = fs::read(&backup_path).unwrap();
        type SnapField = (&'static str, fn(&mut SnapSettings, f32), f32, f32);
        let fields: [SnapField; 6] = [
            (
                "move_increment",
                |snap, value| snap.move_increment = value,
                0.0000001,
                1_000_001.0,
            ),
            (
                "rotation_increment",
                |snap, value| snap.rotation_increment = value,
                0.0001,
                361.0,
            ),
            (
                "scale_increment",
                |snap, value| snap.scale_increment = value,
                0.000001,
                101.0,
            ),
            (
                "vertex_radius",
                |snap, value| snap.vertex_radius = value,
                1.0,
                65.0,
            ),
            (
                "edge_radius",
                |snap, value| snap.edge_radius = value,
                1.0,
                65.0,
            ),
            (
                "grid_step",
                |snap, value| snap.grid_step = value,
                0.0000001,
                1_000_001.0,
            ),
        ];
        for (field, set_value, below, above) in fields {
            for value in [
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
                0.0,
                -1.0,
                below,
                above,
            ] {
                let mut invalid = valid.clone();
                set_value(&mut invalid.snap, value);
                assert_eq!(
                    invalid.save(&path).unwrap_err().kind(),
                    io::ErrorKind::InvalidInput,
                    "{field}={value}"
                );
                assert_eq!(fs::read(&path).unwrap(), saved_bytes);
                assert_eq!(fs::read(&backup_path).unwrap(), backup_bytes);
                if value.is_finite() {
                    let bytes = serde_json::to_vec(&invalid).unwrap();
                    let invalid_path = dir.path().join("invalid.json");
                    fs::write(&invalid_path, &bytes).unwrap();
                    assert_eq!(
                        Preferences::load(&invalid_path).unwrap_err().kind(),
                        io::ErrorKind::InvalidData,
                        "{field}={value}"
                    );
                    assert_eq!(fs::read(&invalid_path).unwrap(), bytes);
                }
            }
        }
        for invalid_snap in [
            r#"{"edge_radius":null}"#,
            r#"{"grid_step":"0.5"}"#,
            r#"{"vertex_radius":1e400}"#,
            r#"{"edge_enabled":1}"#,
            r#"{"unknown_snap_option":true}"#,
        ] {
            let bytes =
                format!(r#"{{"schema_version":1,"keymap_preset":"maya","snap":{invalid_snap}}}"#);
            let invalid_path = dir.path().join("invalid.json");
            fs::write(&invalid_path, bytes.as_bytes()).unwrap();
            assert_eq!(
                Preferences::load(&invalid_path).unwrap_err().kind(),
                io::ErrorKind::InvalidData
            );
            assert_eq!(fs::read_to_string(&invalid_path).unwrap(), bytes);
        }
        assert_eq!(Preferences::load(&path).unwrap(), Some(valid));
    }

    #[test]
    fn snap_preferences_backup_failure_is_atomic_and_cleans_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let original = Preferences::new("blender").with_snap(SnapSettings {
            vertex_enabled: true,
            ..Default::default()
        });
        original.save(&path).unwrap();
        let bytes = fs::read(&path).unwrap();
        let backup = path.with_extension("json.bak");
        fs::create_dir(&backup).unwrap();
        fs::write(
            backup.join("preserve.txt"),
            b"Existing directory must survive",
        )
        .unwrap();
        let filenames = || {
            fs::read_dir(dir.path())
                .unwrap()
                .map(|row| row.unwrap().file_name())
                .collect::<std::collections::BTreeSet<_>>()
        };
        let before = filenames();
        let updated = Preferences::new("maya").with_snap(SnapSettings {
            edge_enabled: true,
            ..Default::default()
        });
        assert!(updated.save(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(Preferences::load(&path).unwrap(), Some(original));
        assert_eq!(
            fs::read(backup.join("preserve.txt")).unwrap(),
            b"Existing directory must survive"
        );
        assert_eq!(filenames(), before);
    }

    #[test]
    fn keymap_overrides_round_trip_separately_and_keep_a_backup() {
        use crate::keymap::{Action, BindingOverride};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested/keymap-overrides.json");
        let mut overrides = KeymapOverrides::default();
        overrides.profiles.insert(
            "max".into(),
            vec![BindingOverride {
                action: Action::Move,
                key: "T".into(),
                ctrl: false,
                shift: false,
                alt: false,
                context: None,
            }],
        );
        overrides.save(&path).unwrap();
        assert_eq!(
            KeymapOverrides::load(&path).unwrap(),
            Some(overrides.clone())
        );
        overrides.profiles.get_mut("max").unwrap()[0].key = "Y".into();
        overrides.save(&path).unwrap();
        assert_eq!(
            KeymapOverrides::load(&path.with_extension("json.bak")).unwrap(),
            Some(KeymapOverrides {
                schema_version: 1,
                profiles: {
                    let mut profiles = BTreeMap::new();
                    profiles.insert(
                        "max".into(),
                        vec![BindingOverride {
                            action: Action::Move,
                            key: "T".into(),
                            ctrl: false,
                            shift: false,
                            alt: false,
                            context: None,
                        }],
                    );
                    profiles
                },
                mouse_navigation: BTreeMap::new(),
            })
        );
    }

    #[test]
    fn workspaces_round_trip_validate_and_keep_a_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested/workspaces.json");
        let mut workspaces = Workspaces::default();
        workspaces.layouts.insert(
            "UV Editing".into(),
            WorkspaceLayout {
                outliner_visible: false,
                properties_width: 420.0,
                ..WorkspaceLayout::default()
            },
        );
        workspaces.save(&path).unwrap();
        assert_eq!(Workspaces::load(&path).unwrap(), Some(workspaces.clone()));
        workspaces
            .layouts
            .get_mut("Modeling")
            .unwrap()
            .timeline_height = 260.0;
        workspaces.save(&path).unwrap();
        let backup = Workspaces::load(&path.with_extension("json.bak"))
            .unwrap()
            .unwrap();
        assert_eq!(backup.layouts["Modeling"].timeline_height, 210.0);
        let mut invalid = workspaces;
        invalid.layouts.get_mut("Modeling").unwrap().outliner_width = f32::NAN;
        assert!(invalid.save(&path).is_err());
    }

    #[test]
    fn corrupt_and_future_preferences_are_reported_without_rewriting() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, br#"{"schema_version":1,"keymap_preset":"max"}"#).unwrap();
        assert_eq!(
            Preferences::load(&path).unwrap(),
            Some(Preferences::new("max"))
        );
        for bytes in [
            b"invalid".as_slice(),
            br#"{"schema_version":2,"keymap_preset":"maya"}"#,
            br#"{"schema_version":1,"keymap_preset":"unknown"}"#,
        ] {
            fs::write(&path, bytes).unwrap();
            assert!(Preferences::load(&path).is_err());
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
    }

    #[test]
    fn dirty_guard_preserves_actions_until_save_discard_or_cancel() {
        let mut guard = DocumentGuard::default();
        assert!(guard.dirty("A", false));
        guard.saved("A".into());
        assert!(!guard.dirty("A", false));
        assert!(guard.dirty("A", true));
        assert!(guard.dirty("B", false));
        let open = PendingAction::Open("next.ezee".into());
        assert_eq!(guard.request(open.clone(), true), None);
        // A failed save leaves the queued open and the dirty content intact.
        assert_eq!(guard.request(PendingAction::Close, true), None);
        assert_eq!(guard.pending, Some(open.clone()));
        assert!(guard.dirty("B", false));
        guard.cancel();
        assert_eq!(guard.pending, None);
        assert!(guard.dirty("B", false));
        guard.request(open.clone(), true);
        guard.saved("B".into());
        assert_eq!(guard.accept(), Some(open));
        assert!(!guard.dirty("B", false));
        assert_eq!(
            guard.request(PendingAction::Close, false),
            Some(PendingAction::Close)
        );
    }

    #[test]
    fn save_includes_drafts_atomically_and_failed_writes_preserve_document_and_history() {
        use ezee_core::{Command, ObjectId, Scene, Transform};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("saved.ezee");
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Before".into(),
                size: 2.0,
            })
            .unwrap();
        let before = scene.summary().unwrap();
        let draft = Command::Transform {
            object_id: ObjectId(1),
            transform: Transform {
                translation: [3.0, 2.0, 1.0],
                ..Transform::default()
            },
        };
        let missing_parent = dir.path().join("missing/project.ezee");
        assert!(save_document(&mut scene, vec![draft.clone()], &missing_parent).is_err());
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(scene.undo_label(), Some("scene.create_cube"));
        save_document(&mut scene, vec![draft], &path).unwrap();
        assert_eq!(
            Scene::open(&path).unwrap().digest().unwrap(),
            scene.digest().unwrap()
        );
        assert_eq!(
            scene.object(ObjectId(1)).unwrap().transform.translation,
            [3.0, 2.0, 1.0]
        );
        scene.undo().unwrap();
        assert_eq!(scene.digest().unwrap(), before["digest"]);
        let prior_file = fs::read(&path).unwrap();
        let bad = Command::Transform {
            object_id: ObjectId(1),
            transform: Transform {
                scale: [0.0; 3],
                ..Transform::default()
            },
        };
        assert!(save_document(&mut scene, vec![bad], &path).is_err());
        assert_eq!(fs::read(path).unwrap(), prior_file);
        assert_eq!(scene.digest().unwrap(), before["digest"]);
    }

    #[test]
    fn save_target_identity_handles_existing_relative_and_absolute_paths() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("target.ezee");
        fs::write(&path, b"target").unwrap();
        assert!(same_path(&path, &dir.path().join("./target.ezee")));
        assert!(!same_path(&path, &dir.path().join("current.ezee")));
    }

    #[test]
    fn autosave_is_atomic_discoverable_and_removable_without_touching_live_scene() {
        use ezee_core::{Command, Scene};
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("settings.json");
        let mut manager = AutosaveManager::new(true, 5, Some(&settings));
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Recovery fixture".into(),
                size: 2.0,
            })
            .unwrap();
        let digest = scene.digest().unwrap();
        let source = dir.path().join("source.ezee");
        let candidate = manager.write_now(&scene, Some(&source)).unwrap();
        assert_eq!(
            Scene::open(&candidate.project_path)
                .unwrap()
                .digest()
                .unwrap(),
            digest
        );
        assert_eq!(
            discover_recovery(manager.directory()).unwrap(),
            vec![candidate.clone()]
        );
        assert!(!manager.due(false, Instant::now() + Duration::from_secs(6)));
        remove_recovery(&candidate).unwrap();
        assert!(discover_recovery(manager.directory()).unwrap().is_empty());
        assert_eq!(scene.digest().unwrap(), digest);
    }

    #[test]
    fn autosave_rejects_invalid_intervals_without_rewriting_preferences() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        for value in [0, 4, 3601] {
            let bytes = format!(
                r#"{{"schema_version":1,"keymap_preset":"max","autosave_enabled":true,"autosave_interval_seconds":{value}}}"#
            );
            fs::write(&path, bytes.as_bytes()).unwrap();
            assert!(Preferences::load(&path).is_err());
            assert_eq!(fs::read(&path).unwrap(), bytes.as_bytes());
        }
    }

    #[test]
    fn matching_saved_source_suppresses_stale_recovery_and_removes_backup() {
        use ezee_core::{Command, Scene};
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("settings.json");
        let source = dir.path().join("scene.ezee");
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Saved source".into(),
                size: 2.0,
            })
            .unwrap();
        Scene::default().save(&source).unwrap();

        let mut manager = AutosaveManager::new(true, 5, Some(&settings));
        // Simulate a stale copy left after a clean save. The autosave write
        // must remove it instead of reintroducing a recovery prompt.
        let candidate = manager.write_now(&scene, Some(&source)).unwrap();
        scene.save(&source).unwrap();
        assert!(candidate.project_path.exists());
        assert!(candidate.metadata_path.exists());
        let backup = recovery_backup_path(&candidate.project_path);
        fs::write(&backup, b"stale backup").unwrap();
        manager.last_digest = None;

        assert_eq!(
            manager.write_now(&scene, Some(&source)).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert!(discover_recovery(manager.directory()).unwrap().is_empty());
        assert!(!backup.exists());
    }
}
