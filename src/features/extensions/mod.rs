//! Extensiones de terceros: JavaScript en un proceso aparte, con permisos declarados.

pub mod engine;
pub mod feature;
pub mod fetch;
pub mod fields;
pub mod host;
pub mod manifest;
pub mod markdown;
pub mod picture;
pub mod protocol;
pub mod session;
pub mod store;

use crate::features::{data_file, Feature};
use feature::ExtensionFeature;
use manifest::{Found, Manifest};
use protocol::Init;
use session::Session;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
use store::Store;

/// Delante del id de la fila de un comando de extensión: `>ext:<extensión>:<comando>`.
pub const PREFIX: &str = ">ext:";

type Changed = Arc<dyn Fn() + Send + Sync>;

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

    /// Los comandos de las activadas: id de la fila, título del comando y de la extensión.
    pub fn commands(&self) -> Vec<(String, String, String)> {
        let found = self.found.lock().unwrap();
        found
            .iter()
            .filter_map(|f| f.manifest.as_ref().ok())
            .filter(|m| self.store.enabled(m))
            .flat_map(|m| m.commands.iter().map(|c| (format!("{PREFIX}{}:{}", m.id, c.name), c.title.clone(), m.title.clone())))
            .collect()
    }

    /// El proceso y la lista de ese comando, si su extensión sigue activada.
    pub fn open(&self, id: &str) -> Option<Arc<dyn Feature>> {
        let (manifest, dir, command) = self.command(id)?;
        let init = Init { network: manifest.network.clone(), preferences: self.store.preferences(&manifest) };
        let changed = self.changed.lock().unwrap().clone().unwrap_or_else(|| Arc::new(|| {}));
        let network = init.network.clone();
        let session = Session::start(&std::env::current_exe().ok()?, &dir, init, changed)?;
        let title = manifest.commands.iter().find(|c| c.name == command)?.title.clone();
        Some(Arc::new(ExtensionFeature::new(title, command, network, session)))
    }

    fn command(&self, id: &str) -> Option<(Manifest, PathBuf, String)> {
        let (extension, command) = id.strip_prefix(PREFIX)?.split_once(':')?;
        let found = self.found.lock().unwrap();
        let found = found.iter().find(|f| f.id == extension)?;
        let manifest = found.manifest.as_ref().ok().filter(|m| self.store.enabled(m))?;
        manifest.commands.iter().any(|c| c.name == command).then(|| (manifest.clone(), found.dir.clone(), command.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_las_aprobadas_y_presentes_tienen_comandos() {
        let base = std::env::temp_dir().join(format!("zasbar-extensiones-{}", std::process::id()));
        let root = base.join("extensions");
        let json = r#"{"api":1,"title":"GitHub","commands":[{"name":"searchRepos","title":"Buscar"}],"network":["api.github.com"]}"#;
        std::fs::create_dir_all(root.join("github")).unwrap();
        std::fs::write(root.join("github").join("zasbar.json"), json).unwrap();
        let extensions = Extensions::with(Some(root.clone()), Store::open(Some(base.join("extensions.json"))));
        assert!(extensions.commands().is_empty()); // instalada pero sin aprobar
        assert!(extensions.open(">ext:github:searchRepos").is_none());
        extensions.store().enable(&manifest::parse("github", json).unwrap());
        assert_eq!(extensions.commands()[0].0, ">ext:github:searchRepos");
        std::fs::remove_dir_all(root.join("github")).unwrap();
        extensions.rescan();
        assert!(extensions.commands().is_empty());
        std::fs::remove_dir_all(&base).unwrap();
    }
}
