//! Electron `safeStorage` values (Cursor): a DPAPI-protected AES key in the
//! app's `Local State`, then AES-256-GCM per value. Decryption only, for the
//! current Windows user, exactly as the app itself does.

use std::ffi::c_void;
use std::path::Path;

const DPAPI_PREFIX: &[u8] = b"DPAPI";
const VALUE_PREFIX: &[u8] = b"v10";
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;

#[repr(C)]
struct Blob {
    size: u32,
    data: *mut u8,
}

#[repr(C)]
struct AuthInfo {
    cb_size: u32,
    version: u32,
    nonce: *mut u8,
    nonce_len: u32,
    auth_data: *mut u8,
    auth_data_len: u32,
    tag: *mut u8,
    tag_len: u32,
    mac_context: *mut u8,
    mac_context_len: u32,
    aad_len: u32,
    data_len: u64,
    flags: u32,
}

#[link(name = "crypt32")]
unsafe extern "system" {
    fn CryptUnprotectData(
        input: *const Blob,
        description: *mut *mut u16,
        entropy: *const Blob,
        reserved: *mut c_void,
        prompt: *mut c_void,
        flags: u32,
        output: *mut Blob,
    ) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LocalFree(memory: *mut c_void) -> *mut c_void;
}

#[link(name = "bcrypt")]
unsafe extern "system" {
    fn BCryptOpenAlgorithmProvider(handle: *mut *mut c_void, algorithm: *const u16, implementation: *const u16, flags: u32) -> i32;
    fn BCryptCloseAlgorithmProvider(handle: *mut c_void, flags: u32) -> i32;
    fn BCryptSetProperty(handle: *mut c_void, property: *const u16, input: *const u8, input_len: u32, flags: u32) -> i32;
    fn BCryptGenerateSymmetricKey(
        algorithm: *mut c_void,
        key: *mut *mut c_void,
        key_object: *mut u8,
        key_object_len: u32,
        secret: *const u8,
        secret_len: u32,
        flags: u32,
    ) -> i32;
    fn BCryptDestroyKey(key: *mut c_void) -> i32;
    fn BCryptDecrypt(
        key: *mut c_void,
        input: *const u8,
        input_len: u32,
        padding: *const c_void,
        iv: *mut u8,
        iv_len: u32,
        output: *mut u8,
        output_len: u32,
        written: *mut u32,
        flags: u32,
    ) -> i32;
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn base64_decode(input: &str) -> Option<Vec<u8>> {
    let input = input.trim().trim_end_matches('=');
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let (mut buffer, mut bits) = (0u32, 0u32);
    for byte in input.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        } as u32;
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buffer >> bits) & 0xff) as u8);
        }
    }
    Some(out)
}

fn dpapi_unprotect(data: &[u8]) -> Option<Vec<u8>> {
    let input = Blob { size: u32::try_from(data.len()).ok()?, data: data.as_ptr().cast_mut() };
    let mut output = Blob { size: 0, data: std::ptr::null_mut() };
    // SAFETY: input points to live bytes; output is freed with LocalFree.
    unsafe {
        let ok = CryptUnprotectData(&input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut(), 0, &mut output);
        if ok == 0 || output.data.is_null() {
            return None;
        }
        let key = std::slice::from_raw_parts(output.data, output.size as usize).to_vec();
        LocalFree(output.data.cast());
        Some(key)
    }
}

/// AES key from an Electron/Chromium `Local State` file.
pub fn local_state_key(local_state: &Path) -> Option<Vec<u8>> {
    let json = super::read_json_file(local_state)?;
    let encoded = json.get("os_crypt")?.get("encrypted_key")?.as_str()?;
    let wrapped = base64_decode(encoded)?;
    dpapi_unprotect(wrapped.strip_prefix(DPAPI_PREFIX)?)
}

/// Decrypt a base64 `v10` + nonce + ciphertext + tag value.
pub fn decrypt(value: &str, key: &[u8]) -> Option<Vec<u8>> {
    let blob = base64_decode(value)?;
    let body = blob.strip_prefix(VALUE_PREFIX)?;
    if body.len() < NONCE_LEN + TAG_LEN {
        return None;
    }
    let (nonce, rest) = body.split_at(NONCE_LEN);
    let (ciphertext, tag) = rest.split_at(rest.len() - TAG_LEN);
    aes_gcm_decrypt(key, nonce, ciphertext, tag)
}

fn aes_gcm_decrypt(key: &[u8], nonce: &[u8], ciphertext: &[u8], tag: &[u8]) -> Option<Vec<u8>> {
    let aes = wide("AES");
    let chaining = wide("ChainingMode");
    let gcm = wide("ChainingModeGCM");
    let mut algorithm: *mut c_void = std::ptr::null_mut();
    // SAFETY: standard BCrypt AES-GCM sequence; every handle is released.
    unsafe {
        if BCryptOpenAlgorithmProvider(&mut algorithm, aes.as_ptr(), std::ptr::null(), 0) != 0 {
            return None;
        }
        let result = (|| {
            if BCryptSetProperty(algorithm, chaining.as_ptr(), gcm.as_ptr().cast(), (gcm.len() * 2) as u32, 0) != 0 {
                return None;
            }
            let mut key_handle: *mut c_void = std::ptr::null_mut();
            if BCryptGenerateSymmetricKey(algorithm, &mut key_handle, std::ptr::null_mut(), 0, key.as_ptr(), key.len() as u32, 0) != 0 {
                return None;
            }
            let mut nonce = nonce.to_vec();
            let mut tag = tag.to_vec();
            let info = AuthInfo {
                cb_size: size_of::<AuthInfo>() as u32,
                version: 1,
                nonce: nonce.as_mut_ptr(),
                nonce_len: nonce.len() as u32,
                auth_data: std::ptr::null_mut(),
                auth_data_len: 0,
                tag: tag.as_mut_ptr(),
                tag_len: tag.len() as u32,
                mac_context: std::ptr::null_mut(),
                mac_context_len: 0,
                aad_len: 0,
                data_len: 0,
                flags: 0,
            };
            let mut plain = vec![0u8; ciphertext.len()];
            let mut written = 0u32;
            let status = BCryptDecrypt(
                key_handle,
                ciphertext.as_ptr(),
                ciphertext.len() as u32,
                (&raw const info).cast(),
                std::ptr::null_mut(),
                0,
                plain.as_mut_ptr(),
                plain.len() as u32,
                &mut written,
                0,
            );
            BCryptDestroyKey(key_handle);
            (status == 0).then(|| {
                plain.truncate(written as usize);
                plain
            })
        })();
        BCryptCloseAlgorithmProvider(algorithm, 0);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_variants() {
        assert_eq!(base64_decode("aGVsbG8=").as_deref(), Some(&b"hello"[..]));
        assert_eq!(base64_decode("aGVsbG8").as_deref(), Some(&b"hello"[..]));
        assert_eq!(base64_decode("_-8"), Some(vec![0xff, 0xef]));
        assert_eq!(base64_decode("!!"), None);
    }
}
