//! Per-user install and removal of the runtime itself (no admin rights needed).
//!
//! What setup does
//! - Places the three executables in `%LOCALAPPDATA%\pwa-runtime\bin`
//! - Adds bin to the user PATH (HKCU\Environment, keeping `%VAR%` entries as written)
//! - Registers the native messaging host for the browser extension
//! - Registers under "Installed apps" (HKCU ...\Uninstall\PwaRuntime) so it can be removed from Settings
//!
//! Uninstall reverses all of this. User data of installed PWAs is deleted only with `purge_apps`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use log::{info, warn};
use pwa_runtime_core::locale::pick;

use crate::{native_host, registry, winreg};

pub const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\PwaRuntime";
const ENV_KEY: &str = "Environment";
/// Development extension ID, fixed by the `key` in the extension manifest.
pub const DEFAULT_EXTENSION_ID: &str = include_str!("../../../extension/EXTENSION_ID");

/// AppUserModelID shared by the manager window and its shortcut.
pub const MANAGER_APP_USER_MODEL_ID: &str = "PwaRuntime.Manager";
/// All localized names, so a shortcut can still be removed after the display language changes.
const MANAGER_SHORTCUT_NAMES: [&str; 2] = ["PWA Runtime 관리자.lnk", "PWA Runtime Manager.lnk"];

fn manager_shortcut_name() -> &'static str {
    pick(MANAGER_SHORTCUT_NAMES[0], MANAGER_SHORTCUT_NAMES[1])
}

fn remove_manager_shortcuts() -> Result<()> {
    let dir = crate::shortcut::start_menu_dir()?;
    for name in MANAGER_SHORTCUT_NAMES {
        let _ = std::fs::remove_file(dir.join(name));
    }
    Ok(())
}

/// (Re)creates the manager shortcut in the Start menu. setup owns this file, so it is overwritten.
fn create_manager_shortcut(launcher: &Path) -> Result<PathBuf> {
    remove_manager_shortcuts()?;
    let lnk = crate::shortcut::start_menu_dir()?.join(manager_shortcut_name());
    crate::shortcut::create(
        &lnk,
        &crate::shortcut::ShortcutSpec {
            target: launcher,
            args: "--manager",
            icon: launcher,
            description: pick(
                "PWA Runtime: 설치한 웹 앱 관리",
                "PWA Runtime: manage installed web apps",
            ),
            app_user_model_id: MANAGER_APP_USER_MODEL_ID,
        },
    )?;
    Ok(lnk)
}

/// Extension IDs assigned by the browser stores. They are allowed by default next to the development ID.
pub const STORE_EXTENSION_IDS: &[&str] = &[
    "oonmdmokehjlfmgcgiaillllhknpmhee", // Microsoft Edge Add-ons
    "pcmfiffemkedkkpblcnkdcbcohlopaik", // Chrome Web Store
];

pub fn default_extension_id() -> &'static str {
    DEFAULT_EXTENSION_ID.trim()
}

/// The development ID and every store ID: what setup allows unless told otherwise.
pub fn default_extension_ids() -> Vec<String> {
    std::iter::once(default_extension_id())
        .chain(STORE_EXTENSION_IDS.iter().copied())
        .map(String::from)
        .collect()
}

#[derive(Debug, Default)]
pub struct SetupReport {
    pub bin_dir: PathBuf,
    pub path_added: bool,
    pub host_registered: bool,
    pub webview2: Option<String>,
}

/// Data from when the manager ran its own engine. It now uses a profile inside the shared engine.
fn remove_standalone_manager_data() {
    let Ok(dir) = registry::root_dir().map(|root| root.join("manager")) else {
        return;
    };
    if dir.exists()
        && let Err(e) = std::fs::remove_dir_all(&dir)
    {
        log::warn!("failed to remove {}: {e}", dir.display());
    }
}

pub fn install(extension_ids: &[String], add_to_path: bool) -> Result<SetupReport> {
    let launcher = crate::deploy_binaries()?;
    let bin = launcher.parent().context("bin dir")?.to_path_buf();
    let cli = bin.join(crate::CLI_EXE);

    let mut report = SetupReport {
        bin_dir: bin.clone(),
        webview2: pwa_runtime_core::webview_version().ok(),
        ..Default::default()
    };

    if add_to_path {
        report.path_added = add_user_path(&bin)?;
    }
    if let Some(first) = extension_ids.first() {
        native_host::register_many(&bin.join(native_host::HOST_EXE), extension_ids)
            .with_context(|| format!("register native host for {first}"))?;
        report.host_registered = true;
    }

    create_manager_shortcut(&launcher)?;
    remove_standalone_manager_data();

    write_uninstall_entry(&cli)?;
    info!("setup complete: {}", bin.display());
    Ok(report)
}

/// Rewrites the "Installed apps" entry the way this version writes it, if there is one. A self-update keeps
/// the entry the first setup wrote, so the hub refreshes it when it starts.
pub fn refresh_uninstall_entry() -> Result<()> {
    // Only an existing entry: a development build run from target\ must not register itself.
    if winreg::get_string(UNINSTALL_KEY, Some("DisplayName"))?.is_none() {
        return Ok(());
    }
    write_uninstall_entry(&registry::bin_dir()?.join(crate::CLI_EXE))
}

fn write_uninstall_entry(cli: &Path) -> Result<()> {
    winreg::set_string(UNINSTALL_KEY, Some("DisplayName"), "PWA Runtime", false)?;
    set_display_version(env!("CARGO_PKG_VERSION"))?;
    // The same publisher as the store listings and the winget package (devnoco.PWARuntime).
    winreg::set_string(UNINSTALL_KEY, Some("Publisher"), "devnoco", false)?;
    winreg::set_string(
        UNINSTALL_KEY,
        Some("URLInfoAbout"),
        "https://github.com/devnoco/pwa-runtime",
        false,
    )?;
    winreg::set_string(
        UNINSTALL_KEY,
        Some("InstallLocation"),
        &registry::root_dir()?.display().to_string(),
        false,
    )?;
    winreg::set_string(
        UNINSTALL_KEY,
        Some("DisplayIcon"),
        &cli.display().to_string(),
        false,
    )?;
    winreg::set_string(
        UNINSTALL_KEY,
        Some("UninstallString"),
        &format!("\"{}\" setup --uninstall", cli.display()),
        false,
    )?;
    // Package managers (winget) remove programs without a console to answer in; the plain command asks first.
    winreg::set_string(
        UNINSTALL_KEY,
        Some("QuietUninstallString"),
        &format!("\"{}\" setup --uninstall --yes", cli.display()),
        false,
    )?;
    winreg::set_dword(UNINSTALL_KEY, "NoModify", 1)?;
    winreg::set_dword(UNINSTALL_KEY, "NoRepair", 1)
}

/// Version shown in the "Installed apps" list.
pub fn set_display_version(version: &str) -> Result<()> {
    winreg::set_string(UNINSTALL_KEY, Some("DisplayVersion"), version, false)
}

#[derive(Debug, Default)]
pub struct UninstallReport {
    pub apps: Vec<String>,
    pub purged: bool,
    /// Data folders that could not be deleted. Everything else was removed.
    pub left_behind: Vec<PathBuf>,
}

/// Removes the runtime. Installed apps are removed first; if any of them cannot be, the runtime itself
/// (executables, PATH entry, "Installed apps" entry) is kept so the uninstall can simply be run again.
pub fn uninstall(purge_apps: bool) -> Result<UninstallReport> {
    // Open apps lock their files; refuse before changing anything.
    if crate::status::any_app_open() || (purge_apps && crate::data_move::engine_in_use()) {
        return Err(crate::user_error::UserError::EngineRunning.into());
    }
    let mut report = UninstallReport {
        purged: purge_apps,
        ..Default::default()
    };
    let mut failed = Vec::new();
    for app in registry::list()? {
        match crate::uninstall(&app.id, purge_apps) {
            Ok(_) => report.apps.push(app.id),
            Err(e) => {
                warn!("failed to uninstall {}: {e:#}", app.id);
                failed.push(format!("{}: {e:#}", app.id));
            }
        }
    }
    if !failed.is_empty() {
        bail!(
            "some apps could not be removed, so PWA Runtime was kept; fix the cause and run the uninstall again\n{}",
            failed.join("\n")
        );
    }
    native_host::unregister()?;
    remove_manager_shortcuts()?;
    remove_user_path(&registry::bin_dir()?)?;
    winreg::delete_tree(UNINSTALL_KEY)?;
    schedule_bin_removal(&registry::bin_dir()?)?;
    if purge_apps {
        // App data moved to another drive is its own `PWA Runtime` folder: delete that folder, never the
        // folder the user picked to hold it. In the default place it is `engine\webview2`, under `engine`.
        let engine = match registry::load_settings()?.engine_dir {
            Some(moved) => moved,
            None => registry::root_dir()?.join("engine"),
        };
        let settings = registry::settings_path()?;
        if settings.exists() {
            let _ = std::fs::remove_file(&settings);
        }
        for dir in [registry::apps_dir()?, engine] {
            if dir.exists()
                && let Err(e) = std::fs::remove_dir_all(&dir)
            {
                warn!("failed to delete {}: {e}", dir.display());
                report.left_behind.push(dir);
            }
        }
    }
    Ok(report)
}

/// A running exe cannot be deleted, so schedule deleting the bin folder after this process exits.
/// Only the fixed path defined in this module (`%LOCALAPPDATA%\pwa-runtime\bin`) is used.
fn schedule_bin_removal(bin: &Path) -> Result<()> {
    let expected = registry::root_dir()?.join("bin");
    if bin != expected || !bin.exists() {
        return Ok(());
    }
    use std::os::windows::process::CommandExt;
    let path = bin.display().to_string();
    if path.contains('"') {
        return Ok(()); // cannot occur in a Windows path, but block it anyway against command injection
    }
    // cmd does not understand Rust's default argument escaping (\"), so pass the command in cmd syntax.
    // With /c "...", cmd strips only the first and last quote.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("cmd.exe")
        .raw_arg(format!(
            "/d /c \"ping -n 3 127.0.0.1 >nul & rd /s /q \"{path}\"\""
        ))
        .creation_flags(CREATE_NO_WINDOW)
        .current_dir(std::env::temp_dir())
        .spawn()
        .context("failed to schedule bin removal")?;
    Ok(())
}

fn path_entries(raw: &str) -> Vec<String> {
    raw.split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

fn same_path(entry: &str, dir: &Path) -> bool {
    let expanded = expand_env(entry);
    let norm = |s: &str| s.trim_end_matches('\\').to_ascii_lowercase();
    norm(&expanded) == norm(&dir.display().to_string())
}

fn expand_env(s: &str) -> String {
    // Expands only %VAR% references (for comparison).
    let mut out = String::new();
    let mut rest = s;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                let var = &after[..end];
                out.push_str(&std::env::var(var).unwrap_or_else(|_| format!("%{var}%")));
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Adds dir to the user PATH. Returns false if it is already there.
pub fn add_user_path(dir: &Path) -> Result<bool> {
    let current = winreg::get_string(ENV_KEY, Some("Path"))?.unwrap_or_default();
    let mut entries = path_entries(&current);
    if entries.iter().any(|e| same_path(e, dir)) {
        return Ok(false);
    }
    entries.push(dir.display().to_string());
    winreg::set_string(ENV_KEY, Some("Path"), &entries.join(";"), true)?;
    broadcast_env_change();
    Ok(true)
}

pub fn remove_user_path(dir: &Path) -> Result<bool> {
    let Some(current) = winreg::get_string(ENV_KEY, Some("Path"))? else {
        return Ok(false);
    };
    let entries = path_entries(&current);
    let kept: Vec<String> = entries
        .iter()
        .filter(|e| !same_path(e, dir))
        .cloned()
        .collect();
    if kept.len() == entries.len() {
        return Ok(false);
    }
    winreg::set_string(ENV_KEY, Some("Path"), &kept.join(";"), true)?;
    broadcast_env_change();
    Ok(true)
}

/// Tells newly opened terminals and Explorer to reload environment variables.
fn broadcast_env_change() {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
    };
    let env: Vec<u16> = "Environment".encode_utf16().chain(Some(0)).collect();
    // SAFETY: standard WM_SETTINGCHANGE broadcast. lParam is a NUL-terminated string that lives for the whole call.
    unsafe {
        let _ = SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(env.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            2000,
            None,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_matching_handles_env_vars_and_case() {
        let local = std::env::var("LOCALAPPDATA").unwrap();
        let dir = PathBuf::from(&local).join(r"pwa-runtime\bin");
        assert!(same_path(r"%LOCALAPPDATA%\pwa-runtime\bin", &dir));
        assert!(same_path(&format!(r"{}\PWA-RUNTIME\BIN\", local), &dir));
        assert!(!same_path(r"C:\other", &dir));
        assert_eq!(path_entries("a; ;b;;c "), vec!["a", "b", "c"]);
    }

    #[test]
    fn embedded_extension_id_is_valid() {
        assert!(native_host::is_valid_extension_id(default_extension_id()));
    }

    #[test]
    fn store_ids_are_valid_and_distinct() {
        let ids = default_extension_ids();
        assert!(
            ids.iter().all(|id| native_host::is_valid_extension_id(id)),
            "{ids:?}"
        );
        let mut unique = ids.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), ids.len(), "duplicate id in {ids:?}");
    }
}
