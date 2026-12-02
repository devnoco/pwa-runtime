//! Keeps a minimized app awake while hibernating would interrupt it: playing sound, using the camera,
//! microphone or screen capture, or downloading a file. The app hibernates once it has been minimized
//! and quiet for the whole hibernate delay.
//!
//! Sound and downloads come from WebView2 events. WebView2 has no event for camera, microphone or
//! screen capture, so a script in the page tracks the tracks it hands out and reports when any is live.

use std::time::{Duration, Instant};

use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_DOWNLOAD_STATE, COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS, ICoreWebView2_4,
    ICoreWebView2_8,
};
use webview2_com::{
    DownloadStartingEventHandler, IsDocumentPlayingAudioChangedEventHandler,
    StateChangedEventHandler,
};
use windows::core::{BOOL, Interface};
use wry::{WebView, WebViewExtWindows};

const CAPTURE_PREFIX: &str = "capture:";

/// Runs in the top-level document before the page's own scripts. Wraps `getUserMedia` and
/// `getDisplayMedia` to keep the tracks they return, and reports whether any of them is still live.
/// `stop()` does not fire `ended`, so it is wrapped too; clones of a tracked track are tracked.
pub(crate) const SCRIPT: &str = r#"(() => {
  if (window.top !== window || !window.ipc) return;
  const devices = navigator.mediaDevices;
  if (!devices || typeof MediaStreamTrack === "undefined") return;
  const tracks = new Set();
  let last = false;
  const report = () => {
    for (const t of tracks) if (t.readyState === "ended") tracks.delete(t);
    const live = tracks.size > 0;
    if (live === last) return;
    last = live;
    window.ipc.postMessage("capture:" + (live ? "1" : "0"));
  };
  const keep = (t) => {
    tracks.add(t);
    t.addEventListener("ended", report);
  };
  const proto = MediaStreamTrack.prototype;
  const stop = proto.stop;
  proto.stop = function () {
    stop.call(this);
    report();
  };
  const clone = proto.clone;
  proto.clone = function () {
    const copy = clone.call(this);
    if (tracks.has(this)) keep(copy);
    report();
    return copy;
  };
  for (const name of ["getUserMedia", "getDisplayMedia"]) {
    const original = devices[name];
    if (typeof original !== "function") continue;
    devices[name] = async function (...args) {
      const stream = await original.apply(this, args);
      stream.getTracks().forEach(keep);
      report();
      return stream;
    };
  }
})();"#;

/// Something the page started or stopped doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Activity {
    /// Sound started (true) or stopped (false).
    Audio(bool),
    /// A camera, microphone or screen capture track became live (true) or none is left (false).
    Capture(bool),
    /// A download started or resumed (true), or finished, failed or was cancelled (false).
    Download(bool),
}

/// Parses a capture message from [`SCRIPT`]. `None` for any other message.
pub(crate) fn parse(body: &str) -> Option<Activity> {
    match body.strip_prefix(CAPTURE_PREFIX)? {
        "1" => Some(Activity::Capture(true)),
        "0" => Some(Activity::Capture(false)),
        _ => None,
    }
}

/// What one app's page is doing right now.
#[derive(Debug, Default)]
pub(crate) struct Busy {
    audio: bool,
    capture: bool,
    downloads: usize,
    /// When the page last stopped being busy.
    quiet_since: Option<Instant>,
}

impl Busy {
    /// Records an activity change. Returns true when the page went from quiet to busy or back.
    pub(crate) fn apply(&mut self, activity: Activity, now: Instant) -> bool {
        let was = self.reason();
        match activity {
            Activity::Audio(on) => self.audio = on,
            Activity::Capture(on) => self.capture = on,
            Activity::Download(true) => self.downloads += 1,
            Activity::Download(false) => self.downloads = self.downloads.saturating_sub(1),
        }
        let is = self.reason();
        if was.is_some() && is.is_none() {
            self.quiet_since = Some(now);
        }
        was.is_some() != is.is_some()
    }

    /// Why the app must stay awake, or `None` when it may hibernate.
    pub(crate) fn reason(&self) -> Option<&'static str> {
        if self.capture {
            Some("camera, microphone or screen capture")
        } else if self.downloads > 0 {
            Some("download")
        } else if self.audio {
            Some("sound")
        } else {
            None
        }
    }

    /// When an app minimized at `idle_since` should hibernate: `delay` after it was both minimized and quiet.
    /// `None` while it is busy.
    pub(crate) fn hibernate_at(&self, idle_since: Instant, delay: Duration) -> Option<Instant> {
        if self.reason().is_some() {
            return None;
        }
        let quiet = self.quiet_since.map_or(idle_since, |q| q.max(idle_since));
        Some(quiet + delay)
    }
}

/// Reports sound and download changes of `webview` through `notify`, on the UI thread.
pub(crate) fn watch(
    webview: &WebView,
    notify: impl Fn(Activity) + Clone + 'static,
) -> windows::core::Result<()> {
    let core = webview.webview();

    let on_audio = notify.clone();
    let audio_handler =
        IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |sender, _| {
            let Some(sender) = sender else { return Ok(()) };
            let mut playing = BOOL::default();
            // SAFETY: reads a flag from the live WebView that raised the event.
            unsafe {
                sender
                    .cast::<ICoreWebView2_8>()?
                    .IsDocumentPlayingAudio(&mut playing)?
            };
            on_audio(Activity::Audio(playing.as_bool()));
            Ok(())
        }));
    let mut token = 0;
    // SAFETY: registers a handler on a live WebView; the handler lives as long as the WebView.
    unsafe {
        core.cast::<ICoreWebView2_8>()?
            .add_IsDocumentPlayingAudioChanged(&audio_handler, &mut token)?
    };

    let download_handler = DownloadStartingEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        notify(Activity::Download(true));
        let on_change = notify.clone();
        let mut running = true;
        let state_handler = StateChangedEventHandler::create(Box::new(move |operation, _| {
            let Some(operation) = operation else {
                return Ok(());
            };
            let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
            // SAFETY: reads the state of the live download that raised the event.
            unsafe { operation.State(&mut state)? };
            // An interrupted download can be resumed, so count each change, not just the first end.
            let now_running = state == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
            if now_running != running {
                running = now_running;
                on_change(Activity::Download(running));
            }
            Ok(())
        }));
        let mut token = 0;
        // SAFETY: watches the download this event announced. The default download UI is left as is.
        unsafe {
            args.DownloadOperation()?
                .add_StateChanged(&state_handler, &mut token)?
        };
        Ok(())
    }));
    // SAFETY: as above; registering a handler does not change how downloads are handled.
    unsafe {
        core.cast::<ICoreWebView2_4>()?
            .add_DownloadStarting(&download_handler, &mut token)?
    };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_only_capture_messages() {
        assert_eq!(parse("capture:1"), Some(Activity::Capture(true)));
        assert_eq!(parse("capture:0"), Some(Activity::Capture(false)));
        for bad in [
            "capture:",
            "capture:2",
            "capture:10",
            "theme-color:#000000",
            "",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn quiet_app_hibernates_after_the_delay() {
        let busy = Busy::default();
        let idle = Instant::now();
        let delay = Duration::from_secs(30);
        assert_eq!(busy.hibernate_at(idle, delay), Some(idle + delay));
    }

    #[test]
    fn busy_app_stays_awake_until_quiet_for_the_whole_delay() {
        let mut busy = Busy::default();
        let idle = Instant::now();
        let delay = Duration::from_secs(30);
        assert!(busy.apply(Activity::Audio(true), idle));
        assert_eq!(busy.reason(), Some("sound"));
        assert_eq!(busy.hibernate_at(idle, delay), None);

        let stopped = idle + Duration::from_secs(600);
        assert!(busy.apply(Activity::Audio(false), stopped));
        assert_eq!(busy.hibernate_at(idle, delay), Some(stopped + delay));
        // Minimizing again later counts from then.
        let later = stopped + Duration::from_secs(60);
        assert_eq!(busy.hibernate_at(later, delay), Some(later + delay));
    }

    #[test]
    fn every_download_must_end() {
        let mut busy = Busy::default();
        let now = Instant::now();
        assert!(busy.apply(Activity::Download(true), now));
        assert!(!busy.apply(Activity::Download(true), now));
        assert!(!busy.apply(Activity::Download(false), now));
        assert_eq!(busy.reason(), Some("download"));
        assert!(busy.apply(Activity::Download(false), now));
        assert_eq!(busy.reason(), None);
        // A stray end (from a WebView that was replaced) never goes below zero.
        assert!(!busy.apply(Activity::Download(false), now));
        assert!(busy.apply(Activity::Download(true), now));
    }

    #[test]
    fn any_activity_keeps_the_app_awake() {
        let mut busy = Busy::default();
        let now = Instant::now();
        busy.apply(Activity::Audio(true), now);
        busy.apply(Activity::Capture(true), now);
        assert!(!busy.apply(Activity::Audio(false), now));
        assert_eq!(busy.reason(), Some("camera, microphone or screen capture"));
        assert!(busy.apply(Activity::Capture(false), now));
        assert_eq!(busy.reason(), None);
    }
}
