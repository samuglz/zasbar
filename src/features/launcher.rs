use super::{
    apps::Apps, calculator::Calculator, clipboard::Clipboard, emoji::Emojis, files::Files, i18n::tr, matching::Query, settings::Settings, system::{Action, Trigger}, todo::Todo, Feature, Hint, Item, Outcome,
};
use std::sync::Arc;

const MAX_RESULTS: usize = 8;
/// Huecos que se guardan para archivos aunque sobren apps.
const FILE_SLOTS: usize = 3;
/// La tarjeta de la calculadora ocupa lo que cuatro filas.
const CARD_ROWS: usize = 4;
/// Con menos letras casi cualquier archivo coincide.
const MIN_FILE_QUERY: usize = 2;
const HISTORY: &str = "Clipboard History";

// Marcas para saber de qué utilidad es cada resultado; ningún id de app empieza así.
const CALC: char = '=';
const FILE: char = '*';
const COMMAND: &str = ">portapapeles";
const INDEXING: &str = ">indexando";
const EMOJIS: &str = "Emoji & Symbols";
const EMOJIS_ID: &str = ">emojis";
const SYSTEM: &str = ">sistema";
const TODO: &str = "Todo List";
const TODO_ID: &str = ">tareas";

/// La caja principal: busca en todo a la vez.
pub struct Launcher {
    pub apps: Arc<Apps>,
    pub files: Arc<Files>,
    pub clipboard: Arc<Clipboard>,
    pub emojis: Arc<Emojis>,
    pub todo: Arc<Todo>,
    pub settings: Arc<Settings>,
}

impl Feature for Launcher {
    fn placeholder(&self) -> &'static str {
        tr("Search apps and files, or calculate…")
    }

    fn hints(&self) -> Vec<Hint> {
        vec![(tr("Open or copy"), "↵"), (tr("Close"), "Esc")]
    }

    fn opened(&self) {
        if self.settings.get().files {
            self.files.refresh();
        }
    }

    fn search(&self, query: &str) -> Vec<Item> {
        let enabled = self.settings.get();
        let mut head = if enabled.calculator { Calculator { rem_px: enabled.rem_px }.search(query) } else { Vec::new() };
        head.iter_mut().for_each(|i| i.id.insert(0, CALC));
        let commands = [(HISTORY, COMMAND, '\u{E77F}'), (EMOJIS, EMOJIS_ID, '\u{E76E}'), (TODO, TODO_ID, '\u{E9D5}')];
        for (name, id, glyph) in commands {
            if matches_command(query, name) {
                head.push(command(id.into(), tr(name), glyph));
            }
        }
        for (n, action) in Action::ALL.into_iter().enumerate() {
            // Apagar y compañía solo si se empieza a escribir su nombre, no por letras sueltas.
            let found = if action.is_power() { starts_command(query, action.name()) } else { matches_command(query, action.name()) };
            if found {
                let title = action.waiting().unwrap_or_else(|| tr(action.name()));
                head.push(command(format!("{SYSTEM}{n}"), title, action.glyph()));
            }
        }
        let mut files = if !enabled.files || query.trim().chars().count() < MIN_FILE_QUERY {
            Vec::new()
        } else {
            self.files.search(query)
        };
        files.iter_mut().for_each(|i| i.id.insert(0, FILE));
        if enabled.files && files.is_empty() && !query.trim().is_empty() && self.files.first_scan_pending() {
            head.push(Item { glyph: None, done: None,
                id: INDEXING.into(),
                title: tr("Indexing files…").into(),
                detail: String::new(),
                code: String::new(), expression: None,
                icon: None,
            });
        }
        merge(head, self.apps.search(query), files)
    }

    fn run(&self, id: &str) -> Outcome {
        if id == INDEXING {
            Outcome::Stay
        } else if let Some(n) = id.strip_prefix(SYSTEM) {
            match n.parse().ok().and_then(|n: usize| Action::ALL.get(n)).map(|a| a.trigger()) {
                // La ventana sigue abierta: el resultado pasa a pedir que se repita.
                Some(Trigger::Confirm(_)) => Outcome::Refresh { clear: false },
                Some(Trigger::Done(notice)) => Outcome::Notify(notice),
                None => Outcome::Stay,
            }
        } else if id == TODO_ID {
            Outcome::Switch(self.todo.clone())
        } else if id == EMOJIS_ID {
            self.emojis.opened();
            Outcome::Switch(self.emojis.clone())
        } else if id == COMMAND {
            Outcome::Switch(self.clipboard.clone())
        } else if let Some(result) = id.strip_prefix(CALC) {
            Calculator { rem_px: self.settings.get().rem_px }.run(result)
        } else if let Some(path) = id.strip_prefix(FILE) {
            self.files.run(path)
        } else {
            self.apps.run(id)
        }
    }
}

fn command(id: String, title: &str, glyph: char) -> Item {
    Item { glyph: Some(glyph), done: None,
        id,
        title: title.into(),
        detail: tr("Command").into(),
        code: String::new(), expression: None,
        icon: None,
    }
}

/// Un comando se encuentra por su nombre en el idioma actual o en inglés.
fn matches_command(query: &str, name: &'static str) -> bool {
    let query = Query::new(query);
    query.score(tr(name), false).or_else(|| query.score(name, false)).is_some()
}

fn starts_command(query: &str, name: &'static str) -> bool {
    let query = query.trim().to_lowercase();
    query.len() >= 2 && [tr(name), name].iter().any(|n| n.to_lowercase().starts_with(&query))
}

/// Primero `head`, luego las apps y los archivos, sin que unas tapen a los otros.
fn merge(mut head: Vec<Item>, apps: Vec<Item>, files: Vec<Item>) -> Vec<Item> {
    let card = head.iter().filter(|i| i.expression.is_some()).count() * (CARD_ROWS - 1);
    let max = MAX_RESULTS - card;
    let room = max.saturating_sub(head.len());
    let for_apps = room - files.len().min(FILE_SLOTS).min(room);
    head.extend(apps.into_iter().take(for_apps));
    let left = max.saturating_sub(head.len());
    head.extend(files.into_iter().take(left));
    head
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(prefix: &str, count: usize) -> Vec<Item> {
        (0..count)
            .map(|n| Item { glyph: None, done: None,
                id: format!("{prefix}{n}"),
                title: String::new(),
                detail: String::new(),
                code: String::new(), expression: None,
                icon: None,
            })
            .collect()
    }

    #[test]
    fn apagar_hay_que_nombrarlo() {
        assert!(starts_command("Shut", "Shut Down"));
        assert!(!starts_command("s", "Shut Down"));
        assert!(!starts_command("std", "Shut Down"));
        assert!(!starts_command("", "Restart"));
    }

    #[test]
    fn reparte_los_huecos() {
        let ids = |apps, files| {
            merge(Vec::new(), items("a", apps), items("f", files))
                .into_iter()
                .map(|i| i.id)
                .collect::<String>()
        };
        assert_eq!(ids(8, 8), "a0a1a2a3a4f0f1f2");
        assert_eq!(ids(8, 0), "a0a1a2a3a4a5a6a7");
        assert_eq!(ids(1, 8), "a0f0f1f2f3f4f5f6");

        let mut card = items("c", 1);
        card[0].expression = Some("1+1".into());
        assert_eq!(merge(card, items("a", 8), items("f", 8)).len(), 8 - 3);
    }
}
