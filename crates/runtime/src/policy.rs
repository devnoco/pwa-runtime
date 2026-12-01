//! URL validation and navigation policy.
//!
//! - Start URLs must be https. Plain http is allowed only for `localhost`, `127.0.0.1` and `[::1]` (development).
//! - Top-level navigation inside an app window is limited to http(s). Leaving the origin (OAuth etc.) is allowed, but the title keeps showing the app's origin.
//! - Top-level navigation to dangerous schemes such as `javascript:`, `file:` and `data:` is blocked.

use anyhow::{Result, bail};
use url::Url;

/// Parses a start URL and checks it against the policy.
pub fn validate_start_url(input: &str) -> Result<Url> {
    let url = Url::parse(input.trim())?;
    match url.scheme() {
        "https" => {}
        "http" if is_loopback(&url) => {}
        "http" => bail!(
            "http is only allowed for localhost; use https: {}",
            redact_url(url.as_str())
        ),
        other => bail!("unsupported scheme '{other}': {}", redact_url(url.as_str())),
    }
    if url.host_str().is_none_or(str::is_empty) {
        bail!("url has no host: {}", redact_url(url.as_str()));
    }
    if !url.username().is_empty() || url.password().is_some() {
        bail!("credentials in url are not allowed");
    }
    Ok(url)
}

/// URL for logs: drops query, fragment and credentials, keeping only origin and path,
/// so OAuth codes, tokens and session values never end up in log files.
pub fn redact_url(input: &str) -> String {
    match Url::parse(input) {
        Ok(mut u) => {
            let had_secret = u.query().is_some() || u.fragment().is_some();
            u.set_query(None);
            u.set_fragment(None);
            let _ = u.set_username("");
            let _ = u.set_password(None);
            if had_secret {
                format!("{u}?<redacted>")
            } else {
                u.to_string()
            }
        }
        Err(_) => "<unparsable url>".to_string(),
    }
}

/// 32-bit FNV-1a: a small stable hash, so a shortened app ID is the same on every machine and version.
fn fnv1a(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811c_9dc5, |hash, b| {
        (hash ^ u32::from(*b)).wrapping_mul(0x0100_0193)
    })
}

fn is_loopback(url: &Url) -> bool {
    matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

/// An app's origin (scheme + host + port).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppOrigin {
    origin: url::Origin,
    host: String,
}

impl AppOrigin {
    pub fn new(start_url: &Url) -> Self {
        Self {
            origin: start_url.origin(),
            host: start_url.host_str().unwrap_or_default().to_string(),
        }
    }

    /// Origin text shown in window titles and dialogs.
    pub fn display(&self) -> String {
        self.origin.ascii_serialization()
    }

    /// A path-safe name to use as the app ID, always accepted by [`crate::hub::is_valid_app_id`].
    /// Host names keep their letters, digits, '.' and '-'; IPv6 literals become `ipv6-<groups>`;
    /// names longer than the limit are shortened and given a short hash so they stay distinct.
    pub fn app_id(&self) -> String {
        const MAX: usize = 64;
        let ipv6 = self
            .host
            .strip_prefix('[')
            .and_then(|h| h.strip_suffix(']'))
            .and_then(|h| h.parse::<std::net::Ipv6Addr>().ok());
        let id: String = match ipv6 {
            Some(ip) => {
                let groups: Vec<String> = ip.segments().iter().map(|s| format!("{s:x}")).collect();
                format!("ipv6-{}", groups.join("-"))
            }
            None => self
                .host
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                        c.to_ascii_lowercase()
                    } else {
                        '_'
                    }
                })
                .collect(),
        };
        let mut id = id
            .trim_start_matches(['.', '_'])
            .trim_end_matches('.')
            .to_string();
        while id.contains("..") {
            id = id.replace("..", ".");
        }
        if id.len() > MAX {
            let hash = fnv1a(self.host.as_bytes());
            let keep = id[..MAX - 9].trim_end_matches('.').to_string();
            id = format!("{keep}-{hash:08x}");
        }
        if crate::hub::is_valid_app_id(&id) {
            id
        } else {
            "app".into()
        }
    }

    pub fn is_same_origin(&self, target: &str) -> bool {
        Url::parse(target)
            .map(|u| u.origin() == self.origin)
            .unwrap_or(false)
    }

    /// Whether a top-level navigation inside the app window is allowed.
    pub fn allow_navigation(&self, target: &str) -> bool {
        match Url::parse(target) {
            Ok(u) => {
                matches!(u.scheme(), "https" | "about") || (u.scheme() == "http" && is_loopback(&u))
            }
            Err(_) => false,
        }
    }

    /// Whether a new-window request may be handed to the default browser.
    pub fn is_external_openable(&self, target: &str) -> bool {
        Url::parse(target)
            .map(|u| matches!(u.scheme(), "https" | "http"))
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_url_policy() {
        assert!(validate_start_url("https://memo.devnoco.com/").is_ok());
        assert!(validate_start_url("http://localhost:3000").is_ok());
        assert!(validate_start_url("http://127.0.0.1:3000").is_ok());
        assert!(validate_start_url("http://example.com").is_err());
        assert!(validate_start_url("file:///C:/Windows").is_err());
        assert!(validate_start_url("javascript:alert(1)").is_err());
        assert!(validate_start_url("https://user:pw@example.com").is_err());
        assert!(validate_start_url("not a url").is_err());
    }

    #[test]
    fn app_id_is_path_safe() {
        let o = AppOrigin::new(&Url::parse("https://memo.devnoco.com/x").unwrap());
        assert_eq!(o.app_id(), "memo.devnoco.com");
        let o = AppOrigin::new(&Url::parse("http://localhost:3000").unwrap());
        assert_eq!(o.app_id(), "localhost");
        let o = AppOrigin::new(&Url::parse("https://xn--3e0b707e.com").unwrap());
        assert!(
            o.app_id()
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        );
    }

    #[test]
    fn app_ids_are_always_valid() {
        let id = |s: &str| AppOrigin::new(&Url::parse(s).unwrap()).app_id();
        assert_eq!(id("http://[::1]:8080/"), "ipv6-0-0-0-0-0-0-0-1");
        assert_eq!(id("https://[2001:db8::1]/"), "ipv6-2001-db8-0-0-0-0-0-1");
        assert_eq!(
            id("https://memo.devnoco.com/"),
            "memo.devnoco.com",
            "unchanged for normal hosts"
        );
        assert_eq!(id("http://127.0.0.1:3000/"), "127.0.0.1");

        let long = format!("https://{}.example.com/", "a".repeat(60));
        let other = format!("https://{}.example.org/", "a".repeat(60));
        assert_ne!(id(&long), id(&other), "shortened ids stay distinct");
        assert_eq!(id(&long), id(&long), "and stable");

        for url in [
            "http://[::1]/",
            "https://[fe80::1ff:fe23:4567:890a]/",
            &long,
            "https://a_b.example/",
            "https://xn--3e0b707e.com/",
        ] {
            let app = id(url);
            assert!(crate::hub::is_valid_app_id(&app), "{url} -> {app}");
        }
    }

    #[test]
    fn redacts_secrets_from_urls() {
        assert_eq!(
            redact_url("https://memo.devnoco.com/"),
            "https://memo.devnoco.com/"
        );
        assert_eq!(
            redact_url("https://accounts.google.com/o/oauth2/auth?code=SECRET&state=X#token=Y"),
            "https://accounts.google.com/o/oauth2/auth?<redacted>"
        );
        assert_eq!(
            redact_url("https://u:p@example.com/a"),
            "https://example.com/a"
        );
        assert!(!redact_url("https://x.test/cb#access_token=abc").contains("abc"));
        assert_eq!(redact_url("not a url"), "<unparsable url>");
    }

    #[test]
    fn navigation_policy() {
        let o = AppOrigin::new(&Url::parse("https://memo.devnoco.com/").unwrap());
        assert!(o.allow_navigation("https://memo.devnoco.com/settings"));
        assert!(o.allow_navigation("https://accounts.google.com/o/oauth2"));
        assert!(!o.allow_navigation("javascript:alert(1)"));
        assert!(!o.allow_navigation("file:///C:/"));
        assert!(!o.allow_navigation("http://evil.example"));
        assert!(o.is_same_origin("https://memo.devnoco.com/a?b"));
        assert!(!o.is_same_origin("https://evil.example/"));
        assert!(!o.is_external_openable("file:///C:/"));
    }
}
