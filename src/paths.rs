//! Known Windows folders.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    FOLDERID_LocalAppData, FOLDERID_Profile, FOLDERID_RoamingAppData, KNOWN_FOLDER_FLAG,
    SHGetKnownFolderPath,
};
use windows::core::GUID;

fn known_folder(id: &GUID) -> Option<PathBuf> {
    // SAFETY: SHGetKnownFolderPath allocates a NUL-terminated string that we
    // copy and then free with CoTaskMemFree exactly once.
    unsafe {
        let path = SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let text = OsString::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.0 as *const _));
        Some(PathBuf::from(text))
    }
}

/// `C:\Users\<name>`
pub fn home_dir() -> Option<PathBuf> {
    known_folder(&FOLDERID_Profile)
}

/// `C:\Users\<name>\AppData\Roaming`
pub fn roaming_app_data() -> Option<PathBuf> {
    known_folder(&FOLDERID_RoamingAppData)
}

/// `C:\Users\<name>\AppData\Local`
pub fn local_app_data() -> Option<PathBuf> {
    known_folder(&FOLDERID_LocalAppData)
}