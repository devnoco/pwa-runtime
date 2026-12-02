//! Native messaging host between the browser extension and the local installer.
//!
//! Security rules (see SECURITY.md for reporting)
//! - Only allowed extension IDs are accepted: the browser enforces `allowed_origins` from the host manifest,
//!   and the host checks the caller origin passed as its first argument again.
//! - Only five structured messages (ping/status/install/launch/manager). No shell commands, local paths or icon paths.
//! - install takes a URL only. The host downloads and validates the manifest itself and installs only after
//!   **the user approves in a Windows confirmation dialog**.
//! - Messages are limited to 1 MiB. Replies never contain cookies, tokens or local paths.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use crate::{InstallOptions, ManifestInfo, registry, winreg};

/// Host name registered with the browsers.
pub const HOST_NAME: &str = "com.pwa_runtime.host";
pub const HOST_EXE: &str = "pwa-native-host.exe";
const MAX_MESSAGE: u32 = 1024 * 1024;

/// Reads one message: a 4-byte little-endian length followed by UTF-8 JSON. Returns None at end of input.
pub fn read_message(r: &mut impl Read) -> Result<Option<Value>> {
    let mut len = [0u8; 4];
    match r.read_exact(&mut len) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e.into()),
    }
    let len = u32::from_le_bytes(len);
    if len > MAX_MESSAGE {
        bail!("message too large: {len} bytes");
    }
    let mut buf = vec![0u8; len as usize];
    r.read_exact(&mut buf)?;
    Ok(Some(serde_json::from_slice(&buf)?))
}

pub fn write_message(w: &mut impl Write, v: &Value) -> Result<()> {
    let bytes = serde_json::to_vec(v)?;
    w.write_all(&(bytes.len() as u32).to_le_bytes())?;
    w.write_all(&bytes)?;
    w.flush()?;
    Ok(())
}

/// Extension ID format: 32 characters a-p.
pub fn is_valid_extension_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

/// Whether the caller origin the browser passes as the first argument (`chrome-extension://<id>/`) is allowed.
pub fn caller_allowed(caller: Option<&str>, allowed_ids: &[String]) -> bool {
    let Some(caller) = caller else { return false };
    let Some(rest) = caller.strip_prefix("chrome-extension://") else {
        return false;
    };
    let id = rest.trim_end_matches('/');
    allowed_ids.iter().any(|a| a == id)
}

/// Side effects (user confirmation etc.), separated so tests can replace them.
pub trait HostEnv {
    /// Asks the user to confirm the install; true means go ahead. `desktop` tells the user a desktop shortcut will be added too.
    fn confirm_install(&self, info: &ManifestInfo, app_id: &str, desktop: bool) -> bool;
    fn fetch_manifest(&self, url: &str) -> Result<ManifestInfo>;
    fn install(&self, info: &ManifestInfo, opts: &InstallOptions) -> Result<crate::AppRecord>;
    fn launch(&self, app_id: &str) -> Result<()>;
    fn open_manager(&self) -> Result<()>;
}

fn err(code: &str, message: impl std::fmt::Display) -> Value {
    json!({ "ok": false, "error": code, "message": message.to_string() })
}

pub fn handle(msg: &Value, env: &dyn HostEnv) -> Value {
    let Some(kind) = msg.get("type").and_then(Value::as_str) else {
        return err("bad_request", "missing type");
    };
    let url = msg.get("url").and_then(Value::as_str);
    match kind {
        "ping" => json!({ "ok": true, "version": env!("CARGO_PKG_VERSION") }),
        "status" => {
            let Some(url) = url else {
                return err("bad_request", "missing url");
            };
            let Ok(page) = pwa_runtime_core::validate_start_url(url) else {
                return json!({ "ok": true, "installable": false, "reason": "unsupported_url" });
            };
            let id = pwa_runtime_core::AppOrigin::new(&page).app_id();
            let installed = registry::exists(&id).unwrap_or(false);
            // `websites`: this runtime installs pages without a manifest too (0.2.0 and later).
            // Older runtimes leave it out, and the extension then offers only web apps.
            json!({ "ok": true, "installable": true, "installed": installed, "appId": id, "websites": true })
        }
        "install" => {
            let Some(url) = url else {
                return err("bad_request", "missing url");
            };
            let desktop = match msg.get("desktop") {
                None => false,
                Some(Value::Bool(on)) => *on,
                Some(_) => return err("bad_request", "desktop must be a boolean"),
            };
            let info = match env.fetch_manifest(url) {
                Ok(i) => i,
                Err(e) => return err("manifest_error", format!("{e:#}")),
            };
            let app_id = match crate::resolve_app_id(&info, None) {
                Ok(id) => id,
                Err(e) => return err("bad_app_id", e),
            };
            if registry::exists(&app_id).unwrap_or(false) {
                return json!({ "ok": true, "result": "already_installed", "appId": app_id, "name": info.name });
            }
            if !env.confirm_install(&info, &app_id, desktop) {
                return json!({ "ok": true, "result": "cancelled" });
            }
            let opts = InstallOptions {
                app_id: Some(app_id),
                desktop_shortcut: desktop,
                hibernate_after_secs: 30,
                replace: false,
            };
            match env.install(&info, &opts) {
                Ok(rec) => {
                    json!({ "ok": true, "result": "installed", "appId": rec.id, "name": rec.name })
                }
                Err(e) => err("install_failed", format!("{e:#}")),
            }
        }
        "launch" => {
            let Some(id) = msg.get("appId").and_then(Value::as_str) else {
                return err("bad_request", "missing appId");
            };
            if registry::validate_id(id).is_err() || !registry::exists(id).unwrap_or(false) {
                return err("not_installed", id);
            }
            match env.launch(id) {
                Ok(()) => json!({ "ok": true, "result": "launched" }),
                Err(e) => err("launch_failed", format!("{e:#}")),
            }
        }
        "manager" => match env.open_manager() {
            Ok(()) => json!({ "ok": true, "result": "opened" }),
            Err(e) => err("manager_failed", format!("{e:#}")),
        },
        other => err("unknown_type", other),
    }
}

// ---- Browser registration (HKCU) ----

/// Browsers to register with: (display name, HKCU subkey)
pub const BROWSERS: [(&str, &str); 2] = [
    ("Edge", r"Software\Microsoft\Edge\NativeMessagingHosts"),
    ("Chrome", r"Software\Google\Chrome\NativeMessagingHosts"),
];

pub fn host_dir() -> Result<PathBuf> {
    Ok(registry::root_dir()?.join("native-host"))
}

pub fn host_manifest_path() -> Result<PathBuf> {
    Ok(host_dir()?.join(format!("{HOST_NAME}.json")))
}

/// Allowed extension IDs, checked by the host at startup.
pub fn allowed_ids_path() -> Result<PathBuf> {
    Ok(host_dir()?.join("allowed-extensions.json"))
}

pub fn load_allowed_ids() -> Result<Vec<String>> {
    let text =
        std::fs::read_to_string(allowed_ids_path()?).context("native host is not registered")?;
    let ids: Vec<String> = serde_json::from_str(&text)?;
    Ok(ids
        .into_iter()
        .filter(|id| is_valid_extension_id(id))
        .collect())
}

/// Writes the host manifest and registers it with Edge and Chrome for one extension ID.
pub fn register(host_exe: &Path, extension_id: &str) -> Result<PathBuf> {
    register_many(host_exe, &[extension_id.to_string()])
}

/// Registers the host for several extension IDs (for example a development build and the store build).
pub fn register_many(host_exe: &Path, extension_ids: &[String]) -> Result<PathBuf> {
    if extension_ids.is_empty() {
        bail!("no extension id");
    }
    for id in extension_ids {
        if !is_valid_extension_id(id) {
            bail!("invalid extension id '{id}' (expected 32 chars a-p)");
        }
    }
    let manifest_path = host_manifest_path()?;
    std::fs::create_dir_all(manifest_path.parent().unwrap())?;
    let origins: Vec<String> = extension_ids
        .iter()
        .map(|id| format!("chrome-extension://{id}/"))
        .collect();
    let manifest = json!({
        "name": HOST_NAME,
        "description": "pwa-runtime installer bridge",
        "path": host_exe,
        "type": "stdio",
        "allowed_origins": origins,
    });
    std::fs::write(&manifest_path, serde_json::to_vec_pretty(&manifest)?)?;
    std::fs::write(allowed_ids_path()?, serde_json::to_vec(extension_ids)?)?;
    for (_, base) in BROWSERS {
        winreg::set_string(
            &format!(r"{base}\{HOST_NAME}"),
            None,
            &manifest_path.display().to_string(),
            false,
        )?;
    }
    Ok(manifest_path)
}

/// Adds any of `wanted` that the existing registration does not allow yet. Does nothing if the host is not
/// registered. Self-update replaces the executables without running setup again, so this is how extension IDs
/// added in a newer version (such as a new store ID) reach runtimes that were installed earlier.
/// The host path recorded at registration is kept. Returns true if the registration changed.
pub fn add_missing_ids(wanted: &[String]) -> Result<bool> {
    let Ok(current) = load_allowed_ids() else {
        return Ok(false);
    };
    let Some(merged) = with_missing(&current, wanted) else {
        return Ok(false);
    };
    let recorded = std::fs::read_to_string(host_manifest_path()?)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|manifest| manifest["path"].as_str().map(PathBuf::from));
    let host_exe = match recorded {
        Some(path) => path,
        None => registry::bin_dir()?.join(HOST_EXE),
    };
    register_many(&host_exe, &merged)?;
    log::info!("native host now allows {} extension id(s)", merged.len());
    Ok(true)
}

/// `current` plus the valid IDs of `wanted` it lacks, or `None` if nothing is missing.
fn with_missing(current: &[String], wanted: &[String]) -> Option<Vec<String>> {
    let missing: Vec<&String> = wanted
        .iter()
        .filter(|id| is_valid_extension_id(id) && !current.contains(id))
        .collect();
    if missing.is_empty() {
        return None;
    }
    Some(current.iter().chain(missing).cloned().collect())
}

pub fn unregister() -> Result<()> {
    for (_, base) in BROWSERS {
        winreg::delete_tree(&format!(r"{base}\{HOST_NAME}"))?;
    }
    let dir = host_dir()?;
    if dir.exists() {
        std::fs::remove_dir_all(dir)?;
    }
    Ok(())
}

/// Reads the registration for one browser (used by doctor).
pub fn registered_manifest(base: &str) -> Option<String> {
    winreg::get_string(&format!(r"{base}\{HOST_NAME}"), None)
        .ok()
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct FakeEnv {
        confirm: bool,
        asked_desktop: std::cell::Cell<Option<bool>>,
        installed_desktop: std::cell::Cell<Option<bool>>,
    }
    impl HostEnv for FakeEnv {
        fn confirm_install(&self, _: &ManifestInfo, _: &str, desktop: bool) -> bool {
            self.asked_desktop.set(Some(desktop));
            self.confirm
        }
        fn fetch_manifest(&self, url: &str) -> Result<ManifestInfo> {
            let page = pwa_runtime_core::validate_start_url(url)?;
            let mf = page.join("/manifest.json")?;
            crate::manifest::parse_manifest(page, mf, &json!({"name": "Fake"}))
        }
        fn install(&self, _: &ManifestInfo, opts: &InstallOptions) -> Result<crate::AppRecord> {
            self.installed_desktop.set(Some(opts.desktop_shortcut));
            bail!("fake install")
        }
        fn launch(&self, _: &str) -> Result<()> {
            Ok(())
        }
        fn open_manager(&self) -> Result<()> {
            Ok(())
        }
    }

    #[test]
    fn missing_ids_are_added_once_and_order_is_kept() {
        let dev = "fhdffkpnnpckbeekkbdlpmailindddgm".to_string();
        let edge = "oonmdmokehjlfmgcgiaillllhknpmhee".to_string();
        let wanted = vec![dev.clone(), edge.clone()];
        assert_eq!(
            with_missing(std::slice::from_ref(&dev), &wanted),
            Some(vec![dev.clone(), edge.clone()])
        );
        assert_eq!(
            with_missing(&wanted, &wanted),
            None,
            "nothing missing, nothing rewritten"
        );
        let invalid = vec!["not-an-id".to_string()];
        assert_eq!(with_missing(std::slice::from_ref(&dev), &invalid), None);
    }

    #[test]
    fn framing_roundtrip_and_limits() {
        let mut buf = Vec::new();
        write_message(&mut buf, &json!({"type": "ping"})).unwrap();
        let mut r = &buf[..];
        assert_eq!(read_message(&mut r).unwrap().unwrap()["type"], "ping");
        assert!(read_message(&mut r).unwrap().is_none(), "EOF -> None");
        let huge = (MAX_MESSAGE + 1).to_le_bytes();
        assert!(read_message(&mut &huge[..]).is_err());
    }

    #[test]
    fn caller_origin_check() {
        let ids = vec!["abcdefghijklmnopabcdefghijklmnop".to_string()];
        assert!(caller_allowed(
            Some("chrome-extension://abcdefghijklmnopabcdefghijklmnop/"),
            &ids
        ));
        assert!(!caller_allowed(
            Some("chrome-extension://pppppppppppppppppppppppppppppppp/"),
            &ids
        ));
        assert!(!caller_allowed(Some("https://evil.example/"), &ids));
        assert!(!caller_allowed(None, &ids));
        assert!(is_valid_extension_id("abcdefghijklmnopabcdefghijklmnop"));
        assert!(!is_valid_extension_id("abcdefghijklmnopabcdefghijklmnoz"));
    }

    #[test]
    fn dispatch() {
        let env = FakeEnv::default();
        assert_eq!(handle(&json!({"type": "ping"}), &env)["ok"], true);
        assert_eq!(handle(&json!({}), &env)["error"], "bad_request");
        assert_eq!(
            handle(&json!({"type": "rm -rf"}), &env)["error"],
            "unknown_type"
        );
        assert_eq!(
            handle(&json!({"type": "status", "url": "file:///C:/"}), &env)["installable"],
            false
        );
        let status = handle(
            &json!({"type": "status", "url": "https://websites.invalid/"}),
            &env,
        );
        assert_eq!(status["installable"], true);
        assert_eq!(
            status["websites"], true,
            "the extension offers pages without a manifest only to runtimes that install them"
        );
        assert_eq!(
            handle(
                &json!({"type": "install", "url": "javascript:alert(1)"}),
                &env
            )["error"],
            "manifest_error"
        );
        // A declined install must not run (FakeEnv.install would turn the result into install_failed).
        let r = handle(
            &json!({"type": "install", "url": "https://not-installed.example/"}),
            &env,
        );
        assert_eq!(r["result"], "cancelled");
        assert_eq!(
            env.installed_desktop.get(),
            None,
            "declined installs must not run"
        );
        assert_eq!(
            handle(&json!({"type": "launch", "appId": "../x"}), &env)["error"],
            "not_installed"
        );
    }

    #[test]
    fn desktop_shortcut_flag() {
        let url = "https://not-installed.example/";
        let env = FakeEnv::default();
        let r = handle(
            &json!({"type": "install", "url": url, "desktop": "yes"}),
            &env,
        );
        assert_eq!(r["error"], "bad_request");
        assert_eq!(env.asked_desktop.get(), None);

        let env = FakeEnv {
            confirm: true,
            ..Default::default()
        };
        handle(
            &json!({"type": "install", "url": url, "desktop": true}),
            &env,
        );
        assert_eq!(
            env.asked_desktop.get(),
            Some(true),
            "the dialog must mention it"
        );
        assert_eq!(env.installed_desktop.get(), Some(true));

        let env = FakeEnv {
            confirm: true,
            ..Default::default()
        };
        handle(&json!({"type": "install", "url": url}), &env);
        assert_eq!(env.installed_desktop.get(), Some(false), "off unless asked");
    }
}
