//! Índice propio, por nombre, de las carpetas elegidas (`carpetas.txt`), sin lo excluido
//! (`exclusiones.txt`).

use super::i18n::tr;
use super::{
    data_file, matching::Query, read_data, settings::Settings, usage::Usage, write_data, Feature, Hint,
    Item, Outcome,
};
use crate::platform::shell;
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

const MAX_RESULTS: usize = 8;
const FRESH: Duration = Duration::from_secs(60);
/// Lo que se excluye si el usuario no ha cambiado la lista.
const DEFAULT_IGNORED: [&str; 9] =
    ["node_modules", "target", "AppData", "cache", "caches", "tmp", "temp", "*.tmp", "*.temp"];

/// Los nombres van seguidos en un solo texto y cada carpeta se guarda una vez.
#[derive(Default)]
struct Index {
    dirs: Vec<PathBuf>,
    names: String,
    /// (carpeta, inicio en `names`, longitud)
    entries: Vec<(u32, u32, u32)>,
}

impl Index {
    fn name(&self, &(_, start, len): &(u32, u32, u32)) -> &str {
        &self.names[start as usize..(start + len) as usize]
    }
}

#[derive(Default)]
pub struct Files {
    index: Arc<Mutex<Index>>,
    scanning: Arc<AtomicBool>,
    scanned: Arc<Mutex<Option<Instant>>>,
    /// Ya hay un índice completo que consultar.
    ready: Arc<AtomicBool>,
    usage: Arc<Usage>,
    settings: Arc<Settings>,
    /// Carpetas y exclusiones: se leen del disco una vez, hasta que se cambian desde aquí.
    chosen: Arc<Mutex<Option<Chosen>>>,
}

type Chosen = (Vec<PathBuf>, Vec<String>);

fn chosen(cache: &Mutex<Option<Chosen>>) -> Chosen {
    cache.lock().unwrap().get_or_insert_with(|| (roots(), ignored())).clone()
}

impl Files {
    pub fn new(usage: Arc<Usage>, settings: Arc<Settings>) -> Self {
        Self { usage, settings, ..Self::default() }
    }

    /// Reindexa en segundo plano si el índice tiene más de un minuto.
    // shortcut: recorre todo cada vez y los cambios se ven al volver a abrir; vigilar las
    // carpetas (ReadDirectoryChangesW) si con discos grandes se nota.
    pub fn refresh(&self) {
        let fresh = self.scanned.lock().unwrap().is_some_and(|t| t.elapsed() < FRESH);
        if fresh || self.scanning.swap(true, Ordering::SeqCst) {
            return;
        }
        let (index, scanning) = (self.index.clone(), self.scanning.clone());
        let (scanned, ready) = (self.scanned.clone(), self.ready.clone());
        let (settings, cache) = (self.settings.clone(), self.chosen.clone());
        std::thread::spawn(move || {
            let wanted = || (chosen(&cache), settings.get().include_hidden);
            let used = wanted();
            let new = scan(&used.0 .0, &used.0 .1, used.1);
            *index.lock().unwrap() = new;
            ready.store(true, Ordering::SeqCst);
            // Si los ajustes cambiaron mientras tanto, se repetirá al volver a abrir.
            *scanned.lock().unwrap() = (wanted() == used).then(Instant::now);
            scanning.store(false, Ordering::SeqCst);
        });
    }

    /// Tras cambiar carpetas, exclusiones u ocultos.
    pub fn rescan(&self) {
        *self.scanned.lock().unwrap() = None;
        self.refresh();
    }

    /// Libera el índice cuando la búsqueda está desactivada.
    pub fn unload(&self) {
        *self.index.lock().unwrap() = Index::default();
        *self.scanned.lock().unwrap() = None;
        self.ready.store(false, Ordering::SeqCst);
    }

    /// Todavía no hay nada que buscar.
    pub fn first_scan_pending(&self) -> bool {
        !self.ready.load(Ordering::SeqCst)
    }

    pub fn status(&self) -> String {
        if self.scanning.load(Ordering::SeqCst) {
            tr("Indexing…").into()
        } else {
            tr("{} items indexed").replace("{}", &self.index.lock().unwrap().entries.len().to_string())
        }
    }

    pub fn folders(&self) -> Vec<PathBuf> {
        chosen(&self.chosen).0
    }

    pub fn set_folders(&self, folders: &[PathBuf]) {
        let lines: Vec<_> = folders.iter().map(|f| f.display().to_string()).collect();
        if let Some(file) = data_file("carpetas.txt") {
            write_data(&file, &lines.join("\r\n"));
        }
        *self.chosen.lock().unwrap() = None;
        self.rescan();
    }

    pub fn ignored(&self) -> Vec<String> {
        chosen(&self.chosen).1
    }

    pub fn set_ignored(&self, patterns: &[String]) {
        if let Some(file) = data_file("exclusiones.txt") {
            write_data(&file, &patterns.join("\r\n"));
        }
        *self.chosen.lock().unwrap() = None;
        self.rescan();
    }
}

impl Feature for Files {
    fn placeholder(&self) -> &'static str {
        tr("Search files…")
    }

    fn hints(&self) -> Vec<Hint> {
        vec![(tr("Open"), "↵"), (tr("Close"), "Esc")]
    }

    fn opened(&self) {
        self.refresh();
    }

    fn search(&self, query: &str) -> Vec<Item> {
        search(&self.index.lock().unwrap(), query, &self.usage)
    }

    fn run(&self, id: &str) -> Outcome {
        if shell::open_path(Path::new(id)) {
            self.usage.hit(id);
            Outcome::Close
        } else {
            Outcome::Stay
        }
    }
}

fn lines(text: &str) -> Vec<&str> {
    text.trim_start_matches('\u{feff}').lines().map(str::trim).filter(|l| !l.is_empty()).collect()
}

/// Sin configurar, la carpeta del usuario.
fn roots() -> Vec<PathBuf> {
    let file = data_file("carpetas.txt");
    let exists = file.as_ref().is_some_and(|f| f.exists());
    let (text, _) = read_data(file);
    let chosen: Vec<PathBuf> = lines(&text).into_iter().map(PathBuf::from).collect();
    // La versión anterior guardaba sola estas tres: cuentan como sin configurar.
    if !exists || chosen == shell::user_folders() {
        shell::user_profile().into_iter().collect()
    } else {
        chosen
    }
}

fn ignored() -> Vec<String> {
    let file = data_file("exclusiones.txt");
    if file.as_ref().is_some_and(|f| f.exists()) {
        lines(&read_data(file).0).into_iter().map(String::from).collect()
    } else {
        DEFAULT_IGNORED.map(String::from).to_vec()
    }
}

/// Un patrón es un nombre exacto o `*.extensión`, sin distinguir mayúsculas.
fn matches(pattern: &str, name: &str) -> bool {
    match pattern.strip_prefix('*') {
        Some(end) => {
            let (name, end) = (name.as_bytes(), end.as_bytes());
            name.len() >= end.len() && name[name.len() - end.len()..].eq_ignore_ascii_case(end)
        }
        None => name.eq_ignore_ascii_case(pattern),
    }
}

/// Recorre las carpetas sin seguir enlaces (evita bucles).
fn scan(roots: &[PathBuf], ignored: &[String], include_hidden: bool) -> Index {
    let mut index = Index::default();
    // Una carpeta dentro de otra ya elegida no se recorre dos veces.
    let mut pending: Vec<PathBuf> = roots
        .iter()
        .filter(|r| !roots.iter().any(|other| other != *r && r.starts_with(other)))
        .cloned()
        .collect();
    while let Some(dir) = pending.pop() {
        let Ok(children) = fs::read_dir(&dir) else { continue };
        let id = index.dirs.len() as u32;
        index.dirs.push(dir);
        for child in children.flatten() {
            let Ok(kind) = child.file_type() else { continue };
            let name = child.file_name().to_string_lossy().into_owned();
            if kind.is_symlink()
                || ignored.iter().any(|p| matches(p, &name))
                || is_hidden(&child, &name, include_hidden)
            {
                continue;
            }
            if kind.is_dir() {
                pending.push(child.path());
            }
            index.entries.push((id, index.names.len() as u32, name.len() as u32));
            index.names.push_str(&name);
        }
    }
    index.entries.shrink_to_fit();
    index.names.shrink_to_fit();
    index.dirs.shrink_to_fit();
    index
}

/// Los archivos de sistema no salen nunca.
fn is_hidden(entry: &fs::DirEntry, name: &str, include_hidden: bool) -> bool {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 0x2;
    const SYSTEM: u32 = 0x4;
    let skipped = if include_hidden { SYSTEM } else { HIDDEN | SYSTEM };
    (!include_hidden && name.starts_with('.'))
        || entry.metadata().is_ok_and(|m| m.file_attributes() & skipped != 0)
}

/// Deben aparecer todas las palabras. Primero las mejores coincidencias y, a igualdad,
/// los nombres más cortos.
fn search(index: &Index, query: &str, usage: &Usage) -> Vec<Item> {
    let query = Query::new(query);
    if query.is_empty() {
        return Vec::new();
    }
    // La ruta completa solo se construye para lo que se ha abierto alguna vez.
    let used: HashSet<String> = usage.file_names();
    let path = |entry: &(u32, u32, u32)| {
        index.dirs[entry.0 as usize].join(index.name(entry)).display().to_string()
    };
    // Puntuar es lo que cuesta: se reparte entre los núcleos para no frenar lo que se escribe.
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let part = index.entries.len().div_ceil(cores).max(10_000);
    let score = |entry: &(u32, u32, u32)| {
        let name = index.name(entry);
        query.may_match(name).then(|| query.score(name, false)).flatten()
    };
    let scored: Vec<_> = std::thread::scope(|scope| {
        let workers: Vec<_> = index
            .entries
            .chunks(part)
            .map(|chunk| scope.spawn(|| chunk.iter().filter_map(|entry| Some((score(entry)?, entry))).collect::<Vec<_>>()))
            .collect();
        workers.into_iter().flat_map(|w| w.join().unwrap_or_default()).collect()
    });
    let mut hits: Vec<_> = scored
        .into_iter()
        .map(|(tier, entry)| {
            let name = index.name(entry);
            let id = if used.contains(name) { path(entry) } else { String::new() };
            (usage.rank(tier, &id), name.len(), entry)
        })
        .collect();
    if hits.len() > MAX_RESULTS {
        hits.select_nth_unstable(MAX_RESULTS);
        hits.truncate(MAX_RESULTS);
    }
    hits.sort();
    hits.into_iter()
        .map(|(_, _, entry)| {
            let id = path(entry);
            Item { glyph: None, done: None,
                title: index.name(entry).into(),
                detail: index.dirs[entry.0 as usize].display().to_string(),
                code: String::new(), expression: None,
                icon: Some(id.clone()),
                id,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexa_y_busca() {
        let root = std::env::temp_dir().join(format!("lanzador-test-{}", std::process::id()));
        for file in [
            "sub/Informe anual.pdf",
            "informe.txt",
            "Node_Modules/informe.js",
            "informe.TMP",
            ".claude.json",
        ] {
            let path = root.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
        let ignored = DEFAULT_IGNORED.map(String::from);
        let roots = [root.clone(), root.join("sub")];
        let index = scan(&roots, &ignored, false);
        let with_hidden = scan(&roots, &ignored, true);
        fs::remove_dir_all(&root).unwrap();

        let usage = Usage::default();
        let titles = |index: &Index, q| {
            search(index, q, &usage).into_iter().map(|i| i.title).collect::<Vec<_>>()
        };
        assert_eq!(titles(&index, "INFORME"), ["informe.txt", "Informe anual.pdf"]);
        assert_eq!(titles(&index, "anual inf"), ["Informe anual.pdf"]);
        assert!(titles(&index, "  ").is_empty());
        assert!(titles(&index, "claude").is_empty());
        assert_eq!(titles(&with_hidden, "claude"), [".claude.json"]);
    }
}
