use super::i18n::tr;
use super::{actions::{self, MenuAction}, data_file, read_bytes, write_data, Feature, Hint, Item, Outcome, SAVE_FAILED};
use crate::platform::{clipboard, secret};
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
/// Con lo que empieza el archivo cifrado. Uno sin cifrar, de antes, nunca empieza por NUL.
const SEALED: &[u8] = b"\0zasbar1\n";

/// Historial de texto, del más reciente al más antiguo.
pub struct Clipboard {
    entries: Mutex<Vec<String>>,
    /// Cifrado en disco con la cuenta de Windows.
    file: Option<PathBuf>,
    seen: AtomicU32,
}

impl Clipboard {
    pub fn load() -> Self {
        Self::at(data_file("portapapeles.dat"))
    }

    fn at(path: Option<PathBuf>) -> Self {
        let (bytes, mut file) = read_bytes(path);
        let (text, plain) = match bytes.strip_prefix(SEALED) {
            Some(sealed) => match secret::unprotect(sealed) {
                Some(text) => (text, false),
                None => {
                    // Se aparta para no pisarlo; si no se puede, no se guarda encima.
                    file = file.filter(|f| std::fs::rename(f, f.with_extension("bad")).is_ok());
                    (Vec::new(), false)
                }
            },
            None => (bytes, true),
        };
        let entries = parse(&String::from_utf8_lossy(&text));
        let history = Self { entries: Mutex::new(entries), file, seen: AtomicU32::new(0) };
        let entries = history.entries.lock().unwrap();
        if plain && !entries.is_empty() {
            history.save(&entries);
        }
        drop(entries);
        history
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
        let Some(file) = &self.file else { return };
        // Si no se puede cifrar no se escribe: nunca en claro.
        match secret::protect(entries.join("\0").as_bytes()) {
            Some(sealed) => write_data(file, [SEALED, &sealed].concat()),
            None => SAVE_FAILED.store(true, Ordering::Relaxed),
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
    fn en_disco_va_cifrado() {
        let dir = std::env::temp_dir().join(format!("zasbar-clip-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("portapapeles.dat");
        let on_disk = || std::fs::read(&file).unwrap();
        let readable = || on_disk().windows(7).any(|w| w == b"secreto");

        // El de una versión anterior se cifra nada más leerlo, sin perder nada.
        std::fs::write(&file, "secreto\0otro").unwrap();
        assert_eq!(*Clipboard::at(Some(file.clone())).entries.lock().unwrap(), ["secreto", "otro"]);
        assert!(!readable());
        assert_eq!(*Clipboard::at(Some(file.clone())).entries.lock().unwrap(), ["secreto", "otro"]);

        // El que no se puede descifrar se aparta, no se pisa.
        let broken = [SEALED, b"basura"].concat();
        std::fs::write(&file, &broken).unwrap();
        assert!(Clipboard::at(Some(file.clone())).entries.lock().unwrap().is_empty());
        assert_eq!(std::fs::read(file.with_extension("bad")).unwrap(), broken);
        std::fs::remove_dir_all(dir).unwrap();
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
