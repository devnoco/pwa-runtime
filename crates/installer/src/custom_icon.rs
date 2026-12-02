//! Lets the user change an installed app's icon: to an image file of their choice, or back to the
//! site's own icon (a letter icon when the site has none).
//!
//! All or nothing, like applying an update: until the shortcuts and the registration are saved, the old
//! icon is kept and put back on any failure.

use std::path::Path;

use anyhow::{Context, Result};
use log::info;

use crate::update::IconSwap;
use crate::user_error::UserError;
use crate::{icon, letter_icon, manifest, recreate_shortcuts, registry, update};

/// Largest image file accepted. Photos straight from a camera fit; anything bigger is not an icon.
const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;

pub enum IconChoice<'a> {
    /// An image file (PNG, JPEG, ICO, BMP or WebP).
    File(&'a Path),
    /// The site's icon, found the same way as at install time.
    Site,
}

/// Sets an app's icon and recreates its shortcuts so Explorer shows the new one.
pub fn set(id: &str, choice: IconChoice) -> Result<()> {
    let original = registry::load(id)?;
    let bytes = match choice {
        IconChoice::File(path) => file_icon(path)?,
        IconChoice::Site => site_icon(&original)?,
    };
    let current = registry::icon_path(id)?;
    let staged = current.with_extension("ico.set");
    std::fs::write(&staged, &bytes).context("failed to save the new icon")?;
    let swap = IconSwap::start(&staged, &current)?;

    let mut rec = original.clone();
    rec.custom_icon = matches!(choice, IconChoice::File(_));
    let links = match recreate_shortcuts(&rec) {
        Ok(links) => links,
        Err(e) => {
            swap.rollback();
            let _ = std::fs::remove_file(&staged);
            return Err(e);
        }
    };
    rec.shortcuts = links.created.clone();
    if let Err(e) = registry::save(&rec) {
        links.rollback();
        swap.rollback();
        let _ = std::fs::remove_file(&staged);
        return Err(e);
    }
    links.commit();
    swap.commit();
    // The site's icon waiting as an update is either what was just set or what the user chose against.
    update::drop_pending_icon(id)?;
    info!(
        "[{id}] icon set ({})",
        if rec.custom_icon { "file" } else { "site" }
    );
    Ok(())
}

fn file_icon(path: &Path) -> Result<Vec<u8>> {
    let size = std::fs::metadata(path)
        .with_context(|| format!("cannot read {}", path.display()))?
        .len();
    if size > MAX_FILE_BYTES {
        return Err(UserError::BadIconImage.into());
    }
    let data = std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
    let img = image::load_from_memory(&data).map_err(|_| UserError::BadIconImage)?;
    icon::encode_ico(&img)
}

/// The icon the app would get if installed now, as .ico bytes.
fn site_icon(rec: &registry::AppRecord) -> Result<Vec<u8>> {
    let info = match &rec.manifest_url {
        Some(url) => manifest::fetch_manifest_at(rec.start_url.clone(), url.clone())
            .or_else(|_| manifest::fetch_manifest(rec.start_url.as_str()))?,
        None => manifest::fetch_manifest(rec.start_url.as_str())?,
    };
    for candidate in icon::candidates(&info.icons) {
        match icon::download_ico_bytes(candidate) {
            Ok(bytes) => return Ok(bytes),
            Err(e) => log::warn!("[{}] skipping icon: {e:#}", rec.id),
        }
    }
    icon::encode_ico(&letter_icon::render(&rec.name, &rec.id)?)
}
