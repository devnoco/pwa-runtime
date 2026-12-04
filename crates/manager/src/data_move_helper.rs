//! The helper that moves app data for the manager. The manager runs on the engine whose folder moves,
//! so it can't move it itself: the hub starts `pwa-launch --move-data`, closes every window and exits;
//! this helper waits for that, moves the data with a Windows progress dialog, and opens the manager again.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use log::info;
use pwa_runtime_core::locale::pick;
use pwa_runtime_installer::{data_move, registry};

/// How long the hub gets to close its windows and exit.
const HUB_EXIT_TIMEOUT: Duration = Duration::from_secs(60);

/// The arguments for `pwa-launch` that start the helper.
pub fn launch_arguments(target: Option<&Path>) -> Vec<String> {
    match target {
        Some(folder) => vec!["--move-data".into(), folder.display().to_string()],
        None => vec!["--move-data".into(), "--default".into()],
    }
}

/// Moves app data into `target` (`None`: back to the default place), then opens the manager again,
/// whether the move worked or not: it shows where the data is now.
pub fn run(target: Option<PathBuf>) -> Result<()> {
    let result = move_with_progress(target.as_deref());
    reopen_manager();
    result
}

fn move_with_progress(target: Option<&Path>) -> Result<()> {
    let started = Instant::now();
    while data_move::engine_in_use() {
        if started.elapsed() > HUB_EXIT_TIMEOUT {
            bail!(
                "{}",
                pick(
                    "앱이 닫히지 않아 데이터를 옮기지 못했어요. 앱을 모두 닫은 뒤 다시 해 주세요",
                    "The apps didn't close, so app data was not moved. Close all apps and try again",
                )
            );
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    let plan = data_move::plan(target)?;
    info!("moving app data to {}", plan.to.display());
    let dialog = Progress::start(&plan);
    let total = plan.bytes;
    let result = data_move::run(&plan, |copied| {
        if let Some(dialog) = &dialog {
            dialog.set(copied, total);
        }
    });
    drop(dialog);
    result
}

fn reopen_manager() {
    let Ok(launcher) = registry::bin_dir().map(|bin| bin.join(pwa_runtime_installer::LAUNCHER_EXE))
    else {
        return;
    };
    if let Err(e) = std::process::Command::new(launcher)
        .arg("--manager")
        .spawn()
    {
        log::warn!("could not open the manager again: {e}");
    }
}

/// The Windows progress dialog, closed when dropped. Purely informative: the move can't be cancelled
/// halfway, so the dialog has no Cancel button.
struct Progress(windows::Win32::UI::Shell::IProgressDialog);

impl Progress {
    fn start(plan: &data_move::Plan) -> Option<Self> {
        use windows::Win32::System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        };
        use windows::Win32::UI::Shell::{
            CLSID_ProgressDialog, IProgressDialog, PROGDLG_AUTOTIME, PROGDLG_NOCANCEL,
            PROGDLG_NORMAL,
        };
        use windows::core::HSTRING;
        let title = HSTRING::from(pick("앱 데이터를 옮기는 중", "Moving app data"));
        let from = HSTRING::from(format!(
            "{} {}",
            pick("지금:", "From:"),
            plan.from.display()
        ));
        let to = HSTRING::from(format!("{} {}", pick("새 위치:", "To:"), plan.to.display()));
        // SAFETY: creates the shell's progress dialog on this thread's apartment and passes strings that
        // live until each call returns.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let dialog: IProgressDialog =
                CoCreateInstance(&CLSID_ProgressDialog, None, CLSCTX_INPROC_SERVER).ok()?;
            dialog.SetTitle(&title).ok()?;
            dialog.SetLine(1, &from, true, None).ok()?;
            dialog.SetLine(2, &to, true, None).ok()?;
            dialog
                .StartProgressDialog(
                    None,
                    None,
                    PROGDLG_NORMAL | PROGDLG_AUTOTIME | PROGDLG_NOCANCEL,
                    None,
                )
                .ok()?;
            Some(Self(dialog))
        }
    }

    fn set(&self, done: u64, total: u64) {
        // SAFETY: updates a dialog this struct started.
        unsafe {
            let _ = self.0.SetProgress64(done, total.max(1));
        }
    }
}

impl Drop for Progress {
    fn drop(&mut self) {
        // SAFETY: stops the dialog this struct started.
        unsafe {
            let _ = self.0.StopProgressDialog();
        }
    }
}
