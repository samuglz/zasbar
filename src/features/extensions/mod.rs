//! Extensiones de terceros: JavaScript en un proceso aparte, con permisos declarados.

pub mod approval;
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
pub mod oauth;
pub mod programs;
pub mod markdown;
pub mod picture;
pub mod protocol;
pub mod session;
pub mod shop;
pub mod signin;
pub mod store;
pub mod texts;
pub mod waiting;

use catalog::{Catalog, Fetch, Listing};
use memory::Memory;

use crate::features::{data_file, i18n, write_data, Feature, PICTURE};
use feature::ExtensionFeature;
use manifest::{Found, Manifest};
use programs::Program;
use signin::{Browse, Flow, Http};
pub use signin::SignState;
use waiting::Waiting;
use protocol::Init;
use session::Session;
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use store::Store;

/// Delante del id de la fila de un comando de extensión: `>ext:<extensión>:<comando>`.
pub const PREFIX: &str = ">ext:";

type Changed = Arc<dyn Fn() + Send + Sync>;
type Download = Arc<dyn Fn(&str, &Path, u64) -> bool + Send + Sync>;

#[derive(Debug, PartialEq)]
pub enum ProgramState {
    Ready(PathBuf),
    Downloading,
    Failed,
    Missing,
}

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
    /// Los que se están bajando o han fallado: (extensión, programa).
    downloads: Mutex<HashMap<(String, String), bool>>,
    /// Cómo se baja; las pruebas ponen otro.
    download: Download,
    /// Inicios de sesión en marcha o fallidos, por extensión.
    flows: Mutex<HashMap<String, Flow>>,
    post: Http,
    browse: Browse,
}

impl Extensions {
    pub fn load() -> Arc<Self> {
        Self::with(data_file("extensions"), Store::load())
    }

    fn with(root: Option<PathBuf>, store: Store) -> Arc<Self> {
        Self::downloading_with(root, store, Arc::new(programs::download))
    }

    fn downloading_with(root: Option<PathBuf>, store: Store, download: Download) -> Arc<Self> {
        Self::connected(root, store, download, Arc::new(signin::post), Arc::new(signin::browse))
    }

    fn connected(root: Option<PathBuf>, store: Store, download: Download, post: Http, browse: Browse) -> Arc<Self> {
        let cached = root.as_ref().and_then(|r| r.parent()).and_then(|data| std::fs::read_to_string(data.join("catalog.json")).ok());
        let catalog = Mutex::new(cached.and_then(|json| Catalog::parse(&json)));
        let extensions = Arc::new(Self { root, found: Mutex::default(), store, changed: Mutex::default(), catalog, memory: Arc::default(), downloads: Mutex::default(), download, flows: Mutex::default(), post, browse });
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

    pub fn install(self: &Arc<Self>, listing: &Listing, fetch: &Fetch) -> Result<(), install::Failed> {
        let (Some(root), Some(staging)) = (&self.root, self.data("downloads")) else { return Err(install::Failed::Disk) };
        install::install(listing, root, &staging, &|path| fetch(path))?;
        self.cancel_sign_in(&listing.id);
        self.store.set_installed_from(&listing.id, &listing.commit);
        self.memory.clear(&listing.id);
        self.rescan();
        // Borra lo que ya no pide y baja lo nuevo.
        self.prepare(&listing.id);
        Ok(())
    }

    pub fn uninstall(&self, id: &str) -> bool {
        let (Some(root), Some(staging)) = (&self.root, self.data("downloads")) else { return false };
        let removed = install::remove(id, root, &staging);
        if removed {
            self.cancel_sign_in(id);
            self.store.forget(id);
            self.memory.clear(id);
            if let Some(dir) = self.programs_of(id) {
                let _ = std::fs::remove_dir_all(dir);
            }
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

    /// Dónde está ese programa, o cómo va su descarga.
    pub fn program_state(&self, id: &str, program: &Program) -> ProgramState {
        if let Some(own) = self.store.program_path(id, &program.name) {
            return if own.is_file() { ProgramState::Ready(own) } else { ProgramState::Missing };
        }
        match self.downloads.lock().unwrap().get(&(id.to_string(), program.name.clone())) {
            Some(true) => return ProgramState::Downloading,
            Some(false) => return ProgramState::Failed,
            None => {}
        }
        let found = self.programs_of(id).and_then(|dir| programs::installed(program, &dir));
        found.map_or(ProgramState::Missing, ProgramState::Ready)
    }

    /// Baja en segundo plano lo que le falte a una activada; cada programa, una vez.
    pub fn prepare(self: &Arc<Self>, id: &str) {
        let Some(manifest) = self.installed(id).and_then(|f| f.manifest.ok()).filter(|m| self.store.enabled(m)) else { return };
        let Some(dir) = self.programs_of(id) else { return };
        // Las huellas que ya no pide no se guardan.
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !manifest.programs.iter().any(|p| name.starts_with(&p.sha256)) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
        for program in manifest.programs {
            let key = (id.to_string(), program.name.clone());
            {
                let mut downloads = self.downloads.lock().unwrap();
                let ready = self.store.program_path(id, &program.name).is_some() || programs::installed(&program, &dir).is_some();
                if ready || downloads.get(&key) == Some(&true) {
                    continue;
                }
                downloads.insert(key.clone(), true);
            }
            let (this, dir) = (self.clone(), dir.clone());
            std::thread::spawn(move || {
                let done = programs::ensure(&program, &dir, &|url, target, size| (this.download)(url, target, size)).is_ok();
                {
                    let mut downloads = this.downloads.lock().unwrap();
                    if done {
                        downloads.remove(&key);
                    } else {
                        downloads.insert(key, false);
                    }
                }
                this.notify();
            });
        }
    }

    fn programs_of(&self, id: &str) -> Option<PathBuf> {
        Some(self.data("programs")?.join(id))
    }

    /// La apaga y olvida lo que tenía en memoria.
    pub fn disable(&self, id: &str) {
        self.cancel_sign_in(id);
        self.store.disable(id);
        self.memory.clear(id);
    }

    /// El proceso y la lista de ese comando, si su extensión sigue activada.
    pub fn open(self: &Arc<Self>, id: &str) -> Option<Arc<dyn Feature>> {
        let (manifest, dir, command) = self.command(id)?;
        let mut programs = BTreeMap::new();
        for program in &manifest.programs {
            match self.program_state(&manifest.id, program) {
                ProgramState::Ready(path) => {
                    programs.insert(program.name.clone(), path.to_string_lossy().into_owned());
                }
                _ => {
                    // Aún no está: se (re)intenta y se enseña cómo va en vez de arrancarla.
                    self.prepare(&manifest.id);
                    return Some(Arc::new(Waiting { extensions: self.clone(), id: id.into(), renewing: false }));
                }
            }
        }
        let renewing = self.needs_renewal(&manifest.id);
        let token = manifest.oauth.as_ref().and_then(|_| self.token(&manifest.id));
        if manifest.oauth.is_some() && token.is_none() {
            return Some(Arc::new(Waiting { extensions: self.clone(), id: id.into(), renewing }));
        }
        let texts = self.found.lock().unwrap().iter().find(|f| f.id == manifest.id).and_then(|f| f.texts.get(i18n::code()).cloned()).unwrap_or_default();
        let language = i18n::code().to_string();
        let values = self.memory.values(&manifest.id, memory::now_ms());
        let init = Init { network: manifest.network.clone(), preferences: self.store.preferences(&manifest), language, texts, memory: values, programs, token };
        let changed = self.changed.lock().unwrap().clone().unwrap_or_else(|| Arc::new(|| {}));
        let network = init.network.clone();
        let (this, asked) = (self.clone(), manifest.clone());
        // Una respuesta que llega tras desactivarla no vuelve a guardar nada.
        let remember = Box::new(move |changes: &[memory::Change]| {
            if this.store.enabled(&asked) {
                this.memory.apply(&asked.id, changes, memory::now_ms());
            }
        });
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
    fn los_programas_se_bajan_una_vez_y_se_borran_al_desinstalar() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let base = std::env::temp_dir().join(format!("zasbar-prepara-{}", std::process::id()));
        let root = base.join("extensions");
        std::fs::create_dir_all(root.join("demo")).unwrap();
        std::fs::write(base.join("tool"), "programa").unwrap();
        let hash = crate::platform::hash::sha256(&base.join("tool")).unwrap();
        let json = format!(r#"{{"api":4,"title":"D","commands":[{{"name":"c","title":"C"}}],"programs":[{{"name":"t","url":"https://github.com/o/r/releases/download/v1/a.exe","sha256":"{hash}","size":8,"file":"a.exe"}}]}}"#);
        std::fs::write(root.join("demo").join("zasbar.json"), json).unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let (release, gate) = std::sync::mpsc::channel::<bool>();
        let (gate, counted, source) = (Mutex::new(gate), calls.clone(), base.join("tool"));
        let download: Download = Arc::new(move |_, target, _| {
            counted.fetch_add(1, Ordering::SeqCst);
            gate.lock().unwrap().recv().unwrap() && std::fs::copy(&source, target).is_ok()
        });
        let extensions = Extensions::downloading_with(Some(root), Store::open(None), download);
        let program = extensions.installed("demo").unwrap().manifest.unwrap().programs[0].clone();
        let settle = || {
            for _ in 0..500 {
                if extensions.program_state("demo", &program) != ProgramState::Downloading {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            extensions.program_state("demo", &program)
        };
        // Sin activar no se baja nada.
        extensions.prepare("demo");
        assert_eq!(extensions.program_state("demo", &program), ProgramState::Missing);
        extensions.store().enable(&extensions.installed("demo").unwrap().manifest.unwrap());
        extensions.prepare("demo");
        extensions.prepare("demo");
        assert_eq!(extensions.program_state("demo", &program), ProgramState::Downloading);
        release.send(false).unwrap();
        assert_eq!((settle(), calls.load(Ordering::SeqCst)), (ProgramState::Failed, 1));
        // Al abrirla se reintenta.
        assert!(extensions.open(">ext:demo:c").is_some());
        release.send(true).unwrap();
        assert!(matches!(settle(), ProgramState::Ready(_)));
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        // Con uno propio no hace falta el descargado.
        extensions.store().set_program_path("demo", "t", Some(&base.join("tool")));
        assert_eq!(extensions.program_state("demo", &program), ProgramState::Ready(base.join("tool")));
        extensions.store().set_program_path("demo", "t", Some(&base.join("gone.exe")));
        let waiting = extensions.open(">ext:demo:c").unwrap();
        assert!(waiting.search("")[0].title.contains("Settings"), "{}", waiting.search("")[0].title);
        extensions.store().set_program_path("demo", "t", Some(&base.join("tool")));
        assert!(extensions.uninstall("demo"));
        assert!(!base.join("programs").join("demo").exists() && base.join("tool").exists());
        std::fs::remove_dir_all(&base).unwrap();
    }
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
