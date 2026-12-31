//! Acciones del sistema: silenciar el micrófono y los altavoces, apagar, reiniciar, hibernar,
//! bloquear, suspender y vaciar la papelera.

use super::{i18n::tr, Notice};
use crate::platform::{audio, bin, power};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Microphone,
    Speakers,
    Shutdown,
    Restart,
    Hibernate,
    Lock,
    Sleep,
    EmptyBin,
}

/// Lo que hay que preguntar antes de una acción; `danger` si se puede perder trabajo.
pub struct Question {
    pub title: &'static str,
    pub message: &'static str,
    pub action: &'static str,
    pub danger: bool,
}

impl Action {
    /// Las nuevas, al final: los favoritos guardan la posición.
    pub const ALL: [Action; 8] = [
        Action::Microphone, Action::Speakers, Action::Shutdown, Action::Restart, Action::Hibernate, Action::Lock, Action::Sleep,
        Action::EmptyBin,
    ];

    /// Nombre en inglés; se traduce al mostrarlo.
    pub fn name(self) -> &'static str {
        match self {
            Action::Microphone => "Toggle Microphone Mute",
            Action::Speakers => "Toggle Speaker Mute",
            Action::Shutdown => "Shut Down",
            Action::Restart => "Restart",
            Action::Hibernate => "Hibernate",
            Action::Lock => "Lock",
            Action::Sleep => "Sleep",
            Action::EmptyBin => "Empty Recycle Bin",
        }
    }

    pub fn glyph(self) -> char {
        match self {
            Action::Microphone => '\u{E720}',
            Action::Speakers => '\u{E767}',
            Action::Shutdown => '\u{E7E8}',
            Action::Restart => '\u{E777}',
            Action::Hibernate => '\u{E708}',
            Action::Lock => '\u{E72E}',
            Action::Sleep => '\u{EC46}',
            Action::EmptyBin => '\u{E74D}',
        }
    }

    /// Cierran, suspenden o bloquean el equipo: hay que nombrarlas para que salgan.
    pub fn is_power(self) -> bool {
        matches!(self, Action::Shutdown | Action::Restart | Action::Hibernate | Action::Lock | Action::Sleep)
    }

    pub fn question(self) -> Option<Question> {
        let lost = tr("Unsaved work may be lost.");
        let (title, message, danger) = match self {
            Action::Shutdown => (tr("Shut down the computer?"), lost, true),
            Action::Restart => (tr("Restart the computer?"), lost, true),
            // Al volver todo sigue como estaba.
            Action::Hibernate => (tr("Hibernate the computer?"), "", false),
            Action::EmptyBin => (tr("Empty the recycle bin?"), tr("Its files are deleted for good."), true),
            // No se pierde nada.
            Action::Microphone | Action::Speakers | Action::Lock | Action::Sleep => return None,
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
            Action::Lock => self.result(power::lock(), tr("Locking…"), tr("Could not lock")),
            Action::Sleep => self.result(power::sleep(), tr("Going to sleep…"), tr("Sleep is not available")),
            Action::EmptyBin => match bin::empty() {
                Some(true) => self.result(true, tr("Recycle bin emptied"), ""),
                Some(false) => self.result(true, tr("The recycle bin is already empty"), ""),
                None => self.result(false, "", tr("Could not empty the recycle bin")),
            },
        }
    }

    fn power(self, args: &[&str], done: &'static str, failed: &'static str) -> Notice {
        self.result(power::shutdown(args), done, failed)
    }

    fn result(self, ok: bool, done: &'static str, failed: &'static str) -> Notice {
        if ok {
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
        // Vaciar no tiene vuelta atrás; bloquear y suspender no pierden nada.
        assert_eq!(danger(Action::EmptyBin), Some(true));
        assert_eq!(danger(Action::Lock), None);
        assert_eq!(danger(Action::Sleep), None);
    }
}
