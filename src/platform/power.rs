//! Apagar, reiniciar e hibernar, con el `shutdown.exe` que trae Windows.

use std::{os::windows::process::CommandExt, path::PathBuf, process::Command};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Sin `/f`: las apps con trabajo sin guardar pueden frenar el apagado. Devuelve si Windows aceptó.
pub fn shutdown(args: &[&str]) -> bool {
    // Con la ruta completa, para no ejecutar otro `shutdown.exe` que haya por medio.
    let windows = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    Command::new(windows.join(r"System32\shutdown.exe"))
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .is_ok_and(|status| status.success())
}
