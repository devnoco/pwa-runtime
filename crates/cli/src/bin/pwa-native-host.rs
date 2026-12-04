//! Native messaging host. Started by the browser (Edge/Chrome); talks over stdin/stdout.
//! The first argument is the calling extension's origin (`chrome-extension://<id>/`). Exits at once if it is not allowed.
//! Log: %LOCALAPPDATA%\pwa-runtime\native-host\host.log (URLs are logged without query strings)
#![windows_subsystem = "windows"]

use std::fs::OpenOptions;
use std::io::{BufReader, BufWriter};

use anyhow::Result;
use pwa_runtime_core::AppOrigin;
use pwa_runtime_core::policy::redact_url;
use pwa_runtime_installer::native_host::{self, HostEnv};
use pwa_runtime_installer::{self as installer, AppRecord, InstallOptions, ManifestInfo, registry};

struct RealEnv;

impl HostEnv for RealEnv {
    fn confirm_install(&self, info: &ManifestInfo, app_id: &str, desktop: bool) -> bool {
        let name = &info.name;
        let origin = AppOrigin::new(&info.start_url).display();
        let places = if desktop {
            pwa_runtime_core::locale::pick("시작 메뉴와 바탕 화면", "the Start menu and desktop")
        } else {
            pwa_runtime_core::locale::pick("시작 메뉴", "the Start menu")
        };
        let website = if info.manifest_url.is_none() {
            pwa_runtime_core::locale::pick(
                "\n이 사이트에는 웹 앱 정보(manifest)가 없어서 페이지 제목과 아이콘으로 설치해요.",
                "\nThis site has no web app manifest, so it is installed with the page's title and icon.",
            )
        } else {
            ""
        };
        let text = pwa_runtime_core::say!(
            ko: "브라우저 확장 프로그램이 다음 웹 앱의 설치를 요청했어요.\n\n이름: {name}\n출처: {origin}\n앱 ID: {app_id}\n\n이 앱은 위 사이트의 코드를 실행하고 해당 사이트와 통신해요.{website}\n{places}에 추가하고 설치할까요?",
            en: "The browser extension asked to install this web app.\n\nName: {name}\nOrigin: {origin}\nApp ID: {app_id}\n\nThe app runs code from this site and talks to it.{website}\nInstall it and add it to {places}?",
        );
        let caption =
            pwa_runtime_core::locale::pick("pwa-runtime: 앱 설치", "pwa-runtime: Install app");
        message_box_yes_no(&text, caption)
    }

    fn open_manager(&self) -> Result<()> {
        let exe = registry::bin_dir()?.join(installer::LAUNCHER_EXE);
        let child = detached(&exe).arg("--manager").spawn()?;
        hand_over_foreground(child.id());
        Ok(())
    }

    fn fetch_manifest(&self, url: &str) -> Result<ManifestInfo> {
        installer::fetch_manifest(url)
    }

    fn install(&self, info: &ManifestInfo, opts: &InstallOptions) -> Result<AppRecord> {
        installer::install(info, opts)
    }

    fn launch(&self, app_id: &str) -> Result<()> {
        let exe = registry::bin_dir()?.join(installer::LAUNCHER_EXE);
        let child = detached(&exe).arg(app_id).spawn()?;
        hand_over_foreground(child.id());
        Ok(())
    }
}

/// A command for the launcher that gets none of this host's standard streams. The launcher may become
/// the hub and run for hours; it must not keep the browser's messaging pipes open.
fn detached(exe: &std::path::Path) -> std::process::Command {
    use std::process::Stdio;
    let mut command = std::process::Command::new(exe);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// Makes this host's own standard handles non-inheritable. Windows hands every inheritable handle to a
/// child, so null stdio for the launcher isn't enough to keep the browser's pipes out of it.
fn keep_std_handles_to_this_process() {
    use windows::Win32::Foundation::{HANDLE_FLAG_INHERIT, HANDLE_FLAGS, SetHandleInformation};
    use windows::Win32::System::Console::{
        GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    };
    for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // SAFETY: only changes the inherit flag of this process's own standard handles.
        unsafe {
            if let Ok(handle) = GetStdHandle(which)
                && !handle.is_invalid()
            {
                let _ = SetHandleInformation(handle, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0));
            }
        }
    }
}

fn main() {
    init_log();
    keep_std_handles_to_this_process();
    let caller = std::env::args().nth(1);
    let allowed = native_host::load_allowed_ids().unwrap_or_default();
    if !native_host::caller_allowed(caller.as_deref(), &allowed) {
        log::warn!("rejected caller {:?}", caller);
        std::process::exit(1);
    }
    log::info!("host started for {:?}", caller);

    let mut input = BufReader::new(std::io::stdin().lock());
    let mut output = BufWriter::new(std::io::stdout().lock());
    loop {
        match native_host::read_message(&mut input) {
            Ok(Some(msg)) => {
                let kind = msg
                    .get("type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("?")
                    .to_string();
                let url = msg.get("url").and_then(|v| v.as_str()).map(redact_url);
                let reply = native_host::handle(&msg, &RealEnv);
                log::info!(
                    "{kind} {:?} -> {}",
                    url,
                    reply
                        .get("result")
                        .or(reply.get("error"))
                        .unwrap_or(&reply["ok"])
                );
                if let Err(e) = native_host::write_message(&mut output, &reply) {
                    log::error!("write failed: {e:#}");
                    break;
                }
            }
            Ok(None) => break,
            Err(e) => {
                log::error!("read failed: {e:#}");
                break;
            }
        }
    }
}

fn init_log() {
    let Ok(dir) = native_host::host_dir() else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("host.log");
    if std::fs::metadata(&path)
        .map(|m| m.len() > 512 * 1024)
        .unwrap_or(false)
    {
        let _ = std::fs::rename(&path, dir.join("host.log.old"));
    }
    if let Ok(file) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
            .target(env_logger::Target::Pipe(Box::new(file)))
            .try_init();
    }
}

/// The user just clicked in the browser, so this process may bring a window to the front. Pass that right on to the
/// launcher so it can pass it to the hub; otherwise the app window opens behind the browser.
fn hand_over_foreground(pid: u32) {
    // SAFETY: a plain call taking one process ID. On failure the window just opens behind.
    if unsafe { AllowSetForegroundWindow(pid) } == 0 {
        log::debug!("AllowSetForegroundWindow({pid}) was refused");
    }
}

fn message_box_yes_no(text: &str, caption: &str) -> bool {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    let wide = |s: &str| {
        OsStr::new(s)
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<u16>>()
    };
    let (text, caption) = (wide(text), wide(caption));
    const MB_YESNO: u32 = 0x4;
    const MB_ICONQUESTION: u32 = 0x20;
    const MB_DEFBUTTON2: u32 = 0x100; // default button is "No"
    const MB_SETFOREGROUND: u32 = 0x10000;
    const MB_TOPMOST: u32 = 0x40000;
    const IDYES: i32 = 6;
    // SAFETY: synchronous message box with NUL-terminated UTF-16 buffers.
    let r = unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            caption.as_ptr(),
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2 | MB_SETFOREGROUND | MB_TOPMOST,
        )
    };
    r == IDYES
}

#[link(name = "user32")]
unsafe extern "system" {
    fn MessageBoxW(
        hwnd: *mut core::ffi::c_void,
        text: *const u16,
        caption: *const u16,
        utype: u32,
    ) -> i32;
    fn AllowSetForegroundWindow(pid: u32) -> i32;
}
