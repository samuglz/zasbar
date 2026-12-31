//! Une el panel Selector de color con sus cuentas.

use super::{features::{color, picker}, notify, place_on, view, ColorPanel, Ui};
use crate::platform::screen::{self, Screen};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

/// Cambia la ventana del lanzador por el panel. El color es el último elegido.
pub fn open(ui: &Ui) {
    let state = ui.global::<ColorPanel>();
    state.set_nested(!view().back.borrow().is_empty());
    show(ui);
    state.set_open(true);
    place_on(ui, &screen::area(Screen::ActiveWindow, view().previous.get()));
}

fn values(ui: &Ui) -> [String; 4] {
    let state = ui.global::<ColorPanel>();
    color::formats(state.get_hue(), state.get_saturation(), state.get_value(), state.get_alpha())
}

fn show(ui: &Ui) {
    let values: Vec<SharedString> = values(ui).map(SharedString::from).into();
    ui.global::<ColorPanel>().set_values(ModelRc::new(VecModel::from(values)));
}

pub fn connect(ui: &Ui) {
    let weak = ui.as_weak();
    ui.global::<ColorPanel>().on_changed(move || {
        if let Some(ui) = weak.upgrade() {
            show(&ui);
        }
    });
    let weak = ui.as_weak();
    ui.global::<ColorPanel>().on_copy(move |n| {
        let Some(ui) = weak.upgrade() else { return };
        if let Some(value) = values(&ui).get(n as usize) {
            notify(&ui, picker::copy(value));
        }
    });
}
