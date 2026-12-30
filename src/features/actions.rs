//! Lo que se puede hacer con un resultado: las entradas del menú `Ctrl+K`.

use super::{i18n::tr, Notice, Outcome};
use crate::platform::clipboard;
use std::borrow::Cow;

/// `open` es lo mismo que pulsar Enter sobre el resultado; las demás las atiende `Feature::act`.
pub const OPEN: &str = "open";

pub struct MenuAction {
    pub key: &'static str,
    /// Ya traducido; el de una extensión, el suyo.
    pub label: Cow<'static, str>,
    /// Atajo, con las teclas separadas por espacios.
    pub keys: &'static str,
    /// En rojo.
    pub danger: bool,
    /// Si hay que confirmarlo, la pregunta.
    pub confirm: Option<Cow<'static, str>>,
    /// Entre grupos distintos va una raya.
    pub group: u8,
}

pub fn action(group: u8, key: &'static str, label: impl Into<Cow<'static, str>>, keys: &'static str) -> MenuAction {
    MenuAction { key, label: label.into(), keys, danger: false, confirm: None, group }
}

pub fn open(label: impl Into<Cow<'static, str>>) -> MenuAction {
    action(0, OPEN, label, "↵")
}

/// Borrar del historial o de la lista: en rojo y preguntando.
pub fn delete(question: &'static str) -> MenuAction {
    MenuAction { danger: true, confirm: Some(question.into()), ..action(2, "delete", tr("Delete"), tr("⇧ Del")) }
}

/// Copia y avisa, cerrando la ventana.
pub fn copy(text: &str) -> Outcome {
    if clipboard::write_text(text) {
        Outcome::Notify(Notice { glyph: '\u{E8C8}', text: tr("Copied") })
    } else {
        Outcome::Stay
    }
}
