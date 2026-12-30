//! Los programas que una extensión declara: se bajan de las publicaciones de GitHub y solo se
//! usan si son exactamente los anunciados.

use super::check::safe_name;
use crate::platform::{hash, http, process, shell};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

const MAX_PROGRAMS: usize = 3;
const MAX_SIZE: u64 = 100 * 1024 * 1024;
const PREFIX: &str = "https://github.com/";

#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub name: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
    /// El `.exe` que se usa; en un zip, con sus carpetas (`bin/gh.exe`).
    pub file: String,
}

#[derive(Debug, PartialEq)]
pub enum Failed {
    Download,
    Checksum,
    Archive,
    Disk,
}

/// La lista del manifiesto; `None` si algo no vale.
pub fn parse(value: &Value) -> Option<Vec<Program>> {
    let list = match value {
        Value::Null => return Some(Vec::new()),
        other => other.as_array().filter(|l| l.len() <= MAX_PROGRAMS)?,
    };
    let mut found: Vec<Program> = Vec::new();
    for value in list {
        let text = |key: &str| value[key].as_str().map(String::from);
        let program = Program {
            name: text("name")?,
            url: text("url")?,
            sha256: text("sha256")?,
            size: value["size"].as_u64().filter(|s| (1..=MAX_SIZE).contains(s))?,
            file: text("file")?,
        };
        let named = !program.name.is_empty() && program.name.len() <= 40 && program.name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        let hashed = program.sha256.len() == 64 && program.sha256.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        // Con `-` delante, `tar` la tomaría por una opción.
        // En un zip puede estar en carpetas; cada parte es un nombre, así que no sale de él.
        let inside = program.file.split('/').all(safe_name) && (program.url.ends_with(".zip") || !program.file.contains('/'));
        let exe = inside && program.file.len() <= 200 && program.file.ends_with(".exe") && !program.file.starts_with('-');
        if !(named && hashed && exe && valid_url(&program.url)) || found.iter().any(|p| p.name == program.name) {
            return None;
        }
        found.push(program);
    }
    Some(found)
}

/// Solo `github.com/<dueño>/<repo>/releases/download/<etiqueta>/<archivo>`.
pub fn valid_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix(PREFIX) else { return false };
    let parts: Vec<&str> = rest.split('/').collect();
    let plain = |p: &&str| !p.is_empty() && *p != "." && *p != ".." && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-+@".contains(&b));
    url.len() <= 500 && parts.len() == 6 && parts.iter().all(plain) && parts[2..4] == ["releases", "download"] && (url.ends_with(".zip") || url.ends_with(".exe"))
}

/// Uno por programa: dos pueden salir del mismo zip. Empieza por la huella, para limpiar.
fn folder(program: &Program) -> String {
    format!("{}-{}", program.sha256, program.name)
}

/// El que ya está bajado y comprobado. `dir` es la carpeta de programas de la extensión.
pub fn installed(program: &Program, dir: &Path) -> Option<PathBuf> {
    Some(dir.join(folder(program)).join(&program.file)).filter(|f| f.is_file())
}

/// Lo baja con `fetch` (dirección, destino, tamaño) si no está. Entero o nada.
pub fn ensure(program: &Program, dir: &Path, fetch: &dyn Fn(&str, &Path, u64) -> bool) -> Result<PathBuf, Failed> {
    if let Some(found) = installed(program, dir) {
        return Ok(found);
    }
    let own = folder(program);
    let (part, unpacked, target) = (dir.join(format!("{own}.part")), dir.join(format!("{own}.tmp")), dir.join(&own));
    let clean = || {
        let _ = fs::remove_file(&part);
        let _ = fs::remove_dir_all(&unpacked);
    };
    clean();
    let result = (|| {
        fs::create_dir_all(&unpacked).map_err(|_| Failed::Disk)?;
        if !fetch(&program.url, &part, program.size) {
            return Err(Failed::Download);
        }
        if hash::sha256(&part).as_deref() != Some(program.sha256.as_str()) {
            return Err(Failed::Checksum);
        }
        if program.url.ends_with(".zip") {
            unzip(&part, &unpacked, &program.file)?;
        } else {
            fs::rename(&part, unpacked.join(&program.file)).map_err(|_| Failed::Disk)?;
        }
        if !unpacked.join(&program.file).is_file() {
            return Err(Failed::Archive);
        }
        let _ = fs::remove_dir_all(&target);
        fs::rename(&unpacked, &target).map_err(|_| Failed::Disk)?;
        Ok(target.join(&program.file))
    })();
    clean();
    result
}

/// Solo sale del zip el archivo nombrado, con el `tar.exe` de Windows.
fn unzip(zip: &Path, into: &Path, file: &str) -> Result<(), Failed> {
    let exe = shell::system(r"System32\tar.exe");
    let args = ["-xf".into(), zip.to_string_lossy().into_owned(), "-C".into(), into.to_string_lossy().into_owned(), file.into()];
    match process::run(Path::new(&exe), &args, &[], b"", Duration::from_secs(60)) {
        Ok(out) if out.code == 0 => Ok(()),
        _ => Err(Failed::Archive),
    }
}

/// La descarga de verdad.
pub fn download(url: &str, target: &Path, size: u64) -> bool {
    valid_url(url) && url.strip_prefix(PREFIX).is_some_and(|path| http::save("github.com", &format!("/{path}"), target, size))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::Cell;

    const URL: &str = "https://github.com/o/r/releases/download/v1/a.zip";

    #[test]
    fn saca_un_exe_de_una_carpeta_del_zip() {
        let base = std::env::temp_dir().join(format!("zasbar-carpeta-{}", std::process::id()));
        fs::create_dir_all(base.join("source/top/bin")).unwrap();
        fs::write(base.join("source/top/bin/tool.exe"), "programa").unwrap();
        fs::write(base.join("source/top/LICENSE"), "texto").unwrap();
        let zip = base.join("a.zip");
        let exe = shell::system(r"System32\tar.exe");
        let args = ["-a", "-cf", zip.to_str().unwrap(), "-C", base.join("source").to_str().unwrap(), "top"].map(String::from);
        assert_eq!(process::run(Path::new(&exe), &args, &[], b"", Duration::from_secs(20)).unwrap().code, 0);
        let program = Program { name: "t".into(), url: URL.into(), sha256: hash::sha256(&zip).unwrap(), size: fs::metadata(&zip).unwrap().len(), file: "top/bin/tool.exe".into() };
        let path = ensure(&program, &base.join("p"), &|_, target, _| fs::copy(&zip, target).is_ok()).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "programa");
        assert!(!path.parent().unwrap().parent().unwrap().join("LICENSE").exists());
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn dos_programas_del_mismo_zip() {
        let base = std::env::temp_dir().join(format!("zasbar-pareja-{}", std::process::id()));
        fs::create_dir_all(&base).unwrap();
        fs::write(base.join("a.exe"), "uno").unwrap();
        let sha256 = hash::sha256(&base.join("a.exe")).unwrap();
        let first = Program { name: "a".into(), url: "https://github.com/o/r/releases/download/v1/a.exe".into(), sha256, size: 3, file: "a.exe".into() };
        let second = Program { name: "b".into(), file: "b.exe".into(), ..first.clone() };
        let fetch = |_: &str, target: &Path, _: u64| fs::copy(base.join("a.exe"), target).is_ok();
        let one = ensure(&first, &base.join("p"), &fetch).unwrap();
        let two = ensure(&second, &base.join("p"), &fetch).unwrap();
        assert!(one.is_file() && two.is_file());
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn solo_acepta_publicaciones_de_github() {
        let good = json!({"name": "bw", "url": URL, "sha256": "a".repeat(64), "size": 5, "file": "bw.exe"});
        assert_eq!(parse(&json!([good])).unwrap()[0].file, "bw.exe");
        assert_eq!(parse(&Value::Null), Some(vec![]));
        let mut nested = good.clone();
        nested["file"] = "gh_2/bin/gh.exe".into();
        assert!(parse(&json!([nested])).is_some());
        let with = |key: &str, value: Value| {
            let mut p = good.clone();
            p[key] = value;
            json!([p])
        };
        let bad = [
            with("url", "https://evil.com/o/r/releases/download/v1/a.zip".into()),
            with("url", "http://github.com/o/r/releases/download/v1/a.zip".into()),
            with("url", "https://github.com/o/r/raw/main/v1/a.zip".into()),
            with("url", "https://github.com/o/r/releases/download/../a.zip".into()),
            with("url", "https://github.com/o/r/releases/download/v1/a.zip?x=.zip".into()),
            with("url", "https://github.com/o/r/releases/download/v1/a.msi".into()),
            with("file", "x.bat".into()),
            with("file", r"a\b.exe".into()),
            with("file", "-C.exe".into()),
            with("file", "../x.exe".into()),
            with("file", "a/../x.exe".into()),
            with("file", "/x.exe".into()),
            with("file", "a//x.exe".into()),
            with("file", "C:/x.exe".into()),
            json!([{"name": "bw", "url": "https://github.com/o/r/releases/download/v1/a.exe", "sha256": "a".repeat(64), "size": 5, "file": "bin/bw.exe"}]),
            with("sha256", "ab".into()),
            with("size", 0.into()),
            with("size", (MAX_SIZE + 1).into()),
            with("name", "a b".into()),
            json!([good, good]),
            json!((0..4).map(|n| { let mut p = good.clone(); p["name"] = n.to_string().into(); p }).collect::<Vec<_>>()),
            json!({}),
        ];
        for (n, value) in bad.iter().enumerate() {
            assert_eq!(parse(value), None, "{n}");
        }
    }

    #[test]
    fn entero_o_nada() {
        let base = std::env::temp_dir().join(format!("zasbar-programas-{}", std::process::id()));
        let (source, dir) = (base.join("source"), base.join("programs"));
        fs::create_dir_all(source.join("sub")).unwrap();
        fs::write(source.join("tool.exe"), "programa").unwrap();
        fs::write(source.join("other.txt"), "otro").unwrap();
        let zip = base.join("a.zip");
        let exe = shell::system(r"System32\tar.exe");
        let args = ["-a", "-cf", zip.to_str().unwrap(), "-C", source.to_str().unwrap(), "tool.exe", "other.txt"].map(String::from);
        assert_eq!(process::run(Path::new(&exe), &args, &[], b"", Duration::from_secs(20)).unwrap().code, 0);
        let program = Program { name: "t".into(), url: URL.into(), sha256: hash::sha256(&zip).unwrap(), size: fs::metadata(&zip).unwrap().len(), file: "tool.exe".into() };
        let calls = Cell::new(0);
        let good = |_: &str, target: &Path, _: u64| {
            calls.set(calls.get() + 1);
            fs::copy(&zip, target).is_ok()
        };
        let cut = |_: &str, target: &Path, _: u64| fs::write(target, "PK").is_err();
        let empty = || fs::read_dir(&dir).unwrap().next().is_none();

        assert_eq!(ensure(&program, &dir, &cut), Err(Failed::Download));
        assert!(empty());
        let wrong = Program { sha256: "0".repeat(64), ..program.clone() };
        assert_eq!(ensure(&wrong, &dir, &good), Err(Failed::Checksum));
        assert!(empty());
        let missing = Program { file: "none.exe".into(), ..program.clone() };
        assert_eq!(ensure(&missing, &dir, &good), Err(Failed::Archive));
        assert!(empty());

        let path = ensure(&program, &dir, &good).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "programa");
        assert!(!path.with_file_name("other.txt").exists());
        let before = calls.get();
        assert_eq!((ensure(&program, &dir, &good), calls.get()), (Ok(path), before));

        // Un `.exe` suelto se guarda con el nombre declarado.
        let single = Program { url: URL.replace(".zip", ".exe"), ..program.clone() };
        let single = Program { sha256: hash::sha256(&source.join("tool.exe")).unwrap(), ..single };
        let found = ensure(&single, &dir, &|_, target, _| fs::copy(source.join("tool.exe"), target).is_ok()).unwrap();
        assert_eq!(fs::read_to_string(found).unwrap(), "programa");
        fs::remove_dir_all(&base).unwrap();
    }
}
