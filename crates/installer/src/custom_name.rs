//! Lets the user rename an installed app, or give it back the site's own name. The Start menu and desktop
//! shortcuts are renamed with it.
//!
//! All or nothing: until the shortcuts and the registration are saved, the old name and shortcuts are kept
//! and put back on any failure.

use anyhow::Result;
use log::info;

use crate::user_error::UserError;
use crate::{manifest, recreate_shortcuts, registry, update};

/// Longest name accepted, in characters. Shortcut file names are cut at the same length.
const MAX_CHARS: usize = 80;

pub enum NameChoice<'a> {
    /// A name the user typed.
    Text(&'a str),
    /// The site's name, found the same way as at install time.
    Site,
}

/// Renames an app and its shortcuts. Returns the new name.
pub fn set(id: &str, choice: NameChoice) -> Result<String> {
    let original = registry::load(id)?;
    let name = match choice {
        NameChoice::Text(text) => clean(text)?,
        NameChoice::Site => site_name(&original)?,
    };
    let mut rec = original.clone();
    rec.name = name.clone();
    rec.custom_name = matches!(choice, NameChoice::Text(_));
    let links = recreate_shortcuts(&rec)?;
    rec.shortcuts = links.created.clone();
    if let Err(e) = registry::save(&rec) {
        links.rollback();
        return Err(e);
    }
    links.commit();
    // The site's name waiting as an update is either what was just set or what the user chose against.
    update::drop_pending_name(id)?;
    info!(
        "[{id}] renamed ({})",
        if rec.custom_name { "user" } else { "site" }
    );
    Ok(name)
}

/// The typed name without control characters and surrounding spaces, if it is 1 to 80 characters long.
fn clean(text: &str) -> Result<String, UserError> {
    let name: String = text.chars().filter(|c| !c.is_control()).collect();
    let name = name.trim();
    let length = name.chars().count();
    if length == 0 || length > MAX_CHARS {
        return Err(UserError::BadName);
    }
    Ok(name.to_string())
}

/// The name the app would get if installed now.
fn site_name(rec: &registry::AppRecord) -> Result<String> {
    let info = match &rec.manifest_url {
        Some(url) => manifest::fetch_manifest_at(rec.start_url.clone(), url.clone())
            .or_else(|_| manifest::fetch_manifest(rec.start_url.as_str()))?,
        None => manifest::fetch_manifest(rec.start_url.as_str())?,
    };
    Ok(info.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_trimmed_and_checked() {
        assert_eq!(clean("  메모  ").unwrap(), "메모");
        assert_eq!(clean("Mail\u{0007}\n").unwrap(), "Mail");
        assert_eq!(clean("   ").unwrap_err(), UserError::BadName);
        assert_eq!(clean(&"가".repeat(80)).unwrap().chars().count(), 80);
        assert_eq!(clean(&"가".repeat(81)).unwrap_err(), UserError::BadName);
    }
}
