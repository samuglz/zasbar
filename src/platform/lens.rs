//! La lupa: una ventana redonda que sigue al cursor y amplía lo que tiene debajo. Los clics la
//! atraviesan. `Esc` la cierra y `Ctrl` + rueda cambia el aumento.
//!
//! Para elegir un color es la misma lupa, con el píxel del centro marcado y quedándose el clic.

use std::sync::{
    atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU8, Ordering::SeqCst},
    mpsc,
};
use windows::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::DwmFlush, Gdi::*},
        System::Threading::GetCurrentThreadId,
        UI::{HiDpi::GetDpiForSystem, Input::KeyboardAndMouse::*, Magnification::*, WindowsAndMessaging::*},
    },
};

/// Diámetro en puntos lógicos.
const SIZE: i32 = 300;

static OPEN: AtomicBool = AtomicBool::new(false);
static CLOSE: AtomicBool = AtomicBool::new(false);
static ZOOM: AtomicU8 = AtomicU8::new(2);
/// El menor y el mayor aumento.
static MIN: AtomicU8 = AtomicU8::new(2);
static MAX: AtomicU8 = AtomicU8::new(2);
/// El hilo de los ganchos, para terminarlo.
static HOOKS: AtomicU32 = AtomicU32::new(0);
/// Se está eligiendo un color: los botones del ratón no llegan a la ventana de debajo.
static PICKING: AtomicBool = AtomicBool::new(false);
/// Se ha hecho clic, en `AT`.
static CLICKED: AtomicBool = AtomicBool::new(false);
static AT: (AtomicI32, AtomicI32) = (AtomicI32::new(0), AtomicI32::new(0));
/// El botón izquierdo se ha pulsado con la lupa abierta.
static DOWN: AtomicBool = AtomicBool::new(false);

type Picked = Box<dyn FnOnce(u8, u8, u8) + Send>;

/// La abre con ese aumento; si ya está abierta, la cierra.
pub fn toggle(zoom: u8, min: u8, max: u8) {
    open(zoom, min, max, None);
}

/// La abre para elegir un color: con un clic llama a `picked` con el del píxel pulsado. `Esc` o
/// el botón derecho la cierran sin llamarlo. Si ya hay una lupa abierta, la cierra.
pub fn pick(zoom: u8, min: u8, max: u8, picked: impl FnOnce(u8, u8, u8) + Send + 'static) {
    open(zoom, min, max, Some(Box::new(picked)));
}

fn open(zoom: u8, min: u8, max: u8, picked: Option<Picked>) {
    if OPEN.swap(true, SeqCst) {
        CLOSE.store(true, SeqCst);
        return;
    }
    CLOSE.store(false, SeqCst);
    CLICKED.store(false, SeqCst);
    DOWN.store(false, SeqCst);
    PICKING.store(picked.is_some(), SeqCst);
    MIN.store(min, SeqCst);
    MAX.store(max, SeqCst);
    ZOOM.store(zoom.clamp(min, max), SeqCst);
    std::thread::spawn(move || {
        // Los ganchos van en su hilo: el ratón no puede esperar a que se dibuje.
        let (ready, started) = mpsc::channel();
        let hooks = std::thread::spawn(move || unsafe { listen(ready) });
        if started.recv().is_ok() {
            let color = unsafe { draw() };
            if let (Some((r, g, b)), Some(picked)) = (color, picked) {
                picked(r, g, b);
            }
            unsafe { _ = PostThreadMessageW(HOOKS.load(SeqCst), WM_QUIT, WPARAM(0), LPARAM(0)) };
        }
        let _ = hooks.join();
        OPEN.store(false, SeqCst);
    });
}

/// Un paso de aumento, sin salirse.
fn step(zoom: u8, up: bool, min: u8, max: u8) -> u8 {
    if up { zoom.saturating_add(1) } else { zoom.saturating_sub(1) }.clamp(min, max)
}

unsafe fn listen(ready: mpsc::Sender<()>) {
    unsafe {
        let mut message = MSG::default();
        // Crea la cola de mensajes antes de que nadie pueda pedirle que termine.
        let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
        HOOKS.store(GetCurrentThreadId(), SeqCst);
        let keys = SetWindowsHookExW(WH_KEYBOARD_LL, Some(key), None, 0);
        let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_input), None, 0);
        let _ = ready.send(());
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {}
        for hook in [keys, mouse].into_iter().flatten() {
            let _ = UnhookWindowsHookEx(hook);
        }
    }
}

/// `Esc` cierra la lupa y no le llega al programa de debajo.
unsafe extern "system" fn key(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 && message.0 as u32 == WM_KEYDOWN && (*(data.0 as *const KBDLLHOOKSTRUCT)).vkCode == u32::from(VK_ESCAPE.0) {
            CLOSE.store(true, SeqCst);
            return LRESULT(1);
        }
        CallNextHookEx(None, code, message, data)
    }
}

unsafe extern "system" fn mouse_input(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 && PICKING.load(SeqCst) {
            match message.0 as u32 {
                WM_LBUTTONDOWN => {
                    let at = (*(data.0 as *const MSLLHOOKSTRUCT)).pt;
                    AT.0.store(at.x, SeqCst);
                    AT.1.store(at.y, SeqCst);
                    DOWN.store(true, SeqCst);
                    return LRESULT(1);
                }
                // Se actúa al soltar, para que ese aviso tampoco llegue a la ventana.
                WM_LBUTTONUP if DOWN.load(SeqCst) => {
                    CLICKED.store(true, SeqCst);
                    CLOSE.store(true, SeqCst);
                    return LRESULT(1);
                }
                WM_RBUTTONDOWN => return LRESULT(1),
                WM_RBUTTONUP => {
                    CLOSE.store(true, SeqCst);
                    return LRESULT(1);
                }
                _ => {}
            }
        }
        if code == HC_ACTION as i32 && message.0 as u32 == WM_MOUSEWHEEL && GetAsyncKeyState(VK_CONTROL.0.into()) < 0 {
            // La parte alta dice hacia dónde ha girado.
            let up = ((*(data.0 as *const MSLLHOOKSTRUCT)).mouseData >> 16) as i16 > 0;
            ZOOM.store(step(ZOOM.load(SeqCst), up, MIN.load(SeqCst), MAX.load(SeqCst)), SeqCst);
            return LRESULT(1);
        }
        CallNextHookEx(None, code, message, data)
    }
}

unsafe extern "system" fn host(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(window, message, w, l) }
}

/// La amplía la API de Lupa de Windows, que permite no ampliarse a sí misma sin esconderse de
/// quien comparte o captura la pantalla.
unsafe fn draw() -> Option<(u8, u8, u8)> {
    unsafe {
        if !MagInitialize().as_bool() {
            return None;
        }
        let dpi = GetDpiForSystem() as i32;
        let (side, line) = (SIZE * dpi / 96, (2 * dpi / 96).max(2));
        let inner = side - 2 * line;
        // El aro es el fondo gris de la ventana, que asoma alrededor de la ampliación. La clase
        // queda registrada desde la primera vez.
        let class = WNDCLASSW { lpfnWndProc: Some(host), lpszClassName: w!("ZasbarLens"), hbrBackground: HBRUSH(GetStockObject(GRAY_BRUSH).0), ..Default::default() };
        RegisterClassW(&class);
        // Encima de todo, sin foco, sin botón en la barra y atravesada por los clics.
        let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
        if let Ok(window) = CreateWindowExW(style, w!("ZasbarLens"), w!("Zasbar"), WS_POPUP, 0, 0, side, side, None, None, None, None) {
            // La marca del píxel que se va a coger, encima de la lupa.
            let mark = PICKING.load(SeqCst).then(|| {
                let class = WNDCLASSW { lpfnWndProc: Some(mark_proc), lpszClassName: w!("ZasbarMark"), ..Default::default() };
                RegisterClassW(&class);
                CreateWindowExW(style, w!("ZasbarMark"), w!("Zasbar"), WS_POPUP, 0, 0, 0, 0, None, None, None, None).ok()
            }).flatten();
            follow(window, mark, side, line, inner);
            if let Some(mark) = mark {
                let _ = DestroyWindow(mark);
            }
            let _ = DestroyWindow(window);
        }
        let _ = MagUninitialize();
        // Ya sin la lupa delante.
        if !CLICKED.load(SeqCst) {
            return None;
        }
        let _ = DwmFlush();
        let _ = DwmFlush();
        pixel(AT.0.load(SeqCst), AT.1.load(SeqCst))
    }
}

unsafe fn pixel(x: i32, y: i32) -> Option<(u8, u8, u8)> {
    unsafe {
        let screen = GetDC(None);
        let color = GetPixel(screen, x, y).0;
        ReleaseDC(None, screen);
        (color != CLR_INVALID).then(|| rgb(color))
    }
}

/// Windows los da como `0x00BBGGRR`.
fn rgb(color: u32) -> (u8, u8, u8) {
    let [r, g, b, _] = color.to_le_bytes();
    (r, g, b)
}

/// Un marco negro con otro blanco dentro: se ve sobre cualquier color.
unsafe extern "system" fn mark_proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if message == WM_ERASEBKGND {
            let mut area = RECT::default();
            let _ = GetClientRect(window, &mut area);
            let context = HDC(w.0 as _);
            for brush in [BLACK_BRUSH, WHITE_BRUSH] {
                FrameRect(context, &area, HBRUSH(GetStockObject(brush).0));
                let _ = InflateRect(&mut area, -1, -1);
            }
            return LRESULT(1);
        }
        DefWindowProcW(window, message, w, l)
    }
}

/// El tamaño de la marca y su hueco, para un aumento: rodea el píxel ampliado.
unsafe fn shape(mark: HWND, zoom: i32) {
    unsafe {
        let side = zoom + 4;
        let ring = CreateRectRgn(0, 0, side, side);
        let hole = CreateRectRgn(2, 2, side - 2, side - 2);
        CombineRgn(Some(ring), Some(ring), Some(hole), RGN_DIFF);
        let _ = DeleteObject(hole.into());
        // Windows se queda con la región.
        SetWindowRgn(mark, Some(ring), true);
        let _ = SetLayeredWindowAttributes(mark, COLORREF(0), 255, LWA_ALPHA);
    }
}

/// Mueve la lupa con el cursor en cada refresco de la pantalla hasta que se pida cerrar.
unsafe fn follow(window: HWND, mark: Option<HWND>, side: i32, line: i32, inner: i32) {
    unsafe {
        let _ = SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA);
        SetWindowRgn(window, Some(CreateEllipticRgn(0, 0, side, side)), true);
        let Ok(lens) = CreateWindowExW(Default::default(), WC_MAGNIFIERW, w!(""), WS_CHILD | WS_VISIBLE, line, line, inner, inner, Some(window), None, None, None) else { return };
        SetWindowRgn(lens, Some(CreateEllipticRgn(0, 0, inner, inner)), true);
        let mut skip = [window, mark.unwrap_or(window)];
        if !MagSetWindowFilterList(lens, MW_FILTERMODE_EXCLUDE, skip.len() as i32, skip.as_mut_ptr()).as_bool() {
            return;
        }

        let (mut zoom, mut shown) = (0, false);
        while !CLOSE.load(SeqCst) {
            let wanted = i32::from(ZOOM.load(SeqCst).max(1));
            if wanted != zoom {
                zoom = wanted;
                let mut matrix = MAGTRANSFORM::default();
                (matrix.v[0], matrix.v[4], matrix.v[8]) = (zoom as f32, zoom as f32, 1.0);
                let _ = MagSetWindowTransform(lens, &mut matrix);
                if let Some(mark) = mark {
                    shape(mark, zoom);
                }
            }
            let source = inner / zoom;
            let mut at = POINT::default();
            let _ = GetCursorPos(&mut at);
            let (left, top) = (at.x - source / 2, at.y - source / 2);
            let _ = MagSetWindowSource(lens, RECT { left, top, right: left + source, bottom: top + source });
            let _ = SetWindowPos(window, Some(HWND_TOPMOST), at.x - side / 2, at.y - side / 2, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
            if !shown {
                // Se enseña ya en su sitio.
                let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
                shown = true;
            }
            if let Some(mark) = mark {
                // Donde la lupa pinta el píxel de debajo del cursor.
                let offset = line + (source / 2) * zoom - 2;
                let _ = SetWindowPos(mark, Some(HWND_TOPMOST), at.x - side / 2 + offset, at.y - side / 2 + offset, zoom + 4, zoom + 4, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
            let _ = InvalidateRect(Some(lens), None, false);
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
            let _ = DwmFlush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{thread::sleep, time::Duration};

    #[test]
    #[ignore = "enseña la lupa un momento"]
    fn se_abre_y_se_cierra() {
        // Dos veces: la segunda encuentra ya registrada la clase de la ventana.
        for _ in 0..2 {
            toggle(2, 2, 5);
            sleep(Duration::from_millis(800));
            // Si la ventana no se hubiera podido crear, ya estaría cerrada.
            assert!(OPEN.load(SeqCst));
            toggle(2, 2, 5);
            sleep(Duration::from_millis(500));
            assert!(!OPEN.load(SeqCst));
        }
    }

    #[test]
    fn el_color_de_windows_va_al_reves() {
        assert_eq!(rgb(0x00D5_7B3A), (0x3A, 0x7B, 0xD5));
    }

    #[test]
    fn el_aumento_no_se_sale() {
        assert_eq!([step(2, true, 2, 5), step(5, true, 2, 5), step(3, false, 2, 5), step(2, false, 2, 5)], [3, 5, 2, 2]);
    }
}
