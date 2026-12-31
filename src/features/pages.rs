//! Páginas de Ajustes de Windows: se abren desde el buscador con su dirección `ms-settings:`.

use super::{i18n::every, matching::{Query, WORD}};
use crate::platform::shell;

pub struct Page {
    /// Lo que va detrás de `ms-settings:`; también identifica a la página.
    pub id: &'static str,
    /// En inglés; se traduce al usarlo.
    pub name: &'static str,
}

/// Cuántas caben en una búsqueda sin tapar lo demás.
const MAX: usize = 4;

const fn page(id: &'static str, name: &'static str) -> Page {
    Page { id, name }
}

pub const PAGES: [Page; 30] = [
    page("display", "Display"),
    page("sound", "Sound"),
    page("apps-volume", "Volume Mixer"),
    page("nightlight", "Night Light"),
    page("network-wifi", "Wi-Fi"),
    page("bluetooth", "Bluetooth"),
    page("network-vpn", "VPN"),
    page("network-status", "Network & Internet"),
    page("network-mobilehotspot", "Mobile Hotspot"),
    page("storagesense", "Storage"),
    page("powersleep", "Power & Battery"),
    page("notifications", "Notifications"),
    page("about", "About This PC"),
    page("appsfeatures", "Installed Apps"),
    page("defaultapps", "Default Apps"),
    page("startupapps", "Startup Apps"),
    page("personalization-background", "Background"),
    page("colors", "Colors"),
    page("themes", "Themes"),
    page("taskbar", "Taskbar"),
    page("printers", "Printers & Scanners"),
    page("mousetouchpad", "Mouse"),
    page("keyboard", "Keyboard"),
    page("camera", "Cameras"),
    page("signinoptions", "Sign-in Options"),
    page("privacy", "Privacy & Security"),
    page("privacy-microphone", "Microphone Privacy"),
    page("dateandtime", "Date & Time"),
    page("regionlanguage", "Language & Region"),
    page("windowsupdate", "Windows Update"),
];

pub fn get(id: &str) -> Option<&'static Page> {
    PAGES.iter().find(|p| p.id == id)
}

/// Desde tres letras, y solo si empiezan una palabra del nombre en cualquier idioma: con letras
/// sueltas saldrían casi siempre.
pub fn search(query: &str) -> Vec<&'static Page> {
    if query.trim().chars().count() < 3 {
        return Vec::new();
    }
    let query = Query::new(query);
    let mut found: Vec<(u8, &Page)> = PAGES
        .iter()
        .filter_map(|p| Some((every(p.name).filter_map(|n| query.score(n, false)).min()?, p)))
        .filter(|(tier, _)| *tier <= WORD)
        .collect();
    found.sort_by_key(|(tier, _)| *tier);
    found.into_iter().take(MAX).map(|(_, p)| p).collect()
}

pub fn open(page: &Page) -> bool {
    shell::open_uri(&format!("ms-settings:{}", page.id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn se_encuentran_en_los_dos_idiomas_y_sin_letras_sueltas() {
        let ids = |query| search(query).into_iter().map(|p| p.id).collect::<Vec<_>>();
        assert_eq!(ids("blue"), ["bluetooth"]);
        assert_eq!(ids("raton"), ["mousetouchpad"]);
        assert_eq!(ids("mouse"), ["mousetouchpad"]);
        assert!(ids("so").is_empty());
        assert!(ids("ueto").is_empty());
        assert!(ids("pri").len() <= MAX);
    }

    #[test]
    fn ninguna_direccion_se_repite() {
        let ids: std::collections::HashSet<_> = PAGES.iter().map(|p| p.id).collect();
        assert_eq!(ids.len(), PAGES.len());
    }
}
