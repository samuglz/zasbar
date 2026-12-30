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
pub mod memory;
pub mod programs;
pub mod markdown;
pub mod picture;
pub mod protocol;
pub mod session;
pub mod shop;
pub mod store;
pub mod texts;

use catalog::{Catalog, Fetch, Listing};
use memory::Memory;

use crate::features::{data_file, i18n, write_data, Feature, PICTURE};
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
    catalog: Mutex<Option<Catalog>>,
    memory: Arc<Memory>,
}

impl Extensions {
    pub fn load() -> Arc<Self> {
        Self::with(data_file("extensions"), Store::load())
    }

    fn with(root: Option<PathBuf>, store: Store) -> Arc<Self> {
        let cached = root.as_ref().and_then(|r| r.parent()).and_then(|data| std::fs::read_to_string(data.join("catalog.json")).ok());
        let catalog = Mutex::new(cached.and_then(|json| Catalog::parse(&json)));
        let extensions = Arc::new(Self { root, found: Mutex::default(), store, changed: Mutex::default(), catalog, memory: Arc::default() });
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
            .filter(|(_, m, _)| self.store.enabled(m) && !self.removed(&m.id))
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

    /// Pide el catálogo; si no llega o no se entiende, se queda el que había.
    pub fn refresh(&self, fetch: &Fetch) -> bool {
        let path = format!("{}/catalog/index.json", catalog::REPOSITORY);
        let Some(json) = fetch(&path).and_then(|bytes| String::from_utf8(bytes).ok()) else { return false };
        let Some(found) = Catalog::parse(&json) else { return false };
        if let Some(file) = self.data("catalog.json") {
            write_data(&file, &json);
        }
        *self.catalog.lock().unwrap() = Some(found);
        true
    }

    /// El último catálogo que se entendió.
    pub fn catalog(&self) -> Option<Catalog> {
        self.catalog.lock().unwrap().clone()
    }

    pub fn listing(&self, id: &str) -> Option<Listing> {
        self.catalog()?.extensions.into_iter().find(|l| l.id == id)
    }

    /// Retirada de la tienda y venida de ella: no se ejecuta.
    pub fn removed(&self, id: &str) -> bool {
        self.store.installed_from(id).is_some() && self.catalog.lock().unwrap().as_ref().is_some_and(|c| c.removed.iter().any(|r| r == id))
    }

    /// Las que hay instaladas desde la tienda.
    pub fn from_store(&self) -> Vec<String> {
        let ids: Vec<String> = self.found.lock().unwrap().iter().map(|f| f.id.clone()).collect();
        ids.into_iter().filter(|id| self.store.installed_from(id).is_some()).collect()
    }

    pub fn withdrawn(&self) -> Vec<String> {
        self.from_store().into_iter().filter(|id| self.removed(id)).collect()
    }

    /// Lo publicado, si es distinto de lo que se instaló desde la tienda.
    pub fn update_for(&self, id: &str) -> Option<Listing> {
        let installed = self.store.installed_from(id)?;
        self.installed(id)?;
        self.listing(id).filter(|l| l.commit != installed && l.api <= manifest::API)
    }

    /// El manifiesto de la que hay en la carpeta, valga o no.
    pub fn installed(&self, id: &str) -> Option<Found> {
        self.found.lock().unwrap().iter().find(|f| f.id == id).cloned()
    }

    pub fn install(&self, listing: &Listing, fetch: &Fetch) -> Result<(), install::Failed> {
        let (Some(root), Some(staging)) = (&self.root, self.data("downloads")) else { return Err(install::Failed::Disk) };
        install::install(listing, root, &staging, &|path| fetch(path))?;
        self.store.set_installed_from(&listing.id, &listing.commit);
        self.memory.clear(&listing.id);
        self.rescan();
        Ok(())
    }

    pub fn uninstall(&self, id: &str) -> bool {
        let (Some(root), Some(staging)) = (&self.root, self.data("downloads")) else { return false };
        let removed = install::remove(id, root, &staging);
        if removed {
            self.store.forget(id);
            self.memory.clear(id);
            self.rescan();
        }
        removed
    }

    /// Algo de la carpeta de datos, al lado de las extensiones.
    pub fn data(&self, name: &str) -> Option<PathBuf> {
        Some(self.root.as_ref()?.parent()?.join(name))
    }

    /// Hay algo nuevo que enseñar.
    pub fn notify(&self) {
        let changed = self.changed.lock().unwrap().clone();
        if let Some(changed) = changed {
            changed();
        }
    }

    /// La apaga y olvida lo que tenía en memoria.
    pub fn disable(&self, id: &str) {
        self.store.disable(id);
        self.memory.clear(id);
    }

    /// El proceso y la lista de ese comando, si su extensión sigue activada.
    pub fn open(&self, id: &str) -> Option<Arc<dyn Feature>> {
        let (manifest, dir, command) = self.command(id)?;
        let texts = self.found.lock().unwrap().iter().find(|f| f.id == manifest.id).and_then(|f| f.texts.get(i18n::code()).cloned()).unwrap_or_default();
        let language = i18n::code().to_string();
        let values = self.memory.values(&manifest.id, memory::now_ms());
        let init = Init { network: manifest.network.clone(), preferences: self.store.preferences(&manifest), language, texts, memory: values, programs: Default::default() };
        let changed = self.changed.lock().unwrap().clone().unwrap_or_else(|| Arc::new(|| {}));
        let network = init.network.clone();
        let (kept, extension) = (self.memory.clone(), manifest.id.clone());
        let remember = Box::new(move |changes: &[memory::Change]| kept.apply(&extension, changes, memory::now_ms()));
        let session = Session::start(&std::env::current_exe().ok()?, &dir, init, changed, remember)?;
        let found = manifest.commands.iter().find(|c| c.name == command)?;
        let picture = found.icon.as_ref().or(manifest.icon.as_ref()).map(|i| picture(&dir, i));
        Some(Arc::new(ExtensionFeature::new(found.title.clone(), command, network, picture, session)))
    }

    fn command(&self, id: &str) -> Option<(Manifest, PathBuf, String)> {
        let (extension, command) = id.strip_prefix(PREFIX)?.split_once(':')?;
        let found = self.found.lock().unwrap();
        let found = found.iter().find(|f| f.id == extension)?;
        let manifest = found.translated().filter(|m| self.store.enabled(m) && !self.removed(&m.id))?;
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
