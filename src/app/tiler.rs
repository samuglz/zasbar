//! Une el panel de ventanas y sus comandos con el cálculo y con Windows.

use super::{hwnd, notify, view, TileCell, Tiler, Ui};
use crate::{
    features::{i18n::tr, settings::{grid_of, Values}, tiler, Notice},
    platform::{arrange::{self, Snapshot}, screen::{self, Area, Screen}, window},
};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

/// Los últimos movimientos, para deshacerlos.
const HISTORY: usize = 30;

fn settings() -> Values {
    view().settings.borrow().as_ref().map(|s| s.settings.get()).unwrap_or_default()
}

/// Los márgenes elegidos, en píxeles de ese monitor.
fn gaps(area: &Area) -> tiler::Gaps {
    let values = settings();
    let pixels = |points: u8| (u32::from(points) * area.dpi / 96) as i32;
    tiler::Gaps { screen: pixels(values.screen_gap), window: pixels(values.window_gap) }
}

/// Cambia la ventana del lanzador por el panel, centrado en el monitor de la que se va a mover.
pub fn open(ui: &Ui) {
    let state = ui.global::<Tiler>();
    state.set_message(SharedString::default());
    if let Some((columns, rows)) = grid_of(settings().tiler_cells) {
        state.set_columns(columns.into());
        state.set_rows(rows.into());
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
    let gaps = gaps(&area);
    let cells: Vec<TileCell> = tiler::SPOTS
        .iter()
        .map(|&key| {
            let next = tiler::target(key, now.frame, &area, gaps).unwrap_or(now.frame);
            let [x, y, w, h] = tiler::fraction(next, &area);
            TileCell { key: key.into(), label: key.to_uppercase().into(), x, y, w, h }
        })
        .collect();
    state.set_title(tr("Move: {}").replace("{}", &arrange::title(target)).into());
    state.set_cells(ModelRc::new(VecModel::from(cells)));
}

/// Una tecla o un botón del panel.
pub fn press(ui: &Ui, key: &str) {
    let done = act(view().previous.get(), key);
    refresh(ui, done);
}

/// Un rectángulo dibujado en la rejilla.
pub fn draw(ui: &Ui, from: (i32, i32), to: (i32, i32)) {
    let target = view().previous.get();
    let state = ui.global::<Tiler>();
    let done = change(target, |_, area| {
        arrange::place(target, tiler::drawn(from, to, state.get_columns(), state.get_rows(), area, gaps(area)))
    });
    refresh(ui, done);
}

/// Un comando lanzado desde el buscador o con su atajo, sin panel.
pub fn run(ui: &Ui, command: &str, target: isize) {
    if let Err(text) = act(target, command) {
        notify(ui, Notice { glyph: '\u{E7F4}', text: text.into() });
    }
}

fn refresh(ui: &Ui, done: Result<(), &'static str>) {
    // Windows activa la ventana al maximizarla: se recupera el foco para seguir en el panel.
    if let Some(ours) = hwnd(ui).filter(|_| !window::we_have_focus()) {
        window::present(ours);
    }
    ui.global::<Tiler>().set_message(done.err().unwrap_or_default().into());
    if done.is_ok() {
        load(ui);
    }
}

/// Mueve `target` según una tecla del panel o el id de un comando.
fn act(target: isize, key: &str) -> Result<(), &'static str> {
    match key {
        "undo" => undo(target),
        "next" | "previous" => {
            let screens = screen::areas();
            if screens.len() < 2 {
                return Err(tr("There is only one screen"));
            }
            change(target, |before, area| {
                let here = screens.iter().position(|a| a == area).unwrap_or(0);
                let step = if key == "next" { 1 } else { screens.len() - 1 };
                let to = screens[(here + step) % screens.len()];
                arrange::place(target, tiler::transfer(before.frame, area, &to)) && (!before.maximized || arrange::maximize(target))
            })
        }
        _ => change(target, |before, area| {
            let gaps = gaps(area);
            let to = tiler::placed(key, before.frame, area, gaps).or_else(|| tiler::target(key, before.frame, area, gaps));
            let Some(to) = to else { return false };
            // Maximizar de verdad, no solo ocupar el hueco.
            if (key == "max" || key == "maximize") && to == tiler::full(area) {
                arrange::maximize(target)
            } else {
                arrange::place(target, to)
            }
        }),
    }
}

/// Hace un cambio en la ventana y, si sale, apunta cómo estaba.
fn change(target: isize, apply: impl FnOnce(&Snapshot, &Area) -> bool) -> Result<(), &'static str> {
    let before = arrange::snapshot(target).ok_or_else(|| tr("There is no window to move"))?;
    if !apply(&before, &screen::area(Screen::ActiveWindow, target)) {
        return Err(tr("Windows doesn't let this window be moved"));
    }
    let view = view();
    let mut history = view.moves.borrow_mut();
    history.push((target, before));
    let extra = history.len().saturating_sub(HISTORY);
    history.drain(..extra);
    Ok(())
}

fn undo(target: isize) -> Result<(), &'static str> {
    let view = view();
    let mut history = view.moves.borrow_mut();
    let n = history.iter().rposition(|(window, _)| *window == target).ok_or_else(|| tr("Nothing to undo"))?;
    let (_, was) = history.remove(n);
    drop(history);
    if arrange::place(target, was.frame) && was.maximized {
        arrange::maximize(target);
    }
    Ok(())
}
