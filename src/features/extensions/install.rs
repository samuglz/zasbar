//! Instalar y quitar extensiones de la tienda: o entera, o no cambia nada.

use super::{
    catalog::{Listing, SignIn},
    manifest,
};
use std::{fs, path::Path};

#[derive(Debug, PartialEq)]
pub enum Failed {
    Download,
    Invalid,
    Disk,
}

/// Descarga a `staging`, comprueba y solo entonces sustituye lo que hubiera.
pub fn install(listing: &Listing, root: &Path, staging: &Path, fetch: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<(), Failed> {
    let new = staging.join(&listing.id);
    let result = download(listing, &new, fetch).and_then(|_| replace(&new, &root.join(&listing.id), &staging.join(format!("{}.old", listing.id))));
    let _ = fs::remove_dir_all(&new);
    result
}

fn download(listing: &Listing, new: &Path, fetch: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<(), Failed> {
    let _ = fs::remove_dir_all(new);
    fs::create_dir_all(new.join("lang")).map_err(|_| Failed::Disk)?;
    for (file, size) in &listing.files {
        let content = fetch(&listing.path(file)).filter(|c| c.len() as u64 == *size).ok_or(Failed::Download)?;
        fs::write(new.join(file), content).map_err(|_| Failed::Disk)?;
    }
    // Lo descargado tiene que ser lo que se enseñó, sobre todo a dónde se conecta.
    let json = fs::read_to_string(new.join("zasbar.json")).map_err(|_| Failed::Invalid)?;
    let found = manifest::parse(&listing.id, json.trim_start_matches('\u{feff}')).map_err(|_| Failed::Invalid)?;
    let programs: Vec<_> = found.programs.iter().map(|p| (p.name.clone(), p.url.clone(), p.size)).collect();
    let oauth = found.oauth.as_ref().map(|p| SignIn { name: p.name.clone(), hosts: p.hosts(), client_id: p.app.as_ref().map(|a| a.id.clone()), scopes: p.scopes.clone() });
    let same = found.network == listing.network && found.version == listing.version && programs == listing.programs && oauth == listing.oauth;
    same.then_some(()).ok_or(Failed::Invalid)
}

/// La anterior se aparta antes, para devolverla si la nueva no llega a su sitio.
fn replace(new: &Path, target: &Path, old: &Path) -> Result<(), Failed> {
    let _ = fs::remove_dir_all(old);
    let existed = target.exists();
    let moved = target.parent().map_or(Ok(()), fs::create_dir_all).and_then(|_| if existed { fs::rename(target, old) } else { Ok(()) });
    moved.map_err(|_| Failed::Disk)?;
    if fs::rename(new, target).is_err() {
        let _ = existed.then(|| fs::rename(old, target));
        return Err(Failed::Disk);
    }
    let _ = fs::remove_dir_all(old);
    Ok(())
}

/// Se aparta de una vez y luego se borra, para no dejarla a medias.
pub fn remove(id: &str, root: &Path, staging: &Path) -> bool {
    let old = staging.join(format!("{id}.old"));
    let _ = fs::remove_dir_all(&old);
    let moved = manifest::valid_id(id) && fs::create_dir_all(staging).and_then(|_| fs::rename(root.join(id), &old)).is_ok();
    if moved {
        let _ = fs::remove_dir_all(&old);
    }
    moved
}

#[cfg(test)]
mod tests {
    use super::super::catalog::{tests, Catalog};
    use super::*;

    const MANIFEST: &str = r#"{"api":3,"title":"Demo","version":"1.0.0","commands":[{"name":"c","title":"C"}],"network":["a.com"]}"#;

    fn listing(manifest: &str, code: &str) -> Listing {
        let mut l = tests::listing("demo");
        l["files"] = serde_json::json!([{"path": "zasbar.json", "size": manifest.len()}, {"path": "index.js", "size": code.len()}, {"path": "lang/es.json", "size": 2}]);
        l["icon"] = serde_json::Value::Null;
        Catalog::parse(&tests::text(vec![l], &[])).unwrap().extensions.remove(0)
    }

    fn served(manifest: &'static str, code: &'static str) -> impl Fn(&str) -> Option<Vec<u8>> {
        move |path| Some(if path.ends_with("zasbar.json") { manifest } else if path.ends_with("index.js") { code } else { "{}" }.into())
    }

    #[test]
    fn instala_entera_o_no_cambia_nada() {
        let base = std::env::temp_dir().join(format!("zasbar-instala-{}", std::process::id()));
        let (root, staging) = (base.join("extensions"), base.join("downloads"));
        let code = || fs::read_to_string(root.join("demo").join("index.js")).unwrap();
        install(&listing(MANIFEST, "one"), &root, &staging, &served(MANIFEST, "one")).unwrap();
        assert_eq!(code(), "one");
        assert!(root.join("demo").join("lang").join("es.json").exists());
        // Red cortada, un tamaño que no es, un manifiesto que no vale o que pide otros dominios.
        let cut = |path: &str| (!path.ends_with("index.js")).then(|| MANIFEST.into());
        assert_eq!(install(&listing(MANIFEST, "two"), &root, &staging, &cut), Err(Failed::Download));
        assert_eq!(install(&listing(MANIFEST, "two"), &root, &staging, &served(MANIFEST, "longer")), Err(Failed::Download));
        assert_eq!(install(&listing("{}", "two"), &root, &staging, &served("{}", "two")), Err(Failed::Invalid));
        const OTHER: &str = r#"{"api":3,"title":"Demo","version":"1.0.0","commands":[{"name":"c","title":"C"}],"network":["evil.com"]}"#;
        assert_eq!(install(&listing(OTHER, "two"), &root, &staging, &served(OTHER, "two")), Err(Failed::Invalid));
        // Un inicio de sesión que la tarjeta no anunciaba.
        const SIGNS: &str = r#"{"api":6,"title":"Demo","version":"1.0.0","commands":[{"name":"c","title":"C"}],"network":["a.com"],"oauth":{"name":"N","authorize":"https://a.com/a","token":"https://a.com/t","scopes":[]}}"#;
        assert_eq!(install(&listing(SIGNS, "two"), &root, &staging, &served(SIGNS, "two")), Err(Failed::Invalid));
        // Un programa que la tarjeta no anunciaba.
        const EXTRA: &str = r#"{"api":4,"title":"Demo","version":"1.0.0","commands":[{"name":"c","title":"C"}],"network":["a.com"],"programs":[{"name":"t","url":"https://github.com/o/r/releases/download/v1/a.zip","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","size":7,"file":"t.exe"}]}"#;
        assert_eq!(install(&listing(EXTRA, "two"), &root, &staging, &served(EXTRA, "two")), Err(Failed::Invalid));
        assert_eq!(code(), "one");
        install(&listing(MANIFEST, "two"), &root, &staging, &served(MANIFEST, "two")).unwrap();
        assert_eq!(code(), "two");
        assert!(!remove("..", &root, &staging));
        assert!(remove("demo", &root, &staging));
        assert!(!root.join("demo").exists() && root.exists());
        fs::remove_dir_all(&base).unwrap();
    }
}
