//! Application settings are also write destinations. In safe mode, withhold the
//! paths from the corresponding loaders and savers. The recovery directory is
//! separate so a corrupt preference file cannot hide a crash recovery project.
use crate::session;
use std::path::{Path, PathBuf};

pub(super) struct Startup {
    pub preferences: Option<PathBuf>,
    pub keymap: Option<PathBuf>,
    pub workspaces: Option<PathBuf>,
    pub profile: usize,
}

impl Startup {
    pub fn new(safe: bool, settings_location: Option<&Path>) -> Self {
        let path = settings_location.filter(|_| !safe);
        Self {
            preferences: path.map(Path::to_owned),
            keymap: path.map(session::keymap_overrides_path),
            workspaces: path.map(session::workspaces_path),
            // First preset in the compiled catalog, same as a fresh normal launch.
            profile: 0,
        }
    }
}

pub(super) fn validate(
    safe: bool,
    bridge: bool,
    smoke: bool,
    perf: bool,
) -> Result<(), &'static str> {
    if safe && bridge {
        return Err("--safe-mode does not start the agent bridge; omit --agent-bridge");
    }
    if safe && (smoke || perf) {
        return Err("--safe-mode is an interactive recovery session; launch smoke or performance checks separately");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn safe_mode_skips_corrupt_user_files_and_preserves_recovery_location() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = dir.path().join("settings.json");
        let normal = Startup::new(false, Some(&prefs));
        for path in [&normal.preferences, &normal.keymap, &normal.workspaces] {
            fs::write(path.as_ref().unwrap(), b"corrupt user bytes").unwrap();
        }
        assert!(session::Preferences::load(&prefs).is_err());
        let safe = Startup::new(true, Some(&prefs));
        assert!(safe.preferences.is_none() && safe.keymap.is_none() && safe.workspaces.is_none());
        assert_eq!(crate::keymap::presets()[safe.profile].navigation, "max");
        let autosave = session::AutosaveManager::new(true, 120, Some(&prefs));
        assert_eq!(
            autosave.directory(),
            Some(dir.path().join("recovery").as_path())
        );
        for path in [&normal.preferences, &normal.keymap, &normal.workspaces] {
            assert_eq!(
                fs::read(path.as_ref().unwrap()).unwrap(),
                b"corrupt user bytes"
            );
        }
    }

    #[test]
    fn safe_mode_refuses_external_bridge_and_diagnostic_launches() {
        for (bridge, smoke, perf) in [
            (true, false, false),
            (false, true, false),
            (false, false, true),
        ] {
            assert!(validate(true, bridge, smoke, perf).is_err());
            assert!(validate(false, bridge, smoke, perf).is_ok());
        }
        assert!(validate(true, false, false, false).is_ok());
    }
}
