//! Aviso flotante abajo en el centro. Es una ventana de Windows y no de la interfaz porque
//! no puede quitar el foco a lo que se esté usando.

use super::screen::Area;
use std::cell::{Cell, RefCell};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM},
        Graphics::{
            Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND},
            Gdi::*,
        },
        UI::WindowsAndMessaging::*,
    },
};

const CLASS: PCWSTR = w!("zasbar-aviso");
const VISIBLE_MS: u32 = 1500;

#[derive(Default)]
struct Content {
    glyph: char,
    text: String,
    background: u32,
    foreground: u32,
    /// El del monitor donde se muestra.
    dpi: i32,
}

thread_local! {
    static CONTENT: RefCell<Content> = RefCell::default();
    static WINDOW: Cell<isize> = const { Cell::new(0) };
}

/// Fuente de `size` puntos lógicos.
unsafe fn font(face: PCWSTR, size: i32, dpi: i32) -> HFONT {
    // Medio grosor, como el resto del lanzador.
    let height = -size * dpi / 96;
    unsafe {
        CreateFontW(height, 0, 0, 0, 500, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, face)
    }
}

unsafe fn draw(dc: HDC, face: PCWSTR, text: &str, mut area: RECT, dpi: i32) {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        let font = font(face, 15, dpi);
        let old = SelectObject(dc, font.into());
        DrawTextW(dc, &mut wide, &mut area, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX);
        SelectObject(dc, old);
        let _ = DeleteObject(font.into());
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_PAINT => unsafe {
            let mut paint = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut paint);
            let mut area = RECT::default();
            let _ = GetClientRect(hwnd, &mut area);
            CONTENT.with_borrow(|c| {
                let scale = |n: i32| n * c.dpi / 96;
                let brush = CreateSolidBrush(COLORREF(c.background));
                FillRect(dc, &area, brush);
                let _ = DeleteObject(brush.into());
                SetBkMode(dc, TRANSPARENT);
                SetTextColor(dc, COLORREF(c.foreground));
                for x in [16, 17] {
                    draw(dc, w!("Segoe MDL2 Assets"), &c.glyph.to_string(), RECT { left: scale(x), ..area }, c.dpi);
                }
                draw(dc, w!("Segoe UI"), &c.text, RECT { left: scale(44), ..area }, c.dpi);
            });
            let _ = EndPaint(hwnd, &paint);
            LRESULT(0)
        },
        WM_TIMER => unsafe {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        },
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

/// Muestra el aviso en el monitor `monitor`, sustituyendo al anterior. Colores como `0x00BBGGRR`.
/// Hay que llamarlo desde el hilo que atiende mensajes.
pub fn show(glyph: char, text: &str, background: u32, foreground: u32, monitor: Area) {
    let dpi = monitor.dpi as i32;
    let scale = |n: i32| n * dpi / 96;
    CONTENT.set(Content { glyph, text: text.into(), background, foreground, dpi });
    unsafe {
        let previous = WINDOW.take();
        if previous != 0 {
            let _ = DestroyWindow(HWND(previous as _));
        }
        // La segunda vez falla porque la clase ya existe, que es lo que se quiere.
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(procedure), lpszClassName: CLASS, ..Default::default() });

        let screen = GetDC(None);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE::default();
        let measure = font(w!("Segoe UI"), 15, dpi);
        let old = SelectObject(screen, measure.into());
        let _ = GetTextExtentPoint32W(screen, &wide, &mut size);
        SelectObject(screen, old);
        let _ = DeleteObject(measure.into());
        ReleaseDC(None, screen);
        let (width, height) = (size.cx + scale(62), scale(48));

        // Ni se activa ni recibe el ratón: los clics pasan a lo que haya debajo.
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_LAYERED,
            CLASS,
            w!(""),
            WS_POPUP,
            monitor.left + (monitor.width - width) / 2,
            monitor.top + monitor.height - height - scale(64),
            width,
            height,
            None,
            None,
            None,
            None,
        ) else {
            return;
        };
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const corner).cast(), size_of_val(&corner) as u32);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetTimer(Some(hwnd), 1, VISIBLE_MS, None);
        WINDOW.set(hwnd.0 as isize);
    }
}
