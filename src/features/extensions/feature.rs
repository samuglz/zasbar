//! La lista de un comando de extensión.

use super::{
    engine::{Action, Body, Entry, Failure, View},
    session::Session,
};
use crate::{
    features::{
        actions::{self, action, MenuAction},
        i18n::tr,
        Feature, Hint, Item, Outcome,
    },
    platform::shell,
};
use std::{borrow::Cow, sync::Mutex};

const GLYPH: char = '\u{EA86}';
/// Claves del menú, por posición; la primera es la de Enter.
const KEYS: [&str; 7] = [actions::OPEN, "second", "third", "fourth", "fifth", "sixth", "seventh"];

pub struct ExtensionFeature {
    /// El título del comando.
    title: String,
    command: String,
    /// Los dominios aprobados: abrir cualquier otra web se pregunta.
    network: Vec<String>,
    session: Session,
    asked: Mutex<Option<String>>,
}

impl ExtensionFeature {
    pub fn new(title: String, command: String, network: Vec<String>, session: Session) -> Self {
        Self { title, command, network, session, asked: Mutex::new(None) }
    }

    /// El resultado con ese id, si la lista sigue siendo la misma.
    fn entry(&self, id: &str) -> Option<Entry> {
        let (seq, n) = id.split_once(':')?;
        let top = self.session.snapshot().stack.pop()?;
        match top.body {
            Body::List(entries) if seq.parse() == Ok(top.id) => entries.into_iter().nth(n.parse().ok()?),
            _ => None,
        }
    }
}

impl Feature for ExtensionFeature {
    fn placeholder(&self) -> &'static str {
        tr("Search…")
    }

    fn custom_placeholder(&self) -> Option<String> {
        Some(self.title.clone())
    }

    fn hints(&self) -> Vec<Hint> {
        vec![(tr("Run"), "↵"), (tr("Close"), "Esc")]
    }

    fn closed(&self) {
        self.session.stop();
    }

    fn search(&self, query: &str) -> Vec<Item> {
        {
            let mut asked = self.asked.lock().unwrap();
            if asked.as_deref() != Some(query) {
                self.session.ask(&self.command, query);
                *asked = Some(query.into());
            }
        }
        let mut now = self.session.snapshot();
        let top = now.stack.pop();
        // Un detalle o un formulario se pintan en su página, no como filas.
        if top.as_ref().is_some_and(|v| !matches!(v.body, Body::List(_))) {
            return Vec::new();
        }
        if let Some(failure) = now.error {
            return vec![row("error".into(), describe(&failure), String::new(), '\u{E783}')];
        }
        match top {
            Some(View { id, body: Body::List(entries), .. }) if !now.busy => {
                entries.into_iter().enumerate().map(|(n, e)| row(format!("{id}:{n}"), e.title, e.detail, GLYPH)).collect()
            }
            _ => vec![row("loading".into(), tr("Loading…").into(), String::new(), '\u{E895}')],
        }
    }

    fn run(&self, id: &str) -> Outcome {
        self.perform(id, 0)
    }

    fn actions(&self, id: &str) -> Vec<MenuAction> {
        let Some(entry) = self.entry(id) else { return Vec::new() };
        entry
            .actions
            .iter()
            .zip(KEYS)
            .enumerate()
            .map(|(n, (a, key))| {
                let entry = |label: Cow<'static, str>| action(0, key, label, if n == 0 { "↵" } else { "" });
                match a {
                    Action::Open(url) => {
                        let question = outside(url, &self.network).map(|host| Cow::Owned(tr("Open {}?").replace("{}", &host)));
                        MenuAction { confirm: question, ..entry(tr("Open in browser").into()) }
                    }
                    Action::Copy(_) => entry(tr("Copy").into()),
                    Action::Run { title, confirm, danger, .. } => {
                        MenuAction { confirm: confirm.clone().map(Cow::Owned), danger: *danger, ..entry(title.clone().into()) }
                    }
                }
            })
            .collect()
    }

    fn act(&self, id: &str, key: &str) -> Outcome {
        match KEYS.iter().position(|k| *k == key) {
            Some(n) => self.perform(id, n),
            None => Outcome::Stay,
        }
    }
}

impl ExtensionFeature {
    fn perform(&self, id: &str, n: usize) -> Outcome {
        let Some(action) = self.entry(id).and_then(|e| e.actions.into_iter().nth(n)) else { return Outcome::Stay };
        match action {
            Action::Open(url) if shell::open_uri(&url) => Outcome::Close,
            Action::Open(_) => Outcome::Stay,
            Action::Copy(text) => actions::copy(&text),
            Action::Run { id: action, .. } => {
                let view = id.split_once(':').and_then(|(view, _)| view.parse().ok()).unwrap_or_default();
                self.session.act(&self.command, view, action);
                Outcome::Refresh { clear: false }
            }
        }
    }
}

/// El sitio que hay que enseñar antes de abrir `url`: nada si es https a un dominio aprobado.
/// Una dirección podría llevar el token a otra web. Ante cualquier rareza, se pregunta.
fn outside(url: &str, network: &[String]) -> Option<String> {
    let (scheme, rest) = url.split_once("://").unwrap_or(("", url));
    // El navegador trata `\` como `/`: también corta ahí.
    let authority = rest.split(['/', '\\', '?', '#']).next().unwrap_or_default();
    let approved = scheme == "https" && network.iter().any(|d| d.eq_ignore_ascii_case(authority));
    (!approved).then(|| authority.rsplit('@').next().unwrap_or_default().chars().take(100).collect())
}

fn describe(failure: &Failure) -> String {
    match failure {
        Failure::Network => tr("Network error").into(),
        Failure::Permission(host) => tr("Not allowed to connect to {}").replace("{}", host),
        Failure::Script(message) => format!("{}: {message}", tr("Extension error")),
        Failure::Timeout => tr("The extension took too long").into(),
    }
}

fn row(id: String, title: String, detail: String, glyph: char) -> Item {
    Item { id, title, detail, code: String::new(), expression: None, icon: None, done: None, glyph: Some(glyph) }
}

#[cfg(test)]
mod tests {
    use super::outside;

    #[test]
    fn solo_abre_sin_preguntar_las_webs_aprobadas() {
        let network = vec!["github.com".to_string()];
        assert_eq!(outside("https://GitHub.com/a?b=https://evil.com", &network), None);
        for (url, host) in [
            ("https://evil.com/?t=1", "evil.com"),
            ("http://github.com/", "github.com"),
            ("https://github.com.evil.com/", "github.com.evil.com"),
            ("https://github.com@evil.com/", "evil.com"),
            ("https://evil.com\\@github.com", "evil.com"),
            ("https://evil.com#@github.com", "evil.com"),
        ] {
            assert_eq!(outside(url, &network).as_deref(), Some(host), "{url}");
        }
    }
}
