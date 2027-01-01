//! `zasbar.json`: lo que una extensión dice de sí misma. Viene de un tercero: se comprueba todo.

use super::{
    fields::{self, Field, Kind},
    picture,
    oauth::{self, Provider},
    programs::{self, Program},
    texts::{self, Texts},
};
use crate::features::i18n;
use std::collections::BTreeMap;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Versión de la API más nueva que este Zasbar entiende; la 2 trae los tipos de campo y las vistas
/// la 3, los iconos y las traducciones; la 4, los programas y los secretos; la 5, carpetas en el zip;
/// la 6, iniciar sesión, y la 7, el azar.
pub const API: u64 = 7;

const FILE: &str = "zasbar.json";
const MAX_FILE: u64 = 64 * 1024;
pub(super) const MAX_TEXT: usize = 200;
const MAX_COMMANDS: usize = 20;

/// Nombres de archivo en la carpeta de la extensión, para cada tema.
#[derive(Clone, Debug, PartialEq)]
pub struct Icon {
    pub light: String,
    pub dark: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    pub name: String,
    pub title: String,
    pub icon: Option<Icon>,
}


#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    pub api: u64,
    pub id: String,
    pub title: String,
    pub description: String,
    pub author: String,
    pub version: String,
    pub commands: Vec<Command>,
    pub network: Vec<String>,
    pub preferences: Vec<Field>,
    pub icon: Option<Icon>,
    pub programs: Vec<Program>,
    pub oauth: Option<Provider>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Invalid {
    Format,
    /// Pide otra versión de la API.
    Api,
}

#[derive(Clone)]
pub struct Found {
    pub id: String,
    pub dir: PathBuf,
    pub manifest: Result<Manifest, Invalid>,
    /// Sus traducciones, por idioma.
    pub texts: BTreeMap<&'static str, Texts>,
    /// Por comando, cómo se llaman él y la extensión en cada idioma, para buscarlo.
    pub names: Vec<Vec<String>>,
}

impl Found {
    /// El manifiesto en el idioma de Zasbar, si vale.
    pub fn translated(&self) -> Option<Manifest> {
        let manifest = self.manifest.as_ref().ok()?;
        Some(self.texts.get(i18n::code()).map_or_else(|| manifest.clone(), |texts| manifest.translated(texts)))
    }
}

/// Las carpetas con `zasbar.json`, ordenadas por id.
pub fn scan(root: &Path) -> Vec<Found> {
    let Ok(entries) = fs::read_dir(root) else { return Vec::new() };
    let mut found: Vec<Found> = entries
        .flatten()
        .filter_map(|entry| {
            let dir = entry.path();
            let file = dir.join(FILE);
            let size = file.metadata().ok()?.len();
            let id = entry.file_name().to_string_lossy().into_owned();
            let json = if size > MAX_FILE { None } else { fs::read_to_string(&file).ok() };
            let mut manifest = json.ok_or(Invalid::Format).and_then(|json| parse(&id, &json));
            if let Ok(manifest) = &mut manifest {
                let keep = |icon: &mut Option<Icon>| {
                    *icon = icon.take().filter(|i| picture::valid(&dir.join(&i.light)) && picture::valid(&dir.join(&i.dark)));
                };
                keep(&mut manifest.icon);
                manifest.commands.iter_mut().for_each(|c| keep(&mut c.icon));
            }
            let new = manifest.as_ref().is_ok_and(|m| m.api >= 3);
            let texts = i18n::languages().filter(|_| new).map(|(code, _)| (code, texts::load(&dir, code))).collect();
            let names = manifest.as_ref().map_or_else(|_| Vec::new(), |m| names(m, &texts));
            Some(Found { id, dir, manifest, texts, names })
        })
        .collect();
    found.sort_by(|a, b| a.id.cmp(&b.id));
    found
}

fn names(manifest: &Manifest, texts: &BTreeMap<&'static str, Texts>) -> Vec<Vec<String>> {
    let all: Vec<Manifest> = texts.values().map(|t| manifest.translated(t)).chain([manifest.clone()]).collect();
    (0..manifest.commands.len())
        .map(|n| {
            let mut names: Vec<String> = all.iter().flat_map(|m| [m.commands[n].title.clone(), m.title.clone()]).collect();
            names.sort();
            names.dedup();
            names
        })
        .collect()
}

pub fn parse(id: &str, json: &str) -> Result<Manifest, Invalid> {
    let root: Value = serde_json::from_str(json.trim_start_matches('\u{feff}')).map_err(|_| Invalid::Format)?;
    if !(1..=API).contains(&root["api"].as_u64().ok_or(Invalid::Format)?) {
        return Err(Invalid::Api);
    }
    read(id, &root).ok_or(Invalid::Format)
}

fn read(id: &str, root: &Value) -> Option<Manifest> {
    if !valid_id(id) {
        return None;
    }
    let api = root["api"].as_u64()?;
    let commands: Vec<Command> = list(&root["commands"])?
        .iter()
        .map(|c| Some(Command { name: name(&c["name"])?, title: required(&c["title"])?, icon: icon(&c["icon"], api) }))
        .collect::<Option<_>>()?;
    if commands.is_empty() || commands.len() > MAX_COMMANDS {
        return None;
    }
    let network: Vec<String> = list(&root["network"])?
        .iter()
        .map(|d| d.as_str().filter(|d| valid_domain(d)).map(str::to_string))
        .collect::<Option<_>>()?;
    let preferences = list(&root["preferences"])?
        .iter()
        .map(|p| preference(p, api))
        .collect::<Option<_>>()?;
    let programs = programs::parse(&root["programs"])?;
    if (api < 4 && !programs.is_empty()) || (api < 5 && programs.iter().any(|p| p.file.contains('/'))) {
        return None;
    }
    let oauth = oauth::parse(&root["oauth"])?;
    if api < 6 && oauth.is_some() {
        return None;
    }
    Some(Manifest {
        oauth,
        programs,
        api,
        id: id.into(),
        title: required(&root["title"])?,
        description: text(&root["description"]),
        author: text(&root["author"]),
        version: text(&root["version"]),
        commands,
        network,
        preferences,
        icon: icon(&root["icon"], api),
    })
}

/// Un archivo o uno por tema. Lo que no valga deja la extensión sin icono, no la invalida.
fn icon(value: &Value, api: u64) -> Option<Icon> {
    let file = |v: &Value| {
        let name = v.as_str()?;
        let plain = !name.starts_with('.') && !name.contains(['/', '\\', ':', '*', '|']);
        (plain && (name.ends_with(".svg") || name.ends_with(".png"))).then(|| name.to_string())
    };
    if api < 3 {
        return None;
    }
    match value.as_str() {
        Some(_) => file(value).map(|name| Icon { light: name.clone(), dark: name }),
        None => Some(Icon { light: file(&value["light"])?, dark: file(&value["dark"])? }),
    }
}

/// Un ajuste. En la API 1 solo había texto y contraseña, y cualquier otro tipo era texto.
fn preference(value: &Value, api: u64) -> Option<Field> {
    if api >= 2 {
        return fields::parse(value);
    }
    let kind = value["type"].as_str().unwrap_or_default();
    if ["textarea", "toggle", "date", "select", "multiselect"].contains(&kind) {
        return None;
    }
    let mut field = fields::parse(&serde_json::json!({"name": value["name"], "title": value["title"]}))?;
    if kind == "password" {
        field.kind = Kind::Password;
    }
    Some(field)
}

/// Una lista; si no está, vacía; si es otra cosa, el manifiesto no vale.
fn list(value: &Value) -> Option<&[Value]> {
    match value {
        Value::Null => Some(&[]),
        other => other.as_array().map(Vec::as_slice),
    }
}

fn text(value: &Value) -> String {
    // Sin saltos de línea: empujarían el resto del diálogo fuera de la ventana.
    value.as_str().unwrap_or_default().chars().take(MAX_TEXT).map(|c| if c.is_control() { ' ' } else { c }).collect()
}

fn required(value: &Value) -> Option<String> {
    Some(text(value)).filter(|t| !t.trim().is_empty())
}

pub fn valid_id(id: &str) -> bool {
    (1..=40).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub(super) fn name(value: &Value) -> Option<String> {
    let name = value.as_str()?;
    let valid = name.len() <= 40
        && name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    valid.then(|| name.into())
}

/// Un nombre de internet exacto: ni IP, ni comodines, ni nada de la red local.
fn valid_domain(domain: &str) -> bool {
    domain.len() <= 253
        && domain.contains('.')
        && domain.split('.').all(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'))
        // Una última etiqueta con letras descarta las direcciones IP en cualquier forma.
        && domain.rsplit('.').next().is_some_and(|l| l.starts_with(|c: char| c.is_ascii_lowercase()))
        && !domain.ends_with(".localhost")
        && !domain.ends_with(".local")
}
#[cfg(test)]
mod tests {
    #[test]
    fn cada_comando_guarda_sus_nombres_en_ingles_y_traducidos() {
        let json = r#"{"api":3,"title":"Forge","description":"d","commands":[{"name":"a","title":"Search Code"}]}"#;
        let es = [("Forge", "Forja"), ("Search Code", "Buscar código")].map(|(a, b)| (a.to_string(), b.to_string()));
        let texts = std::collections::BTreeMap::from([("es", es.into_iter().collect())]);
        let found = super::names(&super::parse("forge", json).unwrap(), &texts);
        assert_eq!(found, [["Buscar código", "Forge", "Forja", "Search Code"]]);
    }
    use super::*;

    const OK: &str = r#"{"api":1,"title":"GitHub","commands":[{"name":"searchRepos","title":"Buscar código"}],
        "network":["api.github.com"],"preferences":[{"name":"token","title":"Token","type":"password"}]}"#;

    #[test]
    fn una_ruta_dentro_del_zip_pide_la_api_5() {
        let json = |api: u8| format!(r#"{{"api":{api},"title":"D","commands":[{{"name":"c","title":"C"}}],"programs":[{{"name":"t","url":"https://github.com/o/r/releases/download/v1/a.zip","sha256":"{}","size":1,"file":"bin/t.exe"}}]}}"#, "a".repeat(64));
        assert!(parse("demo", &json(4)).is_err());
        assert!(parse("demo", &json(5)).is_ok());
    }

    #[test]
    fn iniciar_sesion_pide_la_api_6() {
        let json = |api: u8| format!(r#"{{"api":{api},"title":"D","commands":[{{"name":"c","title":"C"}}],"oauth":{{"name":"N","authorize":"https://a.com/a","token":"https://a.com/t","scopes":[]}}}}"#);
        assert!(parse("demo", &json(5)).is_err());
        assert_eq!(parse("demo", &json(6)).unwrap().oauth.unwrap().name, "N");
    }

    #[test]
    fn el_titulo_no_tiene_saltos_de_linea() {
        let json = r#"{"api":1,"title":"a\n\n\tb","commands":[{"name":"c","title":"C"}]}"#;
        assert_eq!(parse("demo", json).unwrap().title, "a   b");
    }

    #[test]
    fn lee_un_manifiesto() {
        let m = parse("github", &format!("\u{feff}{OK}")).unwrap();
        assert_eq!(m.commands[0].title, "Buscar código");
        assert!(m.preferences[0].kind == Kind::Password && m.network == ["api.github.com"]);
    }

    #[test]
    fn un_tipo_nuevo_exige_api_2() {
        let toggle = OK.replace("\"type\":\"password\"", "\"type\":\"toggle\"");
        assert!(parse("github", &toggle).is_err());
        let two = parse("github", &toggle.replace("\"api\":1", "\"api\":2")).unwrap();
        assert_eq!(two.preferences[0].kind, Kind::Toggle);
    }

    #[test]
    fn un_icono_es_un_archivo_de_la_carpeta() {
        let with = |icon: &str, api: u8| parse("github", &OK.replace("\"api\":1", &format!("\"api\":{api},\"icon\":{icon}"))).unwrap().icon;
        assert_eq!(with("\"a.svg\"", 3), Some(Icon { light: "a.svg".into(), dark: "a.svg".into() }));
        assert_eq!(with(r#"{"light":"a.png","dark":"b.svg"}"#, 3), Some(Icon { light: "a.png".into(), dark: "b.svg".into() }));
        for bad in ["\"../a.svg\"", "\"sub/a.png\"", "\"C:\\\\a.png\"", "\"a.ico\"", "\"a|b.svg\"", r#"{"light":"a.svg"}"#, "5"] {
            assert_eq!(with(bad, 3), None, "{bad}");
        }
        assert_eq!(with("\"a.svg\"", 2), None);
        let command = OK.replace("\"api\":1", "\"api\":3").replace("\"name\":\"searchRepos\"", "\"name\":\"searchRepos\",\"icon\":\"c.svg\"");
        assert_eq!(parse("github", &command).unwrap().commands[0].icon.as_ref().unwrap().light, "c.svg");
    }

    #[test]
    fn rechaza_lo_que_no_vale() {
        assert!(matches!(parse("github", &OK.replace("\"api\":1", "\"api\":8")), Err(Invalid::Api)));
        let programs = r#""programs":[{"name":"t","url":"https://github.com/o/r/releases/download/v1/a.exe","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","size":1,"file":"a.exe"}],"network""#;
        let with = OK.replace("\"network\"", programs);
        assert_eq!(parse("github", &with.replace("\"api\":1", "\"api\":4")).unwrap().programs[0].name, "t");
        assert!(parse("github", &with).is_err());
        for bad in ["localhost", "127.0.0.1", "*.github.com", "api.github.com:8080", "a.local", "github"] {
            assert!(parse("github", &OK.replace("api.github.com", bad)).is_err(), "{bad}");
        }
        assert!(parse("Git Hub", OK).is_err());
        assert!(parse("github", &OK.replace("searchRepos", "a b")).is_err());
        assert!(parse("github", "{").is_err());
    }
}
