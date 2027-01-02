//! Mover y redimensionar las ventanas de otros programas.

use windows::{
    core::{BOOL, PWSTR},
    Win32::{
        Foundation::{CloseHandle, ERROR_SUCCESS, HWND, LPARAM, RECT},
        Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS},
        Storage::{EnhancedStorage::PKEY_AppUserModel_ID, Packaging::Appx::GetApplicationUserModelId},
        System::{
            Com::{CoTaskMemFree, StructuredStorage::PropVariantToStringAlloc},
            Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION},
        },
        UI::{Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow}, WindowsAndMessaging::*},
    },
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
    /// Su `frame` está entonces fuera de la pantalla: no sirve para devolverla.
    pub minimized: bool,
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
        Some(Snapshot { frame: frame(window)?.1, maximized: IsZoomed(window).as_bool(), minimized: IsIconic(window).as_bool() })
    }
}

/// Una ventana de las que se ven en la barra de tareas.
pub struct Open {
    pub hwnd: isize,
    /// Ruta del ejecutable o, en las apps empaquetadas, su identificador.
    pub app: String,
    pub minimized: bool,
}

/// Las ventanas abiertas, de la de delante a la del fondo.
pub fn list() -> Vec<Open> {
    unsafe extern "system" fn collect(window: HWND, list: LPARAM) -> BOOL {
        let hwnd = window.0 as isize;
        let style = GetWindowLongPtrW(window, GWL_STYLE) as u32;
        let tool = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0;
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        // Sin las de otros escritorios, las auxiliares ni las pantallas de carga.
        if !tool && cloaked == 0 && style & (WS_CAPTION.0 | WS_THICKFRAME.0) != 0 && !title(hwnd).is_empty() && snapshot(hwnd).is_some() {
            if let Some(app) = app_of(window) {
                (*(list.0 as *mut Vec<Open>)).push(Open { hwnd, app, minimized: IsIconic(window).as_bool() });
            }
        }
        true.into()
    }
    let mut list: Vec<Open> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&raw mut list as isize));
    }
    list
}

unsafe fn app_of(window: HWND) -> Option<String> {
    let mut pid = 0;
    GetWindowThreadProcessId(window, Some(&mut pid));
    let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
    let mut text = [0u16; 1024];
    let mut len = text.len() as u32;
    let path = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(text.as_mut_ptr()), &mut len)
        .ok()
        .map(|_| String::from_utf16_lossy(&text[..len as usize]));
    let mut len = text.len() as u32;
    let packaged = (GetApplicationUserModelId(process, &mut len, Some(PWSTR(text.as_mut_ptr()))) == ERROR_SUCCESS)
        .then(|| String::from_utf16_lossy(&text[..(len as usize).saturating_sub(1)]));
    let _ = CloseHandle(process);
    let path = path?;
    // Las de la Store comparten este proceso contenedor: la app la dice la propia ventana.
    if path.to_ascii_lowercase().ends_with("\\applicationframehost.exe") {
        return window_id(window);
    }
    Some(packaged.unwrap_or(path))
}

unsafe fn window_id(window: HWND) -> Option<String> {
    let store: IPropertyStore = SHGetPropertyStoreForWindow(window).ok()?;
    let value = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
    let raw = PropVariantToStringAlloc(&value).ok()?;
    let id = raw.to_string().ok();
    CoTaskMemFree(Some(raw.as_ptr().cast()));
    id.filter(|id| !id.is_empty())
}

/// Devuelve si la ha minimizado ahora: no si ya lo estaba o si Windows no deja.
pub fn minimize(hwnd: isize) -> bool {
    let window = HWND(hwnd as _);
    unsafe {
        if IsIconic(window).as_bool() {
            return false;
        }
        let _ = ShowWindow(window, SW_SHOWMINNOACTIVE);
        IsIconic(window).as_bool()
    }
}

/// La devuelve a como estaba; si ya no está minimizada, no la toca.
pub fn restore(hwnd: isize) {
    let window = HWND(hwnd as _);
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
    }
}

/// La trae delante de las demás, restaurándola si estaba minimizada.
pub fn raise(hwnd: isize) {
    let window = HWND(hwnd as _);
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        let _ = SetForegroundWindow(window);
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
