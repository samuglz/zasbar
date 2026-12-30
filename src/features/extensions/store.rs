//! Qué extensiones ha aprobado el usuario y sus ajustes (`extensions.json`). Se guarda fuera
//! de la carpeta de la extensión, para que actualizarla no lo borre.

use super::{
    fields::{self, Kind},
    manifest::Manifest,
};
use crate::{
    features::{data_file, read_data, write_data},
    platform::secret,
};
use serde_json::{json, Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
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
        let programs: BTreeSet<&str> = values[&m.id]["programs"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        approved.iter().filter_map(Value::as_str).collect::<BTreeSet<_>>() == m.network.iter().map(String::as_str).collect()
            && approval(m).iter().all(|p| programs.contains(p.as_str()))
    }

    pub fn enable(&self, m: &Manifest) {
        self.update(&m.id, |entry| {
            forget_if_moved(entry, m);
            entry.insert("network".into(), json!(m.network));
            entry.insert("programs".into(), json!(approval(m)));
        });
    }

    /// Si activarla ahora borraría ajustes guardados.
    pub fn would_forget(&self, m: &Manifest) -> bool {
        let values = self.values.lock().unwrap();
        let entry = values.get(&m.id).and_then(Value::as_object);
        entry.is_some_and(|e| e.get("preferences").and_then(Value::as_object).is_some_and(|p| !p.is_empty()) && moved(e, m))
    }

    /// El `.exe` propio que sustituye al que se descargaría.
    pub fn program_path(&self, id: &str, name: &str) -> Option<PathBuf> {
        let values = self.values.lock().unwrap();
        values.get(id).and_then(|e| e["paths"][name].as_str()).map(Into::into)
    }

    pub fn set_program_path(&self, id: &str, name: &str, path: Option<&Path>) {
        self.update(id, |entry| {
            let paths = entry.entry("paths").or_insert_with(|| json!({}));
            if let Some(paths) = paths.as_object_mut() {
                match path {
                    Some(path) => paths.insert(name.into(), json!(path.to_string_lossy())),
                    None => paths.remove(name),
                };
            }
        });
    }

    /// El commit de la tienda del que vino; una copia a mano no tiene.
    pub fn installed_from(&self, id: &str) -> Option<String> {
        let values = self.values.lock().unwrap();
        values.get(id).and_then(|e| e["commit"].as_str()).map(Into::into)
    }

    pub fn set_installed_from(&self, id: &str, commit: &str) {
        self.update(id, |entry| {
            entry.insert("commit".into(), json!(commit));
        });
    }

    /// Al desinstalar: aprobación y ajustes, contraseñas incluidas.
    pub fn forget(&self, id: &str) {
        let mut values = self.values.lock().unwrap();
        values.remove(id);
        self.save(&values);
    }

    pub fn disable(&self, id: &str) {
        self.update(id, |entry| {
            entry.remove("network");
        });
    }

    /// Un valor vacío (o que no encaja en el campo) borra el ajuste. La contraseña se cifra.
    pub fn set_preference(&self, m: &Manifest, name: &str, value: Value) {
        let Some(preference) = m.preferences.iter().find(|p| p.name == name) else { return };
        let stored = match fields::clean(&preference.kind, &value) {
            Value::Null => None,
            Value::String(value) if preference.kind == Kind::Password => match secret::protect(value.as_bytes()) {
                Some(cipher) => Some(Value::from(hex(&cipher))),
                // Sin poder cifrarlo, no se guarda.
                None => return,
            },
            value => Some(value),
        };
        self.update(&m.id, |entry| {
            forget_if_moved(entry, m);
            let preferences = entry.entry("preferences").or_insert_with(|| json!({}));
            if let Some(preferences) = preferences.as_object_mut() {
                match stored {
                    Some(stored) => preferences.insert(name.into(), stored),
                    None => preferences.remove(name),
                };
            }
        });
    }

    /// Los que tienen valor, guardado o de partida, ya descifrados.
    pub fn preferences(&self, m: &Manifest) -> BTreeMap<String, Value> {
        let values = self.values.lock().unwrap();
        let stored = values.get(&m.id).map(|e| &e["preferences"]);
        m.preferences
            .iter()
            .filter_map(|p| {
                let value = match stored.and_then(|s| s.get(&p.name)) {
                    Some(value) if p.kind == Kind::Password => Value::from(String::from_utf8(secret::unprotect(&unhex(value.as_str()?)?)?).ok()?),
                    Some(value) => fields::clean(&p.kind, value),
                    None => p.value.clone(),
                };
                (!value.is_null()).then(|| (p.name.clone(), value))
            })
            .collect()
    }

    fn update(&self, id: &str, change: impl FnOnce(&mut Map<String, Value>)) {
        let mut values = self.values.lock().unwrap();
        let entry = values.entry(id).or_insert_with(|| json!({}));
        if let Some(entry) = entry.as_object_mut() {
            change(entry);
        }
        self.save(&values);
    }

    fn save(&self, values: &Map<String, Value>) {
        if let Some(file) = &self.file {
            write_data(file, &Value::Object(values.clone()).to_string());
        }
    }
}

/// Lo que se aprueba de cada programa: de dónde sale y cuál es.
fn approval(m: &Manifest) -> Vec<String> {
    m.programs.iter().map(|p| format!("{} {} {} {}", p.name, p.url, p.sha256, p.file)).collect()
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
    fn otro_exe_del_mismo_zip_pide_permiso() {
        let store = Store::open(None);
        let manifest = |file: &str| {
            let json = format!(r#"{{"api":4,"title":"D","commands":[{{"name":"c","title":"C"}}],"programs":[{{"name":"t","url":"https://github.com/o/r/releases/download/v1/a.zip","sha256":"{}","size":1,"file":"{file}"}}]}}"#, "a".repeat(64));
            super::super::manifest::parse("demo", &json).unwrap()
        };
        store.enable(&manifest("a.exe"));
        assert!(!store.enabled(&manifest("b.exe")));
    }

    #[test]
    fn cambiar_un_programa_pide_permiso_sin_borrar_ajustes() {
        let store = Store::open(None);
        let program = |hash: &str| format!(r#"{{"name":"t","url":"https://github.com/o/r/releases/download/v1/a.exe","sha256":"{}","size":1,"file":"a.exe"}}"#, hash.repeat(64));
        let manifest = |programs: &str| {
            let json = format!(r#"{{"api":4,"title":"D","commands":[{{"name":"c","title":"C"}}],"preferences":[{{"name":"k","title":"K"}}],"programs":[{programs}]}}"#);
            super::super::manifest::parse("demo", &json).unwrap()
        };
        let old = manifest(&program("a"));
        store.enable(&old);
        store.set_preference(&old, "k", "v".into());
        store.set_program_path("demo", "t", Some(Path::new(r"C:\t.exe")));
        assert!(store.enabled(&old));
        assert!(!store.enabled(&manifest(&program("b"))));
        assert!(store.enabled(&manifest("")));
        assert_eq!(store.preferences(&manifest(&program("b"))).len(), 1);
        assert_eq!(store.program_path("demo", "t"), Some(r"C:\t.exe".into()));
        store.set_program_path("demo", "t", None);
        assert_eq!(store.program_path("demo", "t"), None);
    }

    #[test]
    fn recuerda_de_donde_vino_y_lo_olvida_todo() {
        let store = Store::open(None);
        let m = super::super::manifest::parse("demo", r#"{"api":1,"title":"D","commands":[{"name":"c","title":"C"}],"preferences":[{"name":"t","title":"T"}]}"#).unwrap();
        store.enable(&m);
        store.set_preference(&m, "t", "x".into());
        assert_eq!(store.installed_from("demo"), None);
        store.set_installed_from("demo", "abc");
        store.disable("demo");
        assert_eq!(store.installed_from("demo").as_deref(), Some("abc"));
        store.forget("demo");
        assert_eq!((store.installed_from("demo"), store.preferences(&m).len(), store.enabled(&m)), (None, 0, false));
    }

    #[test]
    fn guarda_cada_tipo_de_ajuste() {
        let m = manifest::parse("x", r#"{"api":2,"title":"X","commands":[{"name":"c","title":"C"}],"preferences":[
            {"name":"on","title":"On","type":"toggle"},
            {"name":"many","title":"M","type":"multiselect","options":["a","b"]},
            {"name":"order","title":"O","type":"select","options":["a","b"],"value":"b"}]}"#).unwrap();
        let store = Store::open(None);
        assert_eq!(store.preferences(&m)["order"], "b");
        store.set_preference(&m, "on", true.into());
        store.set_preference(&m, "many", serde_json::json!(["b", "z"]));
        store.set_preference(&m, "order", "z".into());
        let got = store.preferences(&m);
        assert_eq!((&got["on"], &got["many"], &got["order"]), (&true.into(), &serde_json::json!(["b"]), &"b".into()));
    }

    #[test]
    fn guarda_aprobacion_y_ajustes_cifrados() {
        let m = manifest::parse("github", r#"{"api":1,"title":"G","commands":[{"name":"c","title":"C"}],
            "network":["api.github.com"],"preferences":[{"name":"token","title":"Token","type":"password"}]}"#).unwrap();
        let file = std::env::temp_dir().join(format!("zasbar-ext-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let store = Store::open(Some(file.clone()));
        assert!(!store.enabled(&m));
        store.enable(&m);
        store.set_preference(&m, "token", "secreto-123".into());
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
        again.set_preference(&m, "token", "otro".into());
        again.enable(&more);
        assert!(again.preferences(&more).is_empty());        std::fs::remove_file(&file).unwrap();
    }
}
