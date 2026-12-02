//! Remembers where each app window was: its normal (restored) bounds and whether it was maximized.
//!
//! Uses Windows' own window placement, which keeps the restored bounds even while the window is
//! maximized or minimized, and moves a window back onto a monitor if the saved bounds are no longer
//! visible (a monitor was unplugged or the layout changed).

use std::path::Path;

use anyhow::{Context, Result, bail};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowPlacement, SW_SHOWMAXIMIZED, SW_SHOWMINIMIZED, SW_SHOWNORMAL, SetWindowPlacement,
    WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED,
};

/// Smallest and largest restored size accepted from the file, in pixels.
const MIN_SIDE: i32 = 200;
const MAX_SIDE: i32 = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Placement {
    /// Restored bounds in workspace coordinates (physical pixels).
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub maximized: bool,
}

impl Placement {
    fn is_sane(&self) -> bool {
        let (w, h) = (self.right - self.left, self.bottom - self.top);
        (MIN_SIDE..=MAX_SIDE).contains(&w) && (MIN_SIDE..=MAX_SIDE).contains(&h)
    }

    fn to_json(self) -> String {
        serde_json::json!({
            "left": self.left,
            "top": self.top,
            "right": self.right,
            "bottom": self.bottom,
            "maximized": self.maximized,
        })
        .to_string()
    }

    fn from_json(text: &str) -> Option<Self> {
        let v: serde_json::Value = serde_json::from_str(text).ok()?;
        let n = |k: &str| v.get(k)?.as_i64().and_then(|x| i32::try_from(x).ok());
        let p = Self {
            left: n("left")?,
            top: n("top")?,
            right: n("right")?,
            bottom: n("bottom")?,
            maximized: v.get("maximized")?.as_bool()?,
        };
        p.is_sane().then_some(p)
    }
}

fn current(hwnd: isize) -> Result<Placement> {
    let mut wp = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: reads the placement of a live top-level window into a correctly sized struct.
    unsafe { GetWindowPlacement(HWND(hwnd as *mut _), &mut wp)? };
    let r = wp.rcNormalPosition;
    let maximized = if wp.showCmd == SW_SHOWMINIMIZED.0 as u32 {
        // Minimized: remember what it goes back to.
        (wp.flags & WPF_RESTORETOMAXIMIZED).0 != 0
    } else {
        wp.showCmd == SW_SHOWMAXIMIZED.0 as u32
    };
    Ok(Placement {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
        maximized,
    })
}

/// Saves the window's placement to `path`.
pub(crate) fn save(hwnd: isize, path: &Path) -> Result<()> {
    let placement = current(hwnd)?;
    if !placement.is_sane() {
        bail!("unexpected window bounds {placement:?}");
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, placement.to_json())
        .and_then(|()| std::fs::rename(&tmp, path))
        .with_context(|| format!("failed to save {}", path.display()))
}

/// The placement saved at `path`, if there is a usable one.
pub(crate) fn load(path: &Path) -> Option<Placement> {
    Placement::from_json(&std::fs::read_to_string(path).ok()?)
}

/// Puts a hidden window where `placement` says and shows it there (maximized or normal).
pub(crate) fn apply(hwnd: isize, placement: Placement) -> Result<()> {
    let wp = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        showCmd: if placement.maximized {
            SW_SHOWMAXIMIZED.0 as u32
        } else {
            SW_SHOWNORMAL.0 as u32
        },
        ptMinPosition: POINT { x: -1, y: -1 },
        ptMaxPosition: POINT { x: -1, y: -1 },
        rcNormalPosition: RECT {
            left: placement.left,
            top: placement.top,
            right: placement.right,
            bottom: placement.bottom,
        },
        ..Default::default()
    };
    // SAFETY: sets the placement of a live top-level window from a fully initialized struct. Windows moves
    // bounds that would be off every monitor back onto one.
    unsafe { SetWindowPlacement(HWND(hwnd as *mut _), &wp)? };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_rejects_nonsense() {
        let p = Placement {
            left: -1900,
            top: 40,
            right: -700,
            bottom: 840,
            maximized: true,
        };
        assert_eq!(Placement::from_json(&p.to_json()), Some(p));
        for bad in [
            r#"{"left":0,"top":0,"right":50,"bottom":50,"maximized":false}"#,
            r#"{"left":0,"top":0,"right":90000,"bottom":800,"maximized":false}"#,
            r#"{"left":0,"top":0,"right":800,"bottom":600}"#,
            r#"{"left":0,"top":0,"right":1e3,"bottom":600,"maximized":false}"#,
            "not json",
        ] {
            assert_eq!(Placement::from_json(bad), None, "{bad}");
        }
    }
}
