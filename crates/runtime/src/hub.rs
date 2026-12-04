//! Hub process and IPC.
//!
//! One hub process per user session owns every app window and shares the WebView2 engine (browser, GPU and network processes).
//! - Ownership: the `Local\pwa-runtime.hub` mutex
//! - Requests: a message-only window (class `PwaRuntimeHubIpc`) receives app IDs via `WM_COPYDATA`
//! - A launcher started later sends "open app" to the hub and exits right away
//!
//! The only input is one app ID string, checked against `[a-z0-9._-]` (max 64 chars). The hub opens installed apps only.

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, TerminateProcess};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, FindWindowExW,
    GetWindowThreadProcessId, HWND_MESSAGE, RegisterClassW, SMTO_ABORTIFHUNG, SendMessageTimeoutW,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_COPYDATA, WNDCLASSW,
};
use windows::core::{HSTRING, PCWSTR, w};

const MUTEX_NAME: &str = r"Local\pwa-runtime.hub";
const IPC_CLASS: PCWSTR = w!("PwaRuntimeHubIpc");
/// WM_COPYDATA tag ("PWAO").
const MAGIC_OPEN: usize = 0x5057_414F;
/// "PWAS": hibernate minimized apps now.
const MAGIC_SLEEP_IDLE: usize = 0x5057_4153;
/// "PWAM": open the manager.
const MAGIC_OPEN_MANAGER: usize = 0x5057_414D;
/// "PWAC": close every open app (the manager stays).
const MAGIC_CLOSE_APPS: usize = 0x5057_4143;
/// "PWAR": read an app's page for an AI assistant. Payload: `<app id>\n<token>`.
const MAGIC_READ_PAGE: usize = 0x5057_4152;
/// The largest request payload: an app ID (64 bytes at most), a newline and a token.
const MAX_PAYLOAD: usize = 128;

/// A request received by the hub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HubRequest {
    Open(String),
    SleepIdle,
    OpenManager,
    CloseApps,
    /// Read an app's page (its text, console or a screenshot) into the token's reply file (see
    /// `crate::page_read`).
    ReadPage {
        app_id: String,
        token: String,
        kind: crate::page_read::ReadKind,
    },
}

/// App ID format check; also satisfies WebView2 profile name rules. Names starting with `_` are reserved for runtime profiles such as the manager.
pub fn is_valid_app_id(id: &str) -> bool {
    // Must start with a letter or digit: an ID is passed to the launcher as a bare argument, so it may
    // never look like an option such as `--manager`.
    id.chars()
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | '_'))
        && !id.ends_with('.')
        && !id.contains("..")
}

/// Kills the process if shutdown cleanup does not finish within `timeout`.
/// A hub stuck while exiting would keep holding the mutex, and every later launch request would be lost.
pub(crate) fn exit_watchdog(timeout: Duration) {
    std::thread::spawn(move || {
        std::thread::sleep(timeout);
        log::warn!("exit stalled for {timeout:?}; terminating");
        // SAFETY: terminates this process through its pseudo handle.
        unsafe {
            let _ = TerminateProcess(GetCurrentProcess(), 0);
        }
    });
}

/// Hub ownership. Held until the process exits.
pub struct HubGuard(HANDLE);
unsafe impl Send for HubGuard {}
impl Drop for HubGuard {
    fn drop(&mut self) {
        // SAFETY: closes the valid handle obtained in acquire, exactly once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Takes hub ownership. None if another hub already has it.
pub fn acquire() -> Result<Option<HubGuard>> {
    // SAFETY: creates a named mutex with default security attributes.
    unsafe {
        let h = CreateMutexW(None, false, &HSTRING::from(MUTEX_NAME))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(h);
            return Ok(None);
        }
        Ok(Some(HubGuard(h)))
    }
}

/// Whether a hub is running (checked before deleting data).
pub fn is_running() -> bool {
    use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
    // SAFETY: only opens by name to check, then closes right away.
    unsafe {
        match OpenMutexW(
            SYNCHRONIZATION_SYNCHRONIZE,
            false,
            &HSTRING::from(MUTEX_NAME),
        ) {
            Ok(h) => {
                let _ = CloseHandle(h);
                true
            }
            Err(_) => false,
        }
    }
}

/// Sends "open app" to the running hub. False if there is no hub window.
pub fn send_open(app_id: &str) -> Result<bool> {
    if !is_valid_app_id(app_id) {
        bail!("invalid app id: {app_id}");
    }
    send(MAGIC_OPEN, app_id.as_bytes(), true)
}

/// Sends "hibernate minimized apps" to the running hub. False if there is no hub.
pub fn send_sleep_idle() -> Result<bool> {
    send(MAGIC_SLEEP_IDLE, &[], false)
}

/// Sends "close every open app" to the running hub. False if there is no hub.
pub fn send_close_apps() -> Result<bool> {
    send(MAGIC_CLOSE_APPS, &[], false)
}

/// Asks the running hub to read an app's page into the token's reply file. False if there is no hub
/// or it doesn't know the request (an older version).
pub fn send_read_page(app_id: &str, token: &str, kind: crate::page_read::ReadKind) -> Result<bool> {
    if !is_valid_app_id(app_id) || !crate::page_read::is_valid_token(token) {
        bail!("invalid app id or token");
    }
    send(
        MAGIC_READ_PAGE,
        format!("{app_id}\n{token}\n{}", kind.as_str()).as_bytes(),
        false,
    )
}

/// Sends "open the manager" to the running hub. False if there is no hub.
pub fn send_open_manager() -> Result<bool> {
    send(MAGIC_OPEN_MANAGER, &[], true)
}

fn send_request(request: &HubRequest) -> Result<bool> {
    match request {
        HubRequest::Open(id) => send_open(id),
        HubRequest::SleepIdle => send_sleep_idle(),
        HubRequest::OpenManager => send_open_manager(),
        HubRequest::CloseApps => send_close_apps(),
        HubRequest::ReadPage {
            app_id,
            token,
            kind,
        } => send_read_page(app_id, token, *kind),
    }
}

fn send(magic: usize, payload: &[u8], hand_over_foreground: bool) -> Result<bool> {
    // SAFETY: finds the message-only window by class and sends a buffer that lives for the call via WM_COPYDATA.
    unsafe {
        let Ok(hwnd) = FindWindowExW(Some(HWND_MESSAGE), None, IPC_CLASS, PCWSTR::null()) else {
            return Ok(false);
        };
        if hand_over_foreground {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            // Hand this process's foreground right (the user just launched it) over to the hub.
            let _ = AllowSetForegroundWindow(pid);
        }
        let cds = COPYDATASTRUCT {
            dwData: magic,
            cbData: payload.len() as u32,
            lpData: payload.as_ptr() as *mut _,
        };
        let mut result = 0usize;
        let r = SendMessageTimeoutW(
            hwnd,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM(&cds as *const _ as isize),
            SMTO_ABORTIFHUNG,
            5000,
            Some(&mut result),
        );
        Ok(r.0 != 0 && result == 1)
    }
}

type RequestCallback = Box<dyn Fn(HubRequest) + Send>;
static ON_REQUEST: OnceLock<Mutex<RequestCallback>> = OnceLock::new();

fn parse_request(magic: usize, bytes: &[u8]) -> Option<HubRequest> {
    match magic {
        MAGIC_OPEN if bytes.len() <= 64 => std::str::from_utf8(bytes)
            .ok()
            .filter(|id| is_valid_app_id(id))
            .map(|id| HubRequest::Open(id.to_string())),
        MAGIC_SLEEP_IDLE if bytes.is_empty() => Some(HubRequest::SleepIdle),
        MAGIC_OPEN_MANAGER if bytes.is_empty() => Some(HubRequest::OpenManager),
        MAGIC_CLOSE_APPS if bytes.is_empty() => Some(HubRequest::CloseApps),
        MAGIC_READ_PAGE => {
            let mut parts = std::str::from_utf8(bytes).ok()?.split('\n');
            let (app_id, token) = (parts.next()?, parts.next()?);
            // Without a kind (0.5.1's server) it is the page text.
            let kind = match parts.next() {
                None => crate::page_read::ReadKind::Page,
                Some(kind) => crate::page_read::ReadKind::parse(kind)?,
            };
            (parts.next().is_none()
                && is_valid_app_id(app_id)
                && crate::page_read::is_valid_token(token))
            .then(|| HubRequest::ReadPage {
                app_id: app_id.to_string(),
                token: token.to_string(),
                kind,
            })
        }
        _ => None,
    }
}

unsafe extern "system" fn ipc_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_COPYDATA && lparam.0 != 0 {
        // SAFETY: for WM_COPYDATA, lParam is a COPYDATASTRUCT the system keeps valid during this call.
        let cds = unsafe { &*(lparam.0 as *const COPYDATASTRUCT) };
        let bytes: &[u8] =
            if cds.lpData.is_null() || cds.cbData == 0 || cds.cbData as usize > MAX_PAYLOAD {
                &[]
            } else {
                // SAFETY: only reads the cbData bytes the structure above points to.
                unsafe { std::slice::from_raw_parts(cds.lpData as *const u8, cds.cbData as usize) }
            };
        if cds.cbData as usize == bytes.len()
            && let Some(request) = parse_request(cds.dwData, bytes)
            && let Some(cb) = ON_REQUEST.get()
            && let Ok(cb) = cb.lock()
        {
            cb(request);
            return LRESULT(1);
        }
        return LRESULT(0);
    }
    // SAFETY: unhandled messages go to the default window procedure.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Creates the IPC window on the current (event loop) thread. Call once per process.
pub fn listen(on_request: impl Fn(HubRequest) + Send + 'static) -> Result<()> {
    if ON_REQUEST.set(Mutex::new(Box::new(on_request))).is_err() {
        bail!("hub ipc already initialized");
    }
    // SAFETY: registers a class with this module's static window procedure and creates an invisible window whose parent is HWND_MESSAGE.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let wc = WNDCLASSW {
            lpfnWndProc: Some(ipc_wndproc),
            hInstance: instance.into(),
            lpszClassName: IPC_CLASS,
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            bail!("RegisterClassW failed: {:?}", GetLastError());
        }
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            IPC_CLASS,
            w!("pwa-runtime hub"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance.into()),
            None,
        )?;
    }
    Ok(())
}

/// What the launcher should do.
pub enum LaunchRole {
    /// The request went to an existing hub; this process can exit.
    Forwarded,
    /// This process becomes the hub.
    Hub(HubGuard),
}

/// Forwards the request to the hub, or makes this process the hub if there is none.
/// Retries briefly in case a hub is just starting or shutting down.
pub fn connect_or_become_hub(request: &HubRequest, timeout: Duration) -> Result<LaunchRole> {
    let deadline = Instant::now() + timeout;
    loop {
        if send_request(request)? {
            return Ok(LaunchRole::Forwarded);
        }
        if let Some(guard) = acquire()? {
            return Ok(LaunchRole::Hub(guard));
        }
        if Instant::now() >= deadline {
            bail!("another hub is running but not responding");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Sets a window's AppUserModelID (taskbar grouping and pinning per app).
pub fn set_window_app_id(hwnd: isize, app_user_model_id: &str) -> Result<()> {
    use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::UI::Shell::PropertiesSystem::{
        IPropertyStore, SHGetPropertyStoreForWindow,
    };
    // SAFETY: writes one string property to the property store of a top-level window this process created.
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(HWND(hwnd as *mut _))?;
        store.SetValue(&PKEY_AppUserModel_ID, &PROPVARIANT::from(app_user_model_id))?;
        store.Commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_id_rules() {
        assert!(is_valid_app_id("memo.devnoco.com"));
        assert!(is_valid_app_id("my-app_1"));
        for bad in [
            "",
            "_manager",
            "--manager",
            "-x",
            ".a",
            "a.",
            "a..b",
            "A",
            "a/b",
            r"a\b",
            "a b",
            &"x".repeat(65),
        ] {
            assert!(!is_valid_app_id(bad), "{bad:?}");
        }
    }

    #[test]
    fn parses_only_known_requests() {
        assert_eq!(
            parse_request(MAGIC_OPEN, b"memo.devnoco.com"),
            Some(HubRequest::Open("memo.devnoco.com".into()))
        );
        assert_eq!(parse_request(MAGIC_OPEN, b"../x"), None);
        assert_eq!(
            parse_request(MAGIC_SLEEP_IDLE, b""),
            Some(HubRequest::SleepIdle)
        );
        assert_eq!(parse_request(MAGIC_SLEEP_IDLE, b"x"), None);
        assert_eq!(
            parse_request(MAGIC_OPEN_MANAGER, b""),
            Some(HubRequest::OpenManager)
        );
        assert_eq!(
            parse_request(MAGIC_CLOSE_APPS, b""),
            Some(HubRequest::CloseApps)
        );
        let token = "0123456789abcdef0123456789abcdef";
        assert_eq!(
            parse_request(
                MAGIC_READ_PAGE,
                format!("app.notion.com\n{token}").as_bytes()
            ),
            Some(HubRequest::ReadPage {
                app_id: "app.notion.com".into(),
                token: token.into(),
                kind: crate::page_read::ReadKind::Page,
            })
        );
        assert_eq!(
            parse_request(
                MAGIC_READ_PAGE,
                format!("app.notion.com\n{token}\nscreenshot").as_bytes()
            ),
            Some(HubRequest::ReadPage {
                app_id: "app.notion.com".into(),
                token: token.into(),
                kind: crate::page_read::ReadKind::Screenshot,
            })
        );
        assert_eq!(
            parse_request(
                MAGIC_READ_PAGE,
                format!("app.notion.com\n{token}\nformat").as_bytes()
            ),
            None
        );
        assert_eq!(
            parse_request(MAGIC_READ_PAGE, b"app.notion.com\n../x"),
            None
        );
        assert_eq!(parse_request(MAGIC_READ_PAGE, b"no-token"), None);
        assert_eq!(parse_request(0x1234, b""), None);
    }

    #[test]
    fn invalid_ids_are_refused_before_anything_is_sent() {
        // Only invalid IDs here: a valid one would reach a hub the developer may have running.
        for bad in ["../x", "--manager", ""] {
            assert!(send_open(bad).is_err(), "{bad:?}");
        }
    }
}
