//! Makes sure the engine profile of an app whose data was deleted is really gone.
//! If the engine (WebView2 browser process) is just shutting down, it can recreate a few files after deletion (observed),
//! so the profile stays on a list and the next hub deletes it again before starting the engine.

use std::path::PathBuf;

use anyhow::Result;
use log::{info, warn};

use crate::registry;
use crate::user_error::UserError;

fn list_path() -> Result<PathBuf> {
    Ok(registry::engine_data_dir()?.join("pending-profile-removal.json"))
}

fn load() -> Vec<String> {
    list_path()
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|text| serde_json::from_str::<Vec<String>>(&text).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|id| registry::validate_id(id).is_ok())
        .collect()
}

fn save(ids: &[String]) -> Result<()> {
    let path = list_path()?;
    if ids.is_empty() {
        let _ = std::fs::remove_file(path);
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, serde_json::to_vec(ids)?)?;
    Ok(())
}

/// Deletes the profile now and remembers it so the next hub start checks again.
/// Returns false if some files are still in use and will only be deleted later.
pub(crate) fn remove(id: &str) -> Result<bool> {
    let dir = registry::engine_profile_dir(id)?;
    let mut gone = true;
    if dir.exists()
        && let Err(e) = std::fs::remove_dir_all(&dir)
    {
        warn!("[{id}] profile removal will be retried: {e}");
        gone = false;
    }
    let mut ids = load();
    if !ids.iter().any(|x| x == id) {
        ids.push(id.to_string());
    }
    save(&ids)?;
    Ok(gone)
}

/// Before an app is installed under `id`: finishes deleting data left by an earlier uninstall of that ID.
/// Refuses while that data is still in use, so a new install never picks up the old profile.
pub(crate) fn clear_before_install(id: &str) -> Result<()> {
    if !load().iter().any(|x| x == id) {
        return Ok(());
    }
    let dir = registry::engine_profile_dir(id)?;
    if dir.exists()
        && let Err(e) = std::fs::remove_dir_all(&dir)
    {
        warn!("[{id}] old profile is still in use: {e}");
        return Err(UserError::OldDataInUse.into());
    }
    forget(id);
    Ok(())
}

/// Reinstalling removes the app from the list, so new data is never deleted.
pub(crate) fn forget(id: &str) {
    let ids: Vec<String> = load().into_iter().filter(|x| x != id).collect();
    if let Err(e) = save(&ids) {
        warn!("[{id}] failed to update profile removal list: {e:#}");
    }
}

/// Called by the hub before it starts the engine. Anything that cannot be deleted is retried next time.
pub fn finish_pending() {
    let mut left = Vec::new();
    for id in load() {
        if registry::exists(&id).unwrap_or(false) {
            continue;
        }
        let Ok(dir) = registry::engine_profile_dir(&id) else {
            continue;
        };
        if !dir.exists() {
            continue;
        }
        match std::fs::remove_dir_all(&dir) {
            Ok(()) => info!("[{id}] removed leftover profile"),
            Err(e) => {
                warn!("[{id}] leftover profile still in use: {e}");
                left.push(id);
            }
        }
    }
    if let Err(e) = save(&left) {
        warn!("failed to update profile removal list: {e:#}");
    }
}
