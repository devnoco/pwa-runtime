//! Runtime self-update. Checks the latest GitHub release and, when the user chooses to, verifies its signature and replaces the executables.
//! A running exe cannot be overwritten but can be renamed, so it is moved aside to `.old` and the new file is put in place.
//! A hub that is already running keeps the old code; the new version is used once all apps are closed and reopened.

use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use ed25519_dalek::{Signature, VerifyingKey};
use log::{info, warn};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::binaries::{self, EXES};
use crate::manifest::http_get_bytes;
use crate::{registry, setup};

const REPO: &str = "devnoco/pwa-runtime";
const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_API_BYTES: u64 = 1024 * 1024;
const MAX_ZIP_BYTES: u64 = 64 * 1024 * 1024;
const MAX_EXE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_SIG_BYTES: u64 = 1024;

/// Release signing public key. The secret key lives outside the repository; releases are signed with `tools/release-sign`.
const RELEASE_PUBLIC_KEY: [u8; 32] = include!("release_public_key.in");

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub version: String,
    zip_url: Url,
    sig_url: Url,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct State {
    checked_at: u64,
    latest: Option<Release>,
}

fn state_path() -> Result<PathBuf> {
    Ok(registry::root_dir()?.join("runtime-update.json"))
}

fn load_state() -> State {
    state_path()
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_state(state: &State) -> Result<()> {
    let path = state_path()?;
    std::fs::write(&path, serde_json::to_vec_pretty(state)?)?;
    Ok(())
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let mut parts = text.trim_start_matches('v').split('.');
    let version = (
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    );
    parts.next().is_none().then_some(version)
}

fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

fn asset_name(version: &str) -> String {
    format!("pwa-runtime-{version}-win-x64.zip")
}

/// The newest version seen by the last check, if newer than this one. Does not use the network.
pub fn known_update() -> Option<Release> {
    load_state()
        .latest
        .filter(|r| is_newer(&r.version, current_version()))
}

/// Asks GitHub at most once a day. After a failure it also waits a day before asking again.
pub fn spawn_check_if_due() {
    std::thread::spawn(|| {
        let state = load_state();
        if now().saturating_sub(state.checked_at) < CHECK_INTERVAL.as_secs() {
            return;
        }
        if let Err(e) = check() {
            warn!("runtime update check failed: {e:#}");
            let _ = save_state(&State {
                checked_at: now(),
                ..state
            });
        }
    });
}

/// Checks the latest release now. Returns it if it is newer than this version.
pub fn check() -> Result<Option<Release>> {
    let body = http_get_bytes(&release_api()?, MAX_API_BYTES)?;
    let latest = parse_latest(&serde_json::from_slice(&body)?)?;
    save_state(&State {
        checked_at: now(),
        latest: latest.clone(),
    })?;
    info!(
        "runtime update check: {:?}",
        latest.as_ref().map(|r| &r.version)
    );
    Ok(latest.filter(|r| is_newer(&r.version, current_version())))
}

/// Only debug builds may point at a local test server; release builds use GitHub only. The signature is checked either way.
fn release_api() -> Result<Url> {
    if cfg!(debug_assertions)
        && let Some(url) = std::env::var_os("PWA_RUNTIME_RELEASE_API")
    {
        return Ok(Url::parse(&url.to_string_lossy())?);
    }
    Ok(Url::parse(&format!(
        "https://api.github.com/repos/{REPO}/releases/latest"
    ))?)
}

fn allowed_download(url: &Url) -> bool {
    url.scheme() == "https" || (cfg!(debug_assertions) && url.host_str() == Some("127.0.0.1"))
}

fn parse_latest(json: &serde_json::Value) -> Result<Option<Release>> {
    let Some(version) = json["tag_name"]
        .as_str()
        .map(|t| t.trim_start_matches('v').to_string())
        .filter(|v| parse_version(v).is_some())
    else {
        return Ok(None);
    };
    let zip_name = asset_name(&version);
    let sig_name = format!("{zip_name}.sig");
    let url_of = |name: &str| -> Option<Url> {
        json["assets"]
            .as_array()?
            .iter()
            .find(|a| a["name"].as_str() == Some(name))?["browser_download_url"]
            .as_str()
            .and_then(|u| Url::parse(u).ok())
            .filter(allowed_download)
    };
    Ok(match (url_of(&zip_name), url_of(&sig_name)) {
        (Some(zip_url), Some(sig_url)) => Some(Release {
            version,
            zip_url,
            sig_url,
        }),
        _ => None,
    })
}

fn verify(zip: &[u8], sig_text: &[u8]) -> Result<()> {
    verify_with(&RELEASE_PUBLIC_KEY, zip, sig_text)
}

fn verify_with(public_key: &[u8; 32], zip: &[u8], sig_text: &[u8]) -> Result<()> {
    use base64::Engine;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(String::from_utf8_lossy(sig_text).trim())
        .context("signature is not base64")?;
    let signature = Signature::from_slice(&raw).context("bad signature length")?;
    VerifyingKey::from_bytes(public_key)?
        .verify_strict(zip, &signature)
        .context("release signature does not match")?;
    Ok(())
}

fn extract(zip: &[u8], dir: &Path) -> Result<()> {
    let mut archive = zip::ZipArchive::new(Cursor::new(zip))?;
    for name in EXES {
        let mut entry = archive
            .by_name(name)
            .with_context(|| format!("{name} is missing from the release"))?;
        let mut bytes = Vec::new();
        (&mut entry)
            .take(MAX_EXE_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_EXE_BYTES {
            bail!("{name} is too large");
        }
        std::fs::write(dir.join(name), bytes)?;
    }
    Ok(())
}

/// Run at startup: restores the runtime if an update was interrupted, then deletes the backups the last
/// update left behind. Files still in use are deleted next time.
pub fn remove_old_binaries() {
    if let (Ok(root), Ok(bin)) = (registry::root_dir(), registry::bin_dir()) {
        binaries::cleanup(&root, &bin);
    }
}

/// Puts a verified release into `bin` as one unit.
fn apply(zip: &[u8], root: &Path, bin: &Path) -> Result<()> {
    binaries::replace(root, bin, |staging| extract(zip, staging))
}

/// Downloads, verifies the signature and swaps the executables. Returns the installed version.
pub fn install(release: &Release) -> Result<String> {
    if !is_newer(&release.version, current_version()) {
        bail!(
            "{} is not newer than {}",
            release.version,
            current_version()
        );
    }
    let zip = http_get_bytes(&release.zip_url, MAX_ZIP_BYTES)?;
    let sig = http_get_bytes(&release.sig_url, MAX_SIG_BYTES)?;
    verify(&zip, &sig)?;
    apply(&zip, &registry::root_dir()?, &registry::bin_dir()?)?;

    setup::set_display_version(&release.version)?;
    let mut state = load_state();
    state.latest = None;
    let _ = save_state(&state);
    info!("runtime updated to {}", release.version);
    Ok(release.version.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(is_newer("0.2.0", "0.1.9"));
        assert!(is_newer("v1.0.0", "0.9.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.2.0-beta", "0.1.0"));
        assert!(!is_newer("garbage", "0.1.0"));
    }

    #[test]
    fn finds_release_assets() {
        let json = serde_json::json!({
            "tag_name": "v0.3.0",
            "assets": [
                { "name": "pwa-runtime-0.3.0-win-x64.zip", "browser_download_url": "https://example.com/a.zip" },
                { "name": "pwa-runtime-0.3.0-win-x64.zip.sig", "browser_download_url": "https://example.com/a.zip.sig" },
            ]
        });
        let release = parse_latest(&json).unwrap().unwrap();
        assert_eq!(release.version, "0.3.0");

        let unsigned = serde_json::json!({
            "tag_name": "v0.3.0",
            "assets": [{ "name": "pwa-runtime-0.3.0-win-x64.zip", "browser_download_url": "https://example.com/a.zip" }]
        });
        assert!(parse_latest(&unsigned).unwrap().is_none());

        let plain_http = serde_json::json!({
            "tag_name": "v0.3.0",
            "assets": [
                { "name": "pwa-runtime-0.3.0-win-x64.zip", "browser_download_url": "http://example.com/a.zip" },
                { "name": "pwa-runtime-0.3.0-win-x64.zip.sig", "browser_download_url": "https://example.com/a.zip.sig" },
            ]
        });
        assert!(parse_latest(&plain_http).unwrap().is_none());
    }

    #[test]
    fn rejects_bad_signatures() {
        assert!(verify(b"zip", b"not base64!").is_err());
        assert!(verify(b"zip", b"AAAA").is_err());
        let zeros = {
            use base64::Engine;
            base64::engine::general_purpose::STANDARD.encode([0u8; 64])
        };
        assert!(verify(b"zip", zeros.as_bytes()).is_err());
    }

    #[test]
    fn accepts_only_the_signed_bytes() {
        use base64::Engine;
        use ed25519_dalek::{Signer, SigningKey};
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let public = key.verifying_key().to_bytes();
        let sig = base64::engine::general_purpose::STANDARD.encode(key.sign(b"release").to_bytes());
        assert!(verify_with(&public, b"release", sig.as_bytes()).is_ok());
        assert!(verify_with(&public, b"tampered", sig.as_bytes()).is_err());
        assert!(
            verify(b"release", sig.as_bytes()).is_err(),
            "a different key must not verify"
        );
    }

    fn release_zip(content: &str) -> Vec<u8> {
        use std::io::Write;
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for name in EXES {
            writer.start_file(name, options).unwrap();
            writer.write_all(content.as_bytes()).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn applies_a_release_zip_as_one_unit() {
        let dir = std::env::temp_dir().join(format!("pwa-rt-apply-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (root, bin) = (dir.join("root"), dir.join("bin"));
        std::fs::create_dir_all(&bin).unwrap();
        for name in EXES {
            std::fs::write(bin.join(name), "v1").unwrap();
        }
        let read = |name: &str| std::fs::read_to_string(bin.join(name)).unwrap();

        let mut partial = zip::ZipWriter::new(Cursor::new(Vec::new()));
        partial
            .start_file(EXES[0], zip::write::SimpleFileOptions::default())
            .unwrap();
        let partial = partial.finish().unwrap().into_inner();
        assert!(
            apply(&partial, &root, &bin).is_err(),
            "a release missing files must be refused"
        );
        assert!(EXES.iter().all(|n| read(n) == "v1"));

        apply(&release_zip("v2"), &root, &bin).unwrap();
        assert!(EXES.iter().all(|n| read(n) == "v2"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
