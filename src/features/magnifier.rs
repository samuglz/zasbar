//! La lupa. No es una lista: aquí solo están sus aumentos; la ventana la pone `platform`.

use crate::platform::lens;

/// Los aumentos que se pueden elegir.
pub const ZOOMS: [u8; 4] = [2, 3, 4, 5];

/// La abre o la cierra.
pub fn toggle(zoom: u8) {
    lens::toggle(zoom, ZOOMS[0], ZOOMS[ZOOMS.len() - 1]);
}
