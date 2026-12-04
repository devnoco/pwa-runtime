//! Moves app data (the shared engine's WebView2 folder) to another folder, usually on another drive, and
//! back to the default place. For people whose system drive runs out of room.
//!
//! Only the engine folder moves; it holds nearly all the bytes. Executables, app registrations and logs
//! stay in `%LOCALAPPDATA%\pwa-runtime`, so shortcuts, PATH and the browser extension host don't change.
//!
//! All or nothing. The engine must be stopped. On the same drive the folder is renamed. Otherwise it is
//! copied next to its new place, checked, and only then renamed into place. `settings.json` switches to
//! the new folder, and the old one is deleted last. A journal records the stage, so a move cut short (a
//! crash, a power cut) is finished or undone the next time the runtime starts.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use log::{info, warn};
use serde::{Deserialize, Serialize};

use crate::registry;
use crate::user_error::UserError;

/// The folder made inside the one the user picks.
pub const FOLDER_NAME: &str = "PWA Runtime";

/// A move that passed every check, ready to run.
#[derive(Debug, Clone)]
pub struct Plan {
    pub from: PathBuf,
    pub to: PathBuf,
    /// Size of the data to move.
    pub bytes: u64,
    /// A rename on the same drive: instant, nothing is copied.
    pub same_volume: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Stage {
    /// Data is on its way; the settings still point at `from`.
    Moving,
    /// Data is complete at `to`; the settings are being switched to it.
    Switching,
    /// The settings point at `to`; `from` is being deleted.
    Cleaning,
}

#[derive(Debug, Serialize, Deserialize)]
struct Journal {
    from: PathBuf,
    to: PathBuf,
    stage: Stage,
}

fn journal_path() -> Result<PathBuf> {
    Ok(registry::root_dir()?.join("data-move.json"))
}

fn write_journal(journal: &Journal) -> Result<()> {
    let path = journal_path()?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(journal)?)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

/// Where a copy is put together before it is renamed into place.
fn staging_path(to: &Path) -> PathBuf {
    let mut name = to.file_name().unwrap_or_default().to_os_string();
    name.push(".moving");
    to.with_file_name(name)
}

/// Whether a hub is running on this data: one hub runs per Windows session, and the hub that owns this
/// data root writes its process ID to the root's `hub-state.json` when it starts.
pub fn engine_in_use() -> bool {
    if !pwa_runtime_core::hub::is_running() {
        return false;
    }
    let pid = registry::hub_state_path()
        .ok()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|state| state.get("pid")?.as_u64());
    // No state here: the running hub keeps its data under another root (a test or benchmark profile).
    pid.is_some_and(|pid| process_alive(pid as u32))
}

fn process_alive(pid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    // SAFETY: opens the process for querying only and closes the handle.
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut code = 0u32;
        let alive = GetExitCodeProcess(process, &mut code).is_ok() && code == STILL_ACTIVE.0 as u32;
        let _ = CloseHandle(process);
        alive
    }
}

/// Checks moving app data into a `PWA Runtime` folder inside `parent`, or back to the default place when
/// `parent` is `None`, with the engine stopped: the plan to run.
pub fn plan(parent: Option<&Path>) -> Result<Plan> {
    if engine_in_use() {
        return Err(UserError::EngineRunning.into());
    }
    recover()?;
    check(parent)
}

/// Everything [`plan`] checks except that the engine is stopped, so the manager (which runs on the
/// engine) can show what a move would do, or why it can't, before it hands over.
pub fn check(parent: Option<&Path>) -> Result<Plan> {
    let from = registry::configured_engine_dir()?;
    if registry::load_settings()?.engine_dir.is_some() && !from.is_dir() {
        return Err(UserError::DataFolderMissing(from.display().to_string()).into());
    }
    let to = match parent {
        Some(parent) => std::path::absolute(parent)?.join(FOLDER_NAME),
        None => registry::default_engine_dir()?,
    };
    if same_path(&from, &to) {
        return Err(UserError::DataAlreadyThere.into());
    }
    if to.starts_with(&from) || from.starts_with(&to) {
        return Err(UserError::DataFolderOverlaps.into());
    }
    if to.exists() && !is_empty_dir(&to) {
        return Err(UserError::DataFolderNotEmpty(to.display().to_string()).into());
    }
    // The nearest folder that exists decides the drive and whether we may write there.
    let anchor = existing_ancestor(&to).context("the folder's drive doesn't exist")?;
    if !is_fixed_drive(&anchor) {
        return Err(UserError::DataFolderNotLocal.into());
    }
    if !can_write(&anchor) {
        return Err(UserError::DataFolderNotWritable.into());
    }
    let bytes = if from.is_dir() {
        crate::status::dir_size(&from)
    } else {
        0
    };
    let same_volume = from.is_dir() && volume_of(&from) == volume_of(&anchor);
    if !same_volume {
        let free = free_space(&anchor).unwrap_or(u64::MAX);
        let needed = bytes + bytes / 10;
        if free < needed {
            return Err(UserError::NotEnoughSpace { needed, free }.into());
        }
    }
    Ok(Plan {
        from,
        to,
        bytes,
        same_volume,
    })
}

/// Runs a checked move. `progress` gets the bytes copied so far (once with everything for a rename).
pub fn run(plan: &Plan, mut progress: impl FnMut(u64)) -> Result<()> {
    if engine_in_use() {
        return Err(UserError::EngineRunning.into());
    }
    let mut journal = Journal {
        from: plan.from.clone(),
        to: plan.to.clone(),
        stage: Stage::Moving,
    };
    write_journal(&journal)?;
    if let Err(e) = put_in_place(plan, &mut progress) {
        undo_move(&journal);
        let _ = std::fs::remove_file(journal_path()?);
        return Err(e);
    }
    journal.stage = Stage::Switching;
    write_journal(&journal)?;
    finish(&mut journal)?;
    info!(
        "app data moved: {} -> {} ({} bytes)",
        plan.from.display(),
        plan.to.display(),
        plan.bytes
    );
    Ok(())
}

/// Gets the data to `to`: a rename, or a copy that is checked before it takes the name.
fn put_in_place(plan: &Plan, progress: &mut impl FnMut(u64)) -> Result<()> {
    if let Some(parent) = plan.to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // An empty folder the user made for this is fine to take over.
    if plan.to.exists() {
        std::fs::remove_dir(&plan.to)
            .with_context(|| format!("cannot use {}", plan.to.display()))?;
    }
    if !plan.from.is_dir() {
        // Nothing stored yet: only the setting moves.
        std::fs::create_dir_all(&plan.to)?;
        progress(0);
        return Ok(());
    }
    if plan.same_volume {
        std::fs::rename(&plan.from, &plan.to).with_context(|| {
            format!(
                "cannot move {} to {}",
                plan.from.display(),
                plan.to.display()
            )
        })?;
        progress(plan.bytes);
        return Ok(());
    }
    let staging = staging_path(&plan.to);
    if staging.exists() {
        std::fs::remove_dir_all(&staging)?;
    }
    let mut copied = 0;
    let made = copy_tree(&plan.from, &staging, &mut |bytes| {
        copied += bytes;
        progress(copied);
    })?;
    let found = tally(&staging);
    if found != made {
        bail!(
            "the copy at {} doesn't match: {} files, {} bytes copied but {} files, {} bytes found",
            staging.display(),
            made.0,
            made.1,
            found.0,
            found.1
        );
    }
    std::fs::rename(&staging, &plan.to)
        .with_context(|| format!("cannot rename {} into place", staging.display()))?;
    Ok(())
}

/// Puts things back after a move failed before the settings switched: data stays (or goes back) at `from`.
fn undo_move(journal: &Journal) {
    let staging = staging_path(&journal.to);
    if staging.exists()
        && let Err(e) = std::fs::remove_dir_all(&staging)
    {
        warn!("failed to delete {}: {e}", staging.display());
    }
    if journal.from.is_dir() {
        // The original is intact; anything at `to` is a finished copy that never took over.
        if journal.to.exists()
            && let Err(e) = std::fs::remove_dir_all(&journal.to)
        {
            warn!("failed to delete {}: {e}", journal.to.display());
        }
    } else if journal.to.is_dir()
        && let Err(e) = std::fs::rename(&journal.to, &journal.from)
    {
        // A rename went through: the only copy is at `to`. Leave it and keep the journal for later.
        warn!("failed to move {} back: {e}", journal.to.display());
    }
}

/// Switches the settings to `to` and deletes `from`, from whatever stage the journal is at.
fn finish(journal: &mut Journal) -> Result<()> {
    if journal.stage == Stage::Switching {
        let mut settings = registry::load_settings()?;
        settings.engine_dir = if same_path(&journal.to, &registry::default_engine_dir()?) {
            None
        } else {
            Some(journal.to.clone())
        };
        registry::save_settings(&settings)?;
        journal.stage = Stage::Cleaning;
        write_journal(journal)?;
    }
    if journal.from.exists() {
        std::fs::remove_dir_all(&journal.from).with_context(|| {
            format!(
                "app data is in its new place, but the old folder {} couldn't be deleted",
                journal.from.display()
            )
        })?;
    }
    // Leaving the default place empties root\engine; remove it too (only if it is empty).
    if same_path(&journal.from, &registry::default_engine_dir()?)
        && let Some(parent) = journal.from.parent()
    {
        let _ = std::fs::remove_dir(parent);
    }
    std::fs::remove_file(journal_path()?)?;
    Ok(())
}

/// Finishes or undoes a move that was cut short. Run before the engine starts.
pub fn recover() -> Result<()> {
    let path = journal_path()?;
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(());
    };
    let mut journal: Journal =
        serde_json::from_str(&text).with_context(|| format!("cannot read {}", path.display()))?;
    warn!(
        "finishing a data move that was cut short ({:?}): {} -> {}",
        journal.stage,
        journal.from.display(),
        journal.to.display()
    );
    if journal.stage == Stage::Moving {
        // A copy may not be complete, so it never takes over. A rename that went through is complete.
        let renamed = !journal.from.exists() && journal.to.is_dir();
        if !renamed {
            undo_move(&journal);
            std::fs::remove_file(&path)?;
            return Ok(());
        }
        journal.stage = Stage::Switching;
    }
    finish(&mut journal)
}

/// Copies a folder tree; returns the number of files and bytes copied.
pub(crate) fn copy_tree(from: &Path, to: &Path, copied: &mut dyn FnMut(u64)) -> Result<(u64, u64)> {
    std::fs::create_dir_all(to).with_context(|| format!("cannot create {}", to.display()))?;
    let (mut files, mut bytes) = (0, 0);
    for entry in
        std::fs::read_dir(from).with_context(|| format!("cannot read {}", from.display()))?
    {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            let (f, b) = copy_tree(&entry.path(), &target, copied)?;
            files += f;
            bytes += b;
        } else if kind.is_file() {
            let size = std::fs::copy(entry.path(), &target)
                .with_context(|| format!("cannot copy {}", entry.path().display()))?;
            files += 1;
            bytes += size;
            copied(size);
        }
    }
    Ok((files, bytes))
}

/// Number of files and bytes under a folder.
fn tally(dir: &Path) -> (u64, u64) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (0, 0);
    };
    entries
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => tally(&e.path()),
            Ok(t) if t.is_file() => (1, e.metadata().map(|m| m.len()).unwrap_or(0)),
            _ => (0, 0),
        })
        .fold((0, 0), |(f, b), (f2, b2)| (f + f2, b + b2))
}

fn is_empty_dir(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_none())
}

fn existing_ancestor(path: &Path) -> Option<PathBuf> {
    path.ancestors().find(|p| p.is_dir()).map(Path::to_path_buf)
}

fn same_path(a: &Path, b: &Path) -> bool {
    let canonical = |p: &Path| std::path::absolute(p).map(|p| p.to_string_lossy().to_lowercase());
    matches!((canonical(a), canonical(b)), (Ok(a), Ok(b)) if a.trim_end_matches('\\') == b.trim_end_matches('\\'))
}

fn can_write(dir: &Path) -> bool {
    let probe = dir.join(format!(".pwa-runtime-write-test-{}", std::process::id()));
    let ok = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

/// The root of the volume a path is on, such as `D:\`.
fn volume_of(path: &Path) -> Option<String> {
    use windows::Win32::Storage::FileSystem::GetVolumePathNameW;
    use windows::core::PCWSTR;
    let mut buffer = [0u16; 512];
    let path = wide(path);
    // SAFETY: passes a NUL-terminated path and a fixed buffer whose length the call is given.
    unsafe { GetVolumePathNameW(PCWSTR(path.as_ptr()), &mut buffer).ok()? };
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..end]).to_lowercase())
}

/// A drive of this PC that stays put: an internal disk or an external SSD, not a network share, a USB
/// stick or a disc.
fn is_fixed_drive(path: &Path) -> bool {
    use windows::Win32::Storage::FileSystem::GetDriveTypeW;
    use windows::core::PCWSTR;
    const DRIVE_FIXED: u32 = 3;
    let Some(root) = volume_of(path) else {
        return false;
    };
    let root = wide(Path::new(&root));
    // SAFETY: passes a NUL-terminated volume root.
    unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) == DRIVE_FIXED }
}

fn free_space(path: &Path) -> Option<u64> {
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows::core::PCWSTR;
    let mut free = 0u64;
    let path = wide(path);
    // SAFETY: passes a NUL-terminated folder and one out value.
    unsafe { GetDiskFreeSpaceExW(PCWSTR(path.as_ptr()), Some(&mut free), None, None).ok()? };
    Some(free)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pwa-rt-move-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn copies_a_tree_and_counts_it() {
        let d = dir("copy");
        let from = d.join("from");
        std::fs::create_dir_all(from.join("a/b")).unwrap();
        std::fs::write(from.join("x"), [1u8; 10]).unwrap();
        std::fs::write(from.join("a/b/y"), [2u8; 32]).unwrap();
        let mut seen = 0;
        let made = copy_tree(&from, &d.join("to"), &mut |b| seen += b).unwrap();
        assert_eq!(made, (2, 42));
        assert_eq!(seen, 42);
        assert_eq!(tally(&d.join("to")), (2, 42));
        assert_eq!(std::fs::read(d.join("to/a/b/y")).unwrap(), [2u8; 32]);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn knows_the_local_drive() {
        let temp = std::env::temp_dir();
        assert!(is_fixed_drive(&temp));
        assert!(volume_of(&temp).is_some_and(|v| v.ends_with(":\\")));
        assert!(free_space(&temp).is_some_and(|f| f > 0));
        assert!(same_path(Path::new(r"C:\A\b\"), Path::new(r"c:\a\B")));
        assert_eq!(
            staging_path(Path::new(r"D:\x\PWA Runtime")),
            Path::new(r"D:\x\PWA Runtime.moving")
        );
    }
}
