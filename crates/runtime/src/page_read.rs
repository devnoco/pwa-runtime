//! Reading an app's page for an AI assistant (`pwa-runtime mcp` read_page).
//!
//! The assistant's server asks the hub over the usual IPC with an app ID and a random token; the hub
//! reads the page with a small script and writes the result to `%LOCALAPPDATA%\pwa-runtime\mcp\<token>.json`,
//! which only this user can open. Nothing is read unless the user allowed it for that app.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};

/// Reads what a person sees: the address without query or fragment (they can carry tokens), the
/// title and the page's text, capped so a huge page doesn't flood the assistant.
pub(crate) const SCRIPT: &str = r#"(() => {
  const MAX = 60000;
  const text = document.body ? document.body.innerText : "";
  return {
    url: location.origin + location.pathname,
    title: document.title,
    text: text.length > MAX ? text.slice(0, MAX) : text,
    truncated: text.length > MAX,
  };
})()"#;

/// Tokens are 32 lowercase hex digits, so a request can only name a file in the reply folder.
pub fn is_valid_token(token: &str) -> bool {
    token.len() == 32
        && token
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Folder the hub writes page reads to.
pub fn reply_dir() -> Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA is not set")?;
    Ok(PathBuf::from(base).join("pwa-runtime").join("mcp"))
}

pub fn reply_path(token: &str) -> Result<PathBuf> {
    if !is_valid_token(token) {
        bail!("invalid token");
    }
    Ok(reply_dir()?.join(format!("{token}.json")))
}

/// Writes a reply atomically (temp file, then rename), so the reader never sees half of it.
pub(crate) fn write_reply(token: &str, json: &str) {
    let result = (|| -> Result<()> {
        let path = reply_path(token)?;
        std::fs::create_dir_all(reply_dir()?)?;
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    })();
    if let Err(e) = result {
        log::warn!("could not write the page read: {e:#}");
    }
}

/// A reply that says why the page wasn't read.
pub(crate) fn error_json(message: &str) -> String {
    serde_json::json!({ "error": message }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_name_only_files_in_the_reply_folder() {
        assert!(is_valid_token("0123456789abcdef0123456789abcdef"));
        assert!(!is_valid_token("0123456789ABCDEF0123456789abcdef"));
        assert!(!is_valid_token("..\\..\\..\\windows\\system32\\x"));
        assert!(!is_valid_token("abc"));
        assert!(reply_path("../evil").is_err());
    }
}
