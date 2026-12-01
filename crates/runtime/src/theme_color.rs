//! Colors the window title bar to follow the page's `<meta name="theme-color">` (Windows 11).
//! A script injected into the page normalizes the color to `#rrggbb`; only that format is accepted here.

use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_COLOR, DWMWA_COLOR_DEFAULT, DWMWA_TEXT_COLOR, DwmSetWindowAttribute,
};

const PREFIX: &str = "theme-color:";

/// Runs in the top-level document only. Picks the theme-color whose media matches and sends it only when it changes.
pub(crate) const SCRIPT: &str = r##"(() => {
  if (window.top !== window || !window.ipc) return;
  const canvas = document.createElement("canvas").getContext("2d");
  let last = "";
  const normalize = (value) => {
    canvas.fillStyle = "#000";
    canvas.fillStyle = value;
    const hex = canvas.fillStyle;
    return /^#[0-9a-f]{6}$/i.test(hex) ? hex.toLowerCase() : "none";
  };
  const send = () => {
    const metas = [...document.querySelectorAll('meta[name="theme-color" i]')];
    const meta = metas.find((m) => !m.media || matchMedia(m.media).matches);
    const color = meta?.content?.trim() ? normalize(meta.content.trim()) : "none";
    if (color === last) return;
    last = color;
    window.ipc.postMessage("theme-color:" + color);
  };
  const watch = () => {
    send();
    new MutationObserver(send).observe(document.head, {
      subtree: true,
      childList: true,
      attributes: true,
      attributeFilter: ["content", "media", "name"],
    });
    matchMedia("(prefers-color-scheme: dark)").addEventListener("change", send);
  };
  if (document.head) watch();
  else document.addEventListener("DOMContentLoaded", watch, { once: true });
})();"##;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ThemeColor {
    /// The page has no theme-color; go back to the Windows default.
    Default,
    Rgb(u8, u8, u8),
}

/// Parses a message from the script. `None` for any other message.
pub(crate) fn parse(body: &str) -> Option<ThemeColor> {
    let value = body.strip_prefix(PREFIX)?;
    if value == "none" {
        return Some(ThemeColor::Default);
    }
    let hex = value.strip_prefix('#').filter(|h| h.len() == 6)?;
    let channel = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    Some(ThemeColor::Rgb(channel(0)?, channel(2)?, channel(4)?))
}

fn colorref(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF(u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16))
}

/// Black text on light backgrounds, white text on dark ones.
fn text_on(r: u8, g: u8, b: u8) -> COLORREF {
    let luminance = 0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b);
    if luminance > 150.0 {
        colorref(0, 0, 0)
    } else {
        colorref(255, 255, 255)
    }
}

/// Paints the title bar. Does nothing where unsupported, such as Windows 10.
pub(crate) fn apply(hwnd: isize, color: ThemeColor) {
    let (caption, text) = match color {
        ThemeColor::Default => (COLORREF(DWMWA_COLOR_DEFAULT), COLORREF(DWMWA_COLOR_DEFAULT)),
        ThemeColor::Rgb(r, g, b) => (colorref(r, g, b), text_on(r, g, b)),
    };
    let hwnd = HWND(hwnd as *mut _);
    for (attribute, value) in [(DWMWA_CAPTION_COLOR, caption), (DWMWA_TEXT_COLOR, text)] {
        // SAFETY: passes a live top-level window handle and a 4-byte COLORREF.
        let result = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                attribute,
                (&value as *const COLORREF).cast(),
                size_of::<COLORREF>() as u32,
            )
        };
        if let Err(e) = result {
            log::debug!("DwmSetWindowAttribute({attribute:?}) failed: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_only_strict_messages() {
        assert_eq!(
            parse("theme-color:#0a0a0a"),
            Some(ThemeColor::Rgb(10, 10, 10))
        );
        assert_eq!(
            parse("theme-color:#FFFFFF"),
            Some(ThemeColor::Rgb(255, 255, 255))
        );
        assert_eq!(parse("theme-color:none"), Some(ThemeColor::Default));
        for bad in [
            "theme-color:red",
            "theme-color:#fff",
            "theme-color:#12345g",
            "theme-color:#1234567",
            "theme-color:",
            "{\"cmd\":\"overview\"}",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn text_contrasts_with_caption() {
        assert_eq!(text_on(255, 255, 255), colorref(0, 0, 0));
        assert_eq!(text_on(10, 10, 10), colorref(255, 255, 255));
        assert_eq!(text_on(49, 130, 246), colorref(255, 255, 255));
    }

    #[test]
    fn colorref_is_bgr() {
        assert_eq!(colorref(0x11, 0x22, 0x33), COLORREF(0x0033_2211));
    }
}
