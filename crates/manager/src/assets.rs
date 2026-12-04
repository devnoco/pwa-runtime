use std::borrow::Cow;

use wry::http::{Request, Response, StatusCode, header::CONTENT_TYPE};

macro_rules! asset {
    ($path:literal) => {
        ($path, include_bytes!(concat!("../ui/", $path)).as_slice())
    };
}

const FILES: &[(&str, &[u8])] = &[
    asset!("index.html"),
    asset!("fonts/PretendardVariable-subset.woff2"),
    asset!("styles/fonts.css"),
    asset!("styles/tokens.css"),
    asset!("styles/reset.css"),
    asset!("styles/layout.css"),
    asset!("styles/components/button.css"),
    asset!("styles/components/badge.css"),
    asset!("styles/components/checkbox.css"),
    asset!("styles/components/app-list.css"),
    asset!("styles/components/storage.css"),
    asset!("styles/components/sheet.css"),
    asset!("styles/components/update.css"),
    asset!("styles/components/toast.css"),
    asset!("styles/components/empty.css"),
    asset!("styles/components/notice.css"),
    asset!("scripts/main.js"),
    asset!("scripts/ipc.js"),
    asset!("scripts/dom.js"),
    asset!("scripts/format.js"),
    asset!("scripts/app-state.js"),
    asset!("scripts/series-colors.js"),
    asset!("scripts/vanish.js"),
    asset!("scripts/i18n/index.js"),
    asset!("scripts/i18n/locale.js"),
    asset!("scripts/i18n/korean.js"),
    asset!("scripts/i18n/ko.js"),
    asset!("scripts/i18n/en.js"),
    asset!("scripts/components/toast.js"),
    asset!("scripts/components/summary.js"),
    asset!("scripts/components/app-icon.js"),
    asset!("scripts/components/icons.js"),
    asset!("scripts/components/app-list.js"),
    asset!("scripts/components/storage-summary.js"),
    asset!("scripts/components/sheet.js"),
    asset!("scripts/components/app-actions.js"),
    asset!("scripts/components/delete-confirm.js"),
    asset!("scripts/components/rename-form.js"),
    asset!("scripts/components/sleep-after.js"),
    asset!("scripts/components/data-location.js"),
    asset!("scripts/components/close-all.js"),
    asset!("scripts/components/ai-access.js"),
    asset!("scripts/components/update-confirm.js"),
    asset!("scripts/components/runtime-notice.js"),
    asset!("scripts/components/checkbox.js"),
    asset!("scripts/components/empty-state.js"),
    asset!("scripts/components/memory-notice.js"),
    asset!("scripts/components/damaged-notice.js"),
    asset!("scripts/components/cleanup-options.js"),
];

pub const SCHEME: &str = "pwa";
pub const ORIGIN: &str = "https://pwa.localhost/";

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

fn lookup(path: &str) -> Option<&'static (&'static str, &'static [u8])> {
    let path = match path.trim_start_matches('/') {
        "" => "index.html",
        p => p,
    };
    FILES.iter().find(|(name, _)| *name == path)
}

pub fn serve(request: Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let response = match lookup(request.uri().path()) {
        Some((name, body)) => Response::builder()
            .header(CONTENT_TYPE, content_type(name))
            .body(Cow::Borrowed(*body)),
        None => Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Cow::Borrowed(&b""[..])),
    };
    response.unwrap_or_else(|_| Response::new(Cow::Borrowed(&b""[..])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serves_known_files_only() {
        assert_eq!(lookup("/").map(|(n, _)| *n), Some("index.html"));
        assert!(lookup("/scripts/main.js").is_some());
        assert!(lookup("/../Cargo.toml").is_none());
        assert!(lookup("/missing.js").is_none());
        assert_eq!(content_type("a/b.js"), "text/javascript; charset=utf-8");
    }

    #[test]
    fn every_referenced_script_is_bundled() {
        for (name, body) in FILES.iter().filter(|(n, _)| n.ends_with(".js")) {
            let body = std::str::from_utf8(body).unwrap();
            for import in body
                .lines()
                .filter_map(|l| l.trim().strip_prefix("import "))
            {
                let Some(spec) = import.split('"').nth(1) else {
                    continue;
                };
                let base = name.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
                let resolved = normalize(&format!("{base}/{spec}"));
                assert!(
                    lookup(&resolved).is_some(),
                    "{name} imports missing {resolved}"
                );
            }
        }
    }

    #[test]
    fn every_file_linked_from_index_is_bundled() {
        let index = std::str::from_utf8(lookup("/").unwrap().1).unwrap();
        for attr in ["href=\"", "src=\""] {
            for chunk in index.split(attr).skip(1) {
                let target = chunk.split('"').next().unwrap();
                assert!(
                    lookup(target).is_some(),
                    "index.html links missing {target}"
                );
            }
        }
    }

    fn catalog_keys(path: &str) -> std::collections::BTreeSet<String> {
        let body = std::str::from_utf8(lookup(path).unwrap().1).unwrap();
        body.lines()
            .filter_map(|line| line.trim_start().strip_prefix('"'))
            .filter_map(|rest| rest.split_once("\":").map(|(key, _)| key.to_string()))
            .collect()
    }

    #[test]
    fn catalogs_have_the_same_keys() {
        let ko = catalog_keys("scripts/i18n/ko.js");
        let en = catalog_keys("scripts/i18n/en.js");
        assert!(ko.len() > 30, "parsed too few keys: {}", ko.len());
        assert_eq!(
            ko.difference(&en).collect::<Vec<_>>(),
            Vec::<&String>::new(),
            "missing in en"
        );
        assert_eq!(
            en.difference(&ko).collect::<Vec<_>>(),
            Vec::<&String>::new(),
            "missing in ko"
        );
    }

    fn normalize(path: &str) -> String {
        let mut parts: Vec<&str> = Vec::new();
        for part in path.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop();
                }
                p => parts.push(p),
            }
        }
        parts.join("/")
    }
}
