//! En qué monitor mostrar las ventanas.

use windows::core::BOOL;
use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT},
    Graphics::Gdi::*,
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::GetCursorPos,
    },
};

#[derive(Clone, Copy)]
pub enum Screen {
    Mouse,
    /// El de la ventana que se estaba usando.
    ActiveWindow,
    Primary,
}

/// Zona útil de un monitor (sin la barra de tareas), en píxeles.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    /// Mitad vertical del monitor entero, contando la barra de tareas.
    pub middle: i32,
    /// 96 es el 100 %.
    pub dpi: u32,
}

impl Area {
    /// Dónde poner la ventana, de `width` puntos lógicos y `height` una vez desplegada: en el
    /// centro del monitor. En modo compacto la barra queda arriba y crece hasta centrarse.
    pub fn launcher_position(&self, width: f32, height: f32) -> (i32, i32) {
        let pixels = |points: f32| (points * self.dpi as f32 / 96.0).round() as i32;
        (self.left + (self.width - pixels(width)) / 2, self.middle - pixels(height) / 2)
    }
}

/// `active` es la ventana que se estaba usando; si no hay, se toma el monitor principal.
pub fn area(screen: Screen, active: isize) -> Area {
    unsafe {
        let mut point = POINT::default();
        let monitor = match screen {
            Screen::Mouse => {
                let _ = GetCursorPos(&mut point);
                MonitorFromPoint(point, MONITOR_DEFAULTTOPRIMARY)
            }
            Screen::ActiveWindow => MonitorFromWindow(HWND(active as _), MONITOR_DEFAULTTOPRIMARY),
            // El principal es el que contiene el origen.
            Screen::Primary => MonitorFromPoint(point, MONITOR_DEFAULTTOPRIMARY),
        };
        describe(monitor)
    }
}

unsafe fn describe(monitor: HMONITOR) -> Area {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(monitor, &mut info);
    let (mut dpi, mut vertical) = (96, 96);
    let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical);
    let (work, full) = (info.rcWork, info.rcMonitor);
    Area { left: work.left, top: work.top, width: work.right - work.left, height: work.bottom - work.top, middle: (full.top + full.bottom) / 2, dpi }
}

/// Todos los monitores, de izquierda a derecha.
pub fn areas() -> Vec<Area> {
    unsafe extern "system" fn collect(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        (*(list.0 as *mut Vec<Area>)).push(describe(monitor));
        true.into()
    }
    let mut list: Vec<Area> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(collect), LPARAM(&raw mut list as isize));
    }
    list.sort_by_key(|a| (a.left, a.top));
    list
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centra_en_el_monitor_con_su_escala() {
        let left = Area { left: -1920, top: 0, width: 1920, height: 1040, middle: 540, dpi: 96 };
        assert_eq!(left.launcher_position(640.0, 428.0), (-1280, 326));
        let scaled = Area { left: 1920, top: 100, width: 2560, height: 1400, middle: 820, dpi: 144 };
        assert_eq!(scaled.launcher_position(640.0, 428.0), (2720, 499));
    }
}
