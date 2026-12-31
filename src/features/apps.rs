use super::i18n::tr;
use super::{matching::Query, usage::Usage, Feature, Hint, Item, Outcome};
use crate::platform::shell;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const MAX_RESULTS: usize = 8;
/// Pasado este tiempo, la lista se vuelve a pedir al abrir el buscador.
const FRESH: Duration = Duration::from_secs(300);

#[derive(Default)]
pub struct Apps {
    list: Mutex<Vec<Item>>,
    usage: Arc<Usage>,
    /// Cuándo se pidió la lista por última vez.
    asked: Mutex<Option<Instant>>,
}

impl Apps {
    pub fn new(usage: Arc<Usage>) -> Self {
        Self { list: Mutex::default(), usage, asked: Mutex::default() }
    }

    pub fn title(&self, id: &str) -> Option<String> {
        self.list.lock().unwrap().iter().find(|a| a.id == id).map(|a| a.title.clone())
    }

    /// Lento (~1 s): llamar fuera del hilo de la interfaz.
    pub fn load(&self) {
        *self.asked.lock().unwrap() = Some(Instant::now());
        self.replace(parse(&shell::start_apps()));
    }

    /// Recoge en segundo plano las apps instaladas después de arrancar.
    pub fn refresh(self: &Arc<Self>) {
        // Sin la primera carga no hay nada que renovar.
        if self.asked.lock().unwrap().is_none_or(|t| t.elapsed() < FRESH) {
            return;
        }
        *self.asked.lock().unwrap() = Some(Instant::now());
        let apps = self.clone();
        std::thread::spawn(move || apps.load());
    }

    /// Si Windows no responde, se queda la lista de antes.
    fn replace(&self, apps: Vec<Item>) {
        if !apps.is_empty() {
            *self.list.lock().unwrap() = apps;
        }
    }
}

impl Feature for Apps {
    fn placeholder(&self) -> &'static str {
        tr("Search apps…")
    }

    fn hints(&self) -> Vec<Hint> {
        vec![(tr("Open"), "↵"), (tr("Close"), "Esc")]
    }

    fn search(&self, query: &str) -> Vec<Item> {
        search(&self.list.lock().unwrap(), query, &self.usage)
    }

    fn run(&self, id: &str) -> Outcome {
        if shell::open_app(id) {
            self.usage.hit(id);
            Outcome::Close
        } else {
            Outcome::Stay
        }
    }
}

/// Una app por línea: nombre, tabulador, identificador.
fn parse(out: &str) -> Vec<Item> {
    out.lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(title, id)| Item { glyph: None, done: None,
            title: title.trim().into(),
            id: id.trim().into(),
            detail: String::new(),
            code: String::new(), expression: None,
            icon: Some(format!("shell:AppsFolder\\{}", id.trim())),
        })
        .filter(|a| !a.title.is_empty() && !a.id.is_empty())
        .collect()
}

/// Ordena por coincidencia y uso y, a igualdad, por nombre.
fn search(apps: &[Item], query: &str, usage: &Usage) -> Vec<Item> {
    let query = Query::new(query);
    let mut hits: Vec<_> = apps
        .iter()
        .filter_map(|a| {
            let tier = query.score(&a.title, true)?;
            Some((usage.rank(tier, &a.id), a.title.to_lowercase(), a))
        })
        .collect();
    hits.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    hits.into_iter().take(MAX_RESULTS).map(|h| h.2.clone()).collect()
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn una_lista_vacia_no_borra_la_de_antes() {
        let apps = Apps::default();
        apps.replace(parse("Uno\tuno\n"));
        apps.replace(Vec::new());
        assert_eq!(apps.title("uno").as_deref(), Some("Uno"));
        apps.replace(parse("Dos\tdos\n"));
        assert_eq!((apps.title("uno"), apps.title("dos").is_some()), (None, true));
    }

    #[test]
    fn parsea_y_ordena() {
        let apps = parse("Google Chrome\tchrome\r\nChrome Remote\tremote\r\nbasura\r\nBloc de notas\tnotepad\r\n");
        assert_eq!(apps.len(), 3);
        let names: Vec<_> = search(&apps, "CHR", &Usage::default()).into_iter().map(|a| a.title).collect();
        assert_eq!(names, ["Chrome Remote", "Google Chrome"]);
        assert!(search(&apps, "zzz", &Usage::default()).is_empty());
        let usage = Usage::default();
        usage.hit("chrome");
        assert_eq!(search(&apps, "chr", &usage)[0].title, "Google Chrome");
    }
}
