//! Replaces the three runtime executables in `bin` as one unit, for both self-update and `setup`.
//!
//! - A per-user lock file keeps two replacements (CLI and manager, or update and setup) from interleaving.
//! - A running exe cannot be overwritten but can be renamed, so each current file is moved to `<name>.old`
//!   and the new one is put in its place.
//! - A journal file exists for exactly as long as the swap runs. If it is still there later, the process died
//!   mid-swap; every `.old` is then put back, so `bin` returns to the complete previous version.
//! - The previous update's `.old` files are cleared before a swap starts, so any `.old` seen during recovery
//!   belongs to the interrupted swap. A `.old` that is still running (the hub or manager that is doing this
//!   update was started from it) cannot be deleted but can be renamed, so it is moved to `<name>.retired-<n>`
//!   and deleted at a later start.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use log::{info, warn};

use crate::{CLI_EXE, LAUNCHER_EXE, native_host};

pub(crate) const EXES: [&str; 3] = [CLI_EXE, LAUNCHER_EXE, native_host::HOST_EXE];
const JOURNAL: &str = "update-journal";
const STAGING: &str = "update-staging";

pub(crate) fn old_path(exe: &Path) -> PathBuf {
    exe.with_extension("exe.old")
}

/// A file moved out of the way during recovery, when the file it replaces may still be running.
fn discard_path(exe: &Path) -> PathBuf {
    exe.with_extension("exe.discard")
}

/// Whether `file_name` is a retired copy of the executable `exe_name` (`<exe_name>.retired-<n>`).
fn is_retired(file_name: &str, exe_name: &str) -> bool {
    file_name
        .strip_prefix(exe_name)
        .and_then(|rest| rest.strip_prefix(".retired-"))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Clears the previous update's backup of `exe` so a new swap can start. A backup that is still running
/// cannot be deleted; it is renamed to a free `.retired-<n>` name instead.
fn clear_backup(exe: &Path) -> Result<()> {
    let old = old_path(exe);
    let in_use = match std::fs::remove_file(&old) {
        Ok(()) => return Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => e,
    };
    let name = exe.file_name().unwrap_or_default().to_string_lossy();
    let retired = (1..1000)
        .map(|n| exe.with_file_name(format!("{name}.retired-{n}")))
        .find(|p| !p.exists())
        .context("too many retired copies")?;
    std::fs::rename(&old, &retired)
        .map_err(|_| in_use)
        .with_context(|| {
            format!(
                "{name} from the previous update is still running; close all apps and try again"
            )
        })?;
    info!(
        "{name}.old is still running; moved it to {}",
        retired.display()
    );
    Ok(())
}

/// Per-user lock. The OS releases it when the file is closed, including when the process dies.
pub(crate) struct Lock {
    _file: std::fs::File,
}

impl Lock {
    /// `None` if another process (or thread) holds the lock.
    pub(crate) fn try_acquire(root: &Path) -> Result<Option<Self>> {
        std::fs::create_dir_all(root)?;
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(root.join("update.lock"))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Self { _file: file })),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(std::fs::TryLockError::Error(e)) => Err(e.into()),
        }
    }
}

/// Installs a new set of executables into `bin`. `fill` must write every file in [`EXES`] into the
/// staging folder it is given. On any error `bin` keeps the complete previous version.
pub(crate) fn replace(
    root: &Path,
    bin: &Path,
    fill: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    let Some(_lock) = Lock::try_acquire(root)? else {
        bail!("another runtime update or setup is already running");
    };
    recover(root, bin)?;
    std::fs::create_dir_all(bin)?;
    let staging = root.join(STAGING);
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)?;
    let result = fill(&staging).and_then(|()| swap(root, &staging, bin));
    let _ = std::fs::remove_dir_all(&staging);
    result
}

fn swap(root: &Path, staging: &Path, bin: &Path) -> Result<()> {
    for name in EXES {
        if !staging.join(name).is_file() {
            bail!("{name} is missing from the new version");
        }
        clear_backup(&bin.join(name))?;
    }
    // The journal lists files that did not exist before, so undoing a first install removes them
    // instead of leaving an incomplete set behind.
    let fresh: Vec<&str> = EXES
        .into_iter()
        .filter(|name| !bin.join(name).exists())
        .collect();
    let journal = root.join(JOURNAL);
    std::fs::write(&journal, fresh.join("\n"))?;
    let result = (|| -> Result<()> {
        for name in EXES {
            let target = bin.join(name);
            if target.exists() {
                std::fs::rename(&target, old_path(&target))
                    .with_context(|| format!("failed to move {name} aside"))?;
            }
            std::fs::rename(staging.join(name), &target)
                .with_context(|| format!("failed to place new {name}"))?;
        }
        Ok(())
    })();
    if result.is_err() {
        // Undo now; if that fails too, the journal stays and the next start retries.
        restore(bin, &fresh)?;
    }
    std::fs::remove_file(&journal)?;
    result
}

/// Undoes a partial swap: every `.old` goes back in place, and files in `fresh` (which did not exist
/// before the swap) are moved out of the way.
fn restore(bin: &Path, fresh: &[&str]) -> Result<()> {
    for name in EXES {
        let target = bin.join(name);
        let old = old_path(&target);
        let undo = old.exists() || fresh.contains(&name);
        if !undo {
            continue;
        }
        if target.exists() {
            let discard = discard_path(&target);
            let _ = std::fs::remove_file(&discard);
            std::fs::rename(&target, &discard)
                .with_context(|| format!("failed to move the new {name} out of the way"))?;
        }
        if old.exists() {
            std::fs::rename(&old, &target).with_context(|| format!("failed to restore {name}"))?;
        }
    }
    Ok(())
}

/// Finishes an interrupted swap by restoring the previous state. Call with the lock held.
fn recover(root: &Path, bin: &Path) -> Result<()> {
    let journal = root.join(JOURNAL);
    let Ok(listed) = std::fs::read_to_string(&journal) else {
        return Ok(());
    };
    let fresh: Vec<&str> = EXES
        .into_iter()
        .filter(|name| listed.lines().any(|l| l == *name))
        .collect();
    warn!("an earlier runtime update was interrupted; restoring the previous version");
    restore(bin, &fresh)?;
    std::fs::remove_file(&journal)?;
    info!("restored the previous runtime version");
    Ok(())
}

/// Run at startup: finishes an interrupted swap, then deletes backups the last update left behind.
/// Skipped while another process holds the lock. Files still in use are deleted next time.
pub(crate) fn cleanup(root: &Path, bin: &Path) {
    let Ok(Some(_lock)) = Lock::try_acquire(root) else {
        return;
    };
    if let Err(e) = recover(root, bin) {
        warn!("could not restore the runtime after an interrupted update: {e:#}");
        return;
    }
    for name in EXES {
        let target = bin.join(name);
        let _ = std::fs::remove_file(old_path(&target));
        let _ = std::fs::remove_file(discard_path(&target));
    }
    let retired = std::fs::read_dir(bin)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let file = e.file_name().to_string_lossy().into_owned();
            EXES.iter().any(|exe| is_retired(&file, exe))
        });
    for entry in retired {
        let _ = std::fs::remove_file(entry.path());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("pwa-rt-bin-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (root, bin) = (dir.join("root"), dir.join("bin"));
        std::fs::create_dir_all(&bin).unwrap();
        for name in EXES {
            std::fs::write(bin.join(name), "v1").unwrap();
        }
        (dir, root, bin)
    }

    fn fill_with(version: &'static str) -> impl FnOnce(&Path) -> Result<()> {
        move |staging| {
            for name in EXES {
                std::fs::write(staging.join(name), version)?;
            }
            Ok(())
        }
    }

    fn versions(bin: &Path) -> Vec<String> {
        EXES.iter()
            .map(|name| {
                std::fs::read_to_string(bin.join(name)).unwrap_or_else(|_| "missing".into())
            })
            .collect()
    }

    fn leftovers(root: &Path, bin: &Path) -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = EXES
            .iter()
            .flat_map(|n| [old_path(&bin.join(n)), discard_path(&bin.join(n))])
            .filter(|p| p.exists())
            .collect();
        found.extend(
            [root.join(JOURNAL), root.join(STAGING)]
                .into_iter()
                .filter(|p| p.exists()),
        );
        found.extend(retired(bin));
        found
    }

    fn retired(bin: &Path) -> Vec<PathBuf> {
        std::fs::read_dir(bin)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.to_string_lossy().contains(".retired-"))
            .collect()
    }

    #[test]
    fn recognizes_only_retired_copies() {
        assert!(is_retired("pwa-launch.exe.retired-1", "pwa-launch.exe"));
        assert!(is_retired("pwa-launch.exe.retired-12", "pwa-launch.exe"));
        for other in [
            "pwa-launch.exe",
            "pwa-launch.exe.old",
            "pwa-launch.exe.retired-",
            "pwa-launch.exe.retired-1x",
            "pwa-runtime.exe.retired-1",
            "notes.txt",
        ] {
            assert!(!is_retired(other, "pwa-launch.exe"), "{other}");
        }
    }

    #[test]
    fn a_backup_that_is_still_running_is_moved_aside() {
        let (dir, root, bin) = layout("old-running");
        // The hub or manager doing an update can itself be running from the previous update's `.old`.
        // A running exe can be renamed but not deleted; a copy of ping stands in for it.
        let old = old_path(&bin.join(LAUNCHER_EXE));
        let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        std::fs::copy(Path::new(&system).join(r"System32\PING.EXE"), &old).unwrap();
        let mut running = std::process::Command::new(&old)
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        assert!(
            std::fs::remove_file(&old).is_err(),
            "a running exe cannot be deleted"
        );

        let result = replace(&root, &bin, fill_with("v2"));
        let moved = retired(&bin);
        let _ = running.kill();
        let _ = running.wait();
        result.unwrap();
        assert_eq!(versions(&bin), ["v2", "v2", "v2"]);
        assert_eq!(moved.len(), 1, "{moved:?}");

        // Once it has exited, the next start deletes it with the other backups.
        cleanup(&root, &bin);
        assert!(leftovers(&root, &bin).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn replaces_all_files_and_keeps_backups_until_cleanup() {
        let (dir, root, bin) = layout("ok");
        replace(&root, &bin, fill_with("v2")).unwrap();
        assert_eq!(versions(&bin), ["v2", "v2", "v2"]);
        assert!(EXES.iter().all(|n| old_path(&bin.join(n)).exists()));
        cleanup(&root, &bin);
        assert!(leftovers(&root, &bin).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn incomplete_new_version_changes_nothing() {
        let (dir, root, bin) = layout("incomplete");
        let result = replace(&root, &bin, |staging| {
            std::fs::write(staging.join(EXES[0]), "v2")?;
            Ok(())
        });
        assert!(result.is_err());
        assert_eq!(versions(&bin), ["v1", "v1", "v1"]);
        assert!(leftovers(&root, &bin).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_locked_file_rolls_back_the_whole_set() {
        use std::os::windows::fs::OpenOptionsExt;
        let (dir, root, bin) = layout("in-use");
        // No sharing at all: the file can be neither replaced nor renamed, like a file another program holds.
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(bin.join(EXES[1]))
            .unwrap();
        assert!(replace(&root, &bin, fill_with("v2")).is_err());
        drop(held);
        assert_eq!(versions(&bin), ["v1", "v1", "v1"]);
        assert!(!root.join(JOURNAL).exists());

        replace(&root, &bin, fill_with("v2")).unwrap();
        assert_eq!(versions(&bin), ["v2", "v2", "v2"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn startup_restores_a_swap_interrupted_by_a_crash() {
        let (dir, root, bin) = layout("crash");
        // State after dying between "move the second file aside" and "place the new second file".
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(JOURNAL), b"").unwrap();
        std::fs::rename(bin.join(EXES[0]), old_path(&bin.join(EXES[0]))).unwrap();
        std::fs::write(bin.join(EXES[0]), "v2").unwrap();
        std::fs::rename(bin.join(EXES[1]), old_path(&bin.join(EXES[1]))).unwrap();
        assert_eq!(versions(&bin), ["v2", "missing", "v1"]);

        cleanup(&root, &bin);
        assert_eq!(versions(&bin), ["v1", "v1", "v1"]);
        assert!(leftovers(&root, &bin).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_interrupted_first_install_leaves_nothing_half_done() {
        let (dir, root, bin) = layout("first-install");
        for name in EXES {
            std::fs::remove_file(bin.join(name)).unwrap();
        }
        // Died after placing the first file of a first install.
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(JOURNAL), EXES.join("\n")).unwrap();
        std::fs::write(bin.join(EXES[0]), "v1").unwrap();

        cleanup(&root, &bin);
        assert_eq!(versions(&bin), ["missing", "missing", "missing"]);
        assert!(leftovers(&root, &bin).is_empty());

        replace(&root, &bin, fill_with("v1")).unwrap();
        assert_eq!(
            versions(&bin),
            ["v1", "v1", "v1"],
            "setup can simply run again"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_new_replace_recovers_first() {
        let (dir, root, bin) = layout("recover-then-replace");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(JOURNAL), b"").unwrap();
        std::fs::rename(bin.join(EXES[0]), old_path(&bin.join(EXES[0]))).unwrap();
        replace(&root, &bin, fill_with("v3")).unwrap();
        assert_eq!(versions(&bin), ["v3", "v3", "v3"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_held_lock_blocks_replace_and_cleanup() {
        let (dir, root, bin) = layout("lock");
        let lock = Lock::try_acquire(&root).unwrap().expect("lock is free");
        assert!(Lock::try_acquire(&root).unwrap().is_none());
        assert!(replace(&root, &bin, fill_with("v2")).is_err());
        assert_eq!(versions(&bin), ["v1", "v1", "v1"]);

        for name in EXES {
            std::fs::write(old_path(&bin.join(name)), "backup").unwrap();
        }
        cleanup(&root, &bin);
        assert!(
            EXES.iter().all(|n| old_path(&bin.join(n)).exists()),
            "backups must survive while another replace runs"
        );
        drop(lock);
        cleanup(&root, &bin);
        assert!(leftovers(&root, &bin).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn overlapping_replacements_leave_one_consistent_version() {
        let (dir, root, bin) = layout("overlap");
        for _ in 0..20 {
            let start = std::sync::Arc::new(std::sync::Barrier::new(2));
            let runs: Vec<_> = ["v2", "v3"]
                .into_iter()
                .map(|version| {
                    let (root, bin, start) = (root.clone(), bin.clone(), start.clone());
                    std::thread::spawn(move || {
                        start.wait();
                        let ok = replace(&root, &bin, fill_with(version)).is_ok();
                        cleanup(&root, &bin);
                        ok
                    })
                })
                .collect();
            let succeeded = runs
                .into_iter()
                .map(|r| r.join().unwrap())
                .filter(|ok| *ok)
                .count();
            assert!(succeeded >= 1, "at least one replacement must win");
            let found = versions(&bin);
            assert!(
                found.iter().all(|v| *v == found[0]) && ["v2", "v3"].contains(&found[0].as_str()),
                "executables must come from one version: {found:?}"
            );
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
