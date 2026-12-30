//! La lista de un comando de extensión.

use super::{
    engine::{Action, Entry, Failure},
    session::{Session, State},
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
    session: Session,
    asked: Mutex<Option<String>>,
}

impl ExtensionFeature {
    pub fn new(title: String, command: String, session: Session) -> Self {
        Self { title, command, session, asked: Mutex::new(None) }
    }

    /// El resultado con ese id, si la lista sigue siendo la misma.
    fn entry(&self, id: &str) -> Option<Entry> {
        let (seq, n) = id.split_once(':')?;
        match self.session.state() {
            State::Ready(current, entries) if seq.parse() == Ok(current) => entries.into_iter().nth(n.parse().ok()?),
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
        match self.session.state() {
            State::Loading => vec![row("loading".into(), tr("Loading…").into(), String::new(), '\u{E895}')],
            State::Failed(failure) => vec![row("error".into(), describe(&failure), String::new(), '\u{E783}')],
            State::Ready(seq, entries) => entries.into_iter().enumerate().map(|(n, e)| row(format!("{seq}:{n}"), e.title, e.detail, GLYPH)).collect(),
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
                    Action::Open(_) => entry(tr("Open in browser").into()),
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
                let list = id.split_once(':').and_then(|(seq, _)| seq.parse().ok()).unwrap_or_default();
                let query = self.asked.lock().unwrap().clone().unwrap_or_default();
                self.session.act(&self.command, &query, list, action);
                Outcome::Refresh { clear: false }
            }
        }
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
