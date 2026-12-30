//! Lo que se ve al abrir un comando cuyos programas aún no están.

use super::{oauth, Extensions, ProgramState, SignState};
use crate::features::{actions::MenuAction, i18n::tr, Feature, Hint, Item, Outcome};
use std::sync::Arc;

pub struct Waiting {
    pub extensions: Arc<Extensions>,
    /// El id de la fila del comando.
    pub id: String,
    /// Solo se esperaba a renovar la sesión: al terminar se abre sola.
    pub renewing: bool,
}

impl Waiting {
    fn extension(&self) -> &str {
        self.id.strip_prefix(super::PREFIX).and_then(|id| id.split(':').next()).unwrap_or_default()
    }

    /// Qué falta; `None` si ya se puede abrir.
    fn status(&self) -> Option<String> {
        self.programs().or_else(|| self.session())
    }

    fn session(&self) -> Option<String> {
        let extension = self.extension();
        let name = self.extensions.installed(extension)?.manifest.ok()?.oauth?.name;
        let text = match self.extensions.sign_state(extension) {
            SignState::Ready => return None,
            SignState::NeedsApp => tr("{} needs your own app: set it in Settings → Extensions"),
            SignState::SignedOut => tr("Press Enter to sign in to {}"),
            SignState::SigningIn(Some((code, _))) => return Some(tr("Enter the code {code} to sign in to {} (copied)").replace("{code}", &code).replace("{}", &name)),
            SignState::SigningIn(None) if self.renewing => tr("Renewing the session with {}…"),
            SignState::SigningIn(None) => tr("Waiting for you to sign in to {}…"),
            SignState::Failed(oauth::Failed::Network) => tr("No connection to {}: press Enter to try again"),
            SignState::Failed(oauth::Failed::Port) => tr("The port to sign in to {} is busy: press Enter to try again"),
            SignState::Failed(_) => tr("Could not sign in to {}: press Enter to try again"),
        };
        Some(text.replace("{}", &name))
    }

    /// Qué decir del primer programa que falte.
    fn programs(&self) -> Option<String> {
        let extension = self.extension();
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

    fn ready(&self) -> Option<Arc<dyn Feature>> {
        // Solo si la renovada dura: si no, volvería a renovar sin parar.
        (self.renewing && self.extensions.fresh(self.extension())).then(|| self.extensions.open(&self.id)).flatten()
    }

    fn run(&self, _id: &str) -> Outcome {
        let extension = self.extension();
        if self.programs().is_none() && matches!(self.extensions.sign_state(extension), SignState::SignedOut | SignState::Failed(_)) {
            self.extensions.sign_in(extension);
            return Outcome::Refresh { clear: false };
        }
        // Abrirla reintenta las descargas que fallaran.
        match self.extensions.open(&self.id) {
            Some(next) if self.status().is_none() => Outcome::Switch(next),
            _ => Outcome::Refresh { clear: false },
        }
    }

    fn actions(&self, _id: &str) -> Vec<MenuAction> {
        let signing = matches!(self.extensions.sign_state(self.extension()), SignState::SigningIn(_));
        let cancel = MenuAction { key: "cancel-sign-in", label: tr("Cancel sign-in").into(), keys: "", danger: false, confirm: None, group: 0 };
        signing.then_some(cancel).into_iter().collect()
    }

    fn act(&self, _id: &str, _key: &str) -> Outcome {
        self.extensions.cancel_sign_in(self.extension());
        Outcome::Refresh { clear: false }
    }
}
