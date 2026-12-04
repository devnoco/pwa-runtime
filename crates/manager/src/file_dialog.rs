//! The Windows file picker, for choosing an app icon.

use std::path::PathBuf;

use anyhow::Result;
use pwa_runtime_core::locale::pick;

/// Asks the user for an image file. `None` when they cancel.
/// Runs a modal dialog on the calling (UI) thread, owned by the window in front, which is the manager.
pub fn pick_image() -> Result<Option<PathBuf>> {
    use windows::Win32::Foundation::ERROR_CANCELLED;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoTaskMemFree,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    use windows::core::{HRESULT, HSTRING, PCWSTR};

    let title = HSTRING::from(pick(
        "아이콘으로 쓸 이미지 고르기",
        "Choose an image for the icon",
    ));
    let kind = HSTRING::from(pick("이미지", "Images"));
    let pattern = HSTRING::from("*.png;*.jpg;*.jpeg;*.ico;*.bmp;*.webp");
    let filters = [COMDLG_FILTERSPEC {
        pszName: PCWSTR(kind.as_ptr()),
        pszSpec: PCWSTR(pattern.as_ptr()),
    }];
    // SAFETY: COM is initialized for this thread (an existing apartment is fine). The filter strings live
    // until the dialog returns, and the path string the shell allocates is freed after it is copied.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetTitle(&title)?;
        dialog.SetFileTypes(&filters)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM)?;
        let owner = GetForegroundWindow();
        if let Err(e) = dialog.Show(Some(owner)) {
            if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
                return Ok(None);
            }
            return Err(e.into());
        }
        let raw = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = raw.to_string();
        CoTaskMemFree(Some(raw.0.cast()));
        Ok(Some(PathBuf::from(path?)))
    }
}

/// Asks the user for a folder to keep app data in. `None` when they cancel.
pub fn pick_folder() -> Result<Option<PathBuf>> {
    use windows::Win32::Foundation::ERROR_CANCELLED;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoTaskMemFree,
    };
    use windows::Win32::UI::Shell::{
        FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog,
        SIGDN_FILESYSPATH,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    use windows::core::{HRESULT, HSTRING};

    let title = HSTRING::from(pick(
        "앱 데이터를 둘 폴더 고르기",
        "Choose a folder for app data",
    ));
    // SAFETY: as in `pick_image`; no filter strings here.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetTitle(&title)?;
        dialog.SetOptions(
            dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_PATHMUSTEXIST | FOS_FORCEFILESYSTEM,
        )?;
        let owner = GetForegroundWindow();
        if let Err(e) = dialog.Show(Some(owner)) {
            if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
                return Ok(None);
            }
            return Err(e.into());
        }
        let raw = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = raw.to_string();
        CoTaskMemFree(Some(raw.0.cast()));
        Ok(Some(PathBuf::from(path?)))
    }
}
