//! Mover y redimensionar las ventanas de otros programas.

use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS},
    UI::WindowsAndMessaging::*,
};

/// En píxeles de pantalla, sin contar el borde invisible que Windows deja alrededor.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

/// Cómo estaba una ventana, para poder devolverla.
#[derive(Clone, Copy)]
pub struct Snapshot {
    pub frame: Rect,
    pub maximized: bool,
}

/// `None` si no es una ventana que se pueda mover: el escritorio, la barra de tareas, las
/// nuestras o una colgada.
pub fn snapshot(hwnd: isize) -> Option<Snapshot> {
    let window = HWND(hwnd as _);
    unsafe {
        if !IsWindow(Some(window)).as_bool() || !IsWindowVisible(window).as_bool() || IsHungAppWindow(window).as_bool() {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        let mut class = [0u16; 64];
        let len = GetClassNameW(window, &mut class) as usize;
        if pid == std::process::id() || ["Progman", "WorkerW", "Shell_TrayWnd"].contains(&String::from_utf16_lossy(&class[..len]).as_str()) {
            return None;
        }
        Some(Snapshot { frame: frame(window)?.1, maximized: IsZoomed(window).as_bool() })
    }
}

/// El rectángulo de Windows (con el borde invisible) y el que se ve.
unsafe fn frame(window: HWND) -> Option<(RECT, Rect)> {
    let mut outer = RECT::default();
    GetWindowRect(window, &mut outer).ok()?;
    let mut seen = outer;
    let _ = DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut seen).cast(), size_of::<RECT>() as u32);
    Some((outer, Rect { left: seen.left, top: seen.top, width: seen.right - seen.left, height: seen.bottom - seen.top }))
}

pub fn title(hwnd: isize) -> String {
    let mut text = [0u16; 256];
    let len = unsafe { GetWindowTextW(HWND(hwnd as _), &mut text) } as usize;
    String::from_utf16_lossy(&text[..len])
}

/// Falso si Windows no deja: las abiertas como administrador, si Zasbar no lo está.
pub fn place(hwnd: isize, to: Rect) -> bool {
    let window = HWND(hwnd as _);
    unsafe {
        if IsZoomed(window).as_bool() || IsIconic(window).as_bool() {
            // Sin activarla: el panel tiene que conservar el teclado.
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        }
        // Dos veces: al cambiar a un monitor con otra escala, la ventana se reajusta sola.
        for _ in 0..2 {
            let Some((outer, seen)) = frame(window) else { return false };
            let (left, top) = (seen.left - outer.left, seen.top - outer.top);
            let (right, bottom) = (outer.right - (seen.left + seen.width), outer.bottom - (seen.top + seen.height));
            let moved = SetWindowPos(window, None, to.left - left, to.top - top, to.width + left + right, to.height + top + bottom, SWP_NOZORDER | SWP_NOACTIVATE);
            if moved.is_err() {
                return false;
            }
        }
    }
    true
}

/// Le da el foco a la ventana maximizada: quien llama debe recuperarlo.
pub fn maximize(hwnd: isize) -> bool {
    let window = HWND(hwnd as _);
    unsafe {
        let _ = ShowWindow(window, SW_MAXIMIZE);
        IsZoomed(window).as_bool()
    }
}
