//! Start menu and desktop shortcuts (.lnk).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};

/// `%APPDATA%\Microsoft\Windows\Start Menu\Programs`
pub fn start_menu_dir() -> Result<PathBuf> {
    let appdata = std::env::var_os("APPDATA").context("APPDATA is not set")?;
    Ok(PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs"))
}

/// The user's desktop. OneDrive redirection is not considered (None if missing).
pub fn desktop_dir() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE")?;
    let candidates = [
        PathBuf::from(&home).join("Desktop"),
        PathBuf::from(&home).join(r"OneDrive\Desktop"),
    ];
    candidates.into_iter().find(|p| p.is_dir())
}

/// Turns an app name into a valid shortcut file name, or uses `fallback` if nothing usable is left.
pub fn sanitize_file_name(name: &str, fallback: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
        })
        .collect();
    let cleaned = cleaned.trim().trim_end_matches(['.', ' ']).to_string();
    let cleaned: String = cleaned.chars().take(80).collect();
    let stem = cleaned.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit());
    if cleaned.is_empty() || reserved {
        fallback.to_string()
    } else {
        cleaned
    }
}

pub struct ShortcutSpec<'a> {
    pub target: &'a Path,
    pub args: &'a str,
    pub icon: &'a Path,
    pub description: &'a str,
    /// AppUserModelID for taskbar grouping and pinning. Must match the ID of the running process.
    pub app_user_model_id: &'a str,
}

/// Creates a shortcut (IShellLinkW + IPropertyStore). Fails instead of overwriting if a file already exists at the path.
pub fn create(lnk: &Path, spec: &ShortcutSpec) -> Result<()> {
    use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        IPersistFile,
    };
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::core::{HSTRING, Interface};

    if lnk.exists() {
        return Err(anyhow!("shortcut already exists: {}", lnk.display()));
    }
    if let Some(parent) = lnk.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // SAFETY: initializes COM on this thread (S_FALSE or a mode mismatch when already initialized is ignored),
    // creates an in-process ShellLink object and passes only string arguments. Every HSTRING lives for the whole call.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(spec.target.as_os_str()))?;
        link.SetArguments(&HSTRING::from(spec.args))?;
        link.SetIconLocation(&HSTRING::from(spec.icon.as_os_str()), 0)?;
        link.SetDescription(&HSTRING::from(spec.description))?;
        if let Some(dir) = spec.target.parent() {
            link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
        }
        let store: IPropertyStore = link.cast()?;
        store.SetValue(
            &PKEY_AppUserModel_ID,
            &PROPVARIANT::from(spec.app_user_model_id),
        )?;
        store.Commit()?;
        let file: IPersistFile = link.cast()?;
        file.Save(&HSTRING::from(lnk.as_os_str()), true)
            .map_err(|e| anyhow!("failed to write {}: {e}", lnk.display()))?;
    }
    Ok(())
}

/// Tells Explorer the icons changed. If the icon file path stays the same, Explorer keeps showing the old image otherwise.
pub fn notify_icons_changed() {
    use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
    // SAFETY: notifies a global refresh with no item pointers.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

/// Reads a shortcut's AppUserModelID (for verification).
pub fn read_app_user_model_id(lnk: &Path) -> Result<String> {
    use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        IPersistFile, STGM_READ,
    };
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::core::{HSTRING, Interface};
    // SAFETY: same as above; opened read-only.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let file: IPersistFile = link.cast()?;
        file.Load(&HSTRING::from(lnk.as_os_str()), STGM_READ)?;
        let store: IPropertyStore = link.cast()?;
        let value = store.GetValue(&PKEY_AppUserModel_ID)?;
        Ok(value.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_shortcut_with_app_user_model_id() {
        let dir = std::env::temp_dir().join(format!("pwa-rt-lnk-{}", std::process::id()));
        let lnk = dir.join("Test App.lnk");
        let target = std::env::current_exe().unwrap();
        let spec = ShortcutSpec {
            target: &target,
            args: "test.app",
            icon: &target,
            description: "Test App (https://example.test)",
            app_user_model_id: "PwaRuntime.test.app",
        };
        create(&lnk, &spec).unwrap();
        assert_eq!(read_app_user_model_id(&lnk).unwrap(), "PwaRuntime.test.app");
        assert!(
            create(&lnk, &spec).is_err(),
            "must not overwrite existing shortcut"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn sanitizes_names() {
        assert_eq!(sanitize_file_name("Memo", "id"), "Memo");
        assert_eq!(sanitize_file_name("a/b\\c:d*?\"<>|", "id"), "abcd");
        assert_eq!(sanitize_file_name("  ..  ", "id"), "id");
        assert_eq!(sanitize_file_name("CON", "id"), "id");
        assert_eq!(sanitize_file_name("com1.txt", "id"), "id");
        assert_eq!(sanitize_file_name("Company", "id"), "Company");
        assert_eq!(sanitize_file_name("메모 앱", "id"), "메모 앱");
        assert_eq!(sanitize_file_name("x\u{0007}y", "id"), "xy");
        assert_eq!(
            sanitize_file_name(&"가".repeat(200), "id").chars().count(),
            80
        );
    }
}
