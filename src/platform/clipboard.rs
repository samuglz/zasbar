use windows::{
    core::w,
    Win32::{
        Foundation::{GlobalFree, HANDLE, HGLOBAL},
        System::{DataExchange::*, Memory::*},
        UI::Input::KeyboardAndMouse::GetActiveWindow,
    },
};

const CF_UNICODETEXT: u32 = 13;

/// Cambia cada vez que alguien escribe en el portapapeles.
pub fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

/// `None`: ocupado por otra app, reintentar. `Some(None)`: sin texto o marcado como privado.
pub fn read_text() -> Option<Option<String>> {
    unsafe {
        OpenClipboard(None).ok()?;
        let text = if is_private() { None } else { text_of_open_clipboard() };
        let _ = CloseClipboard();
        Some(text)
    }
}

/// Las marcas que usan los gestores de contraseñas para quedar fuera de los historiales.
unsafe fn is_private() -> bool {
    let exclude = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
    if IsClipboardFormatAvailable(exclude).is_ok() {
        return true;
    }
    let history = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
    let Ok(handle) = GetClipboardData(history) else { return false };
    let memory = HGLOBAL(handle.0);
    let flag = GlobalLock(memory) as *const u32;
    if flag.is_null() {
        return false;
    }
    let excluded = GlobalSize(memory) >= 4 && flag.read_unaligned() == 0;
    let _ = GlobalUnlock(memory);
    excluded
}

unsafe fn text_of_open_clipboard() -> Option<String> {
    let memory = HGLOBAL(GetClipboardData(CF_UNICODETEXT).ok()?.0);
    let start = GlobalLock(memory) as *const u16;
    if start.is_null() {
        return None;
    }
    let units = std::slice::from_raw_parts(start, GlobalSize(memory) / 2);
    let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
    let text = String::from_utf16_lossy(&units[..end]);
    let _ = GlobalUnlock(memory);
    Some(text)
}

/// Como `write_text`, pero fuera de los historiales y de la nube. Da la secuencia, para `clear_if`.
pub fn write_secret(text: &str) -> Option<u32> {
    write(text, true).then(sequence)
}

/// Vacía el portapapeles si nadie ha copiado nada desde `written`.
pub fn clear_if(written: u32) {
    // Otra aplicación puede tenerlo abierto justo entonces: se insiste unos segundos.
    for _ in 0..20 {
        if sequence() != written {
            return;
        }
        unsafe {
            if OpenClipboard(None).is_ok() {
                let _ = EmptyClipboard();
                let _ = CloseClipboard();
                return;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

/// Las marcas que leen el historial de Windows, el de Zasbar y el portapapeles en la nube.
unsafe fn mark_private() -> Option<()> {
    for name in [w!("ExcludeClipboardContentFromMonitorProcessing"), w!("CanIncludeInClipboardHistory"), w!("CanUploadToCloudClipboard")] {
        let memory = GlobalAlloc(GMEM_MOVEABLE, 4).ok()?;
        let target = GlobalLock(memory) as *mut u32;
        if target.is_null() {
            let _ = GlobalFree(Some(memory));
            return None;
        }
        target.write_unaligned(0);
        let _ = GlobalUnlock(memory);
        if SetClipboardData(RegisterClipboardFormatW(name), Some(HANDLE(memory.0))).is_err() {
            let _ = GlobalFree(Some(memory));
            return None;
        }
    }
    Some(())
}

/// Debe llamarse con una ventana propia activa: Windows exige un dueño para escribir.
pub fn write_text(text: &str) -> bool {
    write(text, false)
}

fn write(text: &str, private: bool) -> bool {
    let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        if OpenClipboard(Some(GetActiveWindow())).is_err() {
            return false;
        }
        let written = (|| {
            let memory = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2).ok()?;
            let target = GlobalLock(memory) as *mut u16;
            if target.is_null() {
                let _ = GlobalFree(Some(memory));
                return None;
            }
            target.copy_from_nonoverlapping(units.as_ptr(), units.len());
            let _ = GlobalUnlock(memory);
            // Se vacía solo cuando el texto nuevo ya está listo.
            let set = EmptyClipboard()
                .and_then(|_| SetClipboardData(CF_UNICODETEXT, Some(HANDLE(memory.0))));
            if set.is_err() {
                let _ = GlobalFree(Some(memory));
            }
            set.ok()?;
            // Sin las marcas no se deja el secreto.
            if private && mark_private().is_none() {
                let _ = EmptyClipboard();
                return None;
            }
            Some(())
        })();
        let _ = CloseClipboard();
        written.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Usa el portapapeles de verdad: solo a mano.
    #[test]
    #[ignore]
    fn un_secreto_no_se_lee_y_se_borra_solo_si_sigue_ahi() {
        let old = write_secret("secreto").unwrap();
        assert_eq!(read_text(), Some(None));
        assert!(write_text("otra cosa"));
        clear_if(old);
        assert_eq!(read_text(), Some(Some("otra cosa".into())));
        clear_if(write_secret("secreto").unwrap());
        assert_eq!(read_text(), Some(None));
    }
}
