//! Un solo Zasbar abierto por carpeta de datos: dos se pisarían lo guardado.

use windows::{
    core::HSTRING,
    Win32::{
        Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, WAIT_OBJECT_0},
        System::Threading::{CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE, INFINITE},
    },
};

/// Falso si ya hay otro con ese nombre. La marca dura lo que el proceso: no se cierra.
pub fn only_one(name: &str) -> bool {
    // Los nombres de estas marcas no admiten barras invertidas.
    let name = HSTRING::from(name.replace('\\', "/"));
    unsafe { CreateMutexW(None, false, &name).is_ok() && GetLastError() != ERROR_ALREADY_EXISTS }
}

/// Lo que se le puede pedir desde fuera al Zasbar abierto.
pub const OPEN: &str = "open";
pub const MAGNIFIER: &str = "magnifier";

/// El nombre del aviso, uno por carpeta de datos como la instancia única.
pub fn event(what: &str) -> String {
    format!("zasbar {what} {}", std::env::var("LOCALAPPDATA").unwrap_or_default()).replace('\\', "/")
}

/// Llama a `run` en otro hilo cada vez que alguien da el aviso.
pub fn listen(name: &str, run: impl Fn() + Send + 'static) {
    let Ok(event) = (unsafe { CreateEventW(None, false, false, &HSTRING::from(name)) }) else { return };
    // Las asas no se pueden pasar de hilo: viaja su número.
    let event = event.0 as isize;
    std::thread::spawn(move || {
        let event = windows::Win32::Foundation::HANDLE(event as _);
        while unsafe { WaitForSingleObject(event, INFINITE) } == WAIT_OBJECT_0 {
            run();
        }
    });
}

/// Falso si nadie escucha ese aviso.
pub fn signal(name: &str) -> bool {
    unsafe {
        let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, &HSTRING::from(name)) else { return false };
        let done = SetEvent(event).is_ok();
        let _ = CloseHandle(event);
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_aviso_llega_a_quien_escucha() {
        let name = format!("zasbar-test aviso {}", std::process::id());
        assert!(!signal(&name));
        let (send, heard) = std::sync::mpsc::channel();
        listen(&name, move || send.send(()).unwrap());
        assert!(signal(&name));
        assert!(heard.recv_timeout(std::time::Duration::from_secs(5)).is_ok());
    }

    #[test]
    fn el_segundo_no_entra() {
        let name = format!(r"zasbar-test\{}", std::process::id());
        assert!(only_one(&name));
        assert!(!only_one(&name));
    }
}
