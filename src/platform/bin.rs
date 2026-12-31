//! La papelera de reciclaje.

use windows::{
    core::PCWSTR,
    Win32::UI::Shell::{SHEmptyRecycleBinW, SHQueryRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHQUERYRBINFO},
};

/// Vacía las de todas las unidades. `Some(false)` si ya estaba vacía; `None` si no se ha podido.
// shortcut: se vacía en el hilo de la interfaz; a otro hilo si una papelera enorme la deja parada.
pub fn empty() -> Option<bool> {
    let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe {
        SHQueryRecycleBinW(PCWSTR::null(), &mut info).ok()?;
        if info.i64NumItems == 0 {
            return Some(false);
        }
        // Ya se ha preguntado en Zasbar.
        SHEmptyRecycleBinW(None, PCWSTR::null(), SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI).ok()?;
    }
    Some(true)
}
