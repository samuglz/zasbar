//! Idioma de los textos. El original es el inglés; cada otro idioma es un `.po` en `lang/`,
//! el mismo que usa la interfaz (`build.rs`).

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicUsize, Ordering},
        LazyLock,
    },
};

/// Para añadir un idioma: su `.po` y una línea aquí (código, nombre propio y archivo).
const LANGUAGES: [(&str, &str, &str); 1] =
    [("es", "Español", include_str!("../../lang/es/LC_MESSAGES/zasbar.po"))];

static CATALOGS: LazyLock<Vec<HashMap<&str, &str>>> =
    LazyLock::new(|| LANGUAGES.iter().map(|(_, _, po)| parse(po)).collect());
/// 0 es inglés; `n` es `LANGUAGES[n - 1]`.
static CURRENT: AtomicUsize = AtomicUsize::new(0);

pub fn set(code: &str) {
    let n = LANGUAGES.iter().position(|(c, ..)| *c == code).map_or(0, |n| n + 1);
    CURRENT.store(n, Ordering::Relaxed);
}

pub fn code() -> &'static str {
    CURRENT.load(Ordering::Relaxed).checked_sub(1).map_or("en", |n| LANGUAGES[n].0)
}

/// Código y nombre de cada idioma que se puede elegir.
pub fn languages() -> impl Iterator<Item = (&'static str, &'static str)> {
    [("en", "English")].into_iter().chain(LANGUAGES.map(|(code, name, _)| (code, name)))
}

/// El texto en el idioma actual, o el original si no está traducido.
pub fn tr(text: &'static str) -> &'static str {
    let catalog = CURRENT.load(Ordering::Relaxed).checked_sub(1).map(|n| &CATALOGS[n]);
    catalog.and_then(|c| c.get(text).copied()).unwrap_or(text)
}

/// El original y sus traducciones: lo que se busca se encuentra en cualquier idioma.
pub fn every(text: &'static str) -> impl Iterator<Item = &'static str> {
    [text].into_iter().chain(CATALOGS.iter().filter_map(move |c| c.get(text).copied()))
}

fn quoted<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    line.strip_prefix(key)?.strip_prefix(" \"")?.strip_suffix('"')
}

fn parse(po: &str) -> HashMap<&str, &str> {
    let mut lines = po.lines();
    let mut texts = HashMap::new();
    while let Some(line) = lines.next() {
        if let Some(id) = quoted(line, "msgid").filter(|id| !id.is_empty()) {
            if let Some(text) = lines.next().and_then(|l| quoted(l, "msgstr")) {
                texts.insert(id, text);
            }
        }
    }
    texts
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::Path};

    /// Lo que va entre `tr("` y la siguiente comilla, en la interfaz y en el código.
    fn used(dir: &Path, found: &mut Vec<String>) {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                used(&path, found);
            } else if !path.ends_with("i18n.rs") {
                let code = fs::read_to_string(&path).unwrap_or_default();
                for part in code.split("tr(\"").skip(1) {
                    found.push(part.split('"').next().unwrap().to_string());
                }
            }
        }
    }

    #[test]
    fn todo_texto_esta_traducido() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut texts = Vec::new();
        used(&root.join("ui"), &mut texts);
        used(&root.join("src"), &mut texts);
        // Los nombres de las categorías se traducen al usarlos, no donde se declaran.
        texts.extend(crate::features::emoji::CATEGORIES.map(String::from));
        texts.extend(crate::features::system::Action::ALL.map(|a| a.name().to_string()));
        texts.extend(crate::features::tiler::COMMANDS.iter().map(|c| c.name.to_string()));
        texts.extend(crate::features::pages::PAGES.iter().map(|p| p.name.to_string()));
        assert!(texts.len() > 60);
        for (language, _, po) in LANGUAGES {
            let catalog = parse(po);
            let missing: Vec<_> = texts.iter().filter(|t| !catalog.contains_key(t.as_str())).collect();
            assert!(missing.is_empty(), "sin traducir en {language}: {missing:?}");
        }
    }
}
