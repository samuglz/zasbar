pub mod actions;
pub mod apps;
pub mod calculator;
pub mod clipboard;
pub mod color;
pub mod connector;
mod dates;
pub mod emoji;
pub mod extensions;
pub mod files;
pub mod grid;
pub mod i18n;
pub mod launcher;
pub mod magnifier;
pub mod layouts;
pub mod marks;
mod pages;
pub mod picker;
mod matching;
pub mod settings;
pub mod system;
pub mod tiler;
pub mod todo;
mod units;
pub mod update;
pub mod usage;

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

static SAVE_FAILED: AtomicBool = AtomicBool::new(false);

/// Si desde la última vez algo no se ha podido guardar, el aviso que hay que enseñar.
pub fn save_failure() -> Option<Notice> {
    SAVE_FAILED.swap(false, Ordering::Relaxed).then(|| Notice { glyph: '\u{E783}', text: i18n::tr("Could not save your data") })
}

/// Archivo dentro de la carpeta de datos del usuario.
fn data_file(name: &str) -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|dir| data_dir(Path::new(&dir)).join(name))
}

/// La carpeta `zasbar`, trayendo la de un nombre anterior. Si no se puede renombrar, se sigue
/// usando la antigua para no perder nada.
fn data_dir(base: &Path) -> PathBuf {
    let new = base.join("zasbar");
    if new.exists() {
        return new;
    }
    match ["zas", "lanzador"].map(|name| base.join(name)).into_iter().find(|old| old.exists()) {
        Some(old) if fs::rename(&old, &new).is_err() && !new.exists() => old,
        _ => new,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_temporal_es_propio_de_cada_proceso() {
        let dir = std::env::temp_dir().join(format!("zasbar-tmp-{}", std::process::id()));
        // El nombre que usaba antes, ocupado: otro proceso no debe poder estorbar.
        fs::create_dir_all(dir.join("tareas.tmp")).unwrap();
        write_data(&dir.join("tareas.txt"), "0 pan\n");
        assert_eq!(fs::read_to_string(dir.join("tareas.txt")).unwrap_or_default(), "0 pan\n");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn avisa_si_no_se_puede_guardar() {
        // La carpeta es en realidad un archivo: no hay donde escribir.
        let file = std::env::temp_dir().join(format!("zasbar-no-{}", std::process::id()));
        fs::write(&file, "").unwrap();
        write_data(&file.join("tareas.txt"), "0 pan\n");
        fs::remove_file(&file).unwrap();
        assert!(save_failure().is_some());
        assert!(save_failure().is_none());
    }

    #[test]
    fn trae_los_datos_de_la_carpeta_antigua() {
        let base = std::env::temp_dir().join(format!("zasbar-datos-{}", std::process::id()));
        for old in ["zas", "lanzador"] {
            fs::create_dir_all(base.join(old)).unwrap();
            fs::write(base.join(old).join("tareas.txt"), "0 pan\n").unwrap();

            let dir = data_dir(&base);
            assert_eq!(dir, base.join("zasbar"));
            assert_eq!(fs::read_to_string(dir.join("tareas.txt")).unwrap(), "0 pan\n");
            assert!(!base.join(old).exists());

            // Con las dos, manda la nueva.
            fs::create_dir_all(base.join(old)).unwrap();
            assert_eq!(data_dir(&base), base.join("zasbar"));
            fs::remove_dir_all(&base).unwrap();
        }
    }
}

/// Lee un archivo de datos. Devuelve también dónde guardar: en ninguna parte si existe pero
/// no se pudo leer, para no sobrescribirlo.
fn read_data(file: Option<PathBuf>) -> (String, Option<PathBuf>) {
    let (bytes, file) = read_bytes(file);
    (String::from_utf8_lossy(&bytes).into_owned(), file)
}

fn read_bytes(file: Option<PathBuf>) -> (Vec<u8>, Option<PathBuf>) {
    match file.as_ref().map(fs::read) {
        Some(Ok(bytes)) => (bytes, file),
        Some(Err(e)) if e.kind() != io::ErrorKind::NotFound => (Vec::new(), None),
        _ => (Vec::new(), file),
    }
}

/// Escribe en un temporal y lo renombra, para no dejar el archivo a medias.
fn write_data(file: &Path, content: impl AsRef<[u8]>) {
    // Con el número de proceso: la app y el conector guardan a la vez los mismos archivos.
    let temp = file.with_extension(format!("{}.tmp", std::process::id()));
    let result = file
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|_| fs::File::create(&temp))
        // Al disco antes de renombrar: un corte de luz no deja el archivo vacío.
        .and_then(|mut f| f.write_all(content.as_ref()).and_then(|_| f.sync_all()))
        .and_then(|_| fs::rename(&temp, file));
    if result.is_err() {
        SAVE_FAILED.store(true, Ordering::Relaxed);
    }
}

/// Qué hacer con la ventana tras ejecutar un resultado.
pub enum Outcome {
    Stay,
    Close,
    /// Cerrar y pegar en la ventana anterior.
    Paste,
    /// Cerrar y escribir este texto en la ventana anterior.
    Type(String),
    /// Volver a buscar sin cerrar; con `clear`, vaciando antes la caja.
    Refresh { clear: bool },
    /// Cerrar y mostrar un aviso flotante.
    Notify(Notice),
    /// Abrir la configuración por ese apartado.
    Configure(i32),
    /// Abrir el panel de ventanas.
    Tile,
    /// Cerrar y elegir un color de la pantalla.
    PickColor,
    /// Abrir el panel Selector de color.
    ColorPanel,
    /// Preguntar ahora si hay versión nueva, sin cerrar.
    CheckUpdates,
    /// Cerrar y aplicar este comando de ventanas a la anterior.
    Window(String),
    /// Abrir el panel de ventanas para poner nombre a la disposición actual.
    SaveLayout,
    /// Pedir permiso para activar esta extensión.
    Approve(String),
    /// Preguntar antes de hacerlo.
    Confirm(system::Action),
    /// Seguir en la ventana con otra utilidad.
    Switch(std::sync::Arc<dyn Feature>),
}

/// Aviso flotante: un icono y un texto ya traducido.
pub struct Notice {
    pub glyph: char,
    pub text: &'static str,
}

/// Delante de un `Item.icon` que es un archivo de imagen; no vale en una ruta de Windows.
pub const PICTURE: char = '*';

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub title: String,
    /// Cómo escribirlo en otras apps (`:heart:`); solo en emojis.
    pub code: String,
    /// Texto secundario, a la derecha.
    pub detail: String,
    /// Si es un cálculo, la operación: se muestra como tarjeta. En rejilla, la sección.
    pub expression: Option<String>,
    /// Nombre del shell (ruta o app) cuyo icono se muestra, si tiene; o una imagen (`PICTURE`).
    pub icon: Option<String>,
    /// En las tareas, si está hecha: separa las secciones y tacha el texto.
    pub done: Option<bool>,
    /// En los comandos, su icono (un símbolo de Segoe MDL2 Assets).
    pub glyph: Option<char>,
}

/// Una acción y sus teclas, separadas por espacios.
pub type Hint = (&'static str, &'static str);

/// Lo que una extensión enseña cuando no es la lista de su comando.
pub struct Page {
    /// Con el que se piden sus acciones.
    pub id: String,
    /// Cambia con cada vista.
    pub key: u32,
    pub title: String,
    pub content: Content,
}

pub enum Content {
    /// Una lista abierta desde otra: las filas de siempre, sin buscar en ella.
    List,
    Detail { blocks: Vec<extensions::markdown::Block>, status: String, failed: bool, sheet: Option<Sheet> },
    Form { fields: Vec<extensions::fields::Field>, submit: String, busy: bool, status: String, failed: bool },
}

/// La ficha de una extensión de la tienda: una cabecera y una columna de datos junto al texto.
pub struct Sheet {
    /// Lo que encabeza la ventana, en lugar del título de la ficha.
    pub section: &'static str,
    pub icon: Option<String>,
    pub subtitle: String,
    /// Título y valor de cada dato. Lo que la extensión pide va primero.
    pub facts: Vec<(String, String)>,
    /// Archivos de las capturas ya descargadas y comprobadas.
    pub shots: Vec<String>,
}

/// Qué hacer con un enlace de un detalle.
pub enum Link {
    Open,
    Ask(String),
    Ignore,
}

/// Cada utilidad recibe lo que escribes y devuelve resultados que se pueden ejecutar.
pub trait Feature: Send + Sync {
    fn placeholder(&self) -> &'static str;
    /// Acciones que se muestran al pie, la de Enter primero.
    fn hints(&self) -> Vec<Hint>;
    fn search(&self, query: &str) -> Vec<Item>;
    fn run(&self, id: &str) -> Outcome;
    /// Entradas del menú de un resultado; la primera, lo que hace Enter.
    fn actions(&self, _id: &str) -> Vec<actions::MenuAction> {
        Vec::new()
    }
    /// Cualquier entrada del menú que no sea `open`.
    fn act(&self, _id: &str, _key: &str) -> Outcome {
        Outcome::Stay
    }
    /// Título del grupo al que pertenece un resultado, si la lista va por grupos.
    fn heading(&self, _item: &Item, _query: &str) -> Option<&'static str> {
        None
    }
    /// Se llama cada vez que se abre la ventana.
    fn opened(&self) {}
    /// Sin nada escrito solo se ve la barra de búsqueda.
    fn compact(&self) -> bool {
        false
    }
    /// Los resultados se muestran en rejilla, por secciones.
    fn grid(&self) -> bool {
        false
    }
    /// Opciones del desplegable para acotar los resultados.
    fn filters(&self) -> Vec<&'static str> {
        Vec::new()
    }
    fn set_filter(&self, _n: usize) {}
    /// El texto de la caja, si no es fijo (el de una extensión).
    fn custom_placeholder(&self) -> Option<String> {
        None
    }
    /// Se llama al esconder la ventana o pasar a otra utilidad.
    fn closed(&self) {}
    fn page(&self) -> Option<Page> {
        None
    }
    /// Vuelve a la vista anterior; `false` si no hay.
    fn back(&self) -> bool {
        false
    }
    /// Envía el formulario que se está viendo.
    fn submit(&self, _values: serde_json::Map<String, serde_json::Value>) -> Outcome {
        Outcome::Stay
    }
    /// La extensión recién instalada que espera permiso; se entrega una vez.
    fn approval(&self) -> Option<String> {
        None
    }
    /// Ya no queda nada que enseñar: la ventana se cierra.
    fn finished(&self) -> bool {
        false
    }
    /// La utilidad que sustituye a esta en cuanto puede, sin pulsar nada.
    fn ready(&self) -> Option<std::sync::Arc<dyn Feature>> {
        None
    }
    fn link(&self, _url: &str) -> Link {
        Link::Ignore
    }
}
