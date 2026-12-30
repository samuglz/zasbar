//! SHA-256 y azar, con la criptografía de Windows.

use std::{fs::File, io::Read, path::Path};
use windows::Win32::Security::Cryptography::{
    BCryptCreateHash, BCryptDestroyHash, BCryptFinishHash, BCryptGenRandom, BCryptHash, BCryptHashData, BCRYPT_HASH_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
};

pub fn digest(data: &[u8]) -> Option<[u8; 32]> {
    let mut digest = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut digest).ok().ok()? };
    Some(digest)
}

/// Azar válido para secretos.
pub fn random<const N: usize>() -> Option<[u8; N]> {
    let mut bytes = [0u8; N];
    unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG).ok().ok()? };
    Some(bytes)
}

/// En hexadecimal y minúsculas; `None` si no se puede leer.
pub fn sha256(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let mut hash = BCRYPT_HASH_HANDLE::default();
    unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut hash, None, None, 0).ok().ok()? };
    let mut chunk = vec![0u8; 64 * 1024];
    let result = loop {
        match file.read(&mut chunk) {
            Ok(0) => {
                let mut digest = [0u8; 32];
                break unsafe { BCryptFinishHash(hash, &mut digest, 0).ok() }.ok().map(|_| digest.iter().map(|b| format!("{b:02x}")).collect());
            }
            Ok(n) if unsafe { BCryptHashData(hash, &chunk[..n], 0).is_ok() } => {}
            _ => break None,
        }
    };
    unsafe {
        let _ = BCryptDestroyHash(hash);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn huella_de_bytes_y_azar() {
        assert_eq!(digest(b"abc").unwrap()[..4], [0xba, 0x78, 0x16, 0xbf]);
        assert_ne!(random::<32>().unwrap(), random::<32>().unwrap());
    }

    #[test]
    fn la_huella_de_abc() {
        let file = std::env::temp_dir().join(format!("zasbar-huella-{}", std::process::id()));
        std::fs::write(&file, "abc").unwrap();
        assert_eq!(sha256(&file).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        std::fs::remove_file(&file).unwrap();
        assert_eq!(sha256(&file), None);
    }
}
