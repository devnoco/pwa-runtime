//! Which engine processes work for which app, so the manager can show the memory each app uses.
//!
//! All apps share one WebView2 engine: one browser, GPU and network process for everyone, and renderer
//! processes that each serve one app's pages. The processes themselves don't say which app they serve.
//! WebView2 does: every renderer reports the frames it hosts, and every frame leads up to the main frame
//! of an app's WebView.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use webview2_com::GetProcessExtendedInfosCompletedHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2_2, ICoreWebView2_20, ICoreWebView2Environment13, ICoreWebView2FrameInfo,
    ICoreWebView2FrameInfo2, ICoreWebView2FrameInfoCollection,
};
use windows::core::{BOOL, Interface};
use wry::{WebView, WebViewExtWindows};

/// The engine's processes by who they work for, as of the last survey.
#[derive(Debug, Clone, Default)]
pub struct ProcessOwners {
    /// Renderer processes of each app, by app ID.
    pub apps: HashMap<String, Vec<u32>>,
    /// The other engine processes (browser, GPU, network and so on) and renderers of no app, such as
    /// the manager's.
    pub shared: Vec<u32>,
}

/// The latest survey, shared between the hub and its panels.
pub type Survey = Arc<Mutex<Option<ProcessOwners>>>;

/// The ID of a WebView's main frame, which every frame in it leads up to.
pub(crate) fn main_frame_id(webview: &WebView) -> Option<u32> {
    let mut id = 0;
    // SAFETY: reads a number from a live WebView.
    unsafe {
        webview
            .webview()
            .cast::<ICoreWebView2_20>()
            .ok()?
            .FrameId(&mut id)
            .ok()?;
    }
    Some(id)
}

/// Asks the engine `webview` belongs to which processes serve which main frame, and reports the result,
/// by app, through `done` on the UI thread.
pub(crate) fn survey(
    webview: &WebView,
    main_frames: HashMap<u32, String>,
    done: impl FnOnce(ProcessOwners) + 'static,
) -> windows::core::Result<()> {
    // SAFETY: queries interfaces of a live WebView and its environment.
    let environment = unsafe {
        webview
            .webview()
            .cast::<ICoreWebView2_2>()?
            .Environment()?
            .cast::<ICoreWebView2Environment13>()?
    };
    let handler =
        GetProcessExtendedInfosCompletedHandler::create(Box::new(move |result, infos| {
            result?;
            let mut owners = ProcessOwners::default();
            if let Some(infos) = infos {
                let mut count = 0;
                // SAFETY: walks the collection WebView2 handed to this callback, within its bounds.
                unsafe { infos.Count(&mut count)? };
                for i in 0..count {
                    // SAFETY: as above.
                    let (pid, frames) = unsafe {
                        let info = infos.GetValueAtIndex(i)?;
                        let mut pid = 0;
                        info.ProcessInfo()?.ProcessId(&mut pid)?;
                        (pid as u32, info.AssociatedFrameInfos()?)
                    };
                    match app_of(&frames, &main_frames) {
                        Some(app) => owners.apps.entry(app).or_default().push(pid),
                        None => owners.shared.push(pid),
                    }
                }
            }
            done(owners);
            Ok(())
        }));
    // SAFETY: the handler lives until WebView2 calls it once.
    unsafe { environment.GetProcessExtendedInfos(&handler) }
}

/// The app whose main frame one of `frames` belongs to.
fn app_of(
    frames: &ICoreWebView2FrameInfoCollection,
    main_frames: &HashMap<u32, String>,
) -> Option<String> {
    // SAFETY: iterates a collection WebView2 handed over, stopping when it says there is no more.
    unsafe {
        let iterator = frames.GetIterator().ok()?;
        let mut has = BOOL::default();
        iterator.HasCurrent(&mut has).ok()?;
        while has.as_bool() {
            if let Ok(frame) = iterator.GetCurrent()
                && let Some(app) = top_frame_id(frame).and_then(|id| main_frames.get(&id))
            {
                return Some(app.clone());
            }
            iterator.MoveNext(&mut has).ok()?;
        }
    }
    None
}

/// Follows a frame up through its parents to the main frame and returns that frame's ID.
fn top_frame_id(frame: ICoreWebView2FrameInfo) -> Option<u32> {
    let mut frame = frame.cast::<ICoreWebView2FrameInfo2>().ok()?;
    // Pages don't nest frames this deep; the limit only guards against a cycle.
    for _ in 0..64 {
        // SAFETY: reads properties of frame infos WebView2 handed over; a main frame has no parent.
        match unsafe { frame.ParentFrameInfo() } {
            Ok(parent) => frame = parent.cast::<ICoreWebView2FrameInfo2>().ok()?,
            Err(_) => {
                let mut id = 0;
                unsafe { frame.FrameId(&mut id).ok()? };
                return Some(id);
            }
        }
    }
    None
}

/// A process's private working set in bytes: the Memory column of Task Manager. `None` if it has exited.
pub fn private_working_set(pid: u32) -> Option<u64> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
    };
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: opens the process for querying only, reads one fixed-size struct and closes the handle.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut counters = PROCESS_MEMORY_COUNTERS_EX2 {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32,
            ..Default::default()
        };
        let read = K32GetProcessMemoryInfo(
            process,
            (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(),
            counters.cb,
        );
        let _ = CloseHandle(process);
        read.as_bool()
            .then_some(counters.PrivateWorkingSetSize as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_this_process() {
        let bytes = private_working_set(std::process::id()).unwrap();
        assert!(bytes > 0);
        assert_eq!(private_working_set(u32::MAX - 3), None);
    }
}
