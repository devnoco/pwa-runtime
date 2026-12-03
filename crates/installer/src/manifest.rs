//! Finds and reads the Web App Manifest from a page's HTML. A site without a manifest is installed as a
//! website: its name and icons come from the page itself (see [`fetch_manifest`]).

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
    /// `None` for a website without a manifest.
    pub manifest_url: Option<Url>,
    pub name: String,
    pub short_name: Option<String>,
    pub id: Option<String>,
    pub start_url: Url,
    pub scope: Url,
    pub display: Option<String>,
    pub icons: Vec<IconRef>,
}

/// The User-Agent of the Edge engine the app will run in. Sites answer an unknown client differently: YouTube
/// Music sends a "browser not supported" page without its manifest, which then installs as a website named
/// after that page. Asking as the engine that will show the app gets the page the app will show.
pub(crate) fn user_agent() -> &'static str {
    static AGENT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    AGENT.get_or_init(|| {
        let major = pwa_runtime_core::webview_version()
            .ok()
            .and_then(|v| v.split('.').next().map(str::to_owned))
            .unwrap_or_else(|| "140".into());
        edge_user_agent(&major)
    })
}

/// Edge's reduced User-Agent string: only the major version is real.
fn edge_user_agent(major: &str) -> String {
    format!(
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
         Chrome/{major}.0.0.0 Safari/537.36 Edg/{major}.0.0.0"
    )
}

/// GET with a size limit. Returns the body and the final URL after redirects.
fn http_get(url: &Url, limit: u64) -> Result<(Vec<u8>, Url)> {
    use ureq::ResponseExt;
    use ureq::tls::{RootCerts, TlsConfig};
    // An https request may not be redirected down to http (local network, localhost).
    // Certificates are checked by Windows, like the browser does: some sites chain to roots that only
    // the Windows store has (partner.microsoft.com), and company networks add their own.
    let mut res = ureq::get(url.as_str())
        .header("User-Agent", user_agent())
        .config()
        .tls_config(
            TlsConfig::builder()
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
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

/// Downloads the page and its manifest and summarizes them. A page that links no manifest is described
/// as a website instead.
pub fn fetch_manifest(input: &str) -> Result<ManifestInfo> {
    let page_url = validate_start_url(input)?;
    let (body, document_url) = http_get(&page_url, MAX_TEXT_BYTES)?;
    let html = String::from_utf8_lossy(&body);
    match manifest_url_in(&html, &document_url) {
        Some(manifest_url) => fetch_manifest_at(page_url, manifest_url),
        None => Ok(website_info(page_url, &document_url, &html)),
    }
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
fn manifest_url_in(html: &str, document_url: &Url) -> Option<Url> {
    let html = element_markup(html);
    let href = find_manifest_href(&html)?;
    base_url(&html, document_url).join(&href).ok()
}

/// What relative URLs in the page resolve against. `markup` comes from [`element_markup`].
fn base_url(markup: &str, document_url: &Url) -> Url {
    find_tag_attr(markup, "base", |_| true, "href")
        .and_then(|b| document_url.join(&b).ok())
        .unwrap_or_else(|| document_url.clone())
}

/// `url` with only its origin left: `https://host/`.
fn origin_root(url: &Url) -> Url {
    let mut root = url.clone();
    root.set_path("/");
    root.set_query(None);
    root.set_fragment(None);
    root
}

/// Describes a site that has no manifest, the way a browser's "install as app" does: the start URL is the
/// address given, the scope is its origin, and the name and icons come from the page.
/// When the page redirected to another origin (often a sign-in page), the page describes that other site,
/// so only the host name and the origin's `/favicon.ico` are used.
fn website_info(page_url: Url, document_url: &Url, html: &str) -> ManifestInfo {
    let scope = origin_root(&page_url);
    let own = document_url.origin() == page_url.origin();
    let host = page_url.host_str().unwrap_or("app").to_string();
    let (name, mut icons) = if own {
        let markup = element_markup(html);
        let base = base_url(&markup, document_url);
        (page_name(html), page_icons(&markup, &base, &page_url))
    } else {
        (None, Vec::new())
    };
    // Browsers look for /favicon.ico when a page declares no icon; it is the last thing to try here.
    if let Ok(src) = scope.join("/favicon.ico") {
        icons.push(IconRef {
            src,
            sizes: String::new(),
            purpose: "any".into(),
            mime: String::new(),
        });
    }
    ManifestInfo {
        manifest_url: None,
        name: name.unwrap_or(host),
        short_name: None,
        id: None,
        start_url: page_url.clone(),
        scope,
        display: None,
        icons,
        page_url,
    }
}

/// The site's name from the page: `application-name`, then `og:site_name`, then `<title>`.
/// Text that did not decode as UTF-8 is skipped, since the page was read as UTF-8 only.
fn page_name(html: &str) -> Option<String> {
    let markup = element_markup(html);
    let meta = |key: &str, value: &str| {
        find_tag_attr(
            &markup,
            "meta",
            |tag| attr(tag, key).is_some_and(|v| v.trim().eq_ignore_ascii_case(value)),
            "content",
        )
    };
    [
        meta("name", "application-name"),
        meta("property", "og:site_name"),
        title_text(html),
    ]
    .into_iter()
    .flatten()
    .map(|text| clean_text(&text))
    .find(|name| !name.is_empty() && !name.contains('\u{FFFD}'))
}

/// The text of the page's `<title>`, with character references decoded.
fn title_text(html: &str) -> Option<String> {
    let markup = strip_elements(
        html,
        &["script", "style", "template", "textarea", "noscript"],
    );
    let lower = markup.to_ascii_lowercase();
    let open = find_open_tag(&lower, "title", 0)?;
    let start = open + lower[open..].find('>')? + 1;
    let end = start + lower[start..].find("</title")?;
    Some(decode_entities(&markup[start..end]))
}

/// Icons the page declares with `<link rel="icon">`, `rel="shortcut icon"` or `rel="apple-touch-icon"`.
fn page_icons(markup: &str, base: &Url, page_url: &Url) -> Vec<IconRef> {
    tags(markup, "link")
        .filter_map(|tag| {
            let rel = attr(tag, "rel")?.to_ascii_lowercase();
            let rels: Vec<&str> = rel.split_ascii_whitespace().collect();
            let apple = rels.iter().any(|r| r.starts_with("apple-touch-icon"));
            if !apple && !rels.contains(&"icon") {
                return None;
            }
            let href = attr(tag, "href").filter(|h| !h.trim().is_empty())?;
            let src = base.join(href.trim()).ok()?;
            let sizes = attr(tag, "sizes").unwrap_or_default();
            // Apple touch icons without sizes are 180x180 by convention.
            let sizes = if apple && sizes.trim().is_empty() {
                "180x180".to_string()
            } else {
                sizes
            };
            fetchable_from(page_url, &src).then(|| IconRef {
                src,
                sizes,
                purpose: "any".into(),
                mime: attr(tag, "type").unwrap_or_default(),
            })
        })
        .collect()
}

/// Decodes the HTML character references that show up in titles: named ones for markup characters
/// and spaces, and numeric ones.
fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let decoded = rest[1..]
            .find(';')
            .filter(|&end| end <= 10)
            .and_then(|end| {
                let name = &rest[1..=end];
                let c = match name {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    "nbsp" => Some(' '),
                    _ => {
                        let number = name.strip_prefix('#')?;
                        let code = match number.strip_prefix(['x', 'X']) {
                            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                            None => number.parse().ok()?,
                        };
                        char::from_u32(code)
                    }
                }?;
                Some((c, end + 2))
            });
        match decoded {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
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
    strip_elements(html, &RAW_TEXT_ELEMENTS)
}

/// The page without comments and without the content of the given elements.
fn strip_elements(html: &str, elements: &[&str]) -> String {
    let html = without_comments(html);
    let lower = html.to_ascii_lowercase();
    let mut out = String::with_capacity(html.len());
    let mut pos = 0;
    while let Some((start, name)) = elements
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
        manifest_url: Some(manifest_url),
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
    tags(html, name)
        .find(|tag| pick(tag))
        .and_then(|tag| attr(tag, attr_name))
}

/// Every `<name ...>` tag in `html`, in order.
fn tags<'a>(html: &'a str, name: &str) -> impl Iterator<Item = &'a str> {
    let lower = html.to_ascii_lowercase();
    let open = format!("<{name}");
    let mut pos = 0;
    std::iter::from_fn(move || {
        while let Some(i) = lower[pos..].find(&open) {
            let start = pos + i;
            let end = start + lower[start..].find('>')?;
            pos = end;
            let after_name = lower.as_bytes().get(start + open.len()).copied();
            if after_name.is_some_and(|b| b.is_ascii_whitespace() || b == b'/' || b == b'>') {
                return Some(&html[start..=end]);
            }
        }
        None
    })
}

/// The value of attribute `name` in `tag`, with character references decoded the way a browser reads it:
/// `href="/manifest?a=1&amp;b=2"` is `/manifest?a=1&b=2`.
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
            return Some(decode_entities(&body[..end]));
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
        // Google Maps writes its manifest query with &amp;, which a browser reads as &.
        assert_eq!(
            find_manifest_href(
                r#"<link rel="manifest" href="/maps/manifest?source=ttpwa&amp;hl=ko">"#
            )
            .as_deref(),
            Some("/maps/manifest?source=ttpwa&hl=ko")
        );
        assert_eq!(
            page_name(r#"<meta name="application-name" content="Fish &amp;amp; Chips">"#)
                .as_deref(),
            Some("Fish &amp; Chips"),
            "decoded once, like a browser"
        );
        assert_eq!(
            page_name("<title>Tom &amp; Jerry</title>").as_deref(),
            Some("Tom & Jerry")
        );
        assert_eq!(
            edge_user_agent("158"),
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
             Chrome/158.0.0.0 Safari/537.36 Edg/158.0.0.0"
        );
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
    fn a_website_is_described_by_its_page() {
        let u = |s: &str| Url::parse(s).unwrap();
        let page = u("https://news.example/today?ref=x");
        let html = r#"<html><head>
            <base href="/assets/">
            <title>Today &amp; Tomorrow &#8211; News</title>
            <link rel="icon" href="favicon-32.png" sizes="32x32">
            <link rel="apple-touch-icon" href="/touch.png">
            <link rel="icon" href="http://news.example/insecure.png" sizes="512x512">
            <link rel="stylesheet" href="/site.css">
            <!-- <link rel="icon" href="/old.png" sizes="999x999"> -->
        </head></html>"#;
        let info = website_info(page.clone(), &page, html);
        assert_eq!(info.manifest_url, None);
        assert_eq!(info.name, "Today & Tomorrow \u{2013} News");
        assert_eq!(info.start_url, page, "opens the address that was given");
        assert_eq!(info.scope.as_str(), "https://news.example/");
        let icons: Vec<(&str, &str)> = info
            .icons
            .iter()
            .map(|i| (i.src.as_str(), i.sizes.as_str()))
            .collect();
        assert_eq!(
            icons,
            [
                ("https://news.example/assets/favicon-32.png", "32x32"),
                ("https://news.example/touch.png", "180x180"),
                ("https://news.example/favicon.ico", ""),
            ],
            "relative to <base>, https only, no stylesheets or comments, favicon.ico last"
        );
    }

    #[test]
    fn site_names_prefer_the_declared_name() {
        let named = r#"<title>Inbox (3) - Mail</title>
            <meta property="og:site_name" content="Example Mail">
            <meta name="application-name" content=" Mail ">"#;
        assert_eq!(page_name(named).as_deref(), Some("Mail"));
        let og = r#"<meta property="og:site_name" content="Example Mail"><title>Inbox</title>"#;
        assert_eq!(page_name(og).as_deref(), Some("Example Mail"));
        assert_eq!(
            page_name("<script>document.title = '<title>fake</title>'</script><title>Real</title>")
                .as_deref(),
            Some("Real")
        );
        assert_eq!(page_name("<title>\n  </title>"), None);
        assert_eq!(
            page_name("<title>\u{FFFD}\u{FFFD}</title>"),
            None,
            "a title in another encoding is not shown garbled"
        );
    }

    #[test]
    fn a_redirect_to_another_site_is_not_described() {
        let u = |s: &str| Url::parse(s).unwrap();
        let page = u("https://mail.example/");
        let signin = u("https://accounts.example/signin?continue=x");
        let html = r#"<title>Sign in</title><link rel="icon" href="/a.png" sizes="64x64">"#;
        let info = website_info(page, &signin, html);
        assert_eq!(info.name, "mail.example");
        assert_eq!(info.icons.len(), 1);
        assert_eq!(
            info.icons[0].src.as_str(),
            "https://mail.example/favicon.ico"
        );
    }

    #[test]
    fn entities_are_decoded_once() {
        assert_eq!(decode_entities("A &amp; B"), "A & B");
        assert_eq!(decode_entities("&amp;amp;"), "&amp;");
        assert_eq!(decode_entities("&#x41;&#66;&nbsp;"), "AB ");
        assert_eq!(
            decode_entities("Fish & Chips &unknown; &#xZZ;"),
            "Fish & Chips &unknown; &#xZZ;"
        );
        assert_eq!(
            decode_entities("&#1114112;"),
            "&#1114112;",
            "not a character"
        );
        assert_eq!(decode_entities("tail &"), "tail &");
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
