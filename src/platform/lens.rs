//! La lupa: una ventana redonda que sigue al cursor y amplía lo que tiene debajo. Los clics la
//! atraviesan. `Esc` la cierra y `Ctrl` + rueda cambia el aumento.

use std::sync::{
    atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::SeqCst},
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

/// La abre con ese aumento; si ya está abierta, la cierra.
pub fn toggle(zoom: u8, min: u8, max: u8) {
    if OPEN.swap(true, SeqCst) {
        CLOSE.store(true, SeqCst);
        return;
    }
    CLOSE.store(false, SeqCst);
    MIN.store(min, SeqCst);
    MAX.store(max, SeqCst);
    ZOOM.store(zoom.clamp(min, max), SeqCst);
    std::thread::spawn(|| {
        // Los ganchos van en su hilo: el ratón no puede esperar a que se dibuje.
        let (ready, started) = mpsc::channel();
        let hooks = std::thread::spawn(move || unsafe { listen(ready) });
        if started.recv().is_ok() {
            unsafe { draw() };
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
        let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(wheel), None, 0);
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

unsafe extern "system" fn wheel(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    unsafe {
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
unsafe fn draw() {
    unsafe {
        if !MagInitialize().as_bool() {
            return;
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
            follow(window, side, line, inner);
            let _ = DestroyWindow(window);
        }
        let _ = MagUninitialize();
    }
}

/// Mueve la lupa con el cursor en cada refresco de la pantalla hasta que se pida cerrar.
unsafe fn follow(window: HWND, side: i32, line: i32, inner: i32) {
    unsafe {
        let _ = SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA);
        SetWindowRgn(window, Some(CreateEllipticRgn(0, 0, side, side)), true);
        let Ok(lens) = CreateWindowExW(Default::default(), WC_MAGNIFIERW, w!(""), WS_CHILD | WS_VISIBLE, line, line, inner, inner, Some(window), None, None, None) else { return };
        SetWindowRgn(lens, Some(CreateEllipticRgn(0, 0, inner, inner)), true);
        let mut skip = [window];
        if !MagSetWindowFilterList(lens, MW_FILTERMODE_EXCLUDE, 1, skip.as_mut_ptr()).as_bool() {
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
    fn el_aumento_no_se_sale() {
        assert_eq!([step(2, true, 2, 5), step(5, true, 2, 5), step(3, false, 2, 5), step(2, false, 2, 5)], [3, 5, 2, 2]);
    }
}
