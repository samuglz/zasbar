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
use std::sync::Mutex;

const GLYPH: char = '\u{EA86}';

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
        vec![(tr("Open or copy"), "↵"), (tr("Close"), "Esc")]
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
        match self.entry(id).and_then(|e| e.actions.into_iter().next()) {
            Some(action) => perform(&action),
            None => Outcome::Stay,
        }
    }

    fn actions(&self, id: &str) -> Vec<MenuAction> {
        let Some(entry) = self.entry(id) else { return Vec::new() };
        entry
            .actions
            .iter()
            .enumerate()
            .map(|(n, a)| {
                let label = match a {
                    Action::Open(_) => tr("Open in browser"),
                    Action::Copy(_) => tr("Copy"),
                };
                // La primera es la de Enter.
                if n == 0 {
                    actions::open(label)
                } else {
                    action(0, "second", label, "")
                }
            })
            .collect()
    }

    fn act(&self, id: &str, key: &str) -> Outcome {
        match self.entry(id).and_then(|e| e.actions.into_iter().nth(1)) {
            Some(action) if key == "second" => perform(&action),
            _ => Outcome::Stay,
        }
    }
}

fn perform(action: &Action) -> Outcome {
    match action {
        Action::Open(url) if shell::open_uri(url) => Outcome::Close,
        Action::Open(_) => Outcome::Stay,
        Action::Copy(text) => actions::copy(text),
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
