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
    /// The user named the app (it can be reset to the site's name).
    pub custom_name: bool,
    /// AI assistants may read the app's page (`pwa-runtime mcp` read_page).
    pub ai_read: bool,
    /// AI assistants may also act in the app (click, type, navigate, run scripts).
    pub ai_control: bool,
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

    /// Drops an app that was deleted. Shared folders (engine, cache) keep their old sizes until the
    /// next measurement.
    pub fn remove_app(&mut self, id: &str) {
        self.apps.remove(id);
    }
}

pub fn disk_usage() -> Result<DiskUsage> {
    disk_usage_with(|_| {})
}

/// Like [`disk_usage`], and calls `progress` with the apps measured so far after each one, so a caller
/// can show them before the whole scan is done.
pub fn disk_usage_with(mut progress: impl FnMut(&DiskUsage)) -> Result<DiskUsage> {
    let mut usage = DiskUsage::default();
    for rec in registry::list()? {
        let profile = dir_size(&registry::engine_profile_dir(&rec.id)?);
        usage.apps.insert(rec.id, profile);
        progress(&usage);
    }
    usage.engine_bytes = dir_size(&registry::engine_data_dir()?);
    usage.cleanable = crate::cleanup::cleanable()?;
    Ok(usage)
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
            custom_name: rec.custom_name,
            ai_read: rec.ai_read || rec.ai_control,
            ai_control: rec.ai_control,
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

/// The main color of an app's icon as `#rrggbb`. An icon that is mostly black, white or gray gives a
/// gray as light as the icon is on average, so a white icon with a black mark is light gray. The manager
/// colors the app with it in its storage chart, so the app is recognizable by color.
pub fn icon_color(id: &str) -> Option<String> {
    let img = image::open(registry::icon_path(id).ok()?).ok()?;
    let img = img
        .resize_exact(32, 32, image::imageops::FilterType::Triangle)
        .to_rgba8();
    let [r, g, b] = dominant_color(&img).or_else(|| gray_level(&img).map(|v| [v; 3]))?;
    Some(format!("#{r:02x}{g:02x}{b:02x}"))
}

/// Average brightness of the icon's opaque pixels: the mix of its white and black.
fn gray_level(img: &image::RgbaImage) -> Option<u8> {
    let (sum, count) =
        img.pixels()
            .filter(|p| p.0[3] >= 200)
            .fold((0u32, 0u32), |(sum, count), p| {
                let [r, g, b, _] = p.0;
                (
                    sum + (u32::from(r) + u32::from(g) + u32::from(b)) / 3,
                    count + 1,
                )
            });
    (count > 0).then(|| (sum / count) as u8)
}

/// Average color of the strongest band of hue, weighting each pixel by how colorful it is.
fn dominant_color(img: &image::RgbaImage) -> Option<[u8; 3]> {
    const BINS: usize = 24; // 15° each
    let mut bins = [0f32; BINS];
    let mut colored: Vec<(f32, f32, [f32; 3])> = Vec::new();
    for p in img.pixels() {
        let [r, g, b, a] = p.0;
        if a < 200 {
            continue;
        }
        let (r, g, b) = (
            f32::from(r) / 255.0,
            f32::from(g) / 255.0,
            f32::from(b) / 255.0,
        );
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let chroma = max - min;
        // Grays, near-black and near-white say nothing about the icon's color.
        if max < 0.2 || chroma < 0.15 {
            continue;
        }
        let hue = if max == r {
            60.0 * (((g - b) / chroma).rem_euclid(6.0))
        } else if max == g {
            60.0 * ((b - r) / chroma + 2.0)
        } else {
            60.0 * ((r - g) / chroma + 4.0)
        };
        bins[(hue / 15.0) as usize % BINS] += chroma;
        colored.push((hue, chroma, [r, g, b]));
    }
    let total: f32 = bins.iter().sum();
    // Barely any color (a few stray pixels): treat the icon as colorless. A small accent, like a colored
    // pen on a black icon, still counts: it is what makes the icon recognizable.
    if total < (img.width() * img.height()) as f32 * 0.015 {
        return None;
    }
    let window = |i: usize| bins[(i + BINS - 1) % BINS] + bins[i] + bins[(i + 1) % BINS];
    let best = (0..BINS).max_by(|&a, &b| window(a).total_cmp(&window(b)))?;
    // Average the pixels inside that band (±22.5° around it, across the 0/360 seam).
    let center = best as f32 * 15.0 + 7.5;
    let (mut sum, mut weight) = ([0f32; 3], 0f32);
    for (hue, w, rgb) in colored {
        let offset = (hue - center + 540.0).rem_euclid(360.0) - 180.0;
        if offset.abs() <= 22.5 {
            for (s, c) in sum.iter_mut().zip(rgb) {
                *s += c * w;
            }
            weight += w;
        }
    }
    Some(sum.map(|s| (s / weight * 255.0).round().clamp(0.0, 255.0) as u8))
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
    fn finds_the_main_color_and_ignores_gray() {
        let fill = |rgba: [u8; 4]| image::RgbaImage::from_pixel(32, 32, image::Rgba(rgba));
        let color = |rgba| dominant_color(&fill(rgba));
        for [r, g, b] in [[0x31, 0x82, 0xF6], [0xF0, 0x44, 0x52], [0x03, 0xB2, 0x6C]] {
            assert_eq!(
                color([r, g, b, 255]),
                Some([r, g, b]),
                "a plain icon keeps its color"
            );
        }
        for colorless in [
            [0, 0, 0, 255],
            [255, 255, 255, 255],
            [128, 128, 128, 255],
            [0x31, 0x82, 0xF6, 0],
        ] {
            assert_eq!(color(colorless), None, "{colorless:?}");
        }
        // A white icon with a red mark is red; the white around it does not wash the color out.
        let mut img = fill([255, 255, 255, 255]);
        for x in 10..20 {
            for y in 10..20 {
                img.put_pixel(x, y, image::Rgba([0xFF, 0x00, 0x33, 255]));
            }
        }
        assert_eq!(dominant_color(&img), Some([0xFF, 0x00, 0x33]));
        // A few stray colored pixels on a gray icon are not its color.
        let mut specks = fill([128, 128, 128, 255]);
        for x in 0..4 {
            specks.put_pixel(x, 0, image::Rgba([0xFF, 0x00, 0x33, 255]));
        }
        assert_eq!(dominant_color(&specks), None);
        // The larger color wins over a small accent of another one.
        for x in 0..4 {
            img.put_pixel(x, 0, image::Rgba([0x00, 0x80, 0xFF, 255]));
        }
        assert_eq!(dominant_color(&img), Some([0xFF, 0x00, 0x33]));
    }

    #[test]
    fn a_colorless_icon_is_as_light_as_its_mix_of_white_and_black() {
        let fill = |rgba: [u8; 4]| image::RgbaImage::from_pixel(32, 32, image::Rgba(rgba));
        assert_eq!(gray_level(&fill([0, 0, 0, 255])), Some(0));
        assert_eq!(gray_level(&fill([255, 255, 255, 255])), Some(255));
        // A white icon with a black quarter: three parts white, one part black.
        let mut img = fill([255, 255, 255, 255]);
        for x in 0..16 {
            for y in 0..16 {
                img.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
            }
        }
        assert_eq!(gray_level(&img), Some(191));
        // Transparent pixels are not part of the icon.
        for x in 16..32 {
            for y in 0..32 {
                img.put_pixel(x, y, image::Rgba([255, 255, 255, 0]));
            }
        }
        assert_eq!(gray_level(&img), Some(127));
        assert_eq!(gray_level(&fill([0, 0, 0, 0])), None);
    }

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
