//! Saber si hay una versión más nueva publicada, e instalarla.

use crate::platform::{http, shell};

const HOST: &str = "github.com";
const RELEASES: &str = "/samuglz/zasbar/releases";

/// La página de la última versión.
pub fn page() -> String {
    format!("https://{HOST}{RELEASES}/latest")
}

/// `None` si no se ha podido preguntar; dentro, la versión nueva si la hay.
/// No se envía nada del usuario: GitHub redirige a la etiqueta de la última publicación.
pub fn check(current: &str) -> Option<Option<String>> {
    let location = http::redirect(HOST, &format!("{RELEASES}/latest"))?;
    Some(newer(&location, current))
}

fn parts(version: &str) -> Option<[u32; 3]> {
    let mut numbers = version.split('.').map(|n| n.parse().ok());
    let found = [numbers.next()??, numbers.next()??, numbers.next()??];
    numbers.next().is_none().then_some(found)
}

/// La versión de esa dirección (`…/tag/v1.2.3`) si es posterior a la actual. Solo se aceptan
/// tres números, porque acaban en el nombre de un archivo que se ejecuta.
fn newer(location: &str, current: &str) -> Option<String> {
    let found = parts(location.rsplit_once("/tag/v")?.1)?;
    (found > parts(current)?).then(|| format!("{}.{}.{}", found[0], found[1], found[2]))
}

/// Solo la copia instalada se puede actualizar sola.
pub fn can_install() -> bool {
    std::env::current_exe().is_ok_and(|exe| exe.with_file_name("unins000.exe").exists())
}

/// Descarga el instalador de esa versión y lo lanza: él cierra Zasbar y lo vuelve a abrir.
pub fn install(version: &str) -> bool {
    let name = format!("ZasbarSetup-{version}.exe");
    let Some(content) = http::download(HOST, &format!("{RELEASES}/download/v{version}/{name}")) else { return false };
    let file = std::env::temp_dir().join(name);
    std::fs::write(&file, content).is_ok() && shell::run_installer(&file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_avisa_de_una_version_posterior() {
        let at = |v: &str| format!("https://github.com/samuglz/zasbar/releases/tag/v{v}");
        assert_eq!(newer(&at("0.2.0"), "0.1.9"), Some("0.2.0".into()));
        assert_eq!(newer(&at("0.1.10"), "0.1.9"), Some("0.1.10".into()));
        assert_eq!(newer(&at("0.1.0"), "0.1.0"), None);
        assert_eq!(newer(&at("0.1.0"), "0.2.0"), None);
        assert_eq!(newer(&at("9.0.0/../x"), "0.1.0"), None);
        assert_eq!(newer(&at("1.0"), "0.1.0"), None);
        // Sin publicaciones, GitHub redirige a la lista.
        assert_eq!(newer("https://github.com/samuglz/zasbar/releases", "0.1.0"), None);
    }
}
