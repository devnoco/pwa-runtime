//! App status for the manager and CLI: registration, hub state and storage.

use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;
use serde::Serialize;

use crate::registry;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStatus {
    pub id: String,
    pub name: String,
    pub origin: String,
    pub start_url: String,
    /// "active" | "idle" | "hibernating" | "hibernated" | "closing" | "closed"
    pub state: String,
    /// Shared-engine profile size (bytes)
    pub profile_bytes: u64,
    pub hibernate_after_secs: u64,
    pub installed_at: u64,
    /// Name or icon changes waiting to be applied.
    pub update: Option<crate::update::Pending>,
    /// The user picked the icon (it can be reset to the site's icon).
    pub custom_icon: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    /// Whether any app window is open. False when only the manager is open.
    pub apps_open: bool,
    pub apps: Vec<AppStatus>,
    pub engine_bytes: u64,
}

/// Total size of a directory in bytes. Symbolic links are not followed.
pub fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    entries
        .filter_map(|e| e.ok())
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

/// Reads the hub state file. If the hub is not running, it counts as empty (leftovers from an earlier run are ignored).
pub fn hub_states() -> HashMap<String, String> {
    if !pwa_runtime_core::hub::is_running() {
        return HashMap::new();
    }
    let Ok(path) = registry::hub_state_path() else {
        return HashMap::new();
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return HashMap::new();
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return HashMap::new();
    };
    v.get("apps")
        .and_then(|a| a.as_object())
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

fn is_open_state(state: &str) -> bool {
    state != "closed"
}

/// Whether the app's window is open (including idle). An open app's profile files are locked by the engine.
pub fn is_open(id: &str) -> bool {
    hub_states().get(id).is_some_and(|s| is_open_state(s))
}

pub fn any_app_open() -> bool {
    hub_states().values().any(|s| is_open_state(s))
}

/// Folder sizes. Computing them scans the disk, so callers reuse the result.
#[derive(Debug, Clone, Default)]
pub struct DiskUsage {
    apps: HashMap<String, u64>,
    engine_bytes: u64,
    pub cleanable: crate::cleanup::Cleanable,
}

impl DiskUsage {
    /// Whether this result includes the app. False for a newly installed app.
    pub fn covers(&self, id: &str) -> bool {
        self.apps.contains_key(id)
    }
}

pub fn disk_usage() -> Result<DiskUsage> {
    let mut apps = HashMap::new();
    for rec in registry::list()? {
        let profile = dir_size(&registry::engine_profile_dir(&rec.id)?);
        apps.insert(rec.id, profile);
    }
    Ok(DiskUsage {
        apps,
        engine_bytes: dir_size(&registry::engine_data_dir()?),
        cleanable: crate::cleanup::cleanable()?,
    })
}

/// Collects registrations and run state. Sizes come from `usage` (0 for a new app).
pub fn overview(usage: &DiskUsage) -> Result<Overview> {
    let states = hub_states();
    let mut apps = Vec::new();
    for rec in registry::list()? {
        let profile_bytes = usage.apps.get(&rec.id).copied().unwrap_or_default();
        apps.push(AppStatus {
            origin: pwa_runtime_core::AppOrigin::new(&rec.start_url).display(),
            start_url: rec.start_url.to_string(),
            state: states
                .get(&rec.id)
                .cloned()
                .unwrap_or_else(|| "closed".into()),
            profile_bytes,
            hibernate_after_secs: rec.hibernate_after_secs,
            installed_at: rec.installed_at,
            update: crate::update::pending(&rec.id),
            custom_icon: rec.custom_icon,
            id: rec.id,
            name: rec.name,
        });
    }
    Ok(Overview {
        apps_open: states.values().any(|s| is_open_state(s)),
        engine_bytes: usage.engine_bytes,
        apps,
    })
}

/// An installed app's icon as a PNG data URL (for the manager).
pub fn icon_data_url(id: &str, size: u32) -> Option<String> {
    image_data_url(&registry::icon_path(id).ok()?, size)
}

pub fn image_data_url(path: &Path, size: u32) -> Option<String> {
    use base64::Engine;
    let img = image::open(path).ok()?;
    let img = img.resize_exact(size, size, image::imageops::FilterType::Lanczos3);
    let mut png = std::io::Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png.into_inner())
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dir_size_counts_nested_files() {
        let dir = std::env::temp_dir().join(format!("pwa-rt-size-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("a/b")).unwrap();
        std::fs::write(dir.join("x"), [0u8; 10]).unwrap();
        std::fs::write(dir.join("a/b/y"), [0u8; 32]).unwrap();
        assert_eq!(dir_size(&dir), 42);
        assert_eq!(dir_size(&dir.join("missing")), 0);
        let _ = std::fs::remove_dir_all(dir);
    }
}
