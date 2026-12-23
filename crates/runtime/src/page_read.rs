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

/// What an assistant asked to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadKind {
    /// Address, title and text (`SCRIPT`).
    Page,
    /// Recent console messages and uncaught errors (`CONSOLE_READ`).
    Console,
    /// A PNG of what the window shows, written next to the reply.
    Screenshot,
    /// An action (click, type, navigate, ...) described in `<token>.req.json` (see `page_act`).
    Act,
    /// Recent network requests (`NETWORK_READ`).
    Network,
    /// Visible buttons, links and fields with click coordinates (`ELEMENTS`).
    Elements,
    /// Waits for text or an element described in `<token>.req.json` (see `page_act::wait`).
    Wait,
}

impl ReadKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Console => "console",
            Self::Screenshot => "screenshot",
            Self::Act => "act",
            Self::Network => "network",
            Self::Elements => "elements",
            Self::Wait => "wait",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "page" => Some(Self::Page),
            "console" => Some(Self::Console),
            "screenshot" => Some(Self::Screenshot),
            "act" => Some(Self::Act),
            "network" => Some(Self::Network),
            "elements" => Some(Self::Elements),
            "wait" => Some(Self::Wait),
            _ => None,
        }
    }
}

/// Runs in every app page from its start and keeps the last messages of `console.*` and uncaught
/// errors in the page itself, so [`CONSOLE_READ`] can return them when the user allowed reading. Nothing
/// leaves the page unless they did.
pub(crate) const CONSOLE_CAPTURE: &str = r#"(() => {
  const KEY = "__pwaRuntimeConsole";
  if (window[KEY]) return;
  const buffer = [];
  const MAX = 200;
  const show = (a) => {
    if (typeof a === "string") return a;
    if (a instanceof Error) return a.stack || String(a);
    try { return JSON.stringify(a); } catch { return String(a); }
  };
  const push = (level, args) => {
    try {
      buffer.push({ time: new Date().toISOString(), level, text: args.map(show).join(" ").slice(0, 2000) });
      if (buffer.length > MAX) {
        // Errors matter most when debugging; a flood of logs drops the oldest non-error first.
        const i = buffer.findIndex((m) => m.level !== "error");
        buffer.splice(i === -1 ? 0 : i, 1);
      }
    } catch {}
  };
  for (const level of ["log", "info", "warn", "error", "debug"]) {
    const original = console[level];
    console[level] = function (...args) {
      push(level, args);
      return original.apply(this, args);
    };
  }
  addEventListener("error", (e) => push("error", [e.message + (e.filename ? ` (${e.filename}:${e.lineno})` : "")]));
  addEventListener("unhandledrejection", (e) => push("error", ["Unhandled rejection: " + show(e.reason)]));
  Object.defineProperty(window, KEY, { value: buffer });
})();"#;

/// Returns what [`CONSOLE_CAPTURE`] kept, newest last.
pub(crate) const CONSOLE_READ: &str = r#"(() => ({
  url: location.origin + location.pathname,
  // False when the page loaded before the recorder existed (a runtime update); reloading starts it.
  recording: Array.isArray(window.__pwaRuntimeConsole),
  messages: (window.__pwaRuntimeConsole || []).slice(),
}))()"#;

/// Runs in every app page from its start and keeps its last network requests in the page: fetch and
/// XMLHttpRequest calls with method, status and time, and other resources (scripts, images, ...) from
/// resource timing. Query values whose names look secret (token, key, code, ...) are masked. Like the
/// console recorder, nothing leaves the page unless the user allowed reading.
pub(crate) const NETWORK_CAPTURE: &str = r#"(() => {
  const KEY = "__pwaRuntimeNetwork";
  if (window[KEY]) return;
  const buffer = [];
  const MAX = 300;
  const SECRET = /token|key|secret|code|pass|auth|sig|session|jwt/i;
  const clean = (u) => {
    try {
      const x = new URL(u, location.href);
      for (const k of [...x.searchParams.keys()]) if (SECRET.test(k)) x.searchParams.set(k, "…");
      x.hash = "";
      return x.href.length > 400 ? x.href.slice(0, 400) + "…" : x.href;
    } catch { return String(u).slice(0, 400); }
  };
  const now = () => new Date().toISOString();
  const push = (entry) => {
    buffer.push(entry);
    if (buffer.length > MAX) {
      // Failures matter most when debugging; drop the oldest successful request first.
      const i = buffer.findIndex((e) => !e.failed && !(e.status >= 400));
      buffer.splice(i === -1 ? 0 : i, 1);
    }
  };
  const originalFetch = window.fetch;
  if (originalFetch) {
    window.fetch = function (input, init) {
      const method = String((init && init.method) || (input && input.method) || "GET").toUpperCase();
      const url = clean(typeof input === "string" ? input : (input && input.url) || String(input));
      const t0 = performance.now();
      return originalFetch.apply(this, arguments).then(
        (r) => { push({ time: now(), kind: "fetch", method, url, status: r.status, ms: Math.round(performance.now() - t0) }); return r; },
        (e) => { push({ time: now(), kind: "fetch", method, url, failed: String((e && e.message) || e), ms: Math.round(performance.now() - t0) }); throw e; },
      );
    };
  }
  const open = XMLHttpRequest.prototype.open;
  const send = XMLHttpRequest.prototype.send;
  XMLHttpRequest.prototype.open = function (method, url) {
    this.__pwaRuntimeRequest = { method: String(method).toUpperCase(), url: clean(url) };
    return open.apply(this, arguments);
  };
  XMLHttpRequest.prototype.send = function () {
    const info = this.__pwaRuntimeRequest;
    if (info) {
      const t0 = performance.now();
      this.addEventListener("loadend", () => push({
        time: now(), kind: "xhr", method: info.method, url: info.url, status: this.status,
        ms: Math.round(performance.now() - t0), failed: this.status === 0 ? "network error or aborted" : undefined,
      }));
    }
    return send.apply(this, arguments);
  };
  try {
    new PerformanceObserver((list) => {
      for (const e of list.getEntries()) {
        if (e.initiatorType === "fetch" || e.initiatorType === "xmlhttprequest") continue;
        push({ time: now(), kind: e.initiatorType, url: clean(e.name), status: e.responseStatus || undefined,
          ms: Math.round(e.duration), bytes: e.transferSize || undefined });
      }
    }).observe({ type: "resource", buffered: true });
  } catch {}
  Object.defineProperty(window, KEY, { value: buffer });
})();"#;

/// Returns what `NETWORK_CAPTURE` kept, oldest first.
pub(crate) const NETWORK_READ: &str = r#"(() => ({
  url: location.origin + location.pathname,
  recording: Array.isArray(window.__pwaRuntimeNetwork),
  requests: (window.__pwaRuntimeNetwork || []).slice(),
}))()"#;

/// The buttons, links and fields a person can see now, with their centers in screenshot pixels
/// (device pixels), ready for `click`.
pub(crate) const ELEMENTS: &str = r#"(() => {
  const dpr = devicePixelRatio;
  const selector = "a[href], button, input:not([type=hidden]), textarea, select, summary, label[for], " +
    "[role=button], [role=link], [role=tab], [role=menuitem], [role=checkbox], [role=switch], [role=option], " +
    "[contenteditable=true], [onclick]";
  const elements = [];
  for (const el of document.querySelectorAll(selector)) {
    const r = el.getBoundingClientRect();
    if (r.width < 1 || r.height < 1 || r.bottom < 0 || r.right < 0 || r.top > innerHeight || r.left > innerWidth) continue;
    const s = getComputedStyle(el);
    if (s.visibility === "hidden" || s.display === "none" || s.opacity === "0") continue;
    const text = (el.getAttribute("aria-label") || el.innerText || el.value || el.placeholder || el.title || el.alt || "")
      .trim().replace(/\s+/g, " ").slice(0, 80);
    elements.push({
      tag: el.tagName.toLowerCase(),
      role: el.getAttribute("role") || undefined,
      type: el.tagName === "INPUT" ? el.type : undefined,
      text,
      disabled: el.disabled || el.getAttribute("aria-disabled") === "true" || undefined,
      x: Math.round((r.left + r.width / 2) * dpr),
      y: Math.round((r.top + r.height / 2) * dpr),
    });
    if (elements.length >= 150) break;
  }
  return { url: location.origin + location.pathname, scale: dpr, elements };
})()"#;
/// Where a screenshot for `token` goes.
pub fn screenshot_path(token: &str) -> Result<PathBuf> {
    if !is_valid_token(token) {
        bail!("invalid token");
    }
    Ok(reply_dir()?.join(format!("{token}.png")))
}

/// Saves what the window shows as PNG next to the token's reply, then writes the reply naming it.
/// WebView2 captures asynchronously; the reply is written from its completion.
pub(crate) fn capture(webview: &wry::WebView, token: &str) -> Result<()> {
    use webview2_com::CapturePreviewCompletedHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG;
    use windows::Win32::System::Com::{STATFLAG_NONAME, STREAM_SEEK_SET};
    use windows::Win32::UI::Shell::SHCreateMemStream;
    use wry::WebViewExtWindows;

    let path = screenshot_path(token)?;
    std::fs::create_dir_all(reply_dir()?)?;
    // SAFETY: creates an in-memory stream, hands it and a completion handler to the live WebView, and
    // reads the stream back on completion on the same (UI) thread.
    unsafe {
        let stream = SHCreateMemStream(None).context("cannot create a memory stream")?;
        let core = webview.controller().CoreWebView2()?;
        let token = token.to_string();
        let reader = stream.clone();
        let handler = CapturePreviewCompletedHandler::create(Box::new(move |result| {
            let saved = result.map_err(anyhow::Error::from).and_then(|()| {
                let mut stat = Default::default();
                reader.Stat(&mut stat, STATFLAG_NONAME)?;
                reader.Seek(0, STREAM_SEEK_SET, None)?;
                let mut bytes = vec![0u8; stat.cbSize as usize];
                let mut read = 0u32;
                reader
                    .Read(
                        bytes.as_mut_ptr().cast(),
                        bytes.len() as u32,
                        Some(&mut read),
                    )
                    .ok()?;
                bytes.truncate(read as usize);
                std::fs::write(&path, &bytes)?;
                Ok(())
            });
            let reply = match saved {
                Ok(()) => serde_json::json!({ "image": format!("{token}.png") }).to_string(),
                Err(e) => error_json(&format!("could not capture the window: {e:#}")),
            };
            write_reply(&token, &reply);
            Ok(())
        }));
        core.CapturePreview(
            COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
            &stream,
            &handler,
        )?;
    }
    Ok(())
}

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
