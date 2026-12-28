//! Gancho de teclado para las combinaciones con la tecla Windows (como Win + .), que
//! Windows se queda y no se pueden registrar como atajo normal.

use super::{
    keyboard::{self, Chord},
    window,
};
use std::cell::{Cell, RefCell};
use windows::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

type Handler = Box<dyn Fn(Chord) -> bool>;

thread_local! {
    static HANDLER: RefCell<Option<Handler>> = const { RefCell::new(None) };
    /// Tecla que nos quedamos y sigue pulsada: sus repeticiones no cuentan.
    static HELD: Cell<u16> = const { Cell::new(0) };
}

/// `handler` recibe cada tecla pulsada junto a Win y devuelve `true` si se la queda.
/// Hay que llamarlo desde el hilo que atiende mensajes.
pub fn install(handler: impl Fn(Chord) -> bool + 'static) -> bool {
    HANDLER.with(|h| *h.borrow_mut() = Some(Box::new(handler)));
    unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0).is_ok() }
}

unsafe extern "system" fn hook(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && matches!(message.0 as u32, WM_KEYUP | WM_SYSKEYUP) {
        let vk = unsafe { (*(data.0 as *const KBDLLHOOKSTRUCT)).vkCode } as u16;
        if HELD.get() == vk {
            HELD.set(0);
        }
    }
    if code == HC_ACTION as i32 && matches!(message.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
        let vk = unsafe { (*(data.0 as *const KBDLLHOOKSTRUCT)).vkCode } as u16;
        let down = |vk: VIRTUAL_KEY| unsafe { GetAsyncKeyState(vk.0.into()) < 0 };
        let win = down(VK_LWIN) || down(VK_RWIN);
        if win && HELD.get() == vk {
            return LRESULT(1);
        }
        if let (true, Some(key)) = (win, keyboard::name(vk)) {
            let chord = Chord {
                ctrl: down(VK_CONTROL),
                alt: down(VK_MENU),
                shift: down(VK_SHIFT),
                win,
                key: Some(key),
            };
            if HANDLER.with(|h| h.borrow().as_ref().is_some_and(|h| h(chord))) {
                HELD.set(vk);
                window::tap_unused_key();
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, message, data) }
}
