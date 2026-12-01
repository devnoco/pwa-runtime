//! Finds and reads the Web App Manifest from a page's HTML.

use anyhow::{Context, Result, bail};
use pwa_runtime_core::policy::redact_url;
use pwa_runtime_core::validate_start_url;
use serde::{Deserialize, Serialize};
use url::Url;

const MAX_TEXT_BYTES: u64 = 5 * 1024 * 1024;
pub(crate) const MAX_ICON_BYTES: u64 = 5 * 1024 * 1024;
/// Maximum app name length in characters. The name is shown in the install dialog, window titles and shortcuts.
const MAX_NAME_CHARS: usize = 100;

/// Whether a manifest or icon URL referenced by the page may be fetched.
/// Only https, except plain http on the same host when the page itself is http (local development).
/// This keeps a public site from making the user's machine send requests to localhost or the local network.
fn fetchable_from(page: &Url, target: &Url) -> bool {
    let plain_ok = target.username().is_empty() && target.password().is_none();
    plain_ok
        && match target.scheme() {
            "https" => true,
            "http" => page.scheme() == "http" && target.host_str() == page.host_str(),
            _ => false,
        }
}

/// Turns a display string from the manifest into one clean line: line breaks and control characters become spaces,
/// bidi and zero-width characters are removed. This stops a name from faking extra lines ("Origin: ...") in the install dialog.
fn clean_text(raw: &str) -> String {
    let invisible = |c: char| matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}');
    let spaced: String = raw
        .chars()
        .filter(|c| !invisible(*c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let one_line = spaced.split_whitespace().collect::<Vec<_>>().join(" ");
    one_line
        .chars()
        .take(MAX_NAME_CHARS)
        .collect::<String>()
        .trim_end()
        .to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IconRef {
    pub src: Url,
    pub sizes: String,
    pub purpose: String,
    pub mime: String,
}

impl IconRef {
    /// Longest side among sizes such as "192x192 512x512". "any" (SVG etc.) counts as 0.
    pub fn max_size(&self) -> u32 {
        self.sizes
            .split_ascii_whitespace()
            .filter_map(|s| s.split_once(['x', 'X']).and_then(|(w, _)| w.parse().ok()))
            .max()
            .unwrap_or(0)
    }
}

#[derive(Debug, Clone)]
pub struct ManifestInfo {
    pub page_url: Url,
    pub manifest_url: Url,
    pub name: String,
    pub short_name: Option<String>,
    pub id: Option<String>,
    pub start_url: Url,
    pub scope: Url,
    pub display: Option<String>,
    pub icons: Vec<IconRef>,
}

pub(crate) fn user_agent() -> &'static str {
    concat!("pwa-runtime/", env!("CARGO_PKG_VERSION"))
}

/// GET with a size limit. Returns the body and the final URL after redirects.
fn http_get(url: &Url, limit: u64) -> Result<(Vec<u8>, Url)> {
    use ureq::ResponseExt;
    // An https request may not be redirected down to http (local network, localhost).
    let mut res = ureq::get(url.as_str())
        .header("User-Agent", user_agent())
        .config()
        .https_only(url.scheme() == "https")
        .build()
        .call()
        .with_context(|| format!("GET {} failed", redact_url(url.as_str())))?;
    let final_url = Url::parse(&res.get_uri().to_string()).unwrap_or_else(|_| url.clone());
    let body = res.body_mut().with_config().limit(limit).read_to_vec()?;
    Ok((body, final_url))
}

pub(crate) fn http_get_bytes(url: &Url, limit: u64) -> Result<Vec<u8>> {
    Ok(http_get(url, limit)?.0)
}

/// Downloads the page and its manifest and summarizes them.
pub fn fetch_manifest(input: &str) -> Result<ManifestInfo> {
    let page_url = validate_start_url(input)?;
    let (body, document_url) = http_get(&page_url, MAX_TEXT_BYTES)?;
    let html = String::from_utf8_lossy(&body);
    let manifest_url = manifest_url_in(&html, &document_url)?;
    fetch_manifest_at(page_url, manifest_url)
}

/// Reads a manifest at a known URL, for example the one recorded at install time.
pub fn fetch_manifest_at(page_url: Url, manifest_url: Url) -> Result<ManifestInfo> {
    if !fetchable_from(&page_url, &manifest_url) {
        bail!(
            "manifest must be served over https: {}",
            redact_url(manifest_url.as_str())
        );
    }
    let (body, served_from) = http_get(&manifest_url, MAX_TEXT_BYTES)?;
    let json = manifest_json(&body)?;
    // Relative start_url, scope and icons belong to where the manifest was actually served from.
    parse_manifest(page_url, served_from, &json)
}

/// The manifest URL a page links to, resolved the way a browser does: against the page's `<base href>`
/// if it has one, otherwise against the URL the page was actually served from (after redirects).
fn manifest_url_in(html: &str, document_url: &Url) -> Result<Url> {
    let html = element_markup(html);
    let href = find_manifest_href(&html).context("no <link rel=\"manifest\"> found on the page")?;
    let base = find_tag_attr(&html, "base", |_| true, "href")
        .and_then(|b| document_url.join(&b).ok())
        .unwrap_or_else(|| document_url.clone());
    Ok(base.join(&href)?)
}

/// Some servers save the manifest with a UTF-8 byte order mark; JSON parsers reject it, browsers skip it.
fn manifest_json(body: &[u8]) -> Result<serde_json::Value> {
    let body = body.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(body);
    serde_json::from_slice(body).context("manifest is not valid JSON")
}

/// Elements whose content a browser reads as text, never as tags.
const RAW_TEXT_ELEMENTS: [&str; 6] = [
    "script", "style", "template", "textarea", "title", "noscript",
];

/// The page with comments and the content of [`RAW_TEXT_ELEMENTS`] removed, so only real tags remain:
/// a `<link>` written inside a comment or a script string is not a link.
fn element_markup(html: &str) -> String {
    let html = without_comments(html);
    let lower = html.to_ascii_lowercase();
    let mut out = String::with_capacity(html.len());
    let mut pos = 0;
    while let Some((start, name)) = RAW_TEXT_ELEMENTS
        .iter()
        .filter_map(|name| find_open_tag(&lower, name, pos).map(|at| (at, *name)))
        .min_by_key(|(at, _)| *at)
    {
        out.push_str(&html[pos..start]);
        let close = format!("</{name}");
        let Some(end) = lower[start..]
            .find(&close)
            .and_then(|c| lower[start + c..].find('>').map(|g| start + c + g + 1))
        else {
            return out; // unclosed: the rest of the page is text
        };
        pos = end;
    }
    out.push_str(&html[pos..]);
    out
}

/// Byte offset of the next `<name` tag at or after `from` whose name is exactly `name`.
fn find_open_tag(lower: &str, name: &str, from: usize) -> Option<usize> {
    let open = format!("<{name}");
    let mut at = from;
    while let Some(i) = lower[at..].find(&open) {
        let start = at + i;
        let next = lower.as_bytes().get(start + open.len()).copied();
        if next.is_none_or(|b| b.is_ascii_whitespace() || b == b'>' || b == b'/') {
            return Some(start);
        }
        at = start + open.len();
    }
    None
}

/// Blanks out `<!-- ... -->` so commented-out tags are not picked up.
fn without_comments(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        match rest[start + 4..].find("-->") {
            Some(end) => rest = &rest[start + 4 + end + 3..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// Parses manifest JSON. start_url and scope are resolved against the manifest URL; if they point to
/// another origin, the page URL and its origin root are used instead (the app always stays on its own origin).
pub fn parse_manifest(
    page_url: Url,
    manifest_url: Url,
    json: &serde_json::Value,
) -> Result<ManifestInfo> {
    let s = |k: &str| {
        json.get(k)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(String::from)
    };
    let resolve = |k: &str| s(k).and_then(|v| manifest_url.join(&v).ok());

    let start_url = resolve("start_url")
        .filter(|u| u.origin() == page_url.origin())
        .unwrap_or_else(|| page_url.clone());
    let scope = resolve("scope")
        .filter(|u| u.origin() == page_url.origin())
        .unwrap_or_else(|| {
            let mut root = page_url.clone();
            root.set_path("/");
            root.set_query(None);
            root.set_fragment(None);
            root
        });
    // If start_url is outside scope, do not trust scope; widen it to the origin root.
    let scope = if start_url.as_str().starts_with(scope.as_str()) {
        scope
    } else {
        let mut root = page_url.clone();
        root.set_path("/");
        root.set_query(None);
        root
    };

    let icons = json
        .get("icons")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|icon| {
                    let g = |k: &str| {
                        icon.get(k)
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string()
                    };
                    // A missing or blank src would resolve to the manifest itself.
                    let raw_src = g("src");
                    if raw_src.trim().is_empty() {
                        return None;
                    }
                    let src = manifest_url.join(raw_src.trim()).ok()?;
                    fetchable_from(&page_url, &src).then(|| IconRef {
                        src,
                        sizes: g("sizes"),
                        purpose: if g("purpose").is_empty() {
                            "any".into()
                        } else {
                            g("purpose")
                        },
                        mime: g("type"),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let text = |k: &str| s(k).map(|v| clean_text(&v)).filter(|v| !v.is_empty());
    let name = text("name")
        .or_else(|| text("short_name"))
        .unwrap_or_else(|| page_url.host_str().unwrap_or("app").to_string());
    Ok(ManifestInfo {
        page_url,
        manifest_url,
        short_name: text("short_name"),
        id: s("id"),
        display: s("display"),
        name,
        start_url,
        scope,
        icons,
    })
}

/// Finds the href of `<link rel="manifest" href="...">`, ignoring commented-out tags.
/// A simple parser that accepts any attribute order and quote style.
pub fn find_manifest_href(html: &str) -> Option<String> {
    let is_manifest = |tag: &str| {
        attr(tag, "rel").is_some_and(|r| {
            r.split_ascii_whitespace()
                .any(|t| t.eq_ignore_ascii_case("manifest"))
        })
    };
    find_tag_attr(&element_markup(html), "link", is_manifest, "href")
}

/// The `attr` value of the first `<name ...>` tag for which `pick` returns true.
fn find_tag_attr(
    html: &str,
    name: &str,
    pick: impl Fn(&str) -> bool,
    attr_name: &str,
) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let open = format!("<{name}");
    let mut pos = 0;
    while let Some(i) = lower[pos..].find(&open) {
        let start = pos + i;
        let end = start + lower[start..].find('>')?;
        let after_name = lower.as_bytes().get(start + open.len()).copied();
        let whole_name =
            after_name.is_some_and(|b| b.is_ascii_whitespace() || b == b'/' || b == b'>');
        let tag = &html[start..=end];
        if whole_name && pick(tag) {
            return attr(tag, attr_name);
        }
        pos = end;
    }
    None
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find(name) {
        let at = from + i;
        let before_ok = at > 0 && lower.as_bytes()[at - 1].is_ascii_whitespace();
        let rest = lower[at + name.len()..].trim_start();
        if before_ok && rest.starts_with('=') {
            let raw = tag[tag.len() - rest.len() + 1..].trim_start();
            let (q, body) = match raw.chars().next()? {
                c @ ('"' | '\'') => (Some(c), &raw[1..]),
                _ => (None, raw),
            };
            let end = match q {
                Some(q) => body.find(q)?,
                None => body
                    .find(|c: char| c.is_ascii_whitespace() || c == '>')
                    .unwrap_or(body.len()),
            };
            return Some(body[..end].to_string());
        }
        from = at + name.len();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_manifest_link() {
        assert_eq!(
            find_manifest_href(r#"<head><link rel="icon" href="/a.ico"/><link rel="manifest" href="/manifest.json"/></head>"#).as_deref(),
            Some("/manifest.json")
        );
        assert_eq!(
            find_manifest_href(r#"<LINK HREF='/m.webmanifest' REL='manifest'>"#).as_deref(),
            Some("/m.webmanifest")
        );
        assert_eq!(
            find_manifest_href(r#"<link data-rel="manifest" href="/x">"#),
            None
        );
        assert_eq!(find_manifest_href("<html></html>"), None);
        assert_eq!(
            find_manifest_href(
                r#"<!-- <link rel="manifest" href="/old.json"> --><link rel="manifest" href="/new.json">"#
            )
            .as_deref(),
            Some("/new.json"),
            "commented-out links are not active"
        );
        assert_eq!(
            find_manifest_href(r#"<!-- <link rel="manifest" href="/old.json">"#),
            None,
            "an unclosed comment hides the rest"
        );
    }

    #[test]
    fn ignores_links_inside_scripts_and_other_text() {
        let page = r#"<head>
            <script>const example = '<link rel="manifest" href="/example.json">';</script>
            <SCRIPT type="module">/* <link rel=manifest href=/x.json> */</SCRIPT>
            <template><link rel="manifest" href="/template.json"></template>
            <title>see <link rel="manifest" href="/title.json"></title>
            <scriptx></scriptx>
            <link rel="manifest" href="/real.json">
        </head>"#;
        assert_eq!(find_manifest_href(page).as_deref(), Some("/real.json"));
        assert_eq!(
            find_manifest_href(r#"<script>'<link rel="manifest" href="/a.json">'"#),
            None,
            "an unclosed script hides the rest"
        );
    }

    #[test]
    fn accepts_a_byte_order_mark() {
        let with_bom = b"\xEF\xBB\xBF{\"name\": \"Memo\"}";
        assert_eq!(manifest_json(with_bom).unwrap()["name"], "Memo");
        assert_eq!(
            manifest_json(b"{\"name\": \"Memo\"}").unwrap()["name"],
            "Memo"
        );
        assert!(
            manifest_json(b"\xEF\xBB\xBF\xEF\xBB\xBF{}").is_err(),
            "only one leading BOM"
        );
    }

    #[test]
    fn icons_without_src_are_skipped() {
        let page = Url::parse("https://app.example/").unwrap();
        let mf = Url::parse("https://app.example/manifest.json").unwrap();
        let json = serde_json::json!({
            "name": "X",
            "icons": [
                {"sizes": "1024x1024", "type": "image/png"},
                {"src": "  ", "sizes": "512x512"},
                {"src": "/icon-192.png", "sizes": "192x192", "type": "image/png"}
            ]
        });
        let m = parse_manifest(page, mf, &json).unwrap();
        assert_eq!(m.icons.len(), 1);
        assert_eq!(m.icons[0].src.as_str(), "https://app.example/icon-192.png");
    }

    #[test]
    fn errors_never_show_query_strings() {
        // Nothing listens on the discard port, so the request fails fast.
        let signed = Url::parse("http://127.0.0.1:9/icon.png?sig=SECRET&token=SECRET").unwrap();
        let err = format!("{:#}", http_get_bytes(&signed, 1024).unwrap_err());
        assert!(!err.contains("SECRET"), "{err}");
        assert!(err.contains("127.0.0.1:9/icon.png"), "{err}");

        let page = Url::parse("https://app.example/").unwrap();
        let plain = Url::parse("http://cdn.example/m.json?token=SECRET").unwrap();
        let err = format!("{:#}", fetch_manifest_at(page, plain).unwrap_err());
        assert!(!err.contains("SECRET"), "{err}");

        let err = format!(
            "{:#}",
            validate_start_url("http://example.com/?token=SECRET").unwrap_err()
        );
        assert!(!err.contains("SECRET"), "{err}");
    }

    #[test]
    fn resolves_against_the_served_page_and_base() {
        let u = |s: &str| Url::parse(s).unwrap();
        let link = r#"<link rel="manifest" href="manifest.json">"#;
        // After a redirect from / to /app/, a relative href belongs to /app/.
        assert_eq!(
            manifest_url_in(link, &u("https://x.test/app/"))
                .unwrap()
                .as_str(),
            "https://x.test/app/manifest.json"
        );
        let with_base = format!(r#"<base href="/app/">{link}"#);
        assert_eq!(
            manifest_url_in(&with_base, &u("https://x.test/"))
                .unwrap()
                .as_str(),
            "https://x.test/app/manifest.json"
        );
        let commented_base = format!(r#"<!-- <base href="/old/"> -->{link}"#);
        assert_eq!(
            manifest_url_in(&commented_base, &u("https://x.test/app/"))
                .unwrap()
                .as_str(),
            "https://x.test/app/manifest.json"
        );
        let basefont = format!(r#"<basefont href="/nope/">{link}"#);
        assert_eq!(
            manifest_url_in(&basefont, &u("https://x.test/"))
                .unwrap()
                .as_str(),
            "https://x.test/manifest.json"
        );
    }

    #[test]
    fn parses_memo_like_manifest() {
        let page = Url::parse("https://memo.devnoco.com/").unwrap();
        let mf = Url::parse("https://memo.devnoco.com/manifest.json").unwrap();
        let json = serde_json::json!({
            "id": "/", "name": "Memo", "short_name": "Memo", "start_url": "/", "scope": "/",
            "display": "standalone",
            "icons": [
                {"src": "/icon-192.png", "sizes": "192x192", "type": "image/png", "purpose": "any"},
                {"src": "/icon-512.png", "sizes": "512x512", "type": "image/png"},
                {"src": "javascript:alert(1)", "sizes": "1x1"}
            ]
        });
        let m = parse_manifest(page, mf, &json).unwrap();
        assert_eq!(m.name, "Memo");
        assert_eq!(m.start_url.as_str(), "https://memo.devnoco.com/");
        assert_eq!(m.scope.as_str(), "https://memo.devnoco.com/");
        assert_eq!(m.icons.len(), 2, "non-http icon must be dropped");
        assert_eq!(m.icons[1].max_size(), 512);
        assert_eq!(m.icons[1].purpose, "any");
    }

    #[test]
    fn names_are_one_clean_line() {
        let page = Url::parse("https://app.example/").unwrap();
        let mf = Url::parse("https://app.example/manifest.json").unwrap();
        let json = serde_json::json!({
            "name": "Mail\n\nOrigin: https://mail.google.com\r\n\u{202E}moc.live\u{200B}",
            "short_name": "\t\n",
        });
        let m = parse_manifest(page.clone(), mf.clone(), &json).unwrap();
        assert_eq!(m.name, "Mail Origin: https://mail.google.com moc.live");
        assert_eq!(m.short_name, None, "blank after cleaning");

        let long = serde_json::json!({ "name": "가".repeat(300) });
        let m = parse_manifest(page.clone(), mf.clone(), &long).unwrap();
        assert_eq!(m.name.chars().count(), MAX_NAME_CHARS);

        let blank = serde_json::json!({ "name": "\u{200B}\n", "short_name": "Short" });
        assert_eq!(parse_manifest(page, mf, &blank).unwrap().name, "Short");
    }

    #[test]
    fn fetches_stay_on_https() {
        let public = Url::parse("https://app.example/").unwrap();
        let dev = Url::parse("http://localhost:3000/").unwrap();
        let u = |s: &str| Url::parse(s).unwrap();
        assert!(fetchable_from(&public, &u("https://cdn.example/icon.png")));
        assert!(!fetchable_from(&public, &u("http://app.example/icon.png")));
        assert!(!fetchable_from(&public, &u("http://localhost:8080/admin")));
        assert!(!fetchable_from(&public, &u("http://192.168.0.1/")));
        assert!(!fetchable_from(
            &public,
            &u("https://user:pw@cdn.example/i.png")
        ));
        assert!(!fetchable_from(&public, &u("file:///C:/icon.png")));
        assert!(fetchable_from(&dev, &u("http://localhost:3000/icon.png")));
        assert!(!fetchable_from(&dev, &u("http://127.0.0.1:9000/x")));

        let mf = u("https://app.example/manifest.json");
        let json = serde_json::json!({
            "name": "X",
            "icons": [
                {"src": "http://localhost:8080/a.png", "sizes": "512x512"},
                {"src": "/ok.png", "sizes": "192x192"}
            ]
        });
        let m = parse_manifest(public, mf, &json).unwrap();
        assert_eq!(m.icons.len(), 1);
        assert_eq!(m.icons[0].src.as_str(), "https://app.example/ok.png");
    }

    #[test]
    fn cross_origin_start_url_is_rejected() {
        let page = Url::parse("https://app.example/").unwrap();
        let mf = Url::parse("https://app.example/manifest.json").unwrap();
        let json = serde_json::json!({"name": "X", "start_url": "https://evil.example/", "scope": "https://evil.example/"});
        let m = parse_manifest(page.clone(), mf, &json).unwrap();
        assert_eq!(m.start_url, page);
        assert_eq!(m.scope.as_str(), "https://app.example/");
    }
}
