use windows::Win32::{
    Foundation::HWND,
    Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

/// Esquinas redondeadas, sin botón en la barra de tareas y en primer plano.
pub fn present(hwnd: isize) {
    let hwnd = HWND(hwnd as _);
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_TOOLWINDOW.0 as isize);
        // En Windows 10 no existe; la ventana se queda con esquinas rectas.
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const corner).cast(),
            size_of_val(&corner) as u32,
        );
        // Tras un atajo del gancho de teclado, Windows puede negar el primer plano a quien no
        // haya generado la última pulsación.
        if !SetForegroundWindow(hwnd).as_bool() || GetForegroundWindow() != hwnd {
            tap_unused_key();
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

/// Una tecla sin uso, generada por nosotros. Con Win pulsada evita además que al soltarla
/// se abra Inicio.
pub fn tap_unused_key() {
    let key = |flags| key(VIRTUAL_KEY(0xE8), 0, flags);
    let inputs = [key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)];
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
}

/// Ventana en primer plano, para devolverle el foco al pegar.
pub fn foreground() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

fn key(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, ..Default::default() },
        },
    }
}

/// Vuelve a `hwnd` y le envía las pulsaciones. Si no recupera el foco no envía nada.
fn send_to(hwnd: isize, inputs: &[INPUT]) {
    let target = HWND(hwnd as _);
    unsafe {
        let _ = SetForegroundWindow(target);
        if GetForegroundWindow() == target {
            SendInput(inputs, size_of::<INPUT>() as i32);
        }
    }
}

/// Vuelve a `hwnd` y envía Ctrl+V.
pub fn paste_into(hwnd: isize) {
    let none = KEYBD_EVENT_FLAGS(0);
    send_to(
        hwnd,
        &[
            key(VK_CONTROL, 0, none),
            key(VK_V, 0, none),
            key(VK_V, 0, KEYEVENTF_KEYUP),
            key(VK_CONTROL, 0, KEYEVENTF_KEYUP),
        ],
    );
}

/// Vuelve a `hwnd` y escribe `text`, sin pasar por el portapapeles.
pub fn type_into(hwnd: isize, text: &str) {
    let inputs: Vec<INPUT> = text
        .encode_utf16()
        .flat_map(|unit| {
            [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP].map(|f| key(VIRTUAL_KEY(0), unit, f))
        })
        .collect();
    send_to(hwnd, &inputs);
}

pub fn we_have_focus() -> bool {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
    pid == std::process::id()
}
