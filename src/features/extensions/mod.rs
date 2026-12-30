//! Extensiones de terceros: JavaScript en un proceso aparte, con permisos declarados.

pub mod catalog;
pub mod check;
pub mod engine;
pub mod feature;
pub mod fetch;
pub mod fields;
pub mod host;
pub mod install;
pub mod manifest;
pub mod markdown;
pub mod picture;
pub mod protocol;
pub mod session;
pub mod store;
pub mod texts;

use crate::features::{data_file, i18n, Feature, PICTURE};
use feature::ExtensionFeature;
use manifest::{Found, Manifest};
use protocol::Init;
use session::Session;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use store::Store;

/// Delante del id de la fila de un comando de extensión: `>ext:<extensión>:<comando>`.
pub const PREFIX: &str = ">ext:";

type Changed = Arc<dyn Fn() + Send + Sync>;

/// Un comando tal como sale en el buscador.
pub struct CommandRow {
    pub id: String,
    pub title: String,
    pub extension: String,
    /// Como los escribe la extensión, para encontrarlo también en inglés.
    pub english: String,
    pub extension_english: String,
    pub picture: Option<String>,
}

/// El icono de `Item.icon`: la ruta para el tema claro y la del oscuro.
pub fn picture(dir: &Path, icon: &manifest::Icon) -> String {
    format!("{PICTURE}{}|{}", dir.join(&icon.light).display(), dir.join(&icon.dark).display())
}

/// Las extensiones instaladas y lo que se sabe de cada una.
pub struct Extensions {
    root: Option<PathBuf>,
    found: Mutex<Vec<Found>>,
    store: Store,
    changed: Mutex<Option<Changed>>,
}

impl Extensions {
    pub fn load() -> Arc<Self> {
        Self::with(data_file("extensions"), Store::load())
    }

    fn with(root: Option<PathBuf>, store: Store) -> Arc<Self> {
        let extensions = Arc::new(Self { root, found: Mutex::default(), store, changed: Mutex::default() });
        extensions.rescan();
        extensions
    }

    /// La carpeta donde se copian.
    pub fn folder(&self) -> Option<&PathBuf> {
        self.root.as_ref()
    }

    pub fn rescan(&self) {
        if let Some(root) = &self.root {
            *self.found.lock().unwrap() = manifest::scan(root);
        }
    }

    pub fn all(&self) -> Vec<Found> {
        self.found.lock().unwrap().clone()
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    /// Se llama cuando una extensión abierta tiene algo nuevo que enseñar.
    pub fn on_change(&self, f: Changed) {
        *self.changed.lock().unwrap() = Some(f);
    }

    /// Los comandos de las activadas.
    pub fn commands(&self) -> Vec<CommandRow> {
        let found = self.found.lock().unwrap();
        found
            .iter()
            .filter_map(|f| Some((f, f.manifest.as_ref().ok()?, f.translated()?)))
            .filter(|(_, m, _)| self.store.enabled(m))
            .flat_map(|(f, m, shown)| {
                m.commands.iter().zip(&shown.commands).map(|(c, t)| CommandRow {
                    id: format!("{PREFIX}{}:{}", m.id, c.name),
                    title: t.title.clone(),
                    english: c.title.clone(),
                    extension: shown.title.clone(),
                    extension_english: m.title.clone(),
                    picture: c.icon.as_ref().or(m.icon.as_ref()).map(|i| picture(&f.dir, i)),
                }).collect::<Vec<_>>()
            })
            .collect()
    }

    /// El proceso y la lista de ese comando, si su extensión sigue activada.
    pub fn open(&self, id: &str) -> Option<Arc<dyn Feature>> {
        let (manifest, dir, command) = self.command(id)?;
        let texts = self.found.lock().unwrap().iter().find(|f| f.id == manifest.id).and_then(|f| f.texts.get(i18n::code()).cloned()).unwrap_or_default();
        let language = i18n::code().to_string();
        let init = Init { network: manifest.network.clone(), preferences: self.store.preferences(&manifest), language, texts };
        let changed = self.changed.lock().unwrap().clone().unwrap_or_else(|| Arc::new(|| {}));
        let network = init.network.clone();
        let session = Session::start(&std::env::current_exe().ok()?, &dir, init, changed)?;
        let found = manifest.commands.iter().find(|c| c.name == command)?;
        let picture = found.icon.as_ref().or(manifest.icon.as_ref()).map(|i| picture(&dir, i));
        Some(Arc::new(ExtensionFeature::new(found.title.clone(), command, network, picture, session)))
    }

    fn command(&self, id: &str) -> Option<(Manifest, PathBuf, String)> {
        let (extension, command) = id.strip_prefix(PREFIX)?.split_once(':')?;
        let found = self.found.lock().unwrap();
        let found = found.iter().find(|f| f.id == extension)?;
        let manifest = found.translated().filter(|m| self.store.enabled(m))?;
        manifest.commands.iter().any(|c| c.name == command).then(|| (manifest, found.dir.clone(), command.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_las_aprobadas_y_presentes_tienen_comandos() {
        let base = std::env::temp_dir().join(format!("zasbar-extensiones-{}", std::process::id()));
        let root = base.join("extensions");
        let json = r#"{"api":3,"icon":"a.svg","title":"GitHub","commands":[{"name":"searchRepos","title":"Buscar"}],"network":["api.github.com"]}"#;
        std::fs::create_dir_all(root.join("github")).unwrap();
        std::fs::write(root.join("github").join("zasbar.json"), json).unwrap();
        let extensions = Extensions::with(Some(root.clone()), Store::open(Some(base.join("extensions.json"))));
        assert!(extensions.commands().is_empty()); // instalada pero sin aprobar
        assert!(extensions.open(">ext:github:searchRepos").is_none());
        extensions.store().enable(&manifest::parse("github", json).unwrap());
        assert_eq!(extensions.commands()[0].id, ">ext:github:searchRepos");
        // Sin el archivo del icono no hay imagen; con él, la de cada tema.
        assert_eq!(extensions.commands()[0].picture, None);
        std::fs::write(root.join("github").join("a.svg"), "<svg/>").unwrap();
        extensions.rescan();
        let picture = extensions.commands()[0].picture.clone().unwrap();
        assert!(picture.starts_with('*') && picture.contains('|') && picture.ends_with("a.svg"));
        std::fs::remove_dir_all(root.join("github")).unwrap();
        extensions.rescan();
        assert!(extensions.commands().is_empty());
        std::fs::remove_dir_all(&base).unwrap();
    }
}
