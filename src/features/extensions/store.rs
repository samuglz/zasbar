//! Qué extensiones ha aprobado el usuario y sus ajustes (`extensions.json`). Se guarda fuera
//! de la carpeta de la extensión, para que actualizarla no lo borre.

use super::manifest::Manifest;
use crate::{
    features::{data_file, read_data, write_data},
    platform::secret,
};
use serde_json::{json, Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::Mutex,
};

pub struct Store {
    /// Por id: `network` (los dominios aprobados; sin él, desactivada) y `preferences`.
    values: Mutex<Map<String, Value>>,
    file: Option<PathBuf>,
}

impl Store {
    pub fn load() -> Self {
        Self::open(data_file("extensions.json"))
    }

    pub fn open(file: Option<PathBuf>) -> Self {
        let (text, file) = read_data(file);
        Self { values: Mutex::new(serde_json::from_str(&text).unwrap_or_default()), file }
    }

    /// Aprobada, y con exactamente los dominios que pide ahora.
    pub fn enabled(&self, m: &Manifest) -> bool {
        let values = self.values.lock().unwrap();
        let Some(approved) = values.get(&m.id).and_then(|e| e["network"].as_array()) else { return false };
        approved.iter().filter_map(Value::as_str).collect::<BTreeSet<_>>() == m.network.iter().map(String::as_str).collect()
    }

    pub fn enable(&self, m: &Manifest) {
        self.update(&m.id, |entry| {
            forget_if_moved(entry, m);
            entry.insert("network".into(), json!(m.network));
        });
    }

    /// Si activarla ahora borraría ajustes guardados.
    pub fn would_forget(&self, m: &Manifest) -> bool {
        let values = self.values.lock().unwrap();
        let entry = values.get(&m.id).and_then(Value::as_object);
        entry.is_some_and(|e| e.get("preferences").and_then(Value::as_object).is_some_and(|p| !p.is_empty()) && moved(e, m))
    }

    pub fn disable(&self, id: &str) {
        self.update(id, |entry| {
            entry.remove("network");
        });
    }

    /// Un valor vacío borra el ajuste.
    pub fn set_preference(&self, m: &Manifest, name: &str, value: &str) {
        let Some(preference) = m.preferences.iter().find(|p| p.name == name) else { return };
        let stored = match value {
            "" => None,
            value if preference.secret => match secret::protect(value.as_bytes()) {
                Some(cipher) => Some(hex(&cipher)),
                // Sin poder cifrarlo, no se guarda.
                None => return,
            },
            value => Some(value.to_string()),
        };
        self.update(&m.id, |entry| {
            forget_if_moved(entry, m);
            let preferences = entry.entry("preferences").or_insert_with(|| json!({}));
            if let Some(preferences) = preferences.as_object_mut() {
                match stored {
                    Some(stored) => preferences.insert(name.into(), stored.into()),
                    None => preferences.remove(name),
                };
            }
        });
    }

    /// Los que tienen valor, ya descifrados.
    pub fn preferences(&self, m: &Manifest) -> BTreeMap<String, String> {
        let values = self.values.lock().unwrap();
        let stored = values.get(&m.id).map(|e| &e["preferences"]);
        m.preferences
            .iter()
            .filter_map(|p| {
                let value = stored?.get(&p.name)?.as_str()?;
                let value = if p.secret { String::from_utf8(secret::unprotect(&unhex(value)?)?).ok()? } else { value.into() };
                Some((p.name.clone(), value))
            })
            .collect()
    }

    fn update(&self, id: &str, change: impl FnOnce(&mut Map<String, Value>)) {
        let mut values = self.values.lock().unwrap();
        let entry = values.entry(id).or_insert_with(|| json!({}));
        if let Some(entry) = entry.as_object_mut() {
            change(entry);
        }
        if let Some(file) = &self.file {
            write_data(file, &Value::Object(values.clone()).to_string());
        }
    }
}

/// Los ajustes se dieron para unos dominios (`domains`, que sobrevive a desactivar): si la
/// extensión pide alguno más, se borran todos y hay que volver a escribirlos.
fn forget_if_moved(entry: &mut Map<String, Value>, m: &Manifest) {
    if moved(entry, m) {
        entry.remove("preferences");
    }
    entry.insert("domains".into(), json!(m.network));
}

fn moved(entry: &Map<String, Value>, m: &Manifest) -> bool {
    let known = entry.get("domains").or_else(|| entry.get("network")).and_then(Value::as_array);
    m.network.iter().any(|domain| !known.is_some_and(|k| k.iter().any(|v| v.as_str() == Some(domain.as_str()))))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.is_ascii() || text.len() % 2 != 0 {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok()).collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::extensions::manifest;

    #[test]
    fn guarda_aprobacion_y_ajustes_cifrados() {
        let m = manifest::parse("github", r#"{"api":1,"title":"G","commands":[{"name":"c","title":"C"}],
            "network":["api.github.com"],"preferences":[{"name":"token","title":"Token","type":"password"}]}"#).unwrap();
        let file = std::env::temp_dir().join(format!("zasbar-ext-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let store = Store::open(Some(file.clone()));
        assert!(!store.enabled(&m));
        store.enable(&m);
        store.set_preference(&m, "token", "secreto-123");
        assert!(!std::fs::read_to_string(&file).unwrap().contains("secreto-123"));
        let again = Store::open(Some(file.clone()));
        assert!(again.enabled(&m));
        assert_eq!(again.preferences(&m)["token"], "secreto-123");
        let mut more = m.clone();
        more.network.push("example.com".into());
        assert!(!again.enabled(&more));
        again.disable("github");
        assert!(!again.enabled(&m));
        assert_eq!(again.preferences(&m)["token"], "secreto-123"); // desactivar no borra ajustes
        again.enable(&m);
        assert_eq!(again.preferences(&m)["token"], "secreto-123"); // los mismos dominios, tampoco
        again.disable("github");
        assert!(again.would_forget(&more) && !again.would_forget(&m));
        again.enable(&more);
        assert!(!again.would_forget(&more)); // ya no queda nada que borrar
        assert!(again.preferences(&more).is_empty()); // un dominio nuevo no hereda la contraseña
        // Guardada sin activar: tampoco pasa a un dominio que no se veía al escribirla.
        again.disable("github");
        again.enable(&m);
        again.disable("github");
        again.set_preference(&m, "token", "otro");
        again.enable(&more);
        assert!(again.preferences(&more).is_empty());        std::fs::remove_file(&file).unwrap();
    }
}
