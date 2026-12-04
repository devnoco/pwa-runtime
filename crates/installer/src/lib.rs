//! Installer: manifests, icons, app registration, Windows shortcuts and removal.

mod binaries;
pub mod cleanup;
pub mod custom_icon;
pub mod custom_name;
pub mod data_move;
pub mod icon;
pub mod letter_icon;
pub mod manifest;
pub mod native_host;
pub mod profile_removal;
pub mod registry;
pub mod self_update;
pub mod setup;
pub mod shortcut;
pub mod status;
pub mod update;
pub mod user_error;
pub mod winreg;

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use log::{info, warn};
use pwa_runtime_core::AppOrigin;
use pwa_runtime_core::policy::redact_url;

pub use manifest::{ManifestInfo, fetch_manifest};
pub use registry::AppRecord;

/// GUI executable that shortcuts point to (no console window).
pub const LAUNCHER_EXE: &str = "pwa-launch.exe";
pub const CLI_EXE: &str = "pwa-runtime.exe";

#[derive(Debug, Clone)]
pub struct InstallOptions {
    pub app_id: Option<String>,
    pub desktop_shortcut: bool,
    pub hibernate_after_secs: u64,
    /// Reinstall over an existing app: recreate its registration and shortcuts, keeping user data.
    pub replace: bool,
}

/// App ID to install under. Defaults to the origin's host name.
pub fn resolve_app_id(info: &ManifestInfo, requested: Option<&str>) -> Result<String> {
    let id = match requested {
        Some(id) => id.to_ascii_lowercase(),
        None => AppOrigin::new(&info.start_url).app_id(),
    };
    registry::validate_id(&id)?;
    Ok(id)
}

/// Copies the executables to `%LOCALAPPDATA%\pwa-runtime\bin`, so shortcuts never point at a temporary
/// location such as the build folder. Skipped when already running from bin. The three files are replaced
/// as one unit: if any of them cannot be replaced, bin keeps the complete previous version.
pub fn deploy_binaries() -> Result<PathBuf> {
    let bin = registry::bin_dir()?;
    let current = std::env::current_exe()?;
    let src_dir = current.parent().context("exe has no parent dir")?;
    let same_dir = std::fs::canonicalize(src_dir).ok() == std::fs::canonicalize(&bin).ok();
    if !same_dir {
        binaries::replace(&registry::root_dir()?, &bin, |staging| {
            for name in binaries::EXES {
                let src = src_dir.join(name);
                if !src.exists() {
                    bail!("{name} not found next to {}", current.display());
                }
                std::fs::copy(&src, staging.join(name))
                    .with_context(|| format!("failed to copy {name}"))?;
            }
            Ok(())
        })?;
    }
    Ok(bin.join(LAUNCHER_EXE))
}

/// Installs an app. The caller must get the user's approval first.
pub fn install(info: &ManifestInfo, opts: &InstallOptions) -> Result<AppRecord> {
    let id = resolve_app_id(info, opts.app_id.as_deref())?;
    let previous_links = if registry::exists(&id)? {
        if !opts.replace {
            bail!(
                "app '{id}' is already installed (use --replace to reinstall; user data is kept)"
            );
        }
        match registry::load(&id) {
            Ok(rec) => rec.shortcuts,
            // A damaged registration is repaired by reinstalling over it; the profile is kept.
            // Its shortcut list is unknown, so take over the ones that carry this app's ID.
            Err(e) => {
                warn!("[{id}] replacing a damaged registration: {e:#}");
                links_of(&id, &info.name, opts.desktop_shortcut)
            }
        }
    } else {
        profile_removal::clear_before_install(&id)?;
        Vec::new()
    };

    deploy_binaries()?;
    let icon_path = registry::icon_path(&id)?;
    let site_icon = match (&info.manifest_url, icon::choose(&info.icons)) {
        // A manifest promises its icons, so a broken one is an error worth seeing.
        (Some(_), Some(icon)) => {
            icon::download_as_ico(icon, &icon_path)
                .with_context(|| format!("icon {}", redact_url(icon.src.as_str())))?;
            true
        }
        // A website's icons are guesses (favicon.ico may not exist); use the first that works.
        (None, Some(_)) => {
            icon::download_first_as_ico(&icon::candidates(&info.icons), &icon_path).is_some()
        }
        (_, None) => false,
    };
    if !site_icon {
        info!("[{id}] the site has no usable icon; drawing a letter icon");
        letter_icon::write(&info.name, &id, &icon_path);
    }
    // Reinstalling keeps a desktop shortcut the app already had, even when not asked for again.
    let had_desktop = shortcut::desktop_dir().is_some_and(|d| {
        previous_links
            .iter()
            .any(|lnk| lnk.parent() == Some(d.as_path()))
    });
    let links = replace_shortcuts(
        &previous_links,
        &id,
        &info.name,
        &info.start_url,
        opts.desktop_shortcut || had_desktop,
    )?;
    let created = links.created.clone();

    let rec = AppRecord {
        id: id.clone(),
        name: info.name.clone(),
        start_url: info.start_url.clone(),
        scope: info.scope.clone(),
        manifest_url: info.manifest_url.clone(),
        installed_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        hibernate_after_secs: opts.hibernate_after_secs,
        shortcuts: created,
        custom_icon: false,
        custom_name: false,
        // Reading the page is something the user allows for an app they know; a reinstall starts off.
        ai_read: false,
        ai_control: false,
    };
    if let Err(e) = registry::save(&rec) {
        links.rollback();
        return Err(e);
    }
    links.commit();
    // An update found for the previous registration no longer applies.
    for stale in update::files(&id)? {
        let _ = std::fs::remove_file(stale);
    }
    info!("installed {id}");
    Ok(rec)
}

/// Where an app's shortcuts go: the Start menu, plus the desktop if asked.
///
/// Another program may already have a shortcut with the app's name there (the desktop app of the same
/// service, for example). It is never replaced: the app's ID is added to the name instead, as in
/// "Notion (www.notion.so)", then a number. A path counts as free when nothing is there, it is one of
/// `ours` (the app's registered shortcuts), or it carries this app's ID.
fn shortcut_paths(id: &str, name: &str, desktop: bool, ours: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut dirs = vec![shortcut::start_menu_dir()?];
    if desktop {
        match shortcut::desktop_dir() {
            Some(d) => dirs.push(d),
            None => warn!("desktop folder not found; skipping desktop shortcut"),
        }
    }
    let aumid = pwa_runtime_core::app_user_model_id(id);
    let free = |lnk: &PathBuf| {
        !lnk.exists()
            || ours.contains(lnk)
            || shortcut::read_app_user_model_id(lnk).is_ok_and(|found| found == aumid)
    };
    let base = shortcut::sanitize_file_name(name, id);
    let names = std::iter::once(base.clone())
        .chain(std::iter::once(format!("{base} ({id})")))
        .chain((2..100).map(|n| format!("{base} ({id}) {n}")));
    for candidate in names {
        let file_name = format!("{}.lnk", shortcut::sanitize_file_name(&candidate, id));
        let paths: Vec<PathBuf> = dirs.iter().map(|d| d.join(&file_name)).collect();
        if paths.iter().all(free) {
            return Ok(paths);
        }
    }
    bail!("every shortcut name for '{name}' is already taken")
}

/// Replaces an app's shortcuts (`old`, from its registration) with new ones. Nothing is lost until the caller
/// commits: see [`LinkSwap`].
fn replace_shortcuts(
    old: &[PathBuf],
    id: &str,
    name: &str,
    start_url: &url::Url,
    desktop: bool,
) -> Result<LinkSwap> {
    let launcher = registry::bin_dir()?.join(LAUNCHER_EXE);
    let icon_path = registry::icon_path(id)?;
    let icon_for_link: &Path = if icon_path.exists() {
        &icon_path
    } else {
        &launcher
    };
    let description = format!("{name} ({})", AppOrigin::new(start_url).display());
    let aumid = pwa_runtime_core::app_user_model_id(id);
    let new = shortcut_paths(id, name, desktop, old)?;
    // A shortcut already at a new path carries this app's ID (see shortcut_paths): replace it too.
    let mut replaced = owned_shortcuts(old);
    for lnk in &new {
        if lnk.exists() && !replaced.contains(lnk) {
            replaced.push(lnk.clone());
        }
    }
    LinkSwap::start(&replaced, &new, |lnk| {
        shortcut::create(
            lnk,
            &shortcut::ShortcutSpec {
                target: &launcher,
                args: id,
                icon: icon_for_link,
                description: &description,
                app_user_model_id: &aumid,
            },
        )
    })
}

/// Existing shortcuts at this app's shortcut paths that point to this app (they carry its AppUserModelID).
fn links_of(id: &str, name: &str, desktop: bool) -> Vec<PathBuf> {
    let aumid = pwa_runtime_core::app_user_model_id(id);
    shortcut_paths(id, name, desktop, &[])
        .unwrap_or_default()
        .into_iter()
        .filter(|lnk| {
            lnk.exists() && shortcut::read_app_user_model_id(lnk).is_ok_and(|found| found == aumid)
        })
        .collect()
}

/// Shortcuts from a registration that this project may touch. Even if app.json was tampered with, nothing
/// outside the shortcut folders and nothing that is not a .lnk is ever moved or deleted.
fn owned_shortcuts(links: &[PathBuf]) -> Vec<PathBuf> {
    let allowed_dirs: Vec<PathBuf> = [shortcut::start_menu_dir().ok(), shortcut::desktop_dir()]
        .into_iter()
        .flatten()
        .collect();
    links
        .iter()
        .filter(|lnk| {
            let safe = lnk
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
                && lnk
                    .parent()
                    .is_some_and(|p| allowed_dirs.iter().any(|d| d == p));
            if !safe {
                warn!("skip unexpected shortcut path {}", lnk.display());
            }
            safe
        })
        .cloned()
        .collect()
}

/// A shortcut replacement in progress. The old shortcuts are parked as `.lnk.bak` and the new ones exist;
/// [`commit`](Self::commit) deletes the parked ones, [`rollback`](Self::rollback) puts them back.
/// Either way the user never ends up without a working shortcut.
#[must_use]
pub(crate) struct LinkSwap {
    pub(crate) created: Vec<PathBuf>,
    parked: Vec<(PathBuf, PathBuf)>,
}

impl LinkSwap {
    fn start(
        old: &[PathBuf],
        new: &[PathBuf],
        create: impl Fn(&Path) -> Result<()>,
    ) -> Result<Self> {
        // Check for name clashes before touching anything.
        if let Some(taken) = new.iter().find(|lnk| lnk.exists() && !old.contains(lnk)) {
            bail!(
                "a shortcut with the same name already exists: {}",
                taken.display()
            );
        }
        let mut swap = Self {
            created: Vec::new(),
            parked: Vec::new(),
        };
        for lnk in old.iter().filter(|lnk| lnk.exists()) {
            let parked = lnk.with_extension("lnk.bak");
            let _ = std::fs::remove_file(&parked);
            if let Err(e) = std::fs::rename(lnk, &parked) {
                swap.rollback();
                return Err(e).with_context(|| format!("failed to move {} aside", lnk.display()));
            }
            swap.parked.push((lnk.clone(), parked));
        }
        for lnk in new {
            if let Err(e) = create(lnk) {
                swap.rollback();
                return Err(e);
            }
            swap.created.push(lnk.clone());
        }
        Ok(swap)
    }

    pub(crate) fn commit(self) {
        for (lnk, parked) in &self.parked {
            match std::fs::remove_file(parked) {
                Ok(()) if !self.created.contains(lnk) => info!("removed {}", lnk.display()),
                Ok(()) => {}
                Err(e) => warn!("failed to remove {}: {e}", parked.display()),
            }
        }
        shortcut::notify_icons_changed();
    }

    pub(crate) fn rollback(self) {
        for lnk in &self.created {
            let _ = std::fs::remove_file(lnk);
        }
        for (lnk, parked) in &self.parked {
            if let Err(e) = std::fs::rename(parked, lnk) {
                warn!("failed to restore {}: {e}", lnk.display());
            }
        }
    }
}

/// Recreates shortcuts after a name or icon change. A desktop shortcut is created only if one existed before.
pub(crate) fn recreate_shortcuts(rec: &AppRecord) -> Result<LinkSwap> {
    let desktop = shortcut::desktop_dir().is_some_and(|d| {
        rec.shortcuts
            .iter()
            .any(|lnk| lnk.parent() == Some(d.as_path()))
    });
    replace_shortcuts(&rec.shortcuts, &rec.id, &rec.name, &rec.start_url, desktop)
}

/// Deletes the app's shortcuts. Returns how many were deleted and the ones that could not be.
fn remove_shortcuts(rec: &AppRecord) -> (usize, Vec<PathBuf>) {
    let mut removed = 0;
    let mut failed = Vec::new();
    for lnk in owned_shortcuts(&rec.shortcuts) {
        match std::fs::remove_file(&lnk) {
            Ok(()) => {
                info!("removed {}", lnk.display());
                removed += 1;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                warn!("failed to remove {}: {e}", lnk.display());
                failed.push(lnk);
            }
        }
    }
    (removed, failed)
}

/// Longest hibernate delay accepted: a day. Anything longer is "never" in practice, which is 0.
pub const MAX_HIBERNATE_AFTER_SECS: u64 = 24 * 60 * 60;

/// Sets how long an app waits after it is minimized before it hibernates; 0 keeps it awake. An open window
/// picks this up when it is opened again (the manager also tells the hub, which applies it at once).
pub fn set_hibernate_after(id: &str, secs: u64) -> Result<()> {
    let min = pwa_runtime_core::MIN_HIBERNATE_AFTER.as_secs();
    if secs != 0 && !(min..=MAX_HIBERNATE_AFTER_SECS).contains(&secs) {
        return Err(user_error::UserError::BadSleepAfter.into());
    }
    let mut rec = registry::load(id)?;
    rec.hibernate_after_secs = secs;
    registry::save(&rec)?;
    info!("[{id}] hibernate after {secs} s (0: never)");
    Ok(())
}

/// What AI assistants may do with the app through `pwa-runtime mcp`: nothing, read its page, or also act
/// in it. Acting implies reading.
pub fn set_ai_access(id: &str, read: bool, control: bool) -> Result<()> {
    let mut rec = registry::load(id)?;
    rec.ai_read = read || control;
    rec.ai_control = control;
    registry::save(&rec)?;
    info!(
        "[{id}] AI may read the page: {}, act in it: {control}",
        rec.ai_read
    );
    Ok(())
}

/// Builds the runtime launch config from a registration.
pub fn app_config(rec: &AppRecord) -> Result<pwa_runtime_core::AppConfig> {
    // Validate the start URL again in case app.json was tampered with.
    let start_url = pwa_runtime_core::validate_start_url(rec.start_url.as_str())?;
    Ok(pwa_runtime_core::AppConfig {
        start_url,
        app_id: rec.id.clone(),
        // All installed apps share one engine; the app ID is the profile name, which keeps their storage apart.
        data_dir: registry::engine_data_dir()?,
        profile: Some(rec.id.clone()),
        hibernate_after: (rec.hibernate_after_secs > 0)
            .then(|| std::time::Duration::from_secs(rec.hibernate_after_secs)),
        browser_args: None,
        window_size: (1200, 800),
        window_state: Some(registry::app_dir(&rec.id)?.join("window.json")),
        icon_path: Some(registry::icon_path(&rec.id)?),
        ai_read: rec.ai_read || rec.ai_control,
        ai_control: rec.ai_control,
    })
}

#[derive(Debug, Default)]
pub struct UninstallReport {
    pub removed_shortcuts: usize,
    pub purged_data: bool,
    /// Some data files were still in use; they are deleted the next time the runtime starts.
    pub data_pending: bool,
    pub data_dir: PathBuf,
}

/// Removes the app's registration and shortcuts. User data (its engine profile and app folder) is deleted only when `purge_data` is true.
/// Refused while the app's window is open, because its profile files are locked. A closed app's profile can be deleted even while the engine runs.
pub fn uninstall(id: &str, purge_data: bool) -> Result<UninstallReport> {
    let rec = registry::load(id)?;
    let profile_dir = registry::engine_profile_dir(id)?;
    if status::is_open(id) {
        return Err(user_error::UserError::AppOpen.into());
    }
    let (removed_shortcuts, stuck) = remove_shortcuts(&rec);
    if !stuck.is_empty() {
        // Keep the registration, so running the uninstall again retries exactly these shortcuts.
        let paths: Vec<String> = stuck.iter().map(|p| p.display().to_string()).collect();
        bail!(
            "could not delete these shortcuts (are they open somewhere?); the app is still installed, try again:\n{}",
            paths.join("\n")
        );
    }
    let dir = registry::app_dir(id)?;
    let [update_state, next_icon] = update::files(id)?;
    for f in [registry::icon_path(id)?, update_state, next_icon] {
        let _ = std::fs::remove_file(f);
    }
    // The registration is what makes an app "installed"; if it stays, the uninstall did not happen.
    let record = registry::record_path(id)?;
    match std::fs::remove_file(&record) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e).with_context(|| format!("failed to delete {}", record.display())),
    }
    let mut data_pending = false;
    if purge_data {
        data_pending = !profile_removal::remove(id)?;
        if dir.exists() {
            std::fs::remove_dir_all(&dir)
                .with_context(|| format!("failed to delete {}", dir.display()))?;
        }
    }
    Ok(UninstallReport {
        removed_shortcuts,
        purged_data: purge_data,
        data_pending,
        data_dir: profile_dir,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pwa-rt-links-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make(content: &'static str) -> impl Fn(&Path) -> Result<()> {
        move |lnk| {
            if lnk.exists() {
                bail!("exists");
            }
            Ok(std::fs::write(lnk, content)?)
        }
    }

    fn read(p: &Path) -> Option<String> {
        std::fs::read_to_string(p).ok()
    }

    #[test]
    fn a_name_clash_changes_nothing() {
        let d = dir("clash");
        let (ours, theirs) = (d.join("Memo.lnk"), d.join("Notes.lnk"));
        std::fs::write(&ours, "old").unwrap();
        std::fs::write(&theirs, "another app").unwrap();
        assert!(
            LinkSwap::start(
                std::slice::from_ref(&ours),
                std::slice::from_ref(&theirs),
                make("new")
            )
            .is_err()
        );
        assert_eq!(
            read(&ours).as_deref(),
            Some("old"),
            "the old shortcut must still work"
        );
        assert_eq!(read(&theirs).as_deref(), Some("another app"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_failed_create_restores_the_old_shortcuts() {
        let d = dir("fail");
        let old = [d.join("Memo.lnk"), d.join("desk-Memo.lnk")];
        for lnk in &old {
            std::fs::write(lnk, "old").unwrap();
        }
        let new = [d.join("Notes.lnk"), d.join("desk-Notes.lnk")];
        let second_fails = |lnk: &Path| -> Result<()> {
            if lnk.ends_with("desk-Notes.lnk") {
                bail!("disk full");
            }
            Ok(std::fs::write(lnk, "new")?)
        };
        assert!(LinkSwap::start(&old, &new, second_fails).is_err());
        assert!(old.iter().all(|l| read(l).as_deref() == Some("old")));
        assert!(new.iter().all(|l| !l.exists()));
        assert!(old.iter().all(|l| !l.with_extension("lnk.bak").exists()));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn rollback_after_success_restores_and_commit_cleans_up() {
        let d = dir("commit");
        let old = d.join("Memo.lnk");
        std::fs::write(&old, "old").unwrap();

        let renamed = [d.join("Notes.lnk")];
        LinkSwap::start(std::slice::from_ref(&old), &renamed, make("new"))
            .unwrap()
            .rollback();
        assert_eq!(read(&old).as_deref(), Some("old"));
        assert!(!renamed[0].exists());

        // Same name: the shortcut is recreated in place.
        let swap = LinkSwap::start(
            std::slice::from_ref(&old),
            std::slice::from_ref(&old),
            make("new"),
        )
        .unwrap();
        assert_eq!(swap.created, std::slice::from_ref(&old));
        swap.commit();
        assert_eq!(read(&old).as_deref(), Some("new"));
        assert!(!old.with_extension("lnk.bak").exists());
        let _ = std::fs::remove_dir_all(d);
    }
}
