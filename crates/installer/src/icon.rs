//! Picks a manifest icon, downloads it and converts it to a Windows .ico (16/24/32/48/64/256).

use std::path::Path;

use anyhow::{Context, Result, bail};
use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::imageops::FilterType;
use image::{DynamicImage, ExtendedColorType};
use pwa_runtime_core::policy::redact_url;

use crate::manifest::{IconRef, MAX_ICON_BYTES, http_get_bytes};

const ICO_SIZES: [u32; 6] = [16, 24, 32, 48, 64, 256];

/// Picks the icon for shortcuts: the first of [`candidates`].
pub fn choose(icons: &[IconRef]) -> Option<&IconRef> {
    candidates(icons).into_iter().next()
}

/// Usable icons, best first: rasters (PNG/JPEG/ICO) whose purpose includes "any", largest first, then the rest.
/// Maskable-only icons have wide padding and look small, so they come last. SVG is not supported.
/// Icons of the same size keep the order the site listed them in.
pub fn candidates(icons: &[IconRef]) -> Vec<&IconRef> {
    let raster = |i: &&IconRef| {
        let p = i.src.path().to_ascii_lowercase();
        !(i.mime.contains("svg") || p.ends_with(".svg"))
    };
    let any = |i: &IconRef| i.purpose.split_ascii_whitespace().any(|p| p == "any");
    let mut usable: Vec<&IconRef> = icons.iter().filter(raster).collect();
    usable.sort_by_key(|i| (!any(i), std::cmp::Reverse(i.max_size())));
    usable
}

/// Tries each icon in turn and writes the first one that downloads and decodes. Returns the one used.
pub fn download_first_as_ico<'a>(icons: &[&'a IconRef], dest: &Path) -> Option<&'a IconRef> {
    icons.iter().copied().find(|icon| {
        download_as_ico(icon, dest)
            .inspect_err(|e| log::warn!("skipping icon {}: {e:#}", redact_url(icon.src.as_str())))
            .is_ok()
    })
}

pub fn download_as_ico(icon: &IconRef, dest: &Path) -> Result<()> {
    write_file(dest, &download_ico_bytes(icon)?)
}

/// The same image always yields the same bytes, so callers can compare results.
pub fn download_ico_bytes(icon: &IconRef) -> Result<Vec<u8>> {
    let bytes = http_get_bytes(&icon.src, MAX_ICON_BYTES)?;
    let img = image::load_from_memory(&bytes)
        .with_context(|| format!("unsupported icon image: {}", redact_url(icon.src.as_str())))?;
    encode_ico(&img)
}

pub fn write_ico(img: &DynamicImage, dest: &Path) -> Result<()> {
    write_file(dest, &encode_ico(img)?)
}

fn write_file(dest: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(dest, bytes)?;
    Ok(())
}

pub(crate) fn encode_ico(img: &DynamicImage) -> Result<Vec<u8>> {
    if img.width() == 0 || img.height() == 0 {
        bail!("empty icon image");
    }
    let mut frames = Vec::new();
    for size in ICO_SIZES {
        let rgba = img
            .resize_exact(size, size, FilterType::Lanczos3)
            .to_rgba8();
        frames.push(IcoFrame::as_png(
            rgba.as_raw(),
            size,
            size,
            ExtendedColorType::Rgba8,
        )?);
    }
    let mut bytes = Vec::new();
    IcoEncoder::new(&mut bytes).encode_images(&frames)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use url::Url;

    fn icon(src: &str, sizes: &str, purpose: &str) -> IconRef {
        IconRef {
            src: Url::parse(src).unwrap(),
            sizes: sizes.into(),
            purpose: purpose.into(),
            mime: String::new(),
        }
    }

    #[test]
    fn prefers_largest_any_raster() {
        let icons = vec![
            icon("https://a/i192.png", "192x192", "any"),
            icon("https://a/i512.png", "512x512", "any"),
            icon("https://a/m512.png", "512x512", "maskable"),
            icon("https://a/i.svg", "any", "any"),
        ];
        assert_eq!(choose(&icons).unwrap().src.path(), "/i512.png");
        let only_maskable = vec![icon("https://a/m.png", "512x512", "maskable")];
        assert_eq!(choose(&only_maskable).unwrap().src.path(), "/m.png");
        assert!(choose(&[icon("https://a/i.svg", "any", "any")]).is_none());
    }

    #[test]
    fn candidates_are_ordered_best_first() {
        let icons = vec![
            icon("https://a/declared.png", "", "any"),
            icon("https://a/m512.png", "512x512", "maskable"),
            icon("https://a/i32.png", "32x32", "any"),
            icon("https://a/favicon.ico", "", "any"),
        ];
        let order: Vec<&str> = candidates(&icons).iter().map(|i| i.src.path()).collect();
        assert_eq!(
            order,
            ["/i32.png", "/declared.png", "/favicon.ico", "/m512.png"],
            "sized before unsized, declared before the favicon.ico guess, maskable last"
        );
    }

    #[test]
    fn the_first_icon_that_works_is_used() {
        let dir = std::env::temp_dir().join(format!("pwa-rt-ico-first-{}", std::process::id()));
        let dest = dir.join("icon.ico");
        // Nothing listens on the discard port, so both downloads fail fast.
        let broken = [
            icon("http://127.0.0.1:9/a.png", "64x64", "any"),
            icon("http://127.0.0.1:9/b.png", "32x32", "any"),
        ];
        let refs: Vec<&IconRef> = broken.iter().collect();
        assert!(download_first_as_ico(&refs, &dest).is_none());
        assert!(!dest.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn writes_multi_size_ico() {
        let dir = std::env::temp_dir().join(format!("pwa-rt-ico-{}", std::process::id()));
        let path = dir.join("t.ico");
        let img = DynamicImage::new_rgba8(300, 300);
        write_ico(&img, &path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[0..4], &[0, 0, 1, 0], "ICO header");
        assert_eq!(
            u16::from_le_bytes([bytes[4], bytes[5]]),
            ICO_SIZES.len() as u16
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
