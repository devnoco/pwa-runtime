//! Installed app registrations, stored as JSON in `%LOCALAPPDATA%\pwa-runtime\apps\<id>\app.json`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppRecord {
    pub id: String,
    pub name: String,
    pub start_url: Url,
    pub scope: Url,
    /// `None` for a website installed without a manifest.
    #[serde(default)]
    pub manifest_url: Option<Url>,
    /// Install time (Unix seconds)
    pub installed_at: u64,
    /// Seconds after minimizing before hibernating. 0 disables hibernation.
    pub hibernate_after_secs: u64,
    /// Shortcuts created at install time (removal deletes only these)
    pub shortcuts: Vec<PathBuf>,
    /// The user picked this app's icon, so updates from the site never replace it.
    #[serde(default)]
    pub custom_icon: bool,
    /// The user named this app, so updates from the site never rename it.
    #[serde(default)]
    pub custom_name: bool,
    /// The user lets AI assistants read this app's page through `pwa-runtime mcp` (off by default).
    #[serde(default)]
    pub ai_read: bool,
    /// The user also lets AI assistants act in this app: click, type, navigate, run scripts (off by
    /// default; implies `ai_read`).
    #[serde(default)]
    pub ai_control: bool,
}

/// Runtime data root: `%LOCALAPPDATA%\pwa-runtime`
pub fn root_dir() -> Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA is not set")?;
    Ok(PathBuf::from(base).join("pwa-runtime"))
}

pub fn apps_dir() -> Result<PathBuf> {
    Ok(root_dir()?.join("apps"))
}

pub fn bin_dir() -> Result<PathBuf> {
    Ok(root_dir()?.join("bin"))
}

/// App directory. `id` must already be validated (prevents path traversal).
pub fn app_dir(id: &str) -> Result<PathBuf> {
    validate_id(id)?;
    Ok(apps_dir()?.join(id))
}

pub fn validate_id(id: &str) -> Result<()> {
    if !pwa_runtime_core::hub::is_valid_app_id(id) {
        bail!(
            "invalid app id '{id}': use 1-64 chars of [a-z0-9._-], starting with a letter or digit, not ending with '.', without '..'"
        );
    }
    Ok(())
}

/// Choices the user made for the runtime as a whole, kept in `settings.json` in the data root.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// Where the shared engine keeps app data, when the user moved it off the default place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine_dir: Option<PathBuf>,
}

pub fn settings_path() -> Result<PathBuf> {
    Ok(root_dir()?.join("settings.json"))
}

/// The settings; defaults when there is no file yet. A file that can't be read is an error, not the
/// defaults: falling back would point the engine at the default place, an empty profile.
pub fn load_settings() -> Result<Settings> {
    let path = settings_path()?;
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            serde_json::from_str(&text).with_context(|| format!("cannot read {}", path.display()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
    }
}

/// Saves the settings in one step: a crash leaves either the old file or the new one.
pub fn save_settings(settings: &Settings) -> Result<()> {
    let path = settings_path()?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(settings)?)?;
    std::fs::rename(&tmp, &path).with_context(|| format!("cannot write {}", path.display()))
}

/// Where app data lives unless the user moved it: `%LOCALAPPDATA%\pwa-runtime\engine\webview2`.
pub fn default_engine_dir() -> Result<PathBuf> {
    Ok(root_dir()?.join("engine").join("webview2"))
}

/// Where app data is set to be, whether or not that folder is there now.
pub fn configured_engine_dir() -> Result<PathBuf> {
    match load_settings()?.engine_dir {
        Some(dir) => Ok(dir),
        None => default_engine_dir(),
    }
}

/// WebView2 user data folder of the shared engine. Every installed app uses it, separated by per-app profiles.
///
/// When the user moved it and the folder is gone (its drive isn't connected), this is an error. Starting
/// over in an empty folder would look as if every sign-in and every app's data were lost.
pub fn engine_data_dir() -> Result<PathBuf> {
    match load_settings()?.engine_dir {
        Some(dir) if dir.is_dir() => Ok(dir),
        Some(dir) => {
            Err(crate::user_error::UserError::DataFolderMissing(dir.display().to_string()).into())
        }
        None => default_engine_dir(),
    }
}

/// An app's profile folder inside the shared engine. WebView2 puts named profiles in `<UDF>\EBWebView\WV2Profile_<name>` (observed).
pub fn engine_profile_dir(id: &str) -> Result<PathBuf> {
    validate_id(id)?;
    Ok(engine_data_dir()?
        .join("EBWebView")
        .join(format!("WV2Profile_{id}")))
}

/// File where the hub records each app's state (read by the manager).
pub fn hub_state_path() -> Result<PathBuf> {
    Ok(root_dir()?.join("hub-state.json"))
}

pub fn logs_dir() -> Result<PathBuf> {
    Ok(root_dir()?.join("logs"))
}

pub fn record_path(id: &str) -> Result<PathBuf> {
    Ok(app_dir(id)?.join("app.json"))
}

pub fn icon_path(id: &str) -> Result<PathBuf> {
    Ok(app_dir(id)?.join("icon.ico"))
}

pub fn load(id: &str) -> Result<AppRecord> {
    let path = record_path(id)?;
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("app '{id}' is not installed ({})", path.display()))?;
    let rec: AppRecord =
        serde_json::from_str(&text).with_context(|| format!("corrupt {}", path.display()))?;
    if rec.id != id {
        bail!("app.json id mismatch: expected '{id}', found '{}'", rec.id);
    }
    Ok(rec)
}

pub fn save(rec: &AppRecord) -> Result<()> {
    let path = record_path(&rec.id)?;
    std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(rec)?)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

pub fn exists(id: &str) -> Result<bool> {
    Ok(record_path(id)?.exists())
}

/// Installed apps. Entries that cannot be read are skipped.
pub fn list() -> Result<Vec<AppRecord>> {
    let dir = apps_dir()?;
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Ok(Vec::new());
    };
    let mut out: Vec<AppRecord> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|id| validate_id(id).is_ok())
        .filter_map(|id| load(&id).ok())
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

/// Registrations whose app.json exists but cannot be read, with the reason. [`list`] leaves them out;
/// reinstalling with `--replace` repairs them and keeps the app's data.
pub fn damaged() -> Result<Vec<(String, String)>> {
    let Ok(entries) = std::fs::read_dir(apps_dir()?) else {
        return Ok(Vec::new());
    };
    let mut out: Vec<(String, String)> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|id| validate_id(id).is_ok() && exists(id).unwrap_or(false))
        .filter_map(|id| load(&id).err().map(|e| (id, format!("{e:#}"))))
        .collect();
    out.sort();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_validation_blocks_traversal() {
        assert!(validate_id("memo.devnoco.com").is_ok());
        assert!(validate_id("my-app_1").is_ok());
        for bad in [
            "",
            "..",
            "_manager",
            "../x",
            "a/b",
            "a\\b",
            ".hidden",
            "UPPER",
            "a..b",
            "c:",
            &"x".repeat(65),
        ] {
            assert!(validate_id(bad).is_err(), "{bad} should be rejected");
        }
    }
}
