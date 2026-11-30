//! Read generic credentials from Windows Credential Manager (where the
//! GitHub CLI, Copilot CLI and Antigravity keep their logins). Read only.

use std::ffi::c_void;

const CRED_TYPE_GENERIC: u32 = 1;

#[repr(C)]
struct CredentialW {
    flags: u32,
    type_: u32,
    target_name: *mut u16,
    comment: *mut u16,
    last_written: u64,
    credential_blob_size: u32,
    credential_blob: *mut u8,
    persist: u32,
    attribute_count: u32,
    attributes: *mut c_void,
    target_alias: *mut u16,
    user_name: *mut u16,
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn CredReadW(target: *const u16, kind: u32, flags: u32, credential: *mut *mut CredentialW) -> i32;
    fn CredEnumerateW(filter: *const u16, flags: u32, count: *mut u32, credentials: *mut *mut *mut CredentialW) -> i32;
    fn CredFree(buffer: *mut c_void);
}

pub struct Stored {
    pub target: String,
    /// FILETIME of the last write (newer = larger).
    pub last_written: u64,
    pub secret: String,
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// SAFETY: `ptr` must be null or point to a NUL-terminated UTF-16 string.
unsafe fn from_wide(ptr: *const u16) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    let mut len = 0;
    // SAFETY: guaranteed NUL-terminated by the caller.
    unsafe {
        while *ptr.add(len) != 0 {
            len += 1;
        }
        String::from_utf16(std::slice::from_raw_parts(ptr, len)).ok()
    }
}

/// Secrets are stored as UTF-16 by some tools and UTF-8 by others.
fn decode_secret(bytes: &[u8]) -> Option<String> {
    if bytes.len() >= 2 && bytes.len() % 2 == 0 && bytes.iter().skip(1).step_by(2).all(|b| *b == 0) {
        let units: Vec<u16> = bytes.chunks_exact(2).map(|p| u16::from_le_bytes([p[0], p[1]])).collect();
        return String::from_utf16(&units).ok();
    }
    String::from_utf8(bytes.to_vec()).ok()
}

/// SAFETY: `credential` must come from CredReadW/CredEnumerateW and be live.
unsafe fn secret_of(credential: &CredentialW) -> Option<String> {
    if credential.credential_blob.is_null() || credential.credential_blob_size == 0 {
        return None;
    }
    // SAFETY: blob pointer and size come from the credential API.
    let bytes = unsafe { std::slice::from_raw_parts(credential.credential_blob, credential.credential_blob_size as usize) };
    decode_secret(bytes)
}

/// One generic credential by exact target name.
pub fn read(target: &str) -> Option<String> {
    let target = wide(target);
    let mut credential: *mut CredentialW = std::ptr::null_mut();
    // SAFETY: valid NUL-terminated target and out pointer; freed with CredFree.
    unsafe {
        if CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut credential) == 0 || credential.is_null() {
            return None;
        }
        let secret = secret_of(&*credential);
        CredFree(credential.cast());
        secret
    }
}

/// All generic credentials whose target starts with `prefix`.
pub fn enumerate(prefix: &str) -> Vec<Stored> {
    let filter = wide(&format!("{prefix}*"));
    let mut count = 0u32;
    let mut list: *mut *mut CredentialW = std::ptr::null_mut();
    let mut found = Vec::new();
    // SAFETY: valid filter and out pointers; the array is freed with CredFree.
    unsafe {
        if CredEnumerateW(filter.as_ptr(), 0, &mut count, &mut list) == 0 || list.is_null() {
            return found;
        }
        for &credential in std::slice::from_raw_parts(list, count as usize) {
            let Some(credential) = credential.as_ref() else { continue };
            if credential.type_ != CRED_TYPE_GENERIC {
                continue;
            }
            if let (Some(target), Some(secret)) = (from_wide(credential.target_name), secret_of(credential)) {
                found.push(Stored { target, last_written: credential.last_written, secret });
            }
        }
        CredFree(list.cast());
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_utf16_and_utf8_secrets() {
        let utf16: Vec<u8> = "gho_abc".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(decode_secret(&utf16).as_deref(), Some("gho_abc"));
        assert_eq!(decode_secret(b"gho_xyz").as_deref(), Some("gho_xyz"));
    }
}
