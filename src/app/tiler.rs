//! Une el panel de ventanas y sus comandos con el cálculo y con Windows.

use super::{fill_menu, hwnd, notify, view, Actions, Dialog, TileCell, Tiler, Ui, View};
use crate::{
    features::{actions::action, i18n::tr, layouts::{self, Saved, Spot}, settings::{Values, GRIDS}, tiler, Notice},
    platform::{arrange::{self, Snapshot}, screen::{self, Area, Screen}, window},
};
use crate::platform::shell;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::{path::Path, time::Duration};

/// Los últimos movimientos, para deshacerlos.
const HISTORY: usize = 30;
/// El id con el que su menú `Ctrl+K` se distingue del de un resultado.
pub const MENU: &str = "tiler";

fn settings() -> Values {
    view().settings.borrow().as_ref().map(|s| s.settings.get()).unwrap_or_default()
}

/// Los márgenes elegidos, en píxeles de ese monitor.
fn gaps(area: &Area) -> tiler::Gaps {
    let values = settings();
    tiler::Gaps::scaled(values.screen_gap, values.window_gap, area.dpi)
}

/// Cambia la ventana del lanzador por el panel, centrado en el monitor de la que se va a mover.
pub fn open(ui: &Ui) {
    let state = ui.global::<Tiler>();
    state.set_message(SharedString::default());
    state.set_naming(0);
    state.set_nested(!view().back.borrow().is_empty());
    state.set_switching(false);
    show_grid(ui);
    // La lista se fija al abrir: así avanzar y retroceder no cambia de orden al traerlas.
    let minimized = settings().tiler_minimized;
    let ours = view();
    *ours.windows.borrow_mut() = arrange::list().into_iter().filter(|w| minimized || !w.minimized).map(|w| w.hwnd).collect();
    state.set_open(true);
    load(ui);
    super::place_on(ui, &screen::area(Screen::ActiveWindow, view().previous.get()));
}

/// La rejilla elegida y las que se pueden elegir.
fn show_grid(ui: &Ui) {
    let state = ui.global::<Tiler>();
    let grid = settings().tiler_grid;
    let names: Vec<SharedString> = GRIDS.iter().map(|(columns, rows)| format!("{columns} × {rows}").into()).collect();
    state.set_grids(ModelRc::new(VecModel::from(names)));
    state.set_grid(GRIDS.iter().position(|&g| g == grid).unwrap_or(0) as i32);
    state.set_columns(grid.0.into());
    state.set_rows(grid.1.into());
}

/// Se guarda como si se eligiera en la configuración.
pub fn choose_grid(ui: &Ui, n: i32) {
    let Some(&grid) = GRIDS.get(n as usize) else { return };
    if let Some(services) = view().settings.borrow().as_ref() {
        services.settings.update(|v| v.tiler_grid = grid);
    }
    show_grid(ui);
}

/// El panel pasa a actuar sobre la ventana `n` de la lista, sin moverse de sitio.
pub fn choose_window(ui: &Ui, n: i32) {
    let Some(target) = usize::try_from(n).ok().and_then(|n| view().windows.borrow().get(n).copied()) else { return };
    if arrange::snapshot(target).is_none() {
        ui.global::<Tiler>().set_message(tr("There is no window to move").into());
        return;
    }
    view().previous.set(target);
    arrange::raise(target);
    refresh(ui, Ok(()));
}

/// Las cerradas desde que se abrió el panel salen del selector.
fn forget_closed(view: &View) {
    view.windows.borrow_mut().retain(|&w| arrange::snapshot(w).is_some());
}

/// La siguiente o la anterior, saltando las que ya se han cerrado.
fn switch_window(ui: &Ui, forward: bool) {
    let view = view();
    forget_closed(&view);
    let (current, count) = {
        let windows = view.windows.borrow();
        (windows.iter().position(|&w| w == view.previous.get()), windows.len())
    };
    if let Some(n) = tiler::step(current, count, forward) {
        choose_window(ui, n as i32);
    }
}

/// Abre o cierra el menú con todo lo que se puede hacer en el panel.
pub fn menu(ui: &Ui) {
    let state = ui.global::<Actions>();
    if state.get_open() {
        state.set_open(false);
        return;
    }
    let actions = vec![
        action(0, "max", tr("Maximize"), "↵"),
        action(0, "next", tr("Next Screen"), "Tab"),
        action(0, "previous", tr("Previous Screen"), "⇧ Tab"),
        action(0, "next-window", tr("Next Window"), "Ctrl Tab"),
        action(0, "previous-window", tr("Previous Window"), "Ctrl ⇧ Tab"),
        action(0, "undo", tr("Undo"), "⌫"),
        action(1, "width", tr("Width"), "H"),
        action(1, "height", tr("Height"), "V"),
        action(1, "grow", tr("Make larger"), "+"),
        action(1, "shrink", tr("Make smaller"), "−"),
        action(2, "left", tr("Move left"), "←"),
        action(2, "right", tr("Move right"), "→"),
        action(2, "up", tr("Move up"), "↑"),
        action(2, "down", tr("Move down"), "↓"),
        action(3, "save-position", tr("Save position"), "G"),
        action(3, "save-layout", tr("Save layout"), "L"),
        action(4, "close", if ui.global::<Tiler>().get_nested() { tr("Back") } else { tr("Close") }, "Esc"),
    ];
    state.set_title(tr("Actions").into());
    *view().menu.borrow_mut() = (MENU.into(), actions);
    fill_menu(ui, "");
    state.set_open(true);
}

/// Una entrada de su menú.
pub fn chosen(ui: &Ui, key: &str) {
    match key {
        "save-position" => ui.global::<Tiler>().set_naming(1),
        "save-layout" => ui.global::<Tiler>().set_naming(2),
        "close" => ui.invoke_dismiss(),
        _ => press(ui, key),
    }
}

pub fn open_to_save_layout(ui: &Ui) {
    open(ui);
    ui.global::<Tiler>().set_naming(2);
}

/// Guarda con ese nombre la posición de la ventana anterior o, según lo pedido, la disposición
/// de todas las que se ven.
pub fn save(ui: &Ui, name: &str) {
    let state = ui.global::<Tiler>();
    let name = layouts::clean(name);
    if name.is_empty() {
        return;
    }
    let layout = state.get_naming() == 2;
    let screens = screen::areas();
    let spot = |window: isize, app: String| {
        let now = arrange::snapshot(window)?;
        let area = screen::area(Screen::ActiveWindow, window);
        let label = layouts::label(&app);
        Some(Spot {
            screen: screens.iter().position(|a| *a == area).unwrap_or(0),
            maximized: now.maximized,
            part: tiler::fraction(now.frame, &area).map(|n| n.clamp(0.0, 1.0)),
            app,
            label,
        })
    };
    let spots: Vec<Spot> = if layout {
        arrange::list().into_iter().filter(|w| !w.minimized).filter_map(|w| spot(w.hwnd, w.app)).collect()
    } else {
        spot(view().previous.get(), String::new()).map(|s| Spot { label: String::new(), ..s }).into_iter().collect()
    };
    state.set_naming(0);
    ui.invoke_focus_keys();
    if spots.is_empty() {
        state.set_message(tr("There are no windows to save").into());
        return;
    }
    if view().layouts.borrow().get(&name).is_some() {
        let dialog = ui.global::<Dialog>();
        dialog.set_title(tr("“{}” already exists. Replace it?").replace("{}", &name).into());
        dialog.set_message(SharedString::default());
        dialog.set_action(tr("Replace").into());
        dialog.set_danger(true);
        dialog.set_key("overwrite".into());
        dialog.set_close_window(false);
        dialog.set_choice(0);
        dialog.set_open(true);
        *view().replacing.borrow_mut() = Some((name, spots));
        return;
    }
    keep(ui, &name, spots);
}

/// Confirmado que se sustituye.
pub fn replace(ui: &Ui) {
    let replacing = view().replacing.borrow_mut().take();
    if let Some((name, spots)) = replacing {
        keep(ui, &name, spots);
    }
}

fn keep(ui: &Ui, name: &str, spots: Vec<Spot>) {
    view().layouts.borrow().save(name, spots);
    ui.global::<Tiler>().set_message(tr("Saved “{}”").replace("{}", name).into());
}
/// Dibuja lo que haría cada tecla con la ventana tal como está ahora.
fn load(ui: &Ui) {
    let state = ui.global::<Tiler>();
    let target = view().previous.get();
    {
        let view = view();
        forget_closed(&view);
        let windows = view.windows.borrow();
        let titles: Vec<SharedString> = windows.iter().map(|&w| arrange::title(w).into()).collect();
        state.set_windows(ModelRc::new(VecModel::from(titles)));
        state.set_window(windows.iter().position(|&w| w == target).map_or(-1, |n| n as i32));
    }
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
    if key == "next-window" || key == "previous-window" {
        return switch_window(ui, key == "next-window");
    }
    let done = act(view().previous.get(), key);
    refresh(ui, done);
}

/// Un rectángulo dibujado en la rejilla.
pub fn draw(ui: &Ui, from: (i32, i32), to: (i32, i32)) {
    let target = view().previous.get();
    let state = ui.global::<Tiler>();
    let mut asked = None;
    let done = change(target, |_, area| {
        let to = tiler::drawn(from, to, state.get_columns(), state.get_rows(), area, gaps(area));
        asked = Some(to);
        arrange::place(target, to)
    });
    let small = done.is_ok()
        && asked.zip(arrange::snapshot(target)).is_some_and(|(asked, now)| tiler::too_big(asked, now.frame));
    refresh(ui, done);
    if small {
        state.set_message(tr("This window cannot be made that small").into());
    }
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
    if let Some(name) = key.strip_prefix('@') {
        let saved = view().layouts.borrow().get(name).ok_or_else(|| tr("There is no window to move"))?;
        return apply(target, &saved);
    }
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

/// Pone una posición guardada en `target`, o cada app de una disposición en su sitio, abriendo
/// las que falten.
fn apply(target: isize, saved: &Saved) -> Result<(), &'static str> {
    if !saved.is_layout() {
        let Some(spot) = saved.spots.first() else { return Ok(()) };
        return change(target, |_, area| layouts::put(target, spot, area));
    }
    let mut missing = saved.spots.clone();
    let mut used = Vec::new();
    place_open(&mut missing, &mut used);
    let view = view();
    let mut waiting = view.waiting.borrow_mut();
    // Lo que ya se está esperando no se abre otra vez.
    let mut launched: Vec<String> = waiting.0.iter().map(|s| s.app.clone()).collect();
    let mut lost = false;
    for spot in &missing {
        if launched.contains(&spot.app) {
            continue;
        }
        launched.push(spot.app.clone());
        if Path::new(&spot.app).is_absolute() {
            match layouts::locate(Path::new(&spot.app)) {
                Some(path) => _ = shell::open_path(&path),
                None => lost = true,
            }
        } else {
            shell::open_app(&spot.app);
        }
    }
    let done = if lost { Err(tr("Some apps in this layout are no longer where they were")) } else { Ok(()) };
    layouts::queue(&mut waiting.0, &saved.spots, missing);
    if waiting.0.is_empty() {
        waiting.1.clear();
        return done;
    }
    waiting.1.extend(used);
    drop(waiting);
    // shortcut: se coloca la primera ventana que aparezca de cada app; si una enseña antes otra
    // provisional, habrá que volver a lanzar la disposición.
    let mut tries = 0;
    view.launching.start(slint::TimerMode::Repeated, Duration::from_millis(500), move || {
        let view = super::view();
        let mut waiting = view.waiting.borrow_mut();
        let (pending, used) = &mut *waiting;
        place_open(pending, used);
        tries += 1;
        if pending.is_empty() || tries >= 40 {
            pending.clear();
            used.clear();
            view.launching.stop();
        }
    });
    done
}
/// Coloca los huecos que ya tienen ventana y los quita de `pending`.
fn place_open(pending: &mut Vec<Spot>, used: &mut Vec<isize>) {
    let open: Vec<_> = arrange::list().into_iter().filter(|w| !used.contains(&w.hwnd)).collect();
    let found = layouts::assign(pending, &open.iter().map(|w| w.app.clone()).collect::<Vec<_>>());
    let screens = screen::areas();
    // De atrás adelante, para que queden apiladas como se guardaron.
    for n in (0..pending.len()).rev() {
        let Some(window) = found[n].map(|w| open[w].hwnd) else { continue };
        let spot = pending.remove(n);
        used.push(window);
        let Some(area) = screens.get(spot.screen.min(screens.len().saturating_sub(1))) else { continue };
        // Las de administrador no se dejan mover: se pasa a la siguiente.
        let _ = change(window, |_, _| layouts::put(window, &spot, area));
        arrange::raise(window);
    }
}

/// Hace un cambio en la ventana y, si sale, apunta cómo estaba.
fn change(target: isize, apply: impl FnOnce(&Snapshot, &Area) -> bool) -> Result<(), &'static str> {
    let before = arrange::snapshot(target).ok_or_else(|| tr("There is no window to move"))?;
    if !apply(&before, &screen::area(Screen::ActiveWindow, target)) {
        return Err(tr("Windows doesn't let this window be moved"));
    }
    if before.minimized {
        return Ok(());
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
