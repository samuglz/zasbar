//! Acciones del sistema: silenciar el micrófono y los altavoces, apagar, reiniciar, hibernar,
//! bloquear, suspender, vaciar la papelera, volumen, tema, escritorio, reproducción y sesión.

use super::{i18n::tr, Notice};
use crate::platform::{appearance, arrange, audio, bin, keyboard, power, shell};
use std::sync::Mutex;

/// Las que minimizó «Mostrar escritorio», de delante a atrás.
static HIDDEN: Mutex<Vec<isize>> = Mutex::new(Vec::new());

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
    VolumeUp,
    VolumeDown,
    DarkMode,
    SignOut,
    ShowDesktop,
    PlayPause,
    NextTrack,
    PreviousTrack,
    OpenBin,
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
    pub const ALL: [Action; 17] = [
        Action::Microphone, Action::Speakers, Action::Shutdown, Action::Restart, Action::Hibernate, Action::Lock, Action::Sleep,
        Action::EmptyBin, Action::VolumeUp, Action::VolumeDown, Action::DarkMode, Action::SignOut, Action::ShowDesktop,
        Action::PlayPause, Action::NextTrack, Action::PreviousTrack, Action::OpenBin,
    ];

    /// Las que guardan su atajo por nombre, sin un ajuste propio para cada una.
    pub const EXTRA: &[Action] = Self::ALL.split_at(8).1;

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
            Action::VolumeUp => "Volume Up",
            Action::VolumeDown => "Volume Down",
            Action::DarkMode => "Toggle Dark Mode",
            Action::SignOut => "Sign Out",
            Action::ShowDesktop => "Show Desktop",
            Action::PlayPause => "Play or Pause",
            Action::NextTrack => "Next Track",
            Action::PreviousTrack => "Previous Track",
            Action::OpenBin => "Open Recycle Bin",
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
            Action::VolumeUp => '\u{E995}',
            Action::VolumeDown => '\u{E993}',
            Action::DarkMode => '\u{E793}',
            Action::SignOut => '\u{F3B1}',
            Action::ShowDesktop => '\u{E7FB}',
            Action::PlayPause => '\u{E768}',
            Action::NextTrack => '\u{E893}',
            Action::PreviousTrack => '\u{E892}',
            Action::OpenBin => '\u{E838}',
        }
    }

    /// Cierran, suspenden o bloquean el equipo: hay que nombrarlas para que salgan.
    pub fn is_power(self) -> bool {
        matches!(self, Action::Shutdown | Action::Restart | Action::Hibernate | Action::Lock | Action::Sleep | Action::SignOut)
    }

    pub fn question(self) -> Option<Question> {
        let lost = tr("Unsaved work may be lost.");
        let (title, message, danger) = match self {
            Action::Shutdown => (tr("Shut down the computer?"), lost, true),
            Action::Restart => (tr("Restart the computer?"), lost, true),
            // Al volver todo sigue como estaba.
            Action::Hibernate => (tr("Hibernate the computer?"), "", false),
            Action::EmptyBin => (tr("Empty the recycle bin?"), tr("Its files are deleted for good."), true),
            Action::SignOut => (tr("Sign out?"), lost, true),
            // No se pierde nada.
            _ => return None,
        };
        Some(Question { title, message, action: tr(self.name()), danger })
    }

    /// `None` si lo que hace ya se ve (o Windows enseña su propio aviso).
    pub fn perform(self) -> Option<Notice> {
        let shown = match self {
            // Las teclas multimedia enseñan el indicador de Windows. Cada una mueve un 2 %.
            Action::VolumeUp => return tap(keyboard::VOLUME_UP, 5),
            Action::VolumeDown => return tap(keyboard::VOLUME_DOWN, 5),
            Action::PlayPause => return tap(keyboard::PLAY_PAUSE, 1),
            Action::NextTrack => return tap(keyboard::NEXT_TRACK, 1),
            Action::PreviousTrack => return tap(keyboard::PREVIOUS_TRACK, 1),
            Action::ShowDesktop => return show_desktop(),
            Action::OpenBin => return self.failed(shell::open_recycle_bin()),
            Action::DarkMode => match appearance::toggle_theme() {
                Some(true) => self.result(true, tr("Light theme"), ""),
                Some(false) => self.result(true, tr("Dark theme"), ""),
                None => self.result(false, "", tr("Could not change the theme")),
            },
            Action::SignOut => self.power(&["/l"], tr("Signing out…"), tr("Could not sign out")),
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
        };
        Some(shown)
    }

    fn failed(self, ok: bool) -> Option<Notice> {
        (!ok).then(|| self.result(false, "", tr("Could not do it")))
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

/// Lo hace Zasbar: ni `Win+D` ni la orden de Explorer están disponibles en todos los equipos.
fn show_desktop() -> Option<Notice> {
    let open: Vec<isize> = arrange::list().into_iter().map(|w| w.hwnd).collect();
    toggle(&open, &mut HIDDEN.lock().unwrap(), arrange::minimize, arrange::restore);
    None
}

/// Minimiza las abiertas y las apunta; si no quedaba ninguna por minimizar, devuelve las apuntadas.
/// `minimize` dice si esa ventana se ha minimizado ahora.
fn toggle(open: &[isize], hidden: &mut Vec<isize>, minimize: impl Fn(isize) -> bool, restore: impl Fn(isize)) {
    let done: Vec<isize> = open.iter().copied().filter(|&w| minimize(w)).collect();
    if done.is_empty() {
        hidden.drain(..).rev().for_each(restore);
    } else {
        *hidden = done;
    }
}

fn tap(key: u16, times: usize) -> Option<Notice> {
    (0..times).for_each(|_| keyboard::tap(key));
    None
}

/// El porcentaje de «volumen 30» o «volume 30%».
pub fn volume_of(query: &str) -> Option<u8> {
    let mut words = query.split_whitespace();
    let (word, number) = (words.next()?.to_lowercase(), words.next()?);
    let asked = word.len() >= 3 && "volumen".starts_with(&word) || word == "volume";
    let number = number.strip_suffix('%').unwrap_or(number).parse().ok().filter(|n| *n <= 100);
    number.filter(|_| asked && words.next().is_none())
}

pub fn set_volume(level: u8) -> Notice {
    if audio::set_volume(f32::from(level) / 100.0) {
        Notice { glyph: '\u{E767}', text: tr("Volume set") }
    } else {
        Notice { glyph: '\u{E783}', text: tr("No audio device") }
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

    #[test]
    fn el_volumen_se_escribe_con_su_numero() {
        for (query, level) in [("volume 30", Some(30)), ("volumen 0", Some(0)), ("Vol 100%", Some(100)), (" volu 5 ", Some(5))] {
            assert_eq!(volume_of(query), level, "{query}");
        }
        for query in ["volume", "volume 101", "volume -1", "vo 30", "volumes 3", "volume 30 40", "30", "volumen alto"] {
            assert_eq!(volume_of(query), None, "{query}");
        }
    }

    #[test]
    fn las_nuevas_van_al_final() {
        // Favoritos y usos guardan la posición: las de antes no se mueven.
        assert_eq!(Action::ALL[7], Action::EmptyBin);
        assert_eq!(Action::EXTRA.len(), Action::ALL.len() - 8);
        assert_eq!(Action::EXTRA[0], Action::VolumeUp);
        assert!(Action::SignOut.is_power() && Action::SignOut.question().is_some_and(|q| q.danger));
        assert!(Action::EXTRA.iter().all(|a| *a == Action::SignOut || (!a.is_power() && a.question().is_none())));
    }

    #[test]
    fn el_escritorio_minimiza_y_la_segunda_vez_lo_devuelve() {
        // Sin tocar ventanas de verdad: la 9 es de administrador y no se deja.
        let minimized = std::cell::RefCell::new(vec![3]);
        let restored = std::cell::RefCell::new(Vec::new());
        let mut hidden = Vec::new();
        let mut run = |open: &[isize]| {
            toggle(open, &mut hidden, |w| {
                let takes = w != 9 && !minimized.borrow().contains(&w);
                if takes {
                    minimized.borrow_mut().push(w);
                }
                takes
            }, |w| {
                minimized.borrow_mut().retain(|m| *m != w);
                restored.borrow_mut().push(w);
            });
        };
        run(&[1, 9, 2, 3]);
        assert_eq!(*minimized.borrow(), [3, 1, 2]);
        run(&[1, 9, 2, 3]);
        // De atrás adelante, para que queden apiladas como estaban; la que ya lo estaba, sigue.
        assert_eq!(*restored.borrow(), [2, 1]);
        assert_eq!(*minimized.borrow(), [3]);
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
