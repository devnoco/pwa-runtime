//! Minimal HKCU registry wrapper. The project only does per-user installs, so only HKCU is used.

use anyhow::{Result, bail};
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_DWORD, REG_EXPAND_SZ, REG_SZ, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ,
    RRF_RT_REG_SZ, RegDeleteKeyValueW, RegDeleteTreeW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::{HSTRING, PCWSTR};

fn name_ptr(name: Option<&str>) -> (Option<HSTRING>, PCWSTR) {
    match name {
        Some(n) => {
            let h = HSTRING::from(n);
            let p = PCWSTR(h.as_ptr());
            (Some(h), p)
        }
        None => (None, PCWSTR::null()),
    }
}

/// Writes a string value. `name` None means the default value; `expand` writes REG_EXPAND_SZ.
pub fn set_string(subkey: &str, name: Option<&str>, value: &str, expand: bool) -> Result<()> {
    let data: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
    let (_keep, name) = name_ptr(name);
    let kind = if expand { REG_EXPAND_SZ } else { REG_SZ };
    // SAFETY: passes a NUL-terminated UTF-16 buffer and its byte length. The name HSTRING lives for the whole call.
    let r = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(subkey),
            name,
            kind.0,
            Some(data.as_ptr().cast()),
            (data.len() * 2) as u32,
        )
    };
    if r.is_err() {
        bail!("failed to write HKCU\\{subkey}: {r:?}");
    }
    Ok(())
}

pub fn set_dword(subkey: &str, name: &str, value: u32) -> Result<()> {
    let (_keep, name) = name_ptr(Some(name));
    // SAFETY: passes the address and size of a 4-byte value.
    let r = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(subkey),
            name,
            REG_DWORD.0,
            Some((&value as *const u32).cast()),
            4,
        )
    };
    if r.is_err() {
        bail!("failed to write HKCU\\{subkey}\\{name:?}: {r:?}");
    }
    Ok(())
}

/// Reads a string value (REG_EXPAND_SZ is returned unexpanded). None if missing.
pub fn get_string(subkey: &str, name: Option<&str>) -> Result<Option<String>> {
    let (_keep, name) = name_ptr(name);
    let sub = HSTRING::from(subkey);
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
    let mut size = 0u32;
    // SAFETY: the first call gets the required byte count; the second call uses a buffer of that size.
    unsafe {
        let r = RegGetValueW(
            HKEY_CURRENT_USER,
            &sub,
            name,
            flags,
            None,
            None,
            Some(&mut size),
        );
        if r == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        if r.is_err() {
            bail!("failed to read HKCU\\{subkey}: {r:?}");
        }
        let mut buf = vec![0u16; (size as usize).div_ceil(2) + 1];
        let mut size = (buf.len() * 2) as u32;
        let r = RegGetValueW(
            HKEY_CURRENT_USER,
            &sub,
            name,
            flags,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        );
        if r.is_err() {
            bail!("failed to read HKCU\\{subkey}: {r:?}");
        }
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Ok(Some(String::from_utf16_lossy(&buf[..n])))
    }
}

pub fn delete_value(subkey: &str, name: &str) -> Result<()> {
    let (_keep, name) = name_ptr(Some(name));
    // SAFETY: deletes only the named value; missing is ignored.
    let r = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(subkey), name) };
    if r.is_err() && r != ERROR_FILE_NOT_FOUND {
        bail!("failed to delete HKCU\\{subkey}: {r:?}");
    }
    Ok(())
}

/// Deletes a subkey and everything under it. Callers must pass only fixed paths created by this project.
pub fn delete_tree(subkey: &str) -> Result<()> {
    // SAFETY: deletes only a fixed HKCU subkey; missing is ignored.
    let r = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(subkey)) };
    if r.is_err() && r != ERROR_FILE_NOT_FOUND {
        bail!("failed to delete HKCU\\{subkey}: {r:?}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A throwaway HKCU key that is deleted when the test ends, even if an assertion fails first.
    struct TestKey(String);

    impl Drop for TestKey {
        fn drop(&mut self) {
            let _ = delete_tree(&self.0);
        }
    }

    #[test]
    fn roundtrip_under_test_key() {
        let guard = TestKey(format!(r"Software\pwa-runtime-test-{}", std::process::id()));
        let key = guard.0.as_str();
        set_string(key, Some("s"), "가나다 abc", false).unwrap();
        set_string(key, Some("e"), r"%LOCALAPPDATA%\x", true).unwrap();
        set_dword(key, "d", 1).unwrap();
        assert_eq!(
            get_string(key, Some("s")).unwrap().as_deref(),
            Some("가나다 abc")
        );
        assert_eq!(
            get_string(key, Some("e")).unwrap().as_deref(),
            Some(r"%LOCALAPPDATA%\x"),
            "must not expand"
        );
        assert_eq!(get_string(key, Some("missing")).unwrap(), None);
        delete_value(key, "s").unwrap();
        assert_eq!(get_string(key, Some("s")).unwrap(), None);
        delete_tree(key).unwrap();
        assert_eq!(get_string(key, Some("e")).unwrap(), None);
    }
}
