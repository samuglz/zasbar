use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};
use windows::{
    core::{w, HSTRING, PCSTR, PCWSTR, PSTR},
    Win32::{Storage::EnhancedStorage::PKEY_Link_TargetParsingPath, System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED}, UI::Shell::*, UI::WindowsAndMessaging::{CreatePopupMenu, DestroyMenu, SW_SHOWNORMAL}},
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

/// Las apps de la Tienda (Terminal, PowerShell 7) no tienen ruta: se busca «runas» en su menú
/// contextual, como hace Inicio. Con `run`, además lo ejecuta.
pub fn store_app_as_admin(id: &str, run: bool) -> bool {
    // Solo sus identificadores llevan «!».
    if !id.contains('!') {
        return false;
    }
    let name = HSTRING::from(format!("shell:AppsFolder\\{id}"));
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let item: windows::core::Result<IShellItem> = SHCreateItemFromParsingName(&name, None);
        let Ok(menu) = item.and_then(|i| i.BindToHandler::<_, IContextMenu>(None, &BHID_SFUIObject)) else { return false };
        let Ok(popup) = CreatePopupMenu() else { return false };
        // Devuelve cuántas órdenes ha puesto.
        let count = menu.QueryContextMenu(popup, 0, 1, 0x7FFF, CMF_NORMAL).0.max(0) as usize;
        let runas = (0..count).find(|&n| {
            let mut verb = [0u16; 64];
            menu.GetCommandString(n, GCS_VERBW, None, PSTR(verb.as_mut_ptr().cast()), verb.len() as u32).is_ok()
                && String::from_utf16_lossy(&verb).trim_end_matches('\0').eq_ignore_ascii_case("runas")
        });
        let done = runas.is_some_and(|n| {
            !run || {
                // Un número en lugar del nombre es la posición de la orden.
                let command = CMINVOKECOMMANDINFO { cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32, lpVerb: PCSTR(n as *const u8), nShow: SW_SHOWNORMAL.0, ..Default::default() };
                menu.InvokeCommand(&command).is_ok()
            }
        });
        let _ = DestroyMenu(popup);
        done
    }
}

/// Instalador de Inno Setup sin preguntas: cierra Zasbar, lo sustituye y lo abre.
pub fn run_installer(setup: &Path) -> bool {
    Command::new(setup).args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]).spawn().is_ok()
}

/// Lo mismo que el botón de la esquina de la barra de tareas.
pub fn show_desktop() -> bool {
    explorer().arg("shell:::{3080F90D-D7AD-11D9-BD98-0000947B0257}").spawn().is_ok()
}

pub fn open_recycle_bin() -> bool {
    explorer().arg("shell:RecycleBinFolder").spawn().is_ok()
}

/// Abre la carpeta que lo contiene, con él seleccionado.
pub fn reveal(path: &Path) -> bool {
    explorer()
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn()
        .is_ok()
}

/// Una página del sistema, como `ms-settings:…`, o una web.
pub fn open_uri(uri: &str) -> bool {
    // Explorer corta a partir de 260 caracteres (una dirección de inicio de sesión los pasa).
    // Solo webs: con otra cosa, ShellExecute podría ejecutar un archivo.
    if uri.len() >= 260 && (uri.starts_with("https://") || uri.starts_with("http://")) {
        let url = HSTRING::from(uri);
        let result = unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            ShellExecuteW(None, w!("open"), &url, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL)
        };
        return result.0 as usize > 32;
    }
    explorer().raw_arg(format!("\"{uri}\"")).spawn().is_ok()
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "depende de las apps instaladas"]
    fn la_terminal_de_la_tienda_se_puede_abrir_como_administrador() {
        // Solo pregunta: no abre nada.
        assert!(super::store_app_as_admin("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", false));
        assert!(!super::store_app_as_admin("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", false));
    }

    use std::io::{BufRead, BufReader, Write};

    #[test]
    #[ignore = "abre una pestaña en el navegador"]
    fn una_direccion_larga_llega_entera() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let path = format!("/?a={}&fin=1", "x".repeat(400));
        assert!(super::open_uri(&format!("http://{}{path}", listener.local_addr().unwrap())));
        let (mut stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK");
        assert_eq!(line, format!("GET {path} HTTP/1.1\r\n"));
    }
}
