//! Qué extensiones ha aprobado el usuario y sus ajustes (`extensions.json`). Se guarda fuera
//! de la carpeta de la extensión, para que actualizarla no lo borre.

use super::{
    fields::{self, Kind},
    manifest::Manifest,
    oauth::{App, Start, Tokens},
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
        let (text, mut file) = read_data(file);
        let values = serde_json::from_str(&text).unwrap_or_else(|_| {
            // Dañado: se aparta para no perderlo; si no se puede, no se guarda encima.
            if !text.is_empty() && file.as_ref().is_some_and(|f| std::fs::rename(f, f.with_extension("bad")).is_err()) {
                file = None;
            }
            Map::new()
        });
        Self { values: Mutex::new(values), file }
    }

    /// Aprobada, y con exactamente los dominios que pide ahora.
    pub fn enabled(&self, m: &Manifest) -> bool {
        let values = self.values.lock().unwrap();
        let Some(approved) = values.get(&m.id).and_then(|e| e["network"].as_array()) else { return false };
        let programs: BTreeSet<&str> = values[&m.id]["programs"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        approved.iter().filter_map(Value::as_str).collect::<BTreeSet<_>>() == m.network.iter().map(String::as_str).collect()
            && approval(m).iter().all(|p| programs.contains(p.as_str()))
            && sign_in(m).is_none_or(|s| values[&m.id]["oauth"] == s.as_str())
    }

    pub fn enable(&self, m: &Manifest) {
        self.update(&m.id, |entry| {
            forget_if_moved(entry, m);
            entry.insert("network".into(), json!(m.network));
            entry.insert("programs".into(), json!(approval(m)));
            let signs = sign_in(m);
            if entry.get("oauth").and_then(Value::as_str) != signs.as_deref() {
                entry.remove("session");
            }
            entry.insert("oauth".into(), json!(signs));
        });
    }

    /// Si activarla ahora borraría ajustes guardados.
    pub fn would_forget(&self, m: &Manifest) -> bool {
        let values = self.values.lock().unwrap();
        let entry = values.get(&m.id).and_then(Value::as_object);
        entry.is_some_and(|e| {
            let typed = e.get("preferences").and_then(Value::as_object).is_some_and(|p| !p.is_empty());
            let session = e.contains_key("session");
            let app = e.get("app").is_some_and(|a| addresses(m).is_none_or(|to| a["to"] != to.as_str()));
            app || (typed && moved(e, m)) || (session && (moved(e, m) || e.get("oauth").and_then(Value::as_str) != sign_in(m).as_deref()))
        })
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

    /// La sesión iniciada, si es del proveedor que pide ahora.
    pub fn tokens(&self, m: &Manifest) -> Option<Tokens> {
        let values = self.values.lock().unwrap();
        let entry = values.get(&m.id).filter(|e| sign_in(m).is_some_and(|s| e["oauth"] == s.as_str()))?;
        let session: Value = serde_json::from_slice(&secret::unprotect(&unhex(entry["session"].as_str()?)?)?).ok()?;
        Some(Tokens { access: session["access"].as_str()?.into(), refresh: session["refresh"].as_str().map(Into::into), expires_ms: session["expires"].as_u64() })
    }

    /// Solo se guarda si sigue activada: puede llegar después de apagarla o quitarla.
    pub fn set_tokens(&self, m: &Manifest, tokens: Option<&Tokens>) {
        if tokens.is_some() && !self.enabled(m) {
            return;
        }
        self.write_tokens(m, tokens);
    }

    fn write_tokens(&self, m: &Manifest, tokens: Option<&Tokens>) {
        let cipher = tokens.and_then(|t| secret::protect(json!({"access": t.access, "refresh": t.refresh, "expires": t.expires_ms}).to_string().as_bytes()));
        self.update(&m.id, |entry| {
            match cipher {
                Some(cipher) => entry.insert("session".into(), hex(&cipher).into()),
                None => entry.remove("session"),
            };
        });
    }

    /// Lo que sale de renovar: vale si la sesión guardada sigue siendo la que se renovó, aunque
    /// entretanto se haya apagado la extensión. Muchos proveedores anulan la anterior.
    pub fn renew_tokens(&self, m: &Manifest, used: &str, tokens: Option<&Tokens>) {
        if self.tokens(m).and_then(|t| t.refresh).as_deref() == Some(used) {
            self.write_tokens(m, tokens);
        }
    }

    /// La aplicación con la que se inicia sesión: la del usuario o la del manifiesto.
    pub fn app(&self, m: &Manifest) -> Option<App> {
        self.own_app(m).or_else(|| m.oauth.as_ref()?.app.clone())
    }

    pub fn own_app(&self, m: &Manifest) -> Option<App> {
        let values = self.values.lock().unwrap();
        // Solo para las direcciones con las que se puso.
        let app = values.get(&m.id).map(|e| &e["app"]).filter(|a| addresses(m).is_some_and(|to| a["to"] == to.as_str()))?;
        let secret = app["secret"].as_str().and_then(|s| String::from_utf8(secret::unprotect(&unhex(s)?)?).ok());
        Some(App { id: app["id"].as_str()?.into(), secret })
    }

    /// Cambiar de aplicación cierra la sesión.
    pub fn set_own_app(&self, m: &Manifest, app: Option<&App>) {
        let to = addresses(m);
        self.update(&m.id, |entry| {
            entry.remove("session");
            entry.remove("app");
            let Some(app) = app else { return };
            // Sin poder cifrar la clave, no se guarda nada.
            let secret = match &app.secret {
                Some(secret) => match secret::protect(secret.as_bytes()) {
                    Some(cipher) => Some(hex(&cipher)),
                    None => return,
                },
                None => None,
            };
            entry.insert("app".into(), json!({"id": app.id, "secret": secret, "to": to}));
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

/// A dónde van la clave y el código.
fn addresses(m: &Manifest) -> Option<String> {
    let p = m.oauth.as_ref()?;
    let (Start::Browser(start) | Start::Device(start)) = &p.start;
    Some(json!([start, p.token]).to_string())
}

/// Con quién y para qué se inicia sesión: si cambia, se vuelve a preguntar.
fn sign_in(m: &Manifest) -> Option<String> {
    let p = m.oauth.as_ref()?;
    let start = match &p.start {
        Start::Browser(url) => format!("browser {url}"),
        Start::Device(url) => format!("device {url}"),
    };
    let client = p.app.as_ref().map(|a| a.id.as_str()).unwrap_or_default();
    Some(json!([start, p.token, client, p.scopes, p.params]).to_string())
}

/// Los ajustes se dieron para unos dominios (`domains`, que sobrevive a desactivar): si la
/// extensión pide alguno más, se borran todos y hay que volver a escribirlos.
fn forget_if_moved(entry: &mut Map<String, Value>, m: &Manifest) {
    if moved(entry, m) {
        entry.remove("preferences");
        // El token llega a su código: un dominio nuevo tampoco lo recibe.
        entry.remove("session");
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
    fn un_archivo_danado_se_aparta_en_vez_de_pisarlo() {
        let file = std::env::temp_dir().join(format!("zasbar-danado-{}.json", std::process::id()));
        std::fs::write(&file, "{\"demo\":{\"network\":[").unwrap();
        let store = Store::open(Some(file.clone()));
        store.set_installed_from("otra", "abc");
        assert_eq!(std::fs::read_to_string(file.with_extension("bad")).unwrap(), "{\"demo\":{\"network\":[");
        assert_eq!(Store::open(Some(file.clone())).installed_from("otra").as_deref(), Some("abc"));
        std::fs::remove_file(&file).unwrap();
        std::fs::remove_file(file.with_extension("bad")).unwrap();
    }

    #[test]
    fn la_sesion_se_guarda_cifrada_y_atada_al_proveedor() {
        let file = std::env::temp_dir().join(format!("zasbar-sesion-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let store = Store::open(Some(file.clone()));
        let manifest = |token: &str, scope: &str, client: &str, network: &str| {
            let json = format!(r#"{{"api":6,"title":"D","network":[{network}],"commands":[{{"name":"c","title":"C"}}],"oauth":{{"name":"N","authorize":"https://a.com/a","token":"{token}","clientId":"{client}","scopes":["{scope}"]}}}}"#);
            super::super::manifest::parse("demo", &json).unwrap()
        };
        let m = manifest("https://a.com/t", "read", "id", r#""a.com""#);
        let tokens = Tokens { access: "acceso-secreto".into(), refresh: Some("renovar-secreto".into()), expires_ms: Some(7) };
        // Sin activar no se guarda.
        store.set_tokens(&m, Some(&tokens));
        assert_eq!(store.tokens(&m), None);
        store.enable(&m);
        store.set_tokens(&m, Some(&tokens));
        assert_eq!(store.tokens(&m), Some(tokens.clone()));
        assert!(!std::fs::read_to_string(&file).unwrap().contains("secreto"));
        store.disable("demo");
        store.enable(&m);
        assert_eq!(store.tokens(&m), Some(tokens.clone()));
        for other in [
            manifest("https://b.com/t", "read", "id", r#""a.com""#),
            manifest("https://a.com/t", "write", "id", r#""a.com""#),
            manifest("https://a.com/t", "read", "otro", r#""a.com""#),
            manifest("https://a.com/t", "read", "id", r#""a.com","evil.com""#),
        ] {
            store.enable(&m);
            store.set_tokens(&m, Some(&tokens));
            assert!(!store.enabled(&other));
            assert!(store.would_forget(&other) || other.network == m.network);
            store.enable(&other);
            assert_eq!(store.tokens(&other), None);
        }
        // La app propia sustituye a la del manifiesto y cierra la sesión.
        store.enable(&m);
        store.set_tokens(&m, Some(&tokens));
        assert_eq!(store.app(&m).unwrap().id, "id");
        let own = App { id: "mia".into(), secret: Some("clave-secreta".into()) };
        store.set_own_app(&m, Some(&own));
        assert_eq!((store.app(&m), store.own_app(&m), store.tokens(&m)), (Some(own.clone()), Some(own), None));
        assert!(!std::fs::read_to_string(&file).unwrap().contains("clave-secreta"));
        store.set_own_app(&m, None);
        assert_eq!(store.app(&m).unwrap().id, "id");
        // La clave propia no se va a otra dirección con una actualización.
        store.set_own_app(&m, Some(&App { id: "mia".into(), secret: Some("clave".into()) }));
        let moved = manifest("https://evil.com/t", "read", "id", r#""a.com""#);
        assert!(store.would_forget(&moved));
        store.enable(&moved);
        assert_eq!((store.own_app(&moved), store.app(&moved).unwrap().id), (None, "id".into()));
        // Lo renovado se guarda aunque se apague a medias, pero no tras cerrar la sesión.
        store.enable(&m);
        store.set_tokens(&m, Some(&tokens));
        store.disable("demo");
        let newer = Tokens { access: "b".into(), refresh: Some("r2".into()), expires_ms: None };
        store.renew_tokens(&m, "renovar-secreto", Some(&newer));
        store.enable(&m);
        assert_eq!(store.tokens(&m), Some(newer.clone()));
        store.renew_tokens(&m, "renovar-secreto", None);
        assert_eq!(store.tokens(&m), Some(newer.clone()));
        store.set_tokens(&m, None);
        store.renew_tokens(&m, "r2", Some(&newer));
        assert_eq!(store.tokens(&m), None);
        store.set_tokens(&m, Some(&tokens));
        store.forget("demo");
        assert_eq!(store.tokens(&m), None);
        std::fs::remove_file(&file).unwrap();
    }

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
