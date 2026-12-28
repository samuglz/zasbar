//! Arranque con Windows mediante la clave `Run` del usuario (sin permisos de administrador).

use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::System::Registry::*,
};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");

pub fn is_enabled(name: &str) -> bool {
    let name = HSTRING::from(name);
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, RUN, &name, RRF_RT_REG_SZ, None, None, None)
            .ok()
            .is_ok()
    }
}

/// Registra (o quita) el ejecutable actual.
pub fn set_enabled(name: &str, enabled: bool) -> bool {
    let name = HSTRING::from(name);
    if !enabled {
        return unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, &name).ok().is_ok() };
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    let command: Vec<u16> =
        format!("\"{}\"", exe.display()).encode_utf16().chain([0]).collect();
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            RUN,
            &name,
            REG_SZ.0,
            Some(command.as_ptr().cast()),
            (command.len() * 2) as u32,
        )
        .ok()
        .is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activa_y_desactiva() {
        // Nombre propio del test: no toca el ajuste real.
        let name = "lanzador-test";
        assert!(set_enabled(name, true));
        assert!(is_enabled(name));
        assert!(set_enabled(name, false));
        assert!(!is_enabled(name));
    }
}
