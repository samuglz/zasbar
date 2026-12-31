//! Apagar, reiniciar e hibernar (con el `shutdown.exe` que trae Windows), bloquear y suspender.

use super::shell;
use std::{os::windows::process::CommandExt, process::Command};
use windows::{
    core::w,
    Win32::{
        Foundation::{CloseHandle, HANDLE, LUID},
        Security::{AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES},
        System::{
            Power::{IsPwrSuspendAllowed, SetSuspendState},
            Shutdown::LockWorkStation,
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
    },
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Sin `/f`: las apps con trabajo sin guardar pueden frenar el apagado. Devuelve si Windows aceptó.
pub fn shutdown(args: &[&str]) -> bool {
    Command::new(shell::system(r"System32\shutdown.exe"))
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .is_ok_and(|status| status.success())
}

pub fn lock() -> bool {
    unsafe { LockWorkStation().is_ok() }
}

/// Devuelve si el equipo admite suspenderse. La llamada no vuelve hasta que se despierta, así que
/// va en su propio hilo.
pub fn sleep() -> bool {
    let allowed = unsafe { IsPwrSuspendAllowed() };
    if allowed {
        std::thread::spawn(|| unsafe {
            allow_shutdown();
            let _ = SetSuspendState(false, false, false);
        });
    }
    allowed
}

/// Suspender pide un privilegio que el usuario tiene, pero apagado.
unsafe fn allow_shutdown() {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES, &mut token).is_err() {
            return;
        }
        let mut id = LUID::default();
        if LookupPrivilegeValueW(None, w!("SeShutdownPrivilege"), &mut id).is_ok() {
            let wanted = TOKEN_PRIVILEGES { PrivilegeCount: 1, Privileges: [LUID_AND_ATTRIBUTES { Luid: id, Attributes: SE_PRIVILEGE_ENABLED }] };
            let _ = AdjustTokenPrivileges(token, false, Some(&wanted), 0, None, None);
        }
        let _ = CloseHandle(token);
    }
}
