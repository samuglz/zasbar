//! Acciones del sistema: silenciar el micrófono y los altavoces, apagar, reiniciar e hibernar.

use super::{i18n::tr, Notice};
use crate::platform::{audio, power};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Microphone,
    Speakers,
    Shutdown,
    Restart,
    Hibernate,
}

/// Lo que hay que preguntar antes de una acción; `danger` si se puede perder trabajo.
pub struct Question {
    pub title: &'static str,
    pub message: &'static str,
    pub action: &'static str,
    pub danger: bool,
}

impl Action {
    pub const ALL: [Action; 5] =
        [Action::Microphone, Action::Speakers, Action::Shutdown, Action::Restart, Action::Hibernate];

    /// Nombre en inglés; se traduce al mostrarlo.
    pub fn name(self) -> &'static str {
        match self {
            Action::Microphone => "Toggle Microphone Mute",
            Action::Speakers => "Toggle Speaker Mute",
            Action::Shutdown => "Shut Down",
            Action::Restart => "Restart",
            Action::Hibernate => "Hibernate",
        }
    }

    pub fn glyph(self) -> char {
        match self {
            Action::Microphone => '\u{E720}',
            Action::Speakers => '\u{E767}',
            Action::Shutdown => '\u{E7E8}',
            Action::Restart => '\u{E777}',
            Action::Hibernate => '\u{E708}',
        }
    }

    /// Cierran o suspenden el equipo.
    pub fn is_power(self) -> bool {
        matches!(self, Action::Shutdown | Action::Restart | Action::Hibernate)
    }

    pub fn question(self) -> Option<Question> {
        let lost = tr("Unsaved work may be lost.");
        let (title, message, danger) = match self {
            Action::Shutdown => (tr("Shut down the computer?"), lost, true),
            Action::Restart => (tr("Restart the computer?"), lost, true),
            // Al volver todo sigue como estaba.
            Action::Hibernate => (tr("Hibernate the computer?"), "", false),
            Action::Microphone | Action::Speakers => return None,
        };
        Some(Question { title, message, action: tr(self.name()), danger })
    }

    pub fn perform(self) -> Notice {
        match self {
            Action::Microphone => notice(self, audio::toggle_mute(true)),
            Action::Speakers => notice(self, audio::toggle_mute(false)),
            Action::Shutdown => self.power(&["/s", "/t", "0"], tr("Shutting down…"), tr("Could not shut down")),
            Action::Restart => self.power(&["/r", "/t", "0"], tr("Restarting…"), tr("Could not restart")),
            Action::Hibernate => self.power(&["/h"], tr("Hibernating…"), tr("Hibernation is not available")),
        }
    }

    fn power(self, args: &[&str], done: &'static str, failed: &'static str) -> Notice {
        if power::shutdown(args) {
            Notice { glyph: self.glyph(), text: done }
        } else {
            Notice { glyph: '\u{E783}', text: failed }
        }
    }
}

/// Lo que se avisa según cómo haya quedado. Los iconos son de Segoe MDL2 Assets.
fn notice(action: Action, muted: Option<bool>) -> Notice {
    let (glyph, text) = match (action, muted) {
        (Action::Microphone, Some(true)) => ('\u{EC54}', tr("Microphone muted")),
        (Action::Microphone, Some(false)) => ('\u{E720}', tr("Microphone unmuted")),
        (Action::Speakers, Some(true)) => ('\u{E74F}', tr("Sound muted")),
        (_, Some(_)) => ('\u{E767}', tr("Sound unmuted")),
        (_, None) => ('\u{E783}', tr("No audio device")),
    };
    Notice { glyph, text }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cada_estado_tiene_su_aviso() {
        let glyphs: std::collections::HashSet<char> = [Action::Microphone, Action::Speakers]
            .into_iter()
            .flat_map(|a| [Some(true), Some(false)].map(|m| notice(a, m).glyph))
            .collect();
        assert_eq!(glyphs.len(), 4);
        assert_eq!(notice(Action::Speakers, None).glyph, '\u{E783}');
    }

    /// Sin ejecutar nada: ningún test llega a llamar a `shutdown`.
    #[test]
    fn apagar_y_reiniciar_preguntan_en_rojo() {
        let danger = |a: Action| a.question().map(|q| q.danger);
        assert_eq!(danger(Action::Shutdown), Some(true));
        assert_eq!(danger(Action::Restart), Some(true));
        assert_eq!(danger(Action::Hibernate), Some(false));
        assert_eq!(danger(Action::Microphone), None);
    }
}
