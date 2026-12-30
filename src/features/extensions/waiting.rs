//! Lo que se ve al abrir un comando cuyos programas aún no están.

use super::{Extensions, ProgramState};
use crate::features::{i18n::tr, Feature, Hint, Item, Outcome};
use std::sync::Arc;

pub struct Waiting {
    pub extensions: Arc<Extensions>,
    /// El id de la fila del comando.
    pub id: String,
}

impl Waiting {
    /// Qué decir del primero que falte; `None` si ya están todos.
    fn status(&self) -> Option<String> {
        let extension = self.id.strip_prefix(super::PREFIX)?.split(':').next()?;
        let manifest = self.extensions.installed(extension)?.manifest.ok()?;
        manifest.programs.iter().find_map(|program| {
            let text = match self.extensions.program_state(extension, program) {
                ProgramState::Ready(_) => return None,
                ProgramState::Downloading => tr("Downloading {}…"),
                ProgramState::Failed => tr("Could not download {}: press Enter to try again"),
                // Con un .exe propio no hay nada que volver a bajar.
                ProgramState::Missing if self.extensions.store().program_path(extension, &program.name).is_some() => tr("{} is not where you chose it: change it in Settings → Extensions"),
                ProgramState::Missing => tr("{} is missing: press Enter to try again"),
            };
            Some(text.replace("{}", &program.name))
        })
    }
}

impl Feature for Waiting {
    fn placeholder(&self) -> &'static str {
        tr("Preparing the extension…")
    }

    fn hints(&self) -> Vec<Hint> {
        vec![(tr("Open"), "↵"), (tr("Close"), "Esc")]
    }

    fn search(&self, _query: &str) -> Vec<Item> {
        let title = self.status().unwrap_or_else(|| tr("Ready: press Enter").into());
        vec![Item { id: self.id.clone(), title, detail: String::new(), code: String::new(), expression: None, icon: None, done: None, glyph: Some(super::feature::GLYPH) }]
    }

    fn run(&self, _id: &str) -> Outcome {
        self.extensions.open(&self.id).map_or(Outcome::Stay, Outcome::Switch)
    }
}
