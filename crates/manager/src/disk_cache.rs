//! Caches folder sizes. The manager runs on the hub's UI thread, so slow disk scans run on a separate thread.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use log::warn;
use pwa_runtime_installer::status::{self, DiskUsage};

const TTL: Duration = Duration::from_secs(30);

#[derive(Default)]
struct State {
    value: Option<(Instant, DiskUsage)>,
    refreshing: bool,
}

#[derive(Default, Clone)]
pub struct DiskCache {
    state: Arc<Mutex<State>>,
}

impl DiskCache {
    /// The last measured sizes, or `None` while the first measurement is still running. Never scans the
    /// disk on the calling thread: a missing or stale value is (re)measured in the background.
    pub fn get(&self) -> Option<DiskUsage> {
        let mut state = self.state.lock().expect("disk cache lock");
        let stale = state
            .value
            .as_ref()
            .is_none_or(|(at, _)| at.elapsed() >= TTL);
        if stale && !state.refreshing {
            state.refreshing = true;
            self.refresh_in_background();
        }
        state.value.as_ref().map(|(_, usage)| usage.clone())
    }

    /// For when sizes may have changed (an app was added, opened or closed): keep using the current value and re-measure in the background.
    pub fn refresh_soon(&self) {
        let mut state = self.state.lock().expect("disk cache lock");
        if state.refreshing || state.value.is_none() {
            return;
        }
        state.refreshing = true;
        drop(state);
        self.refresh_in_background();
    }

    /// For when the value surely changed (for example right after deleting data): drop it and re-measure
    /// in the background. Until that finishes, `get` reports that sizes are being measured.
    pub fn invalidate(&self) {
        let mut state = self.state.lock().expect("disk cache lock");
        state.value = None;
        if !state.refreshing {
            state.refreshing = true;
            self.refresh_in_background();
        }
    }

    fn refresh_in_background(&self) {
        let state = Arc::clone(&self.state);
        std::thread::spawn(move || {
            let result = status::disk_usage();
            let mut state = state.lock().expect("disk cache lock");
            state.refreshing = false;
            match result {
                Ok(usage) => state.value = Some((Instant::now(), usage)),
                Err(e) => warn!("disk usage refresh failed: {e:#}"),
            }
        });
    }
}
