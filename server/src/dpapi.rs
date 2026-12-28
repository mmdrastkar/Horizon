//! Protect the service key with the current Windows account's DPAPI key.
use anyhow::{ensure, Result};
use windows::Win32::{
    Foundation::{LocalFree, HLOCAL},
    Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    },
};

pub fn protect(data: &[u8], encrypt: bool) -> Result<Vec<u8>> {
    ensure!(!data.is_empty(), "empty service key");
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len().try_into()?,
        pbData: data.as_ptr().cast_mut(),
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: DPAPI reads exactly cbData bytes during this synchronous call.
    // On success the OS owns a LocalAlloc buffer which we copy then free once.
    unsafe {
        if encrypt {
            CryptProtectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )?;
        } else {
            CryptUnprotectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )?;
        }
        ensure!(!out.pbData.is_null(), "no key returned by Windows");
        let value = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(HLOCAL(out.pbData.cast()));
        Ok(value)
    }
}

#[test]
fn account_key_roundtrip() -> Result<()> {
    let sample = b"synthetic data";
    let encrypted = protect(sample, true)?;
    assert_ne!(encrypted, sample);
    assert_eq!(protect(&encrypted, false)?, sample);
    Ok(())
}
