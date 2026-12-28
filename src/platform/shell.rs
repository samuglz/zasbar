use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};
use windows::Win32::UI::Shell::*;

/// La carpeta del usuario actual.
pub fn user_profile() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(PathBuf::from)
}

/// Escritorio, Documentos y Descargas, estén donde estén (OneDrive incluido).
pub fn user_folders() -> Vec<PathBuf> {
    [FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads]
        .iter()
        .filter_map(|id| unsafe {
            let raw = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
            let path = raw.to_string().ok();
            windows::Win32::System::Com::CoTaskMemFree(Some(raw.as_ptr().cast()));
            path.map(PathBuf::from)
        })
        .collect()
}

/// Abre un archivo o carpeta con su programa predeterminado, también vía Explorer.
pub fn open_path(path: &Path) -> bool {
    // Entre comillas siempre: Explorer separa los argumentos por comas.
    Command::new("explorer.exe")
        .raw_arg(format!("\"{}\"", path.display()))
        .spawn()
        .is_ok()
}

// shortcut: Get-StartApps tarda ~1 s al arrancar y no ve apps nuevas hasta reiniciar;
// pasar a la API del shell (AppsFolder) si molesta.
pub fn start_apps() -> String {
    const SCRIPT: &str = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; \
        Get-StartApps | ForEach-Object { \"$($_.Name)`t$($_.AppID)\" }";
    Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

/// Vía Explorer: la app lanzada no queda como hija del lanzador.
pub fn open_app(id: &str) -> bool {
    Command::new("explorer.exe")
        .arg(format!("shell:AppsFolder\\{id}"))
        .spawn()
        .is_ok()
}

