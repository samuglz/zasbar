//! Acciones del sistema: silenciar el micrófono y los altavoces.

use super::{i18n::tr, Notice};
use crate::platform::audio;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Microphone,
    Speakers,
}

impl Action {
    pub const ALL: [Action; 2] = [Action::Microphone, Action::Speakers];

    /// Nombre en inglés; se traduce al mostrarlo.
    pub fn name(self) -> &'static str {
        match self {
            Action::Microphone => "Toggle Microphone Mute",
            Action::Speakers => "Toggle Speaker Mute",
        }
    }

    pub fn glyph(self) -> char {
        match self {
            Action::Microphone => '\u{E720}',
            Action::Speakers => '\u{E767}',
        }
    }

    pub fn perform(self) -> Notice {
        notice(self, audio::toggle_mute(self == Action::Microphone))
    }
}

/// Lo que se avisa según cómo haya quedado. Los iconos son de Segoe MDL2 Assets.
fn notice(action: Action, muted: Option<bool>) -> Notice {
    let (glyph, text) = match (action, muted) {
        (Action::Microphone, Some(true)) => ('\u{EC54}', tr("Microphone muted")),
        (Action::Microphone, Some(false)) => ('\u{E720}', tr("Microphone unmuted")),
        (Action::Speakers, Some(true)) => ('\u{E74F}', tr("Sound muted")),
        (Action::Speakers, Some(false)) => ('\u{E767}', tr("Sound unmuted")),
        (_, None) => ('\u{E783}', tr("No audio device")),
    };
    Notice { glyph, text }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cada_estado_tiene_su_aviso() {
        let glyphs: std::collections::HashSet<char> = Action::ALL
            .into_iter()
            .flat_map(|a| [Some(true), Some(false)].map(|m| notice(a, m).glyph))
            .collect();
        assert_eq!(glyphs.len(), 4);
        assert_eq!(notice(Action::Speakers, None).glyph, '\u{E783}');
    }
}
