//! La lista de un comando de extensión.

use serde_json::{Map, Value};
use super::{
    engine::{Action, Body, Entry, Failure, View},
    fields, markdown,
    protocol,
    session::{Session, Snapshot},
};
use crate::{
    features::{
        actions::{self, action, MenuAction},
        i18n::tr,
        Content, Feature, Hint, Item, Link, Outcome, Page,
    },
    platform::shell,
};
use std::{borrow::Cow, sync::Mutex};

pub(super) const GLYPH: char = '\u{EA86}';
/// Claves del menú, por posición; la primera es la de Enter.
const KEYS: [&str; 7] = [actions::OPEN, "second", "third", "fourth", "fifth", "sixth", "seventh"];

pub struct ExtensionFeature {
    /// El título del comando.
    title: String,
    command: String,
    /// Los dominios aprobados: abrir cualquier otra web se pregunta.
    network: Vec<String>,
    /// El icono del comando, para sus filas.
    picture: Option<String>,
    session: Session,
    asked: Mutex<Option<String>>,
}

impl ExtensionFeature {
    pub fn new(title: String, command: String, network: Vec<String>, picture: Option<String>, session: Session) -> Self {
        Self { title, command, network, picture, session, asked: Mutex::new(None) }
    }

    fn entry(&self, id: &str) -> Option<Entry> {
        entry_of(self.session.snapshot(), id)
    }
}

/// El resultado con ese id, si la vista de arriba sigue siendo la misma. El de un detalle son
/// sus acciones.
fn entry_of(mut now: Snapshot, id: &str) -> Option<Entry> {
    let (view, n) = id.split_once(':')?;
    let top = now.stack.pop().filter(|top| view.parse() == Ok(top.id))?;
    match top.body {
        Body::List(entries) => entries.into_iter().nth(n.parse().ok()?),
        Body::Detail { actions, .. } => Some(Entry { title: top.title, detail: String::new(), actions }),
        Body::Form { .. } => None,
    }
}

fn page_of(mut now: Snapshot, command: &str) -> Option<Page> {
    let depth = now.stack.len();
    let top = now.stack.pop()?;
    let status = match &now.error {
        Some(failure) => describe(failure),
        None if now.busy => tr("Loading…").into(),
        None => String::new(),
    };
    let content = match top.body {
        Body::List(_) if depth == 1 => return None,
        Body::List(_) => Content::List,
        Body::Detail { markdown, .. } => {
            let (blocks, truncated) = markdown::blocks(&markdown);
            let status = if status.is_empty() && truncated { tr("The text was too long and has been cut").into() } else { status };
            Content::Detail { blocks, status, failed: now.error.is_some(), sheet: None }
        }
        Body::Form { fields, submit } => {
            let submit = if submit.is_empty() { tr("Submit").into() } else { submit };
            Content::Form { fields, submit, busy: now.busy, status, failed: now.error.is_some() }
        }
    };
    let title = if top.title.is_empty() { command.to_string() } else { top.title };
    Some(Page { id: format!("{}:0", top.id), key: top.id, title, content })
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

    fn page(&self) -> Option<Page> {
        page_of(self.session.snapshot(), &self.title)
    }

    fn back(&self) -> bool {
        self.session.back()
    }

    fn submit(&self, values: Map<String, Value>) -> Outcome {
        if let Some(View { id, body: Body::Form { fields, .. }, .. }) = self.session.snapshot().stack.pop() {
            self.session.submit(&self.command, id, fields::filled(&fields, &values));
        }
        Outcome::Stay
    }

    fn finished(&self) -> bool {
        self.session.snapshot().done
    }

    fn link(&self, url: &str) -> Link {
        if !protocol::is_web(url) {
            return Link::Ignore;
        }
        match outside(url, &self.network) {
            Some(host) => Link::Ask(tr("Open {}?").replace("{}", &host)),
            None => Link::Open,
        }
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
        // El error de una vista se enseña en ella.
        if top.as_ref().is_some_and(|v| !matches!(v.body, Body::List(_))) {
            return Vec::new();
        }
        if let Some(failure) = now.error {
            return vec![row("error".into(), describe(&failure), String::new(), '\u{E783}')];
        }
        match top {
            Some(View { id, body: Body::List(entries), .. }) if !now.busy => {
                entries.into_iter().enumerate().map(|(n, e)| Item { icon: self.picture.clone(), ..row(format!("{id}:{n}"), e.title, e.detail, GLYPH) }).collect()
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
                    Action::Copy { .. } => entry(tr("Copy").into()),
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
            Action::Copy { text, secret: true } => actions::copy_secret(&text),
            Action::Copy { text, .. } => actions::copy(&text),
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
    let approved = scheme == "https" && network.iter().any(|d| d.eq_ignore_ascii_case(authority(rest)));
    (!approved).then(|| site(url))
}

/// Lo que va entre el esquema y la ruta. El navegador trata `\` como `/`: también corta ahí.
fn authority(rest: &str) -> &str {
    rest.split(['/', '\\', '?', '#']).next().unwrap_or_default()
}

/// El sitio de una dirección, para preguntar antes de abrirlo. Si no cabe se enseña el final,
/// que es donde está el dominio de verdad.
pub(super) fn site(url: &str) -> String {
    let host = authority(url.split_once("://").map_or(url, |(_, rest)| rest)).rsplit('@').next().unwrap_or_default();
    match host.char_indices().rev().nth(99) {
        Some((start, _)) if start > 0 => format!("…{}", &host[start..]),
        _ => host.into(),
    }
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
    use super::*;
    use crate::features::extensions::markdown::Block;

    fn snapshot(bodies: Vec<Body>) -> Snapshot {
        let stack = bodies.into_iter().enumerate().map(|(n, body)| View { id: n as u32 + 1, title: String::new(), body }).collect();
        Snapshot { stack, ..Snapshot::default() }
    }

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

    #[test]
    fn de_un_sitio_larguisimo_se_ensena_el_final() {
        let url = format!("https://accounts.google.com.{}evil.com/x", "a.".repeat(100));
        let shown = outside(&url, &[]).unwrap();
        assert!(shown.starts_with('…') && shown.ends_with(".a.evil.com"), "{shown}");
        assert_eq!(shown.chars().count(), 101);
        assert_eq!(site("https://user@evil.com/path?q=1"), "evil.com");
    }

    #[test]
    fn la_pagina_es_el_detalle_o_una_lista_apilada() {
        let list = || Body::List(Vec::new());
        assert!(page_of(snapshot(vec![list()]), "T").is_none());
        assert!(matches!(page_of(snapshot(vec![list(), list()]), "T"), Some(Page { content: Content::List, .. })));
        let detail = || Body::Detail { markdown: "# Hola".into(), actions: vec![Action::Copy { text: "x".into(), secret: false }] };
        let page = page_of(snapshot(vec![list(), detail()]), "Comando").unwrap();
        assert_eq!((page.id.as_str(), page.title.as_str()), ("2:0", "Comando"));
        assert!(matches!(page.content, Content::Detail { blocks, failed: false, .. } if blocks == [Block::Heading(1, "Hola".into())]));
        let entry = entry_of(snapshot(vec![list(), detail()]), "2:0").unwrap();
        assert_eq!(entry.actions, [Action::Copy { text: "x".into(), secret: false }]);
        assert!(entry_of(snapshot(vec![detail()]), "9:0").is_none());
        let form = page_of(snapshot(vec![Body::Form { fields: Vec::new(), submit: "Crear".into() }]), "T").unwrap();
        assert!(matches!(form.content, Content::Form { submit, busy: false, .. } if submit == "Crear"));
    }
}
