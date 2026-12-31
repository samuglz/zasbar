use super::i18n::tr;
use super::{actions::{self, MenuAction}, data_file, read_data, write_data, Feature, Hint, Item, Outcome};
use crate::platform::clipboard;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU32, Ordering},
        Mutex,
    },
};

const MAX_ENTRIES: usize = 200;
/// Textos mayores no se guardan, para acotar la memoria.
const MAX_BYTES: usize = 50_000;
/// Tope de todo el historial junto: la memoria de Zasbar no llega a 20 MB.
const MAX_TOTAL: usize = 2_000_000;
const MAX_RESULTS: usize = 8;
const TITLE_CHARS: usize = 90;

/// Historial de texto, del más reciente al más antiguo.
pub struct Clipboard {
    entries: Mutex<Vec<String>>,
    // shortcut: se guarda sin cifrar en el perfil del usuario; cifrar con DPAPI si hace falta.
    file: Option<PathBuf>,
    seen: AtomicU32,
}

impl Clipboard {
    pub fn load() -> Self {
        let (text, file) = read_data(data_file("portapapeles.dat"));
        let entries = parse(&text);
        Self { entries: Mutex::new(entries), file, seen: AtomicU32::new(0) }
    }

    /// Recoge lo último copiado. Llamar periódicamente.
    pub fn poll(&self) {
        let now = clipboard::sequence();
        if now == self.seen.load(Ordering::Relaxed) {
            return;
        }
        let Some(text) = clipboard::read_text() else { return };
        self.seen.store(now, Ordering::Relaxed);
        if let Some(text) = text {
            let mut entries = self.entries.lock().unwrap();
            if add(&mut entries, text) {
                self.save(&entries);
            }
        }
    }

    /// Da por visto lo que hay copiado, sin guardarlo.
    pub fn skip(&self) {
        self.seen.store(clipboard::sequence(), Ordering::Relaxed);
    }

    pub fn clear(&self) {
        let mut entries = self.entries.lock().unwrap();
        entries.clear();
        self.save(&entries);
    }

    fn save(&self, entries: &[String]) {
        if let Some(file) = &self.file {
            write_data(file, &entries.join("\0"));
        }
    }
}

impl Feature for Clipboard {
    fn placeholder(&self) -> &'static str {
        tr("Search the clipboard…")
    }

    fn hints(&self) -> Vec<Hint> {
        vec![(tr("Paste"), "↵"), (tr("Delete"), tr("⇧ Del")), (tr("Close"), "Esc")]
    }

    fn search(&self, query: &str) -> Vec<Item> {
        search(&self.entries.lock().unwrap(), query)
    }

    fn run(&self, id: &str) -> Outcome {
        if clipboard::write_text(id) {
            Outcome::Paste
        } else {
            Outcome::Stay
        }
    }

    fn actions(&self, _id: &str) -> Vec<MenuAction> {
        vec![
            actions::open(tr("Paste")),
            actions::action(1, "copy", tr("Copy"), ""),
            actions::delete(tr("Delete this text from the history?")),
        ]
    }

    fn act(&self, id: &str, key: &str) -> Outcome {
        match key {
            "copy" => actions::copy(id),
            "delete" => {
                let mut entries = self.entries.lock().unwrap();
                entries.retain(|e| e != id);
                self.save(&entries);
                Outcome::Refresh { clear: false }
            }
            _ => Outcome::Stay,
        }
    }
}

fn parse(data: &str) -> Vec<String> {
    // El texto del portapapeles nunca contiene NUL, así que sirve de separador.
    let mut entries = data.split('\0').filter(|e| !e.is_empty()).map(String::from).collect();
    trim(&mut entries);
    entries
}

/// Quita los más antiguos hasta que caben, en número y en tamaño.
fn trim(entries: &mut Vec<String>) {
    let mut total = 0;
    let fit = entries.iter().take_while(|e| {
        total += e.len();
        total <= MAX_TOTAL
    });
    let fit = fit.count();
    entries.truncate(fit.min(MAX_ENTRIES));
}

/// Pone `text` el primero, sin duplicados. Devuelve `false` si no se guarda.
fn add(entries: &mut Vec<String>, text: String) -> bool {
    if text.trim().is_empty() || text.len() > MAX_BYTES {
        return false;
    }
    entries.retain(|e| *e != text);
    entries.insert(0, text);
    trim(entries);
    true
}

fn search(entries: &[String], query: &str) -> Vec<Item> {
    let q = query.trim().to_lowercase();
    entries
        .iter()
        .filter(|e| e.to_lowercase().contains(&q))
        .take(MAX_RESULTS)
        .map(|e| Item { glyph: None, done: None, id: e.clone(), title: title(e), detail: String::new(), code: String::new(), expression: None, icon: None })
        .collect()
}

/// Una sola línea y corta.
fn title(text: &str) -> String {
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    words.chars().take(TITLE_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sin_duplicados_acotado_y_persistible() {
        let mut entries = Vec::new();
        assert!(add(&mut entries, "uno".into()));
        assert!(add(&mut entries, "dos\nlíneas".into()));
        assert!(add(&mut entries, "uno".into()));
        assert!(!add(&mut entries, "  ".into()));
        assert!(!add(&mut entries, "x".repeat(MAX_BYTES + 1)));
        assert_eq!(entries, ["uno", "dos\nlíneas"]);
        assert_eq!(parse(&entries.join("\0")), entries);
        assert_eq!(search(&entries, "LÍN")[0].title, "dos líneas");

        for n in 0..MAX_ENTRIES + 5 {
            add(&mut entries, n.to_string());
        }
        assert_eq!(entries.len(), MAX_ENTRIES);
    }

    #[test]
    fn el_historial_entero_tambien_tiene_tope() {
        let big = |n: usize| format!("{n:05}{}", "x".repeat(MAX_BYTES - 5));
        let fit = MAX_TOTAL / MAX_BYTES;
        let mut entries = Vec::new();
        for n in 0..fit + 3 {
            add(&mut entries, big(n));
        }
        assert_eq!((entries.len(), entries[0].clone()), (fit, big(fit + 2)));
        // Un archivo guardado antes del tope se recorta al leerlo.
        let saved = (0..fit + 3).map(big).collect::<Vec<_>>().join("\0");
        assert_eq!(parse(&saved).len(), fit);
    }
}
