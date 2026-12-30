use std::ptr::null;

use windows_sys::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};

pub fn sha256(bytes: &[u8]) -> Option<[u8; 32]> {
    let mut out = [0; 32];
    let len = u32::try_from(bytes.len()).ok()?;
    // SAFETY: las longitudes son las de cada búfer, y sin secreto el puntero nulo es válido.
    let status = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, null(), 0, bytes.as_ptr(), len, out.as_mut_ptr(), 32) };
    (status == 0).then_some(out)
}
