//! La tienda: la lista del catálogo y la ficha de cada extensión.

use super::{
    catalog::{Fetch, Listing},
    feature::GLYPH, install::Failed, manifest::Icon, markdown, picture, Extensions,
};
use crate::features::{
    actions::{self, action, MenuAction},
    i18n::{self, tr},
    matching::Query,
    Content, Feature, Hint, Item, Link, Outcome, Page, Sheet,
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

/// Lo que tarda va aparte.
pub type Job = Box<dyn FnOnce() + Send>;
type Spawn = Arc<dyn Fn(Job) + Send + Sync>;

pub struct Shop {
    state: Arc<State>,
    spawn: Spawn,
}

struct State {
    extensions: Arc<Extensions>,
    fetch: Fetch,
    view: Mutex<View>,
}

#[derive(Default)]
struct View {
    /// La ficha abierta.
    open: Option<String>,
    /// Cambia con cada vista, para que el detalle empiece arriba.
    key: u32,
    loading: bool,
    offline: bool,
    /// La que se está instalando.
    installing: Option<String>,
    failed: Option<&'static str>,
    /// Recién instalada: hay que pedir permiso.
    approve: Option<String>,
    readmes: HashMap<String, String>,
}

impl Shop {
    pub fn new(extensions: Arc<Extensions>, fetch: Fetch) -> Self {
        Self::with(extensions, fetch, Arc::new(|job| drop(std::thread::spawn(job))))
    }

    fn with(extensions: Arc<Extensions>, fetch: Fetch, spawn: Spawn) -> Self {
        Self { state: Arc::new(State { extensions, fetch, view: Mutex::default() }), spawn }
    }
}

impl Feature for Shop {
    fn placeholder(&self) -> &'static str {
        tr("Search extensions…")
    }

    fn hints(&self) -> Vec<Hint> {
        vec![(tr("Open"), "↵"), (tr("Close"), "Esc")]
    }

    fn opened(&self) {
        {
            let mut view = self.state.view.lock().unwrap();
            *view = View { loading: true, key: view.key + 1, installing: view.installing.take(), ..View::default() };
        }
        self.state.extensions.rescan();
        let state = self.state.clone();
        (self.spawn)(Box::new(move || {
            let online = state.extensions.refresh(&state.fetch);
            {
                let mut view = state.view.lock().unwrap();
                view.loading = false;
                view.offline = !online;
            }
            state.extensions.notify();
            state.icons();
        }));
    }

    fn search(&self, query: &str) -> Vec<Item> {
        let catalog = self.state.extensions.catalog();
        let view = self.state.view.lock().unwrap();
        if view.open.is_some() {
            return Vec::new();
        }
        let Some(catalog) = catalog.filter(|c| !c.extensions.is_empty()) else {
            let text = if view.loading {
                tr("Loading…")
            } else if view.offline {
                tr("The store could not be reached")
            } else {
                tr("There are no extensions yet")
            };
            return vec![row(String::new(), text.into(), String::new(), None)];
        };
        drop(view);
        let typed = Query::new(query);
        catalog
            .extensions
            .iter()
            .filter_map(|listing| {
                let card = listing.card(i18n::code());
                let found = query.trim().is_empty() || [&card.title, &card.description, &listing.author].iter().any(|t| typed.score(t, false).is_some());
                let detail = match self.state.status(listing) {
                    Status::Missing => listing.author.clone(),
                    Status::Outdated => tr("Update available").into(),
                    _ => tr("Installed").into(),
                };
                found.then(|| row(listing.id.clone(), card.title, detail, self.state.picture(listing)))
            })
            .collect()
    }

    fn page(&self) -> Option<Page> {
        let id = self.state.view.lock().unwrap().open.clone()?;
        let listing = self.state.extensions.listing(&id)?;
        let card = listing.card(i18n::code());
        let view = self.state.view.lock().unwrap();
        let (status, failed) = match (&view.installing, view.failed) {
            (Some(installing), _) if *installing == id => (tr("Installing…").to_string(), false),
            (_, Some(failed)) => (failed.to_string(), true),
            _ if listing.api > super::manifest::API => (tr("It needs a newer Zasbar").to_string(), true),
            _ => (String::new(), false),
        };
        // Lo que pide va en su columna, donde el README, que lo escribe el autor, no puede taparlo.
        let bullets = |items: &[String]| items.iter().map(|i| format!("• {i}")).collect::<Vec<_>>().join("\n");
        let network = if listing.network.is_empty() && !listing.programs.is_empty() {
            tr("Its code will not connect to the internet.").to_string()
        } else if listing.network.is_empty() {
            tr("It will not connect to the internet.").to_string()
        } else {
            tr("It will be able to connect to {}").replace("{}", &listing.network.join(", "))
        };
        let mut facts = vec![("Internet".to_string(), network)];
        let programs: Vec<String> = listing.programs.iter().map(|(name, url, size)| format!("{name} · {} MB · {url}", size.div_ceil(1024 * 1024))).collect();
        if !programs.is_empty() {
            facts.push((tr("It will download and run:").into(), bullets(&programs)));
        }
        if !listing.passwords.is_empty() {
            facts.push((tr("It asks for").into(), bullets(&listing.passwords)));
        }
        if let Some(o) = &listing.oauth {
            let title = format!("{} ({})", tr("It will sign in to {}").replace("{}", &o.name), o.hosts.join(", "));
            facts.push((title, bullets(&o.scopes)));
        }
        facts.push((tr("Author").into(), listing.author.clone()));
        facts.push((tr("Version").into(), listing.version.clone()));
        if let Some(updated) = &listing.updated {
            facts.push((tr("Updated").into(), updated.clone()));
        }
        let commands: String = card.commands.iter().map(|c| format!("- {c}\n")).collect();
        let markdown = format!(
            "## {}\n\n{}\n\n## {}\n\n{commands}\n---\n\n{}",
            tr("Description"),
            card.description,
            tr("Commands"),
            view.readmes.get(&id).map_or("", String::as_str),
        );
        let (blocks, _) = markdown::blocks(&markdown);
        let count = match card.commands.len() {
            1 => tr("1 command").to_string(),
            n => tr("{} commands").replace("{}", &n.to_string()),
        };
        let shots = listing.screenshots.iter()
            .filter_map(|name| self.state.shot_file(&listing, name).filter(|f| picture::screenshot(f)))
            .map(|file| file.to_string_lossy().into_owned())
            .collect();
        let sheet = Sheet {
            shots,
            section: tr("Extension Store"),
            icon: self.state.picture(&listing),
            subtitle: format!("{} · v{} · {}", listing.author, listing.version, count),
            facts,
        };
        Some(Page { id, key: view.key, title: card.title, content: Content::Detail { blocks, status, failed, sheet: Some(sheet) } })
    }

    fn back(&self) -> bool {
        let mut view = self.state.view.lock().unwrap();
        view.failed = None;
        view.key += 1;
        view.open.take().is_some()
    }

    fn approval(&self) -> Option<String> {
        self.state.view.lock().unwrap().approve.take()
    }

    fn link(&self, url: &str) -> Link {
        if url.starts_with("https://github.com/") {
            Link::Open
        } else if super::protocol::is_web(url) {
            Link::Ask(tr("Open {}?").replace("{}", &super::feature::site(url)))
        } else {
            Link::Ignore
        }
    }

    fn run(&self, id: &str) -> Outcome {
        let open = self.state.view.lock().unwrap().open.clone();
        if open.as_deref() == Some(id) {
            return match self.actions(id).first().map(|a| a.key) {
                Some(actions::OPEN) => self.primary(id),
                _ => Outcome::Stay,
            };
        }
        let Some(listing) = self.state.extensions.listing(id) else { return Outcome::Stay };
        {
            let mut view = self.state.view.lock().unwrap();
            view.open = Some(id.into());
            view.failed = None;
            view.key += 1;
        }
        let state = self.state.clone();
        (self.spawn)(Box::new(move || {
            let readme = (state.fetch)(&listing.path("README.md")).and_then(|b| String::from_utf8(b).ok());
            if let Some(readme) = readme {
                state.view.lock().unwrap().readmes.insert(listing.id.clone(), readme);
                state.extensions.notify();
            }
            state.screenshots(&listing);
        }));
        Outcome::Refresh { clear: false }
    }

    fn actions(&self, id: &str) -> Vec<MenuAction> {
        // En la lista, Enter abre la ficha; el resto está dentro de ella.
        if self.state.view.lock().unwrap().open.as_deref() != Some(id) {
            return Vec::new();
        }
        let Some(listing) = self.state.extensions.listing(id) else { return Vec::new() };
        let status = self.state.status(&listing);
        let mut found = Vec::new();
        let installable = listing.api <= super::manifest::API;
        match status {
            Status::Missing if installable => found.push(actions::open(tr("Install"))),
            Status::Manual if installable => {
                let question = tr("Replace your copy of {}?").replace("{}", &listing.card(i18n::code()).title);
                found.push(MenuAction { danger: true, confirm: Some(question.into()), ..actions::open(tr("Install")) });
            }
            Status::Outdated => found.push(actions::open(tr("Update"))),
            Status::Off => found.push(actions::open(tr("Turn on"))),
            _ => {}
        }
        if matches!(status, Status::Outdated | Status::Off | Status::Ready) {
            let question = tr("Uninstall it? Its settings and passwords are erased.");
            found.push(MenuAction { danger: true, confirm: Some(question.into()), ..action(1, "uninstall", tr("Uninstall"), "") });
        }
        found
    }

    fn act(&self, id: &str, key: &str) -> Outcome {
        if key != "uninstall" {
            return Outcome::Stay;
        }
        if !self.state.extensions.uninstall(id) {
            self.state.view.lock().unwrap().failed = Some(tr("Could not uninstall it: close its commands and try again"));
        }
        Outcome::Refresh { clear: false }
    }
}

impl Shop {
    /// Instalar, actualizar o activar, según en qué esté.
    fn primary(&self, id: &str) -> Outcome {
        let Some(listing) = self.state.extensions.listing(id) else { return Outcome::Stay };
        if self.state.status(&listing) == Status::Off {
            return Outcome::Approve(id.into());
        }
        {
            let mut view = self.state.view.lock().unwrap();
            if view.installing.is_some() {
                return Outcome::Stay;
            }
            view.installing = Some(id.into());
            view.failed = None;
        }
        let state = self.state.clone();
        (self.spawn)(Box::new(move || {
            let result = state.extensions.install(&listing, &state.fetch);
            let off = result.is_ok() && state.status(&listing) == Status::Off;
            {
                let mut view = state.view.lock().unwrap();
                view.installing = None;
                view.approve = off.then(|| listing.id.clone());
                view.failed = result.err().map(|failed| match failed {
                    Failed::Download => tr("The download failed: nothing has changed"),
                    Failed::Invalid => tr("What was downloaded is not what the store announced"),
                    Failed::Disk => tr("Could not save it: close its commands and try again"),
                });
            }
            state.extensions.notify();
        }));
        Outcome::Refresh { clear: false }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Status {
    Missing,
    /// Copiada a mano: la tienda no la toca sin preguntar.
    Manual,
    Outdated,
    Off,
    Ready,
}

impl State {
    fn status(&self, listing: &Listing) -> Status {
        let Some(found) = self.extensions.installed(&listing.id) else { return Status::Missing };
        if self.extensions.store().installed_from(&listing.id).is_none() {
            return Status::Manual;
        }
        if self.extensions.update_for(&listing.id).is_some() {
            return Status::Outdated;
        }
        let off = found.manifest.is_ok_and(|m| !self.extensions.store().enabled(&m));
        if off { Status::Off } else { Status::Ready }
    }

    /// Dónde se guarda el icono de una que quizá no esté instalada.
    fn icon_file(&self, listing: &Listing, name: &str) -> Option<std::path::PathBuf> {
        Some(self.extensions.data("downloads")?.join("icons").join(format!("{}-{}-{name}", listing.id, listing.commit)))
    }

    fn shot_file(&self, listing: &Listing, name: &str) -> Option<std::path::PathBuf> {
        Some(self.extensions.data("downloads")?.join("screenshots").join(format!("{}-{}-{name}", listing.id, listing.commit)))
    }

    /// Baja las que falten de la ficha abierta, sin instalarlas.
    // shortcut: las de versiones anteriores se quedan en disco (hasta 1,5 MB por ficha vista); borrarlas si llega a pesar.
    fn screenshots(&self, listing: &Listing) {
        for name in &listing.screenshots {
            let Some(file) = self.shot_file(listing, name).filter(|f| !f.exists()) else { continue };
            if let Some(bytes) = (self.fetch)(&listing.path(&format!("screenshots/{name}"))) {
                let _ = file.parent().map(std::fs::create_dir_all);
                // Lo que no vale se guarda igual que un icono: `page` lo comprueba.
                if bytes.len() as u64 <= picture::MAX_SHOT && std::fs::write(&file, bytes).is_ok() {
                    self.extensions.notify();
                }
            }
        }
    }

    fn picture(&self, listing: &Listing) -> Option<String> {
        let icon = listing.icon.as_ref()?;
        let [light, dark] = [&icon.light, &icon.dark].map(|name| self.icon_file(listing, name).filter(|f| picture::valid(f)));
        let name = |file: std::path::PathBuf| file.to_string_lossy().into_owned();
        Some(super::picture(std::path::Path::new(""), &Icon { light: name(light?), dark: name(dark?) }))
    }

    /// Baja los que falten. Un icono malo se guarda pero no se pinta: `picture` lo comprueba.
    fn icons(&self) {
        for listing in self.extensions.catalog().map(|c| c.extensions).unwrap_or_default() {
            let Some(icon) = &listing.icon else { continue };
            for name in [&icon.light, &icon.dark] {
                let Some(file) = self.icon_file(&listing, name).filter(|f| !f.exists()) else { continue };
                if let Some(bytes) = (self.fetch)(&listing.path(name)).filter(|b| b.len() <= 64 * 1024) {
                    let _ = file.parent().map(std::fs::create_dir_all);
                    let _ = std::fs::write(&file, bytes);
                    self.extensions.notify();
                }
            }
        }
    }
}

fn row(id: String, title: String, detail: String, picture: Option<String>) -> Item {
    Item { id, title, detail, code: String::new(), expression: None, icon: picture, done: None, glyph: Some(GLYPH) }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::extensions::{catalog, manifest, store::Store};
    use serde_json::json;
    use std::sync::atomic::{AtomicBool, Ordering};

    const MANIFEST: &str = r#"{"api":3,"title":"Demo","version":"1.0.0","commands":[{"name":"c","title":"Run"}],"network":["a.com"]}"#;

    fn index(commit: char, removed: &[&str]) -> String {
        let mut l = catalog::tests::listing("demo");
        l["commit"] = commit.to_string().repeat(40).into();
        l["icon"] = json!(null);
        l["screenshots"] = json!(["1.png", "2.png"]);
        l["files"] = json!([{"path": "zasbar.json", "size": MANIFEST.len()}, {"path": "index.js", "size": 2}]);
        catalog::tests::text(vec![l], removed)
    }

    #[test]
    fn de_la_lista_a_instalada_actualizada_y_retirada() {
        let base = std::env::temp_dir().join(format!("zasbar-tienda-{}", std::process::id()));
        let extensions = Extensions::with(Some(base.join("extensions")), Store::open(Some(base.join("extensions.json"))));
        let online = Arc::new(AtomicBool::new(false));
        let published = Arc::new(Mutex::new(index('a', &[])));
        let fetch: Fetch = {
            let (online, published) = (online.clone(), published.clone());
            Arc::new(move |path| {
                let body = if path.ends_with("index.json") {
                    published.lock().unwrap().clone()
                } else if path.ends_with("zasbar.json") {
                    MANIFEST.into()
                } else if path.ends_with("index.js") {
                    "//".into()
                } else {
                    "# Read me".into()
                };
                // La primera captura vale; la segunda no es un PNG.
                let png = [b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".as_slice(), &640u32.to_be_bytes(), &400u32.to_be_bytes()].concat();
                let body = if path.ends_with("screenshots/1.png") { png } else { body.into_bytes() };
                online.load(Ordering::Relaxed).then_some(body)
            })
        };
        let jobs: Arc<Mutex<Vec<Job>>> = Arc::default();
        let spawn: Spawn = {
            let jobs = jobs.clone();
            Arc::new(move |job| jobs.lock().unwrap().push(job))
        };
        let work = || {
            let pending: Vec<Job> = jobs.lock().unwrap().drain(..).collect();
            let n = pending.len();
            pending.into_iter().for_each(|job| job());
            n
        };
        let shop = Shop::with(extensions.clone(), fetch, spawn);
        let labels = || shop.actions("demo").iter().map(|a| a.label.to_string()).collect::<Vec<_>>();

        // Sin red y sin nada guardado.
        shop.opened();
        work();
        assert_eq!(shop.search("")[0].id, "");
        online.store(true, Ordering::Relaxed);
        shop.opened();
        work();
        assert_eq!(shop.search("things")[0].title, "Demo");
        assert!(shop.search("zzz").is_empty());

        // La ficha, con lo que pide antes del README.
        assert!(matches!(shop.run("demo"), Outcome::Refresh { clear: false }));
        work();
        let Some(Page { content: Content::Detail { blocks, sheet: Some(sheet), .. }, id, .. }) = shop.page() else { panic!("sin ficha") };
        let (text, facts) = (format!("{blocks:?}"), format!("{:?}", sheet.facts));
        // Lo que pide va aparte del texto del autor.
        assert!(id == "demo" && text.contains("Read me") && !text.contains("a.com"), "{text}");
        assert!(facts.contains("a.com") && facts.contains("Token"), "{facts}");
        assert!(sheet.subtitle.ends_with("· 1 command"), "{}", sheet.subtitle);
        assert!(sheet.shots.len() == 1 && sheet.shots[0].ends_with("1.png"), "{:?}", sheet.shots);
        assert_eq!(labels(), ["Install"]);
        assert!(shop.back() && shop.page().is_none() && !shop.back());

        // Dos Enter, una sola instalación.
        shop.run("demo");
        work();
        shop.run("demo");
        shop.run("demo");
        assert_eq!(work(), 1);
        assert_eq!((shop.approval(), shop.approval()), (Some("demo".into()), None));
        assert_eq!(labels(), ["Turn on", "Uninstall"]);
        assert!(!base.join("extensions/demo/screenshots").exists());
        assert!(matches!(shop.run("demo"), Outcome::Approve(id) if id == "demo"));
        extensions.store().enable(&manifest::parse("demo", MANIFEST).unwrap());
        assert_eq!(labels(), ["Uninstall"]);
        assert!(shop.actions("demo")[0].danger && shop.actions("demo")[0].confirm.is_some());

        *published.lock().unwrap() = index('b', &[]);
        extensions.refresh(&shop.state.fetch);
        assert_eq!(labels(), ["Update", "Uninstall"]);

        // Un catálogo corrupto no borra el anterior; uno que la retira la apaga.
        *published.lock().unwrap() = "{".into();
        assert!(!extensions.refresh(&shop.state.fetch));
        assert_eq!(extensions.commands().len(), 1);
        *published.lock().unwrap() = index('b', &["demo"]);
        assert!(extensions.refresh(&shop.state.fetch));
        assert_eq!(extensions.withdrawn(), ["demo"]);
        assert!(extensions.removed("demo") && extensions.commands().is_empty() && extensions.open(">ext:demo:c").is_none());

        shop.act("demo", "uninstall");
        assert!(!base.join("extensions").join("demo").exists() && extensions.store().installed_from("demo").is_none());

        // Sobre una copia a mano, instalar pregunta.
        std::fs::create_dir_all(base.join("extensions").join("demo")).unwrap();
        std::fs::write(base.join("extensions").join("demo").join("zasbar.json"), MANIFEST).unwrap();
        extensions.rescan();
        *published.lock().unwrap() = index('b', &[]);
        extensions.refresh(&shop.state.fetch);
        assert!(shop.actions("demo")[0].confirm.is_some() && extensions.update_for("demo").is_none());
        std::fs::remove_dir_all(&base).unwrap();
    }
}
