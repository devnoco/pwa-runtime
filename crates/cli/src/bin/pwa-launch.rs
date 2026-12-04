//! GUI launcher used by shortcuts. Opens an installed app without a console window.
//! If a hub (the shared engine process) is running, it forwards "open app" and exits; otherwise this process becomes the hub.
//! Usage: `pwa-launch.exe <app-id>`, `pwa-launch.exe --manager`, or `pwa-launch.exe --move-data <folder> | --default`
//! (started by the manager to move app data once the hub has exited)
//! Log: %LOCALAPPDATA%\pwa-runtime\logs\hub.log (rotated to hub.log.old above 1 MiB)
#![windows_subsystem = "windows"]

use std::fs::OpenOptions;

use anyhow::{Context, Result};
use pwa_runtime_installer::registry;

const MAX_LOG_BYTES: u64 = 1024 * 1024;

fn main() {
    if let Err(e) = real_main() {
        log::error!("{e:#}");
        show_error(&format!("{e:#}"));
        std::process::exit(1);
    }
}

fn real_main() -> Result<()> {
    // Started by the hub to move app data once the hub has exited (see data_move_helper).
    if std::env::args().nth(1).as_deref() == Some("--move-data") {
        init_file_log();
        let target = match std::env::args().nth(2) {
            Some(arg) if arg == "--default" => None,
            Some(folder) => Some(std::path::PathBuf::from(folder)),
            None => anyhow::bail!("usage: pwa-launch --move-data <folder> | --default"),
        };
        log::info!("data move helper (pid {})", std::process::id());
        return pwa_runtime_manager::data_move_helper::run(target);
    }
    if std::env::args().nth(1).as_deref() == Some("--manager") {
        init_file_log();
        log::info!("manager launch (pid {})", std::process::id());
        return pwa_runtime::open_manager();
    }
    let id = std::env::args()
        .nth(1)
        .context("usage: pwa-launch <app-id>")?
        .to_ascii_lowercase();
    registry::validate_id(&id)?;
    init_file_log();
    log::info!("[{id}] launch (pid {})", std::process::id());
    pwa_runtime::open_app(&id)
}

fn init_file_log() {
    let Ok(dir) = registry::logs_dir() else {
        return;
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join("hub.log");
    if std::fs::metadata(&path)
        .map(|m| m.len() > MAX_LOG_BYTES)
        .unwrap_or(false)
    {
        let _ = std::fs::rename(&path, dir.join("hub.log.old"));
    }
    if let Ok(file) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
            .target(env_logger::Target::Pipe(Box::new(file)))
            .try_init();
    }
}

/// There is no console, so errors are shown in a message box.
fn show_error(message: &str) {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    let wide = |s: &str| {
        OsStr::new(s)
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<u16>>()
    };
    let text = wide(message);
    let title = wide("pwa-runtime");
    // SAFETY: passes NUL-terminated UTF-16 buffers and shows a synchronous message box with no owner window.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            0x10, /* MB_ICONERROR */
        );
    }
}

#[link(name = "user32")]
unsafe extern "system" {
    fn MessageBoxW(
        hwnd: *mut core::ffi::c_void,
        text: *const u16,
        caption: *const u16,
        utype: u32,
    ) -> i32;
}
