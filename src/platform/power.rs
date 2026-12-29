//! Apagar, reiniciar e hibernar, con el `shutdown.exe` que trae Windows.

use super::shell;
use std::{os::windows::process::CommandExt, process::Command};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Sin `/f`: las apps con trabajo sin guardar pueden frenar el apagado. Devuelve si Windows aceptó.
pub fn shutdown(args: &[&str]) -> bool {
    Command::new(shell::system(r"System32\shutdown.exe"))
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .is_ok_and(|status| status.success())
}
