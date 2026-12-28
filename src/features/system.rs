//! Acciones del sistema: silenciar el micrófono y los altavoces, apagar, reiniciar e hibernar.

use super::{i18n::tr, Notice};
use crate::platform::{audio, power};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

/// Tiempo para repetir la orden de apagar, reiniciar o hibernar.
const CONFIRM_WITHIN: Duration = Duration::from_secs(5);
/// Antes de esto se toma como un rebote o una tecla mantenida.
const CONFIRM_AFTER: Duration = Duration::from_millis(600);

type Pending = Option<(Action, Instant)>;
static PENDING: Mutex<Pending> = Mutex::new(None);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Microphone,
    Speakers,
    Shutdown,
    Restart,
    Hibernate,
}

/// Qué pasó al pedir una acción.
pub enum Trigger {
    /// Falta repetirla; el aviso dice cómo.
    Confirm(Notice),
    Done(Notice),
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

    /// Cierran la sesión: piden confirmación.
    pub fn is_power(self) -> bool {
        matches!(self, Action::Shutdown | Action::Restart | Action::Hibernate)
    }

    /// El texto que pide repetir, si se está esperando la confirmación.
    pub fn waiting(self) -> Option<&'static str> {
        let pending = *PENDING.lock().unwrap();
        pending.filter(|(a, at)| *a == self && at.elapsed() < CONFIRM_WITHIN).map(|_| self.ask())
    }

    fn ask(self) -> &'static str {
        match self {
            Action::Shutdown => tr("Press again to shut down"),
            Action::Restart => tr("Press again to restart"),
            _ => tr("Press again to hibernate"),
        }
    }

    pub fn trigger(self) -> Trigger {
        if self.is_power() && !confirm(&mut PENDING.lock().unwrap(), self, Instant::now()) {
            return Trigger::Confirm(Notice { glyph: self.glyph(), text: self.ask() });
        }
        Trigger::Done(match self {
            Action::Microphone => notice(self, audio::toggle_mute(true)),
            Action::Speakers => notice(self, audio::toggle_mute(false)),
            Action::Shutdown => self.power(&["/s", "/t", "0"], tr("Shutting down…"), tr("Could not shut down")),
            Action::Restart => self.power(&["/r", "/t", "0"], tr("Restarting…"), tr("Could not restart")),
            Action::Hibernate => self.power(&["/h"], tr("Hibernating…"), tr("Hibernation is not available")),
        })
    }

    fn power(self, args: &[&str], done: &'static str, failed: &'static str) -> Notice {
        if power::shutdown(args) {
            Notice { glyph: self.glyph(), text: done }
        } else {
            Notice { glyph: '\u{E783}', text: failed }
        }
    }
}

/// Verdadero a la segunda vez, si llega a tiempo y no es la misma pulsación repetida.
fn confirm(pending: &mut Pending, action: Action, now: Instant) -> bool {
    let confirmed = pending.is_some_and(|(a, at)| {
        a == action && (CONFIRM_AFTER..CONFIRM_WITHIN).contains(&now.duration_since(at))
    });
    *pending = (!confirmed).then_some((action, now));
    confirmed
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

    /// Solo la confirmación: ningún test llega a ejecutar `shutdown`.
    #[test]
    fn apagar_pide_repetirlo() {
        let (mut pending, start) = (None, Instant::now());
        let at = |ms| start + Duration::from_millis(ms);
        assert!(!confirm(&mut pending, Action::Shutdown, at(0)));
        // Tecla mantenida: no vale, por muchas veces que llegue.
        assert!(!confirm(&mut pending, Action::Shutdown, at(500)));
        assert!(!confirm(&mut pending, Action::Shutdown, at(530)));
        // Otra acción no confirma la anterior.
        assert!(!confirm(&mut pending, Action::Restart, at(2000)));
        assert!(!confirm(&mut pending, Action::Shutdown, at(3000)));
        // Tarde.
        assert!(!confirm(&mut pending, Action::Shutdown, at(9000)));
        assert!(confirm(&mut pending, Action::Shutdown, at(10000)));
        assert!(pending.is_none());
    }
}
