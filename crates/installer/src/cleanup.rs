//! Removes only data that gets rebuilt. Sign-ins, IndexedDB, Local Storage and service workers (offline data) are never touched.

use std::path::PathBuf;

use anyhow::Result;
use serde::Serialize;

use crate::registry;
use crate::status::{self, dir_size};
use crate::user_error::UserError;

const PROFILE_CACHES: &[&str] = &[
    "Cache",
    "Code Cache",
    "GPUCache",
    "DawnGraphiteCache",
    "DawnWebGPUCache",
];
const ENGINE_CACHES: &[&str] = &["GrShaderCache", "ShaderCache"];

#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cleanable {
    pub cache_bytes: u64,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Plan {
    pub cache: bool,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Freed {
    pub cache_bytes: u64,
}

/// The engine-wide cache is locked while the engine runs (even with only the manager open), so it is skipped then and only app profile caches are cleared.
fn cache_dirs() -> Result<Vec<PathBuf>> {
    let mut dirs = Vec::new();
    if !pwa_runtime_core::hub::is_running() {
        let root = registry::engine_data_dir()?.join("EBWebView");
        dirs.extend(ENGINE_CACHES.iter().map(|name| root.join(name)));
    }
    for app in registry::list()? {
        let profile = registry::engine_profile_dir(&app.id)?;
        dirs.extend(PROFILE_CACHES.iter().map(|name| profile.join(name)));
    }
    Ok(dirs.into_iter().filter(|d| d.is_dir()).collect())
}

fn total(dirs: &[PathBuf]) -> u64 {
    dirs.iter().map(|d| dir_size(d)).sum()
}

fn remove_all(dirs: &[PathBuf]) -> Result<u64> {
    let mut freed = 0;
    for dir in dirs {
        let size = dir_size(dir);
        std::fs::remove_dir_all(dir)?;
        freed += size;
    }
    Ok(freed)
}

pub fn cleanable() -> Result<Cleanable> {
    Ok(Cleanable {
        cache_bytes: total(&cache_dirs()?),
    })
}

pub fn run(plan: Plan) -> Result<Freed> {
    if plan.cache && status::any_app_open() {
        return Err(UserError::EngineRunning.into());
    }
    let mut freed = Freed::default();
    if plan.cache {
        freed.cache_bytes = remove_all(&cache_dirs()?)?;
    }
    Ok(freed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_targets_app_data() {
        for name in PROFILE_CACHES.iter().chain(ENGINE_CACHES) {
            for kept in [
                "IndexedDB",
                "Local Storage",
                "Service Worker",
                "Network",
                "Session Storage",
            ] {
                assert_ne!(*name, kept);
            }
        }
    }
}
