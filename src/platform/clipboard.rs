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

/// Debe llamarse con una ventana propia activa: Windows exige un dueño para escribir.
pub fn write_text(text: &str) -> bool {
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
            set.ok()
        })();
        let _ = CloseClipboard();
        written.is_some()
    }
}
