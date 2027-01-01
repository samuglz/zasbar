//! `zasbar --check <carpeta>`: si una extensión se puede publicar en la tienda, y su ficha.

use super::{
    fields::Kind,
    manifest::{self, Invalid, Manifest},
    picture, texts,
};
use crate::features::i18n;
use serde_json::{json, Map, Value};
use std::{fs, path::Path};

pub(super) const MAX_FILES: usize = 30;
pub(super) const MAX_SHOTS: usize = 3;
pub(super) const MAX_TOTAL: u64 = 3 * 1024 * 1024;
const MAX_CODE: u64 = 2 * 1024 * 1024;
const MAX_LINE: usize = 500;

/// El informe (`errors`, `warnings` y `card`) y si se puede publicar.
pub fn run(dir: &Path) -> (Value, bool) {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let dir = std::path::absolute(dir).unwrap_or_else(|_| dir.into());
    let id = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();

    let files = files(&dir, &mut errors);
    if files.len() > MAX_FILES {
        errors.push(format!("More than {MAX_FILES} files"));
    }
    if files.iter().map(|f| f.1).sum::<u64>() > MAX_TOTAL {
        errors.push("The folder is larger than 3 MB".into());
    }
    match files.iter().find(|f| f.0 == "index.js") {
        None => errors.push("index.js is missing".into()),
        Some(f) if f.1 > MAX_CODE => errors.push("index.js is larger than 2 MB".into()),
        Some(_) => {}
    }
    if !files.iter().any(|f| f.0 == "README.md" && f.1 > 0) {
        errors.push("README.md is missing".into());
    }
    for (path, _) in files.iter().filter(|f| f.0.ends_with(".js")) {
        if fs::read_to_string(dir.join(path)).is_ok_and(|code| code.lines().any(|l| l.len() > MAX_LINE)) {
            warnings.push(format!("{path} has lines longer than {MAX_LINE} characters: it must be readable source"));
        }
    }
    for (code, _) in i18n::languages() {
        let path = format!("lang/{code}.json");
        if files.iter().any(|f| f.0 == path) && !strings(&dir.join(&path)) {
            errors.push(format!("{path} must be an object of non-empty strings, up to 64 KB"));
        }
    }

    let shots = shots(&dir, &mut errors);

    let json = fs::read_to_string(dir.join("zasbar.json")).unwrap_or_default();
    let json = json.trim_start_matches('\u{feff}');
    let manifest = match manifest::parse(&id, json) {
        Ok(manifest) => Some(manifest),
        Err(Invalid::Api) => {
            errors.push("zasbar.json asks for a newer API".into());
            None
        }
        Err(Invalid::Format) => {
            errors.push("zasbar.json is missing or not valid, or the folder name is not a valid id".into());
            None
        }
    };
    if let Some(m) = &manifest {
        check_manifest(&dir, m, &serde_json::from_str(json).unwrap_or_default(), &mut errors);
    }

    let card = manifest.filter(|_| errors.is_empty()).map(|m| card(&dir, &m, &files, &shots));
    let ok = card.is_some();
    (json!({"errors": errors, "warnings": warnings, "card": card}), ok)
}

fn check_manifest(dir: &Path, m: &Manifest, raw: &Value, errors: &mut Vec<String>) {
    let numbers: Vec<_> = m.version.split('.').collect();
    if numbers.len() != 3 || numbers.iter().any(|n| n.parse::<u32>().is_err()) {
        errors.push("version must be three numbers, like 1.0.0".into());
    }
    if m.icon.is_none() {
        errors.push("The extension needs a valid icon".into());
    }
    // `parse` deja sin icono lo que no vale: aquí hay que decirlo.
    let commands = raw["commands"].as_array().into_iter().flatten().zip(&m.commands);
    for (json, icon) in std::iter::once((raw, &m.icon)).chain(commands.map(|(json, c)| (json, &c.icon))) {
        let usable = icon.as_ref().is_some_and(|i| picture::valid(&dir.join(&i.light)) && picture::valid(&dir.join(&i.dark)));
        if !json["icon"].is_null() && !usable {
            errors.push(format!("This icon is not valid: {}", json["icon"]));
        }
    }
}

/// Un nombre que se puede pedir por internet y crear en Windows.
pub fn safe_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().to_ascii_uppercase();
    let numbered = stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.ends_with(|c: char| c.is_ascii_digit());
    !name.is_empty()
        && !name.starts_with('.')
        && !name.ends_with('.')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        && !["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        && !numbered
}

/// Las capturas de la ficha. No son parte de lo que se instala.
fn shots(dir: &Path, errors: &mut Vec<String>) -> Vec<String> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir.join("screenshots")).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if safe_name(&name) && entry.path().is_file() && picture::screenshot(&entry.path()) {
            found.push(name);
        } else {
            errors.push(format!("Not a valid screenshot (PNG, up to 1000 x 625 and 500 KB): screenshots/{name}"));
        }
    }
    if found.len() > MAX_SHOTS {
        errors.push(format!("More than {MAX_SHOTS} screenshots"));
    }
    found.sort();
    found
}

/// Los archivos, con su tamaño. Las subcarpetas son `lang` y `screenshots`, que se lee aparte.
fn files(dir: &Path, errors: &mut Vec<String>) -> Vec<(String, u64)> {
    let mut found = Vec::new();
    for prefix in ["", "lang/"] {
        for entry in fs::read_dir(dir.join(prefix)).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = format!("{prefix}{name}");
            match entry.metadata() {
                Ok(meta) if meta.is_dir() && (path == "lang" || path == "screenshots") => {}
                Ok(meta) if meta.is_file() && safe_name(&name) => found.push((path, meta.len())),
                _ => errors.push(format!("Not allowed: {path}")),
            }
        }
    }
    found.sort();
    found
}

fn strings(file: &Path) -> bool {
    let small = file.metadata().is_ok_and(|m| m.len() <= 64 * 1024);
    let json = small.then(|| fs::read_to_string(file).ok()).flatten();
    let value: Option<Map<String, Value>> = json.and_then(|j| serde_json::from_str(j.trim_start_matches('\u{feff}')).ok());
    value.is_some_and(|o| o.values().all(|v| v.as_str().is_some_and(|s| !s.trim().is_empty())))
}

/// Lo que la tienda enseña de ella antes de instalarla.
fn card(dir: &Path, m: &Manifest, files: &[(String, u64)], shots: &[String]) -> Value {
    let shown = |m: &Manifest| json!({"title": m.title, "description": m.description, "commands": m.commands.iter().map(|c| &c.title).collect::<Vec<_>>()});
    let mut card = Map::new();
    for (code, _) in i18n::languages() {
        card.insert(code.into(), shown(&m.translated(&texts::load(dir, code))));
    }
    let passwords: Vec<_> = m.preferences.iter().filter(|p| p.kind == Kind::Password).map(|p| &p.title).collect();
    card.extend([
        ("id".into(), json!(m.id)),
        ("api".into(), json!(m.api)),
        ("version".into(), json!(m.version)),
        ("author".into(), json!(m.author)),
        ("network".into(), json!(m.network)),
        ("passwords".into(), json!(passwords)),
        ("oauth".into(), m.oauth.as_ref().map(|p| json!({"name": p.name, "hosts": p.hosts(), "clientId": p.app.as_ref().map(|a| &a.id), "scopes": p.scopes})).into()),
        ("programs".into(), m.programs.iter().map(|p| json!({"name": p.name, "url": p.url, "size": p.size})).collect()),
        ("icon".into(), json!(m.icon.as_ref().map(|i| json!({"light": i.light, "dark": i.dark})))),
        ("screenshots".into(), json!(shots)),
        ("files".into(), json!(files.iter().map(|(path, size)| json!({"path": path, "size": size})).collect::<Vec<_>>())),
    ]);
    Value::Object(card)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};

    const MANIFEST: &str = r#"{"api":3,"title":"Demo","version":"1.0.0","icon":"a.svg","commands":[{"name":"c","title":"C"}]}"#;

    /// Una extensión publicable.
    fn good(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zasbar-check-{}-{name}", std::process::id())).join("demo");
        fs::create_dir_all(dir.join("lang")).unwrap();
        for (file, text) in [("zasbar.json", MANIFEST), ("index.js", "export function c() {}"), ("README.md", "# Demo"), ("a.svg", "<svg/>"), ("lang/es.json", r#"{"C":"Ce"}"#)] {
            fs::write(dir.join(file), text).unwrap();
        }
        dir
    }

    #[test]
    fn el_ejemplo_pasa() {
        let (report, ok) = run(&Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/extensions/github"));
        assert!(ok, "{report}");
        let card = &report["card"];
        assert_eq!((card["id"].as_str(), card["es"]["commands"][0].as_str()), (Some("github"), Some("Buscar repositorios de GitHub")));
        assert_eq!(card["passwords"][0], "Personal access token");
        assert!(card["files"].as_array().unwrap().iter().any(|f| f["path"] == "lang/es.json"));
    }

    #[test]
    fn la_ficha_dice_que_programas_descarga() {
        let dir = good("programas");
        let program = format!(r#""api":4,"programs":[{{"name":"t","url":"https://github.com/o/r/releases/download/v1/a.zip","sha256":"{}","size":7,"file":"t.exe"}}]"#, "a".repeat(64));
        fs::write(dir.join("zasbar.json"), MANIFEST.replace(r#""api":3"#, &program)).unwrap();
        let (report, ok) = run(&dir);
        assert!(ok, "{report}");
        assert_eq!(report["card"]["programs"], json!([{"name": "t", "url": "https://github.com/o/r/releases/download/v1/a.zip", "size": 7}]));
        fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }

    #[test]
    fn la_ficha_dice_con_quien_inicia_sesion() {
        let dir = good("sesion");
        let oauth = r#""api":6,"oauth":{"name":"N","authorize":"https://a.com/a","token":"https://b.com/t","clientId":"id","clientSecret":"clave","scopes":["read"]}"#;
        fs::write(dir.join("zasbar.json"), MANIFEST.replace(r#""api":3"#, oauth)).unwrap();
        let (report, ok) = run(&dir);
        assert!(ok, "{report}");
        assert_eq!(report["card"]["oauth"], json!({"name": "N", "hosts": ["a.com", "b.com"], "clientId": "id", "scopes": ["read"]}));
        fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }

    #[test]
    fn lo_que_no_se_publica() {
        let (report, ok) = run(&good("bien"));
        assert!(ok, "{report}");
        type Break = fn(&Path);
        let cases: [(&str, Break); 14] = [
            ("manifiesto", |d| fs::write(d.join("zasbar.json"), "{").unwrap()),
            ("sin-readme", |d| fs::remove_file(d.join("README.md")).unwrap()),
            ("sin-icono", |d| fs::write(d.join("zasbar.json"), MANIFEST.replace(r#""icon":"a.svg","#, "")).unwrap()),
            ("icono-malo", |d| fs::write(d.join("a.svg"), "<svg><image/></svg>").unwrap()),
            ("icono-de-comando", |d| fs::write(d.join("zasbar.json"), MANIFEST.replace(r#""name":"c","#, r#""name":"c","icon":"no.svg","#)).unwrap()),
            ("version", |d| fs::write(d.join("zasbar.json"), MANIFEST.replace("1.0.0", "1.0")).unwrap()),
            ("sin-codigo", |d| fs::remove_file(d.join("index.js")).unwrap()),
            ("codigo-grande", |d| fs::write(d.join("index.js"), "a\n".repeat(1024 * 1024 + 1)).unwrap()),
            ("idioma", |d| fs::write(d.join("lang/es.json"), r#"{"C":1}"#).unwrap()),
            ("carpeta", |d| fs::create_dir(d.join("src")).unwrap()),
            ("nombre", |d| fs::write(d.join("a b.txt"), "").unwrap()),
            ("reservado", |d| fs::write(d.join("con.js"), "").unwrap()),
            ("demasiados", |d| (0..31).for_each(|n| fs::write(d.join(format!("{n}.txt")), "").unwrap())),
            ("pesado", |d| fs::write(d.join("big.txt"), "a\n".repeat(1_600_000)).unwrap()),
        ];
        for (name, spoil) in cases {
            let dir = good(name);
            spoil(&dir);
            let (report, ok) = run(&dir);
            assert!(!ok && report["card"].is_null() && !report["errors"].as_array().unwrap().is_empty(), "{name}: {report}");
            fs::remove_dir_all(dir.parent().unwrap()).unwrap();
        }
    }

    #[test]
    fn las_capturas_van_aparte() {
        let png = [b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".as_slice(), &640u32.to_be_bytes(), &400u32.to_be_bytes()].concat();
        let dir = good("capturas");
        fs::create_dir(dir.join("screenshots")).unwrap();
        fs::write(dir.join("screenshots/1.png"), &png).unwrap();
        let (report, ok) = run(&dir);
        assert!(ok, "{report}");
        assert_eq!(report["card"]["screenshots"], json!(["1.png"]));
        assert!(!report["card"]["files"].to_string().contains("screenshots"), "{report}");
        for name in ["2.png", "3.png", "4.png"] {
            fs::write(dir.join("screenshots").join(name), &png).unwrap();
        }
        assert!(!run(&dir).1);
        fs::remove_file(dir.join("screenshots/4.png")).unwrap();
        fs::write(dir.join("screenshots/3.png"), "no").unwrap();
        assert!(!run(&dir).1);
        fs::remove_file(dir.join("screenshots/3.png")).unwrap();
        fs::create_dir(dir.join("screenshots/more")).unwrap();
        assert!(!run(&dir).1);
        fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }

    #[test]
    fn una_linea_larga_solo_avisa() {
        let dir = good("larga");
        fs::write(dir.join("index.js"), format!("// {}", "x".repeat(501))).unwrap();
        let (report, ok) = run(&dir);
        assert!(ok && report["warnings"][0].as_str().unwrap().contains("index.js"), "{report}");
        fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }
}
