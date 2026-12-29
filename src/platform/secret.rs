//! Cifrado con la cuenta de Windows (DPAPI): solo este usuario puede leerlo.

use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{LocalFree, HLOCAL},
        Security::Cryptography::*,
    },
};

pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
    let input = blob(data);
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(&input, PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output).ok()?;
        Some(take(output))
    }
}

pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
    let input = blob(data);
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output).ok()?;
        Some(take(output))
    }
}

fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr().cast_mut() }
}

/// Copia lo que devuelve Windows y lo libera.
unsafe fn take(output: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    let copy = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
    LocalFree(Some(HLOCAL(output.pbData.cast())));
    copy
}
