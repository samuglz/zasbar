//! El catálogo de la tienda (`index.json`). Viene de internet: se comprueba todo.

use super::{
    check::{safe_name, MAX_FILES, MAX_SHOTS, MAX_TOTAL},
    manifest::{valid_id, Icon, MAX_TEXT},
    programs::valid_url,
};
use crate::{features::i18n, platform::http};
use serde_json::Value;
use std::{collections::BTreeMap, sync::Arc};

/// Pide una ruta del repositorio de la tienda.
pub type Fetch = Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

const MAX_CATALOG: usize = 1024 * 1024;
const MAX_ITEMS: usize = 20;

/// Dónde está lo publicado.
pub const REPOSITORY: &str = "/samuglz/zasbar-extensions";

/// Lo que se enseña de una extensión en un idioma.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub title: String,
    pub description: String,
    pub commands: Vec<String>,
}

/// Con quién dice que inicia sesión.
#[derive(Clone, Debug, PartialEq)]
pub struct SignIn {
    pub name: String,
    pub hosts: Vec<String>,
    pub client_id: Option<String>,
    pub scopes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Listing {
    pub id: String,
    pub api: u64,
    pub version: String,
    pub author: String,
    /// Día de su último cambio (`2027-01-31`), si el catálogo lo dice.
    pub updated: Option<String>,
    /// El aprobado: sus archivos se piden de ahí.
    pub commit: String,
    pub network: Vec<String>,
    pub passwords: Vec<String>,
    /// Lo que descargará: nombre, dirección y bytes.
    pub programs: Vec<(String, String, u64)>,
    pub oauth: Option<SignIn>,
    pub texts: BTreeMap<String, Card>,
    pub icon: Option<Icon>,
    pub files: Vec<(String, u64)>,
    /// Nombres de sus capturas, en `screenshots/`.
    pub screenshots: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Catalog {
    pub extensions: Vec<Listing>,
    pub removed: Vec<String>,
}

impl Listing {
    /// En ese idioma, o en inglés.
    pub fn card(&self, code: &str) -> Card {
        self.texts.get(code).or_else(|| self.texts.get("en")).cloned().unwrap_or_default()
    }

    /// La ruta de uno de sus archivos.
    pub fn path(&self, file: &str) -> String {
        format!("{REPOSITORY}/{}/extensions/{}/{file}", self.commit, self.id)
    }
}

impl Catalog {
    /// `None` si no se entiende. Una extensión que no vale se salta.
    pub fn parse(json: &str) -> Option<Self> {
        let value: Value = (json.len() <= MAX_CATALOG).then(|| serde_json::from_str(json).ok()).flatten()?;
        if value["version"] != 1 {
            return None;
        }
        let extensions = value["extensions"].as_array()?.iter().filter_map(listing).collect();
        let removed = value["removed"].as_array()?.iter().filter_map(|id| id.as_str().filter(|id| valid_id(id)).map(Into::into)).collect();
        Some(Self { extensions, removed })
    }
}

/// Lo que responde GitHub, o nada.
pub fn fetch(path: &str) -> Option<Vec<u8>> {
    let reply = http::request("GET", "raw.githubusercontent.com", path, &[], &[])?;
    (reply.status == 200).then_some(reply.body)
}

fn is_date(text: &str) -> bool {
    text.len() == 10 && text.bytes().enumerate().all(|(n, b)| if n == 4 || n == 7 { b == b'-' } else { b.is_ascii_digit() })
}

fn listing(value: &Value) -> Option<Listing> {
    let text = |v: &Value| v.as_str().unwrap_or_default().chars().take(MAX_TEXT).collect::<String>();
    let texts = |v: &Value| v.as_array().into_iter().flatten().take(MAX_ITEMS).map(text).collect::<Vec<_>>();
    let id = value["id"].as_str().filter(|id| valid_id(id))?;
    let commit = value["commit"].as_str().filter(|c| c.len() == 40 && c.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))?;

    let files = value["files"].as_array().filter(|f| f.len() <= MAX_FILES)?;
    let files: Vec<(String, u64)> = files
        .iter()
        .map(|f| {
            let path = f["path"].as_str()?;
            let name = path.strip_prefix("lang/").unwrap_or(path);
            Some((path.to_string(), f["size"].as_u64().filter(|_| safe_name(name))?))
        })
        .collect::<Option<_>>()?;
    let total = files.iter().try_fold(0u64, |sum, f| sum.checked_add(f.1))?;
    let has = |name: &str| files.iter().any(|f| f.0 == name);
    if total > MAX_TOTAL || !has("zasbar.json") || !has("index.js") {
        return None;
    }

    let cards: BTreeMap<String, Card> = i18n::languages()
        .filter(|(code, _)| value[*code].is_object())
        .map(|(code, _)| {
            let card = &value[code];
            (code.to_string(), Card { title: text(&card["title"]), description: text(&card["description"]), commands: texts(&card["commands"]) })
        })
        .collect();
    cards.get("en").filter(|c| !c.title.is_empty())?;

    let icon = match &value["icon"] {
        Value::Null => None,
        icon => {
            let file = |v: &Value| v.as_str().filter(|name| safe_name(name) && has(name)).map(String::from);
            Some(Icon { light: file(&icon["light"])?, dark: file(&icon["dark"])? })
        }
    };
    let programs = value["programs"].as_array().map(Vec::as_slice).unwrap_or_default();
    let programs = programs
        .iter()
        .take(MAX_ITEMS)
        .map(|p| Some((text(&p["name"]), p["url"].as_str().filter(|u| valid_url(u))?.to_string(), p["size"].as_u64()?)))
        .collect::<Option<_>>()?;
    let oauth = match &value["oauth"] {
        Value::Null => None,
        o => {
            let list = |v: &Value| v.as_array().filter(|l| l.len() <= MAX_ITEMS)?.iter().map(|i| i.as_str().map(|_| text(i))).collect::<Option<Vec<_>>>();
            Some(SignIn {
                name: o["name"].as_str().map(|_| text(&o["name"]))?,
                hosts: list(&o["hosts"])?,
                client_id: o["clientId"].as_str().map(|_| text(&o["clientId"])),
                scopes: list(&o["scopes"])?,
            })
        }
    };
    Some(Listing {
        oauth,
        programs,
        id: id.into(),
        api: value["api"].as_u64()?,
        version: text(&value["version"]),
        updated: value["updated"].as_str().filter(|d| is_date(d)).map(Into::into),
        author: text(&value["author"]),
        commit: commit.into(),
        network: texts(&value["network"]),
        passwords: texts(&value["passwords"]),
        texts: cards,
        icon,
        files,
        screenshots: value["screenshots"].as_array().into_iter().flatten()
            .filter_map(|v| v.as_str().filter(|name| safe_name(name) && name.ends_with(".png")).map(Into::into))
            .take(MAX_SHOTS)
            .collect(),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    pub(crate) fn listing(id: &str) -> Value {
        json!({"id": id, "api": 3, "version": "1.0.0", "author": "ana", "commit": "a".repeat(40), "network": ["a.com"], "passwords": ["Token"],
               "en": {"title": "Demo", "description": "Does things", "commands": ["Run"]}, "es": {"title": "Prueba", "description": "Hace cosas", "commands": ["Correr"]},
               "icon": {"light": "a.svg", "dark": "a.svg"},
               "files": [{"path": "zasbar.json", "size": 1}, {"path": "index.js", "size": 1}, {"path": "a.svg", "size": 1}, {"path": "lang/es.json", "size": 1}]})
    }

    pub(crate) fn text(extensions: Vec<Value>, removed: &[&str]) -> String {
        json!({"version": 1, "extensions": extensions, "removed": removed}).to_string()
    }

    #[test]
    fn lee_el_catalogo() {
        let c = Catalog::parse(&text(vec![listing("demo")], &["gone"])).unwrap();
        assert_eq!((c.extensions[0].id.as_str(), c.removed[0].as_str()), ("demo", "gone"));
        assert_eq!(c.extensions[0].card("es").title, "Prueba");
        assert_eq!(c.extensions[0].card("fr").title, "Demo");
        let mut signs = listing("demo");
        signs["oauth"] = json!({"name": "N", "hosts": ["a.com"], "clientId": null, "scopes": ["read"]});
        let parsed = Catalog::parse(&text(vec![signs.clone()], &[])).unwrap();
        assert_eq!(parsed.extensions[0].oauth.as_ref().unwrap().scopes, ["read"]);
        signs["oauth"]["hosts"] = "a.com".into();
        assert!(Catalog::parse(&text(vec![signs], &[])).unwrap().extensions.is_empty());
        let mut with = listing("demo");
        with["programs"] = json!([{"name": "t", "url": "https://github.com/o/r/releases/download/v1/a.zip", "size": 7}]);
        assert_eq!(Catalog::parse(&text(vec![with.clone()], &[])).unwrap().extensions[0].programs[0].2, 7);
        with["programs"][0]["url"] = "https://evil.com/a.zip".into();
        assert!(Catalog::parse(&text(vec![with], &[])).unwrap().extensions.is_empty());
        assert_eq!(c.extensions[0].path("index.js"), format!("{REPOSITORY}/{}/extensions/demo/index.js", "a".repeat(40)));
    }

    #[test]
    fn solo_capturas_con_nombre_valido() {
        let shots = |value: Value| {
            let mut l = listing("demo");
            l["screenshots"] = value;
            Catalog::parse(&text(vec![l], &[])).unwrap().extensions.remove(0).screenshots
        };
        assert!(shots(Value::Null).is_empty());
        assert_eq!(shots(json!(["1.png", "../a.png", "a.svg", 7])), ["1.png"]);
        assert_eq!(shots(json!(["1.png", "2.png", "3.png", "4.png"])).len(), 3);
    }

    #[test]
    fn rechaza_lo_que_no_vale() {
        assert!(Catalog::parse("{").is_none());
        assert!(Catalog::parse(r#"{"version":2,"extensions":[],"removed":[]}"#).is_none());
        assert!(Catalog::parse(r#"{"version":1,"removed":[]}"#).is_none());
        assert!(Catalog::parse(&text(vec![listing("demo")], &[]).replace("Does things", &"x".repeat(1024 * 1024))).is_none());
        let file = |path: &str, size: u64| {
            let mut l = listing("demo");
            l["files"].as_array_mut().unwrap().push(json!({"path": path, "size": size}));
            l
        };
        let with = |key: &str, value: Value| {
            let mut l = listing("demo");
            l[key] = value;
            l
        };
        let bad = [
            file("lang/../x", 1),
            file("../x", 1),
            file("CON.js", 1),
            file("a.", 1),
            file("src/a.js", 1),
            file("big", 3 * 1024 * 1024),
            with("id", "A B".into()),
            with("commit", "main".into()),
            with("commit", "../".repeat(20).into()),
            with("files", json!([])),
            with("files", (0..31).map(|n| json!({"path": n.to_string(), "size": 1})).collect()),
            with("en", Value::Null),
            with("icon", json!({"light": "no.svg", "dark": "no.svg"})),
        ];
        for (n, extension) in bad.into_iter().enumerate() {
            // Una mala se salta; las demás siguen.
            let c = Catalog::parse(&text(vec![extension, listing("other")], &[])).unwrap();
            assert_eq!(c.extensions.len(), 1, "{n}");
        }
    }
}
