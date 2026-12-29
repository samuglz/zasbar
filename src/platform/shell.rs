use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{Storage::EnhancedStorage::PKEY_Link_TargetParsingPath, System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED}, UI::Shell::*, UI::WindowsAndMessaging::SW_SHOWNORMAL},
};

/// Un programa de Windows con su ruta completa, para no ejecutar otro con el mismo nombre que
/// haya junto a `zasbar.exe`.
pub fn system(program: &str) -> PathBuf {
    std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from).join(program)
}

fn explorer() -> Command {
    Command::new(system("explorer.exe"))
}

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
    explorer()
        .raw_arg(format!("\"{}\"", path.display()))
        .spawn()
        .is_ok()
}

// shortcut: Get-StartApps tarda ~1 s al arrancar y no ve apps nuevas hasta reiniciar;
// pasar a la API del shell (AppsFolder) si molesta.
pub fn start_apps() -> String {
    const SCRIPT: &str = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; \
        Get-StartApps | ForEach-Object { \"$($_.Name)`t$($_.AppID)\" }";
    Command::new(system(r"System32\WindowsPowerShell\v1.0\powershell.exe"))
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

/// Vía Explorer: la app lanzada no queda como hija del lanzador.
pub fn open_app(id: &str) -> bool {
    explorer()
        .arg(format!("shell:AppsFolder\\{id}"))
        .spawn()
        .is_ok()
}

/// El ejecutable de una app del menú Inicio. Las de la Store y los enlaces (juegos de Steam) no tienen.
pub fn app_path(id: &str) -> Option<PathBuf> {
    // Algunas (Android Studio) tienen la propia ruta como identificador.
    if Path::new(id).is_absolute() && Path::new(id).is_file() {
        return Some(id.into());
    }
    let name = HSTRING::from(format!("shell:AppsFolder\\{id}"));
    let path = unsafe {
        // Si el hilo ya usa COM, no hace nada.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let item: IShellItem2 = SHCreateItemFromParsingName(&name, None).ok()?;
        let raw = item.GetString(&PKEY_Link_TargetParsingPath).ok()?;
        let path = raw.to_string().ok();
        CoTaskMemFree(Some(raw.as_ptr().cast()));
        PathBuf::from(path?)
    };
    path.is_file().then_some(path)
}

/// Windows pide permiso (UAC) antes de abrirlo.
pub fn run_as_admin(path: &Path) -> bool {
    let file = HSTRING::from(path.as_os_str());
    let folder = HSTRING::from(path.parent().map(Path::as_os_str).unwrap_or_default());
    let result = unsafe { ShellExecuteW(None, w!("runas"), &file, PCWSTR::null(), &folder, SW_SHOWNORMAL) };
    // Por herencia de Windows 3.1, más de 32 es que ha ido bien.
    result.0 as usize > 32
}

/// Instalador de Inno Setup sin preguntas: cierra Zasbar, lo sustituye y lo abre.
pub fn run_installer(setup: &Path) -> bool {
    Command::new(setup).args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]).spawn().is_ok()
}

/// Abre la carpeta que lo contiene, con él seleccionado.
pub fn reveal(path: &Path) -> bool {
    explorer()
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn()
        .is_ok()
}

/// Una página del sistema, como `ms-settings:…`.
pub fn open_uri(uri: &str) -> bool {
    explorer().raw_arg(format!("\"{uri}\"")).spawn().is_ok()
}
