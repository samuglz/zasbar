//! Ajustes del usuario, en `config.txt` (una línea `clave=valor` por ajuste).

use super::magnifier::ZOOMS;
use super::{data_file, read_data, write_data};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
};

#[derive(Clone, Debug, PartialEq)]
pub struct Values {
    /// Atajos como `Alt+Shift+Space`. El del portapapeles puede estar vacío.
    pub open_shortcut: String,
    pub clipboard_shortcut: String,
    pub calculator: bool,
    /// Píxeles que mide 1 rem o 1 em.
    pub rem_px: f64,
    pub files: bool,
    /// Ofrecer las páginas de Ajustes de Windows en el buscador.
    pub windows_pages: bool,
    /// Atajo que abre el panel de emojis; puede estar vacío.
    pub emoji_shortcut: String,
    /// Silenciar el micrófono y los altavoces; pueden estar vacíos.
    pub microphone_shortcut: String,
    pub speakers_shortcut: String,
    /// Apagar, reiniciar e hibernar; pueden estar vacíos.
    pub shutdown_shortcut: String,
    pub restart_shortcut: String,
    pub hibernate_shortcut: String,
    /// Bloquear, suspender y vaciar la papelera; pueden estar vacíos.
    pub lock_shortcut: String,
    pub sleep_shortcut: String,
    pub bin_shortcut: String,
    /// Abre el selector de color; puede estar vacío.
    pub picker_shortcut: String,
    /// Abre el panel Selector de color; puede estar vacío.
    pub colors_shortcut: String,
    /// Abre la lista de tareas; puede estar vacío.
    pub todo_shortcut: String,
    /// Abre el panel de ventanas; puede estar vacío.
    pub tiler_shortcut: String,
    /// Columnas y filas de la rejilla para dibujar una ventana: una de GRIDS.
    pub tiler_grid: (u8, u8),
    /// Que el selector de ventanas del panel ofrezca también las minimizadas.
    pub tiler_minimized: bool,
    /// Margen con la pantalla y entre ventanas, en puntos lógicos.
    pub screen_gap: u8,
    pub window_gap: u8,
    /// Atajo directo de cada comando de ventanas, por su id.
    pub window_shortcuts: BTreeMap<String, String>,
    /// Atajos de las acciones de `Action::EXTRA`, por su nombre en inglés.
    pub system_shortcuts: BTreeMap<String, String>,
    pub emoji_columns: u8,
    /// Abre y cierra la lupa; puede estar vacío.
    pub magnifier_shortcut: String,
    pub magnifier_zoom: u8,
    /// 0 amarillo, 1 a 5 de más claro a más oscuro.
    pub emoji_tone: u8,
    /// Abrir solo con la barra de búsqueda hasta que se escriba.
    pub compact: bool,
    /// Monitor en el que aparecer: `primary`, `mouse` o `window`.
    pub screen: String,
    /// `auto` (el de Windows), `dark` o `light`.
    pub theme: String,
    /// `auto` (el de Windows), `en` o `es`.
    pub language: String,
    /// Indexar también lo oculto y lo que empieza por punto.
    pub include_hidden: bool,
    /// Guardar en el historial lo que se copia.
    pub record_clipboard: bool,
    /// Preguntar a GitHub una vez al día si hay versión nueva.
    pub check_updates: bool,
}

impl Default for Values {
    fn default() -> Self {
        Self {
            open_shortcut: "Alt+Shift+Space".into(),
            clipboard_shortcut: "Alt+Shift+V".into(),
            calculator: true,
            rem_px: 16.0,
            files: true,
            windows_pages: true,
            emoji_shortcut: "Super+Period".into(),
            microphone_shortcut: String::new(),
            speakers_shortcut: String::new(),
            todo_shortcut: String::new(),
            tiler_shortcut: "Alt+Shift+W".into(),
            tiler_grid: (6, 4),
            tiler_minimized: false,
            screen_gap: 0,
            window_gap: 0,
            window_shortcuts: BTreeMap::new(),
            system_shortcuts: BTreeMap::new(),
            shutdown_shortcut: String::new(),
            restart_shortcut: String::new(),
            hibernate_shortcut: String::new(),
            lock_shortcut: String::new(),
            sleep_shortcut: String::new(),
            bin_shortcut: String::new(),
            picker_shortcut: String::new(),
            colors_shortcut: String::new(),
            emoji_columns: 8,
            magnifier_shortcut: String::new(),
            magnifier_zoom: 2,
            emoji_tone: 0,
            compact: false,
            screen: "primary".into(),
            theme: "auto".into(),
            language: "auto".into(),
            include_hidden: false,
            record_clipboard: true,
            check_updates: true,
        }
    }
}

/// Rejillas que se pueden elegir, en columnas y filas, de menos a más casillas.
/// Entre dos con las mismas, primero la que ya existía: ver `grid`.
pub const GRIDS: [(u8, u8); 18] = [
    (2, 2), (3, 2), (4, 2), (3, 3), (4, 3), (4, 4), (6, 3), (6, 4), (8, 4), (9, 4), (6, 6), (12, 4), (8, 6), (8, 8), (12, 6),
    (12, 8), (16, 8), (16, 10),
];

/// La guardada como «6x6». Las versiones anteriores guardaban solo el número de casillas.
fn grid(value: &str) -> Option<(u8, u8)> {
    GRIDS.into_iter().find(|&(columns, rows)| value == format!("{columns}x{rows}") || value.parse() == Ok(columns * rows))
}

/// Por defecto solo vive en memoria; `load` lo conserva entre arranques.
#[derive(Default)]
pub struct Settings {
    values: Mutex<Values>,
    file: Option<PathBuf>,
    /// Primer arranque sin confirmar: los cambios se quedan en memoria.
    pending: AtomicBool,
}

impl Settings {
    pub fn load() -> Self {
        Self::open(data_file("config.txt"))
    }

    /// Sin archivo todavía, es el primer arranque.
    fn open(file: Option<PathBuf>) -> Self {
        let first = file.as_ref().is_some_and(|f| !f.exists());
        let (text, file) = read_data(file);
        Self { values: Mutex::new(parse(&text)), file, pending: AtomicBool::new(first) }
    }

    pub fn pending(&self) -> bool {
        self.pending.load(Ordering::Relaxed)
    }

    /// Da por bueno el primer arranque y guarda.
    pub fn confirm(&self) {
        self.pending.store(false, Ordering::Relaxed);
        self.update(|_| {});
    }

    pub fn get(&self) -> Values {
        self.values.lock().unwrap().clone()
    }

    pub fn update(&self, change: impl FnOnce(&mut Values)) {
        let mut values = self.values.lock().unwrap();
        change(&mut values);
        if let Some(file) = self.file.as_ref().filter(|_| !self.pending()) {
            write_data(file, &serialize(&values));
        }
    }
}

/// Lo que falte o no se entienda se queda con su valor por defecto.
fn parse(text: &str) -> Values {
    let mut values = Values::default();
    for (key, value) in text.trim_start_matches('\u{feff}').lines().filter_map(|l| l.split_once('=')) {
        let value = value.trim();
        match key.trim() {
            "atajo_abrir" if !value.is_empty() => values.open_shortcut = value.into(),
            "atajo_portapapeles" => values.clipboard_shortcut = value.into(),
            "calculadora" => values.calculator = value != "no",
            "archivos" => values.files = value != "no",
            "paginas_windows" => values.windows_pages = value != "no",
            "atajo_emojis" => values.emoji_shortcut = value.into(),
            "atajo_micro" => values.microphone_shortcut = value.into(),
            "atajo_altavoces" => values.speakers_shortcut = value.into(),
            "atajo_tareas" => values.todo_shortcut = value.into(),
            "atajo_lupa" => values.magnifier_shortcut = value.into(),
            "aumentos_lupa" => values.magnifier_zoom = value.parse().ok().filter(|n| ZOOMS.contains(n)).unwrap_or(2),
            "atajo_ventanas" => values.tiler_shortcut = value.into(),
            "margen_pantalla" => values.screen_gap = value.parse().unwrap_or(0).min(32),
            "margen_ventanas" => values.window_gap = value.parse().unwrap_or(0).min(32),
            "casillas_ventanas" => values.tiler_grid = grid(value).unwrap_or((6, 4)),
            "ventanas_minimizadas" => values.tiler_minimized = value == "si",
            "atajo_apagar" => values.shutdown_shortcut = value.into(),
            "atajo_reiniciar" => values.restart_shortcut = value.into(),
            "atajo_hibernar" => values.hibernate_shortcut = value.into(),
            "atajo_bloquear" => values.lock_shortcut = value.into(),
            "atajo_suspender" => values.sleep_shortcut = value.into(),
            "atajo_papelera" => values.bin_shortcut = value.into(),
            "atajo_color" => values.picker_shortcut = value.into(),
            "atajo_selector" => values.colors_shortcut = value.into(),
            "compacto" => values.compact = value == "si",
            "tema" if !value.is_empty() => values.theme = value.into(),
            "monitor" if !value.is_empty() => values.screen = value.into(),
            "columnas_emojis" => values.emoji_columns = value.parse().unwrap_or(8).clamp(6, 10),
            "tono_emojis" => values.emoji_tone = value.parse().unwrap_or(0).min(5),
            "idioma" if !value.is_empty() => values.language = value.into(),
            "px_por_rem" => values.rem_px = pixels(value).unwrap_or(16.0),
            "ocultos" => values.include_hidden = value == "si",
            "guardar_portapapeles" => values.record_clipboard = value != "no",
            "buscar_actualizaciones" => values.check_updates = value != "no",
            key => {
                if let Some(command) = key.strip_prefix("atajo_ventana_").filter(|_| !value.is_empty()) {
                    values.window_shortcuts.insert(command.into(), value.into());
                }
                if let Some(action) = key.strip_prefix("atajo_sistema_").filter(|_| !value.is_empty()) {
                    values.system_shortcuts.insert(action.into(), value.into());
                }
            }
        }
    }
    values
}

/// Un tamaño en píxeles escrito por el usuario, con coma o punto.
pub fn pixels(text: &str) -> Option<f64> {
    let value: f64 = text.trim().replace(',', ".").parse().ok()?;
    (value > 0.0 && value <= 1000.0).then_some(value)
}

fn serialize(values: &Values) -> String {
    let yes = |on| if on { "si" } else { "no" };
    format!(
        "atajo_abrir={}\natajo_portapapeles={}\ncalculadora={}\narchivos={}\nguardar_portapapeles={}\nocultos={}\natajo_emojis={}\ncolumnas_emojis={}\ntono_emojis={}\nidioma={}\npx_por_rem={}\natajo_micro={}\natajo_altavoces={}\natajo_tareas={}\ntema={}\nmonitor={}\natajo_apagar={}\natajo_reiniciar={}\natajo_hibernar={}\ncompacto={}\natajo_ventanas={}\ncasillas_ventanas={}x{}\nmargen_pantalla={}\nmargen_ventanas={}\nbuscar_actualizaciones={}\nventanas_minimizadas={}\natajo_lupa={}\naumentos_lupa={}\natajo_bloquear={}\natajo_suspender={}\natajo_papelera={}\npaginas_windows={}\natajo_color={}\natajo_selector={}\n{}{}",
        values.open_shortcut,
        values.clipboard_shortcut,
        yes(values.calculator),
        yes(values.files),
        yes(values.record_clipboard),
        yes(values.include_hidden),
        values.emoji_shortcut,
        values.emoji_columns,
        values.emoji_tone,
        values.language,
        values.rem_px,
        values.microphone_shortcut,
        values.speakers_shortcut,
        values.todo_shortcut,
        values.theme,
        values.screen,
        values.shutdown_shortcut,
        values.restart_shortcut,
        values.hibernate_shortcut,
        yes(values.compact),
        values.tiler_shortcut,
        values.tiler_grid.0,
        values.tiler_grid.1,
        values.screen_gap,
        values.window_gap,
        yes(values.check_updates),
        yes(values.tiler_minimized),
        values.magnifier_shortcut,
        values.magnifier_zoom,
        values.lock_shortcut,
        values.sleep_shortcut,
        values.bin_shortcut,
        yes(values.windows_pages),
        values.picker_shortcut,
        values.colors_shortcut,
        values.window_shortcuts.iter().filter(|(_, keys)| !keys.is_empty()).map(|(id, keys)| format!("atajo_ventana_{id}={keys}\n")).collect::<String>(),
        values.system_shortcuts.iter().filter(|(_, keys)| !keys.is_empty()).map(|(name, keys)| format!("atajo_sistema_{name}={keys}\n")).collect::<String>(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_guarda_hasta_confirmar() {
        let file = std::env::temp_dir().join(format!("zasbar-primero-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let settings = Settings::open(Some(file.clone()));
        settings.update(|v| v.open_shortcut = "Ctrl+Space".into());
        assert!(settings.pending() && !file.exists());
        settings.confirm();
        let again = Settings::open(Some(file.clone()));
        std::fs::remove_file(&file).unwrap();
        assert!(!again.pending());
        assert_eq!(again.get().open_shortcut, "Ctrl+Space");
    }

    #[test]
    fn guarda_y_lee() {
        let values = Values {
            open_shortcut: "Ctrl+Space".into(),
            clipboard_shortcut: String::new(),
            calculator: false,
            rem_px: 10.5,
            windows_pages: false,
            files: true,
            include_hidden: true,
            compact: true,
            screen: "mouse".into(),
            theme: "light".into(),
            language: "es".into(),
            emoji_shortcut: "Alt+Shift+E".into(),
            microphone_shortcut: "Super+Shift+Q".into(),
            speakers_shortcut: "Ctrl+Alt+M".into(),
            todo_shortcut: "Alt+Shift+T".into(),
            tiler_shortcut: String::new(),
            tiler_grid: (6, 6),
            tiler_minimized: true,
            screen_gap: 8,
            window_gap: 4,
            window_shortcuts: [("left-half".to_string(), "Ctrl+Alt+Left".to_string())].into(),
            system_shortcuts: [("Volume Up".to_string(), "Ctrl+Alt+Up".to_string())].into(),
            emoji_columns: 6,
            magnifier_shortcut: "Alt+Shift+L".into(),
            magnifier_zoom: 4,
            shutdown_shortcut: "Ctrl+Alt+P".into(),
            restart_shortcut: "Ctrl+Alt+R".into(),
            hibernate_shortcut: "Ctrl+Alt+H".into(),
            lock_shortcut: "Ctrl+Alt+L".into(),
            sleep_shortcut: "Ctrl+Alt+S".into(),
            bin_shortcut: "Ctrl+Alt+B".into(),
            picker_shortcut: "Ctrl+Alt+C".into(),
            colors_shortcut: "Ctrl+Alt+K".into(),
            emoji_tone: 2,
            record_clipboard: false,
            check_updates: false,
        };
        assert_eq!(parse(&serialize(&values)), values);
        // Lo que guardaban las versiones anteriores: el número de casillas.
        assert_eq!(parse("casillas_ventanas=36").tiler_grid, (9, 4));
        assert_eq!(parse("casillas_ventanas=48").tiler_grid, (12, 4));
        assert_eq!(parse("casillas_ventanas=8x8").tiler_grid, (8, 8));
        assert_eq!(parse("casillas_ventanas=16x10").tiler_grid, (16, 10));
        assert_eq!(parse("casillas_ventanas=7").tiler_grid, (6, 4));
        assert_eq!(parse("casillas_ventanas=5x5").tiler_grid, (6, 4));
        assert_eq!(parse("aumentos_lupa=9").magnifier_zoom, 2);
        assert_eq!(parse("basura\natajo_abrir=\n"), Values::default());
    }
}
