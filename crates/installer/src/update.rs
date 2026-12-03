//! Checks whether an installed app's manifest changed (name, icon) and applies the change when the user chooses to.
//! Names and icons can be used for impersonation, so they never change on their own. Start URL, scope and app ID never change.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use log::{info, warn};
use pwa_runtime_core::policy::redact_url;
use serde::{Deserialize, Serialize};

use crate::user_error::UserError;
use crate::{icon, manifest, recreate_shortcuts, registry};

const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

/// Changes waiting for the user to apply.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pending {
    /// New name, if it changed.
    pub name: Option<String>,
    /// A new icon is waiting in `icon.next.ico`.
    pub icon: bool,
}

impl Pending {
    fn is_empty(&self) -> bool {
        self.name.is_none() && !self.icon
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct State {
    checked_at: u64,
    pending: Option<Pending>,
}

fn state_path(id: &str) -> Result<PathBuf> {
    Ok(registry::app_dir(id)?.join("update.json"))
}

pub fn next_icon_path(id: &str) -> Result<PathBuf> {
    Ok(registry::app_dir(id)?.join("icon.next.ico"))
}

/// Update record files. Deleted together with the app.
pub(crate) fn files(id: &str) -> Result<[PathBuf; 2]> {
    Ok([state_path(id)?, next_icon_path(id)?])
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn load_state(id: &str) -> State {
    state_path(id)
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_state(id: &str, state: &State) -> Result<()> {
    let path = state_path(id)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(state)?)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

pub fn pending(id: &str) -> Option<Pending> {
    load_state(id).pending
}

/// Forgets a waiting icon change once the user set the icon themselves. A waiting rename stays.
pub(crate) fn drop_pending_icon(id: &str) -> Result<()> {
    let mut state = load_state(id);
    if state.pending.as_ref().is_some_and(|p| p.icon) {
        state.pending = state
            .pending
            .map(|p| Pending { icon: false, ..p })
            .filter(|p| !p.is_empty());
        save_state(id, &state)?;
    }
    let _ = std::fs::remove_file(next_icon_path(id)?);
    Ok(())
}

/// Forgets a waiting rename once the user named the app themselves. A waiting icon change stays.
pub(crate) fn drop_pending_name(id: &str) -> Result<()> {
    let mut state = load_state(id);
    if state.pending.as_ref().is_some_and(|p| p.name.is_some()) {
        state.pending = state
            .pending
            .map(|p| Pending { name: None, ..p })
            .filter(|p| !p.is_empty());
        save_state(id, &state)?;
    }
    Ok(())
}

/// Checks only if a day has passed since the last check. After a failure it also waits a day.
pub fn check_if_due(id: &str) {
    let state = load_state(id);
    if now().saturating_sub(state.checked_at) < CHECK_INTERVAL.as_secs() {
        return;
    }
    if let Err(e) = check(id) {
        warn!("[{id}] update check failed: {e:#}");
        let state = State {
            checked_at: now(),
            ..state
        };
        let _ = save_state(id, &state);
    }
}

pub fn spawn_check_if_due(id: &str) {
    let id = id.to_string();
    std::thread::spawn(move || check_if_due(&id));
}

/// Fetches the manifest now and compares it with the installed app. `None` if nothing changed.
pub fn check(id: &str) -> Result<Option<Pending>> {
    let rec = registry::load(id)?;
    // A website without a manifest has nothing that announces updates. Its page title often changes with
    // what is on screen, so it is not taken as a rename either.
    let Some(manifest_url) = rec.manifest_url.clone() else {
        save_state(
            id,
            &State {
                checked_at: now(),
                pending: None,
            },
        )?;
        return Ok(None);
    };
    // The manifest recorded at install time is the one the app came from; the start page may not link it.
    // Only if that URL stops working, look for the manifest from the start page again.
    let info =
        manifest::fetch_manifest_at(rec.start_url.clone(), manifest_url).or_else(|recorded| {
            manifest::fetch_manifest(rec.start_url.as_str())
                .ok()
                .filter(|info| info.manifest_url.is_some())
                .ok_or(recorded)
        })?;
    // A name the user gave stays; the site's name is not offered over it.
    let name = (!rec.custom_name && info.name != rec.name).then(|| info.name.clone());

    let next_icon = next_icon_path(id)?;
    // An icon the user picked stays; the site's icon is not offered over it.
    let icon_changed = match icon::choose(&info.icons) {
        Some(choice) if !rec.custom_icon => {
            let bytes = icon::download_ico_bytes(choice)
                .with_context(|| format!("icon {}", redact_url(choice.src.as_str())))?;
            let current = std::fs::read(registry::icon_path(id)?).unwrap_or_default();
            if bytes != current {
                let tmp = next_icon.with_extension("ico.tmp");
                std::fs::write(&tmp, &bytes)?;
                std::fs::rename(&tmp, &next_icon)?;
                true
            } else {
                false
            }
        }
        _ => false,
    };
    if !icon_changed {
        let _ = std::fs::remove_file(&next_icon);
    }

    let pending = Some(Pending {
        name,
        icon: icon_changed,
    })
    .filter(|p| !p.is_empty());
    save_state(
        id,
        &State {
            checked_at: now(),
            pending: pending.clone(),
        },
    )?;
    info!("[{id}] update check: {pending:?}");
    Ok(pending)
}

/// Applies the waiting changes: replace the icon, rename, recreate shortcuts.
/// All or nothing: on failure the icon, shortcuts and registration stay as they were and the update stays
/// pending, so it can be applied again once the cause (such as a shortcut name clash) is gone.
pub fn apply(id: &str) -> Result<Pending> {
    let mut state = load_state(id);
    let pending = state.pending.clone().ok_or(UserError::NoUpdate)?;
    let original = registry::load(id)?;
    let mut rec = original.clone();
    let icon = if pending.icon {
        Some(IconSwap::start(
            &next_icon_path(id)?,
            &registry::icon_path(id)?,
        )?)
    } else {
        None
    };
    if let Some(name) = &pending.name {
        rec.name = name.clone();
    }
    let links = match recreate_shortcuts(&rec) {
        Ok(links) => links,
        Err(e) => {
            if let Some(icon) = icon {
                icon.rollback();
            }
            return Err(e);
        }
    };
    rec.shortcuts = links.created.clone();
    // Record everything before committing, so a failure at any step can still be undone completely.
    state.pending = None;
    let saved = registry::save(&rec).and_then(|()| {
        save_state(id, &state).inspect_err(|_| {
            let _ = registry::save(&original);
        })
    });
    if let Err(e) = saved {
        links.rollback();
        if let Some(icon) = icon {
            icon.rollback();
        }
        return Err(e);
    }
    links.commit();
    if let Some(icon) = icon {
        icon.commit();
    }
    info!("[{id}] applied update {pending:?}");
    Ok(pending)
}

/// Puts the waiting icon in place while keeping the current one as `icon.prev` until committed.
pub(crate) struct IconSwap {
    next: PathBuf,
    current: PathBuf,
    prev: PathBuf,
}

impl IconSwap {
    pub(crate) fn start(next: &Path, current: &Path) -> Result<Self> {
        if !next.exists() {
            bail!("the downloaded icon is missing; check for updates again");
        }
        let swap = Self {
            next: next.to_path_buf(),
            current: current.to_path_buf(),
            prev: current.with_extension("ico.prev"),
        };
        let _ = std::fs::remove_file(&swap.prev);
        if current.exists() {
            std::fs::rename(current, &swap.prev).context("failed to replace the icon")?;
        }
        if let Err(e) = std::fs::rename(next, current) {
            let _ = std::fs::rename(&swap.prev, current);
            return Err(e).context("failed to replace the icon");
        }
        Ok(swap)
    }

    pub(crate) fn commit(self) {
        let _ = std::fs::remove_file(&self.prev);
    }

    pub(crate) fn rollback(self) {
        let _ = std::fs::rename(&self.current, &self.next);
        let _ = std::fs::rename(&self.prev, &self.current);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_swap_commits_or_restores() {
        let dir = std::env::temp_dir().join(format!("pwa-rt-icon-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (next, current) = (dir.join("icon.next.ico"), dir.join("icon.ico"));
        let read = |p: &Path| std::fs::read_to_string(p).ok();

        std::fs::write(&current, "old").unwrap();
        std::fs::write(&next, "new").unwrap();
        IconSwap::start(&next, &current).unwrap().rollback();
        assert_eq!(read(&current).as_deref(), Some("old"));
        assert_eq!(
            read(&next).as_deref(),
            Some("new"),
            "a retry needs the waiting icon"
        );

        IconSwap::start(&next, &current).unwrap().commit();
        assert_eq!(read(&current).as_deref(), Some("new"));
        assert!(!next.exists() && !current.with_extension("ico.prev").exists());

        assert!(IconSwap::start(&next, &current).is_err(), "nothing waiting");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn empty_pending_is_dropped() {
        assert!(Pending::default().is_empty());
        assert!(
            !Pending {
                name: Some("New".into()),
                icon: false
            }
            .is_empty()
        );
    }

    #[test]
    fn state_round_trip_uses_camel_case() {
        let state = State {
            checked_at: 5,
            pending: Some(Pending {
                name: None,
                icon: true,
            }),
        };
        let text = serde_json::to_string(&state).unwrap();
        assert!(text.contains("checkedAt"), "{text}");
        let back: State = serde_json::from_str(&text).unwrap();
        assert_eq!(back.pending, state.pending);
    }
}
