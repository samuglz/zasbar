//! Las traducciones que trae una extensión: `lang/<idioma>.json`, del inglés a ese idioma.

use super::{fields::Kind, manifest::{Manifest, MAX_TEXT}};
use serde_json::Value;
use std::{collections::BTreeMap, path::Path};

pub type Texts = BTreeMap<String, String>;

const MAX_FILE: u64 = 64 * 1024;

/// Lo que no se entienda se queda en inglés.
pub fn load(dir: &Path, code: &str) -> Texts {
    let file = dir.join("lang").join(format!("{code}.json"));
    let json = file.metadata().ok().filter(|m| m.len() <= MAX_FILE).and_then(|_| std::fs::read_to_string(file).ok());
    let value: Value = json.and_then(|j| serde_json::from_str(j.trim_start_matches('\u{feff}')).ok()).unwrap_or_default();
    let entries = value.as_object().into_iter().flatten();
    entries.filter_map(|(k, v)| Some((k.clone(), v.as_str().filter(|v| !v.trim().is_empty())?.into()))).collect()
}

impl Manifest {
    /// Con lo que se enseña traducido; los nombres y los valores no cambian.
    pub fn translated(&self, texts: &Texts) -> Manifest {
        let mut m = self.clone();
        let tr = |text: &mut String| {
            if let Some(found) = texts.get(text) {
                *text = found.chars().take(MAX_TEXT).collect();
            }
        };
        tr(&mut m.title);
        tr(&mut m.description);
        m.commands.iter_mut().for_each(|c| tr(&mut c.title));
        for field in &mut m.preferences {
            tr(&mut field.title);
            tr(&mut field.help);
            if let Kind::Select(options) | Kind::MultiSelect(options) = &mut field.kind {
                options.iter_mut().for_each(|c| tr(&mut c.title));
            }
        }
        m
    }
}

#[cfg(test)]
mod tests {
    use super::super::manifest;
    use super::*;

    #[test]
    fn traduce_los_textos_del_manifiesto() {
        let json = r#"{"api":3,"title":"GitHub","description":"Repos","commands":[{"name":"a","title":"Search"}],
            "preferences":[{"name":"sort","title":"Sort","help":"Order","type":"select","options":[{"value":"stars","title":"Stars"}]}]}"#;
        let long = "x".repeat(300);
        let texts: Texts = [("Search", "Buscar"), ("Order", "Orden"), ("Stars", "Estrellas"), ("Repos", &long), ("stars", "no")]
            .into_iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        let m = manifest::parse("github", json).unwrap().translated(&texts);
        assert_eq!((m.title.as_str(), m.commands[0].title.as_str(), m.commands[0].name.as_str()), ("GitHub", "Buscar", "a"));
        assert_eq!((m.description.len(), m.preferences[0].help.as_str(), m.preferences[0].title.as_str()), (200, "Orden", "Sort"));
        let Kind::Select(options) = &m.preferences[0].kind else { panic!() };
        assert_eq!((options[0].value.as_str(), options[0].title.as_str()), ("stars", "Estrellas"));
    }

    #[test]
    fn un_idioma_mal_formado_se_ignora() {
        let dir = std::env::temp_dir().join(format!("zasbar-idioma-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("lang")).unwrap();
        let file = dir.join("lang").join("es.json");
        for bad in ["{", "[]", &format!(r#"{{"a":"{}"}}"#, "x".repeat(65 * 1024))] {
            std::fs::write(&file, bad).unwrap();
            assert!(load(&dir, "es").is_empty());
        }
        std::fs::write(&file, "\u{feff}{\"Search\":\"Buscar\",\"Empty\":\" \",\"n\":1}").unwrap();
        assert_eq!(load(&dir, "es"), Texts::from([("Search".into(), "Buscar".into())]));
        assert!(load(&dir, "en").is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
