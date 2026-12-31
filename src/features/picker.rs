//! El selector de color: la lupa de `platform` y el código que se copia.

use super::{i18n::tr, magnifier::ZOOMS, Notice};
use crate::platform::{clipboard, lens};

/// Segoe MDL2 Assets: el cuentagotas.
pub const GLYPH: char = '\u{EF3C}';

/// Abre la lupa; al hacer clic llama a `done` con el código del color, en otro hilo.
pub fn start(zoom: u8, done: impl FnOnce(String) + Send + 'static) {
    lens::pick(zoom, ZOOMS[0], ZOOMS[ZOOMS.len() - 1], move |r, g, b| done(hex(r, g, b)));
}

/// Lo copia y devuelve el aviso.
pub fn copy(color: &str) -> Notice {
    if clipboard::write_text(color) {
        // shortcut: el texto del aviso no se libera; son unos bytes por color elegido.
        Notice { glyph: GLYPH, text: tr("Copied {}").replace("{}", color).leak() }
    } else {
        Notice { glyph: '\u{E783}', text: tr("Could not copy the color") }
    }
}

fn hex(r: u8, g: u8, b: u8) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_codigo_va_con_dos_cifras_por_color() {
        assert_eq!(hex(58, 123, 5), "#3A7B05");
    }
}
