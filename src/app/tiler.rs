//! Une el panel de ventanas con su cálculo y con Windows.

use super::{hwnd, view, TileCell, Tiler, Ui};
use crate::{
    features::{i18n::tr, settings::grid_of, tiler},
    platform::{arrange::{self, Snapshot}, screen::{self, Screen}, window},
};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

/// Los últimos movimientos, para deshacerlos.
const HISTORY: usize = 30;

/// Cambia la ventana del lanzador por el panel, centrado en el monitor de la que se va a mover.
pub fn open(ui: &Ui) {
    let state = ui.global::<Tiler>();
    state.set_message(SharedString::default());
    if let Some(services) = view().settings.borrow().as_ref() {
        let values = services.settings.get();
        if let Some((columns, rows)) = grid_of(values.tiler_cells) {
            state.set_columns(columns.into());
            state.set_rows(rows.into());
        }
    }
    state.set_open(true);
    load(ui);
    let area = screen::area(Screen::ActiveWindow, view().previous.get());
    let (x, y) = area.launcher_position(ui.get_window_width(), ui.get_window_height());
    ui.window().set_position(slint::PhysicalPosition::new(x, y));
}

/// Dibuja lo que haría cada tecla con la ventana tal como está ahora.
fn load(ui: &Ui) {
    let state = ui.global::<Tiler>();
    let target = view().previous.get();
    let Some(now) = arrange::snapshot(target) else {
        state.set_title(SharedString::default());
        state.set_message(tr("There is no window to move").into());
        state.set_cells(ModelRc::default());
        return;
    };
    let area = screen::area(Screen::ActiveWindow, target);
    let cells: Vec<TileCell> = tiler::SPOTS
        .iter()
        .map(|&key| {
            let next = tiler::target(key, now.frame, &area).unwrap_or(now.frame);
            let [x, y, w, h] = tiler::fraction(next, &area);
            TileCell { key: key.into(), label: key.to_uppercase().into(), x, y, w, h }
        })
        .collect();
    state.set_title(tr("Move: {}").replace("{}", &arrange::title(target)).into());
    state.set_cells(ModelRc::new(VecModel::from(cells)));
}

pub fn press(ui: &Ui, key: &str) {
    let target = view().previous.get();
    let Some(before) = arrange::snapshot(target) else { return };
    let area = screen::area(Screen::ActiveWindow, target);
    let done = match key {
        "undo" => return undo(ui, target),
        "next" | "previous" => {
            let screens = screen::areas();
            if screens.len() < 2 {
                return say(ui, tr("There is only one screen"));
            }
            let here = screens.iter().position(|a| *a == area).unwrap_or(0);
            let step = if key == "next" { 1 } else { screens.len() - 1 };
            let to = screens[(here + step) % screens.len()];
            let moved = arrange::place(target, tiler::transfer(before.frame, &area, &to));
            moved && (!before.maximized || maximize(ui, target))
        }
        _ => {
            let Some(to) = tiler::target(key, before.frame, &area) else { return };
            // Maximizar de verdad, no solo ocupar el hueco.
            if key == "max" && to == tiler::full(&area) {
                maximize(ui, target)
            } else {
                arrange::place(target, to)
            }
        }
    };
    finish(ui, target, before, done);
}

/// Un rectángulo dibujado en la rejilla.
pub fn draw(ui: &Ui, from: (i32, i32), to: (i32, i32)) {
    let target = view().previous.get();
    let Some(before) = arrange::snapshot(target) else { return };
    let area = screen::area(Screen::ActiveWindow, target);
    let state = ui.global::<Tiler>();
    let done = arrange::place(target, tiler::drawn(from, to, state.get_columns(), state.get_rows(), &area));
    finish(ui, target, before, done);
}

fn finish(ui: &Ui, target: isize, before: Snapshot, done: bool) {
    if !done {
        return say(ui, tr("Windows doesn't let this window be moved"));
    }
    let view = view();
    let mut history = view.moves.borrow_mut();
    history.push((target, before));
    let extra = history.len().saturating_sub(HISTORY);
    history.drain(..extra);
    drop(history);
    say(ui, "");
    load(ui);
}

fn undo(ui: &Ui, target: isize) {
    let view = view();
    let mut history = view.moves.borrow_mut();
    let Some(n) = history.iter().rposition(|(window, _)| *window == target) else {
        return say(ui, tr("Nothing to undo"));
    };
    let (_, was) = history.remove(n);
    drop(history);
    if arrange::place(target, was.frame) && was.maximized {
        maximize(ui, target);
    }
    say(ui, "");
    load(ui);
}

/// Windows activa la ventana al maximizarla: se recupera el foco para seguir en el panel.
fn maximize(ui: &Ui, target: isize) -> bool {
    let done = arrange::maximize(target);
    if let Some(ours) = hwnd(ui) {
        window::present(ours);
    }
    done
}

fn say(ui: &Ui, message: &str) {
    ui.global::<Tiler>().set_message(message.into());
}
