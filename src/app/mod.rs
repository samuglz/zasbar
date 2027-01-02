//! Único módulo que conoce a la vez la interfaz, las utilidades y Windows.

use crate::features::actions::{MenuAction, OPEN};
use crate::features::marks::Marks;
use crate::features::system::Action;
use crate::{
    features::{self, extensions::{catalog, markdown::Block as Markdown, shop::Shop, Extensions}, Content, Link, i18n::tr, update, apps::Apps, clipboard::Clipboard, emoji::Emojis, files::Files, grid, launcher::Launcher, magnifier, picker, layouts::{Layouts, Spot}, settings::Settings, todo::Todo, usage::Usage, Feature, Item, Notice, Outcome, PICTURE},
    platform::{arrange::Snapshot, autostart, hook, icons, instance, keyboard, screen::{self, Screen}, shell, toast, window},
};
use global_hotkey::{GlobalHotKeyEvent, HotKeyState};
use hotkeys::{Hotkeys, Target};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::{ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, StyledText, VecModel};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

mod color;
mod form;
mod hotkeys;
mod settings;
mod tiler;

slint::include_modules!();

#[cfg(test)]
mod keys_tests;

#[cfg(test)]
mod shot_index_tests {
    #[test]
    fn la_captura_se_mantiene_en_la_misma_ficha() {
        use super::shot_index;
        assert_eq!(shot_index(true, 1, 3, 0), 1);
        assert_eq!(shot_index(false, 2, 3, 0), 0);
        assert_eq!((shot_index(true, 2, 3, 1), shot_index(true, 0, 3, -1)), (2, 0));
        assert_eq!(shot_index(true, 2, 0, 0), 0);
    }
}

/// Estado que vive en el hilo de la interfaz.
#[derive(Default)]
struct View {
    /// Ventanas movidas y cómo estaban.
    moves: RefCell<Vec<(isize, Snapshot)>>,
    layouts: RefCell<Arc<Layouts>>,
    /// Espera a que aparezcan las ventanas de las apps que se acaban de abrir.
    launching: slint::Timer,
    /// Huecos sin ventana todavía y ventanas que ya tienen sitio.
    waiting: RefCell<(Vec<Spot>, Vec<isize>)>,
    form: RefCell<Option<form::Form>>,
    /// Los ajustes de las extensiones que se están mostrando, por extensión y nombre.
    preferences: RefCell<HashMap<(String, String), form::State>>,
    /// El enlace de un detalle que espera a que se confirme.
    link: RefCell<String>,
    /// El menú abierto: sobre qué resultado, sus acciones y cuáles quedan tras filtrar.
    menu: RefCell<(String, Vec<MenuAction>)>,
    menu_shown: RefCell<Vec<usize>>,
    /// La extensión que espera a que se confirme que se activa.
    approving: RefCell<Option<features::extensions::manifest::Manifest>>,
    /// La acción que espera a que se confirme.
    pending: RefCell<Option<(String, &'static str)>>,
    /// Posición o disposición que espera a que se confirme sustituir la que ya había.
    replacing: RefCell<Option<(String, Vec<Spot>)>>,
    /// Las capturas de la ficha: de qué vista son, cuál se ve y sus archivos.
    shots: RefCell<(i32, usize, Vec<String>)>,
    /// Lo que se está mostrando, en el mismo orden que las filas.
    items: RefCell<Vec<Item>>,
    // shortcut: el icono se carga al mostrarlo por primera vez, en el hilo de la interfaz;
    // moverlo a otro hilo si se nota al escribir.
    icons: RefCell<HashMap<(String, u32), Image>>,
    focus_watch: slint::Timer,
    /// Utilidad abierta y ventana a la que volver al pegar.
    feature: RefCell<Option<Arc<dyn Feature>>>,
    /// Desde dónde se ha ido entrando: `Esc` vuelve allí. Vacía si se abrió con un atajo.
    back: RefCell<Vec<Arc<dyn Feature>>>,
    previous: Cell<isize>,
    /// Las que ofrece el selector del panel de ventanas.
    windows: RefCell<Vec<isize>>,
    /// Reparto de la rejilla que se está mostrando.
    lines: RefCell<Vec<grid::Line>>,
    hotkeys: RefCell<Option<Hotkeys>>,
    settings: RefCell<Option<settings::Services>>,
}

thread_local! {
    static VIEW: Rc<View> = Rc::default();
}

fn view() -> Rc<View> {
    VIEW.with(Rc::clone)
}

/// Nombre de la entrada de arranque automático.
const APP_NAME: &str = "Zasbar";
/// Como se llamaba antes: su arranque automático se traspasa.
const OLD_NAMES: [&str; 2] = ["Zas", "Lanzador"];

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// La consulta que se pide a mano: responde siempre, haya o no versión nueva.
fn check_now(ui: &Ui) {
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        let found = update::check(VERSION);
        let _ = weak.upgrade_in_event_loop(move |ui| {
            let (glyph, text) = match found {
                Some(Some(version)) => {
                    ui.set_update(version.into());
                    ('\u{E72C}', tr("A new version is available"))
                }
                Some(None) => ('\u{E73E}', tr("Zasbar is up to date")),
                None => ('\u{E783}', tr("Could not check for updates")),
            };
            notify(&ui, Notice { glyph, text });
        });
    });
}

/// Pregunta al arrancar y una vez al día; si falla (sin red), vuelve a probar en un rato.
fn watch_updates(ui: slint::Weak<Ui>, settings: Arc<Settings>, extensions: Arc<Extensions>) {
    std::thread::spawn(move || {
        let mut next = std::time::Instant::now();
        // Las retiradas de las que ya se ha avisado.
        let mut told = Vec::new();
        loop {
            if !settings.get().check_updates {
                // Al volver a activarlo, se pregunta enseguida.
                next = std::time::Instant::now();
            } else if std::time::Instant::now() >= next {
                let found = update::check(VERSION);
                // La tienda solo se consulta si hay algo instalado desde ella.
                extensions.rescan();
                if !extensions.from_store().is_empty() && extensions.refresh(&(Arc::new(catalog::fetch) as _)) {
                    extensions.notify();
                    let new: Vec<String> = extensions.withdrawn().into_iter().filter(|id| !told.contains(id)).collect();
                    if !new.is_empty() {
                        told.extend(new);
                        let _ = ui.upgrade_in_event_loop(|ui| notify(&ui, Notice { glyph: '\u{E783}', text: tr("An extension was removed from the store and turned off") }));
                    }
                }                next = std::time::Instant::now() + Duration::from_secs(if found.is_some() { 24 * 60 * 60 } else { 10 * 60 });
                if let Some(version) = found {
                    let _ = ui.upgrade_in_event_loop(move |ui| ui.set_update(version.unwrap_or_default().into()));
                }
            }
            std::thread::sleep(Duration::from_secs(30));
        }
    });
}


fn icon(id: &str, side: u32) -> Image {
    // Cada archivo tiene su entrada: se vacía para que no crezca sin límite.
    if view().icons.borrow().len() > 200 {
        view().icons.borrow_mut().clear();
    }
    view()
        .icons
        .borrow_mut()
        .entry((id.to_owned(), side))
        .or_insert_with(|| {
            icons::icon(id, side).map_or_else(Image::default, |rgba| {
                let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&rgba, side, side);
                Image::from_rgba8(buffer)
            })
        })
        .clone()
}

/// El icono de `Item.icon`: el del shell o, con `PICTURE` delante, la imagen del tema actual.
pub(crate) fn picture(ui: &Ui, id: &str) -> Image {
    let Some(files) = id.strip_prefix(PICTURE) else {
        // Se pinta a 24 lógicos (result_row.slint, controls.slint): cambia con la escala del monitor.
        return icon(id, (24.0 * ui.window().scale_factor()).round() as u32);
    };
    let Some((light, dark)) = files.split_once('|') else { return Image::default() };
    let file = if ui.global::<Theme>().get_light() { light } else { dark };
    Image::load_from_path(std::path::Path::new(file)).unwrap_or_default()
}

fn current() -> Option<Arc<dyn Feature>> {
    view().feature.borrow().clone()
}

/// Textos de la utilidad abierta, en el idioma actual.
fn retitle(ui: &Ui) {
    let Some(feature) = current() else { return };
    ui.set_placeholder(feature.custom_placeholder().unwrap_or_else(|| feature.placeholder().into()).into());
    ui.set_compact(feature.compact());
    let hints: Vec<Hint> = feature
        .hints()
        .into_iter()
        // Si se puede volver, `Esc` no cierra.
        .map(|(label, keys)| if keys == "Esc" && !view().back.borrow().is_empty() { (tr("Back"), keys) } else { (label, keys) })
        .map(|(label, keys)| Hint { label: label.into(), keys: ModelRc::new(VecModel::from_iter(keys.split(' ').map(SharedString::from))) })
        .collect();
    ui.set_hints(ModelRc::new(VecModel::from(hints)));
    show_filter(ui, ui.get_filter());
}

fn refresh(ui: &Ui) {
    let Some(feature) = current() else { return };
    if feature.finished() {
        return hide(ui);
    }
    // Escondida no: aparecería sola.
    if let Some(next) = ui.window().is_visible().then(|| feature.ready()).flatten() {
        let back = view().back.take();
        return open(ui, next, back);
    }
    let items = feature.search(&ui.get_query());
    show_page(ui, &*feature);
    ui.set_grid(feature.grid());
    if feature.grid() {
        show_grid(ui, items);
        return;
    }
    let (mut top, mut group) = (0.0, None);
    let query = ui.get_query();
    let rows: Vec<Row> = items
        .iter()
        .map(|i| {
            let heading = feature.heading(i, &query);
            let section = heading.is_some() && heading != group;
            group = heading;
            let start = top;
            top += ROW_HEIGHT + if section { SECTION_HEIGHT } else { 0.0 };
            let (from, to) = i.detail.split_once('|').unwrap_or_default();
            let icon = i.icon.as_deref().map(|id| picture(ui, id)).unwrap_or_default();
            // La imagen de una extensión ocupa el sitio del símbolo; si no carga, queda este.
            let glyph = i.glyph.filter(|_| icon.size().width == 0);
            Row { glyph: glyph.map(String::from).unwrap_or_default().into(), task: i.done.is_some(), done: i.done == Some(true), section, heading: heading.unwrap_or_default().into(), top: start, from: from.into(), to: to.into(), title: i.title.as_str().into(), detail: i.detail.as_str().into(), expression: i.expression.as_deref().unwrap_or_default().into(), icon }
        })
        .collect();
    *view().items.borrow_mut() = items;
    ui.set_rows(ModelRc::new(VecModel::from(rows)));
}

/// Qué captura toca: la misma mientras no cambie la vista, sin salirse por los extremos.
fn shot_index(same_page: bool, index: usize, count: usize, by: isize) -> usize {
    let from = if same_page { index } else { 0 };
    from.saturating_add_signed(by).min(count.saturating_sub(1))
}

/// Solo se carga la que se ve, por la memoria.
fn show_shot(ui: &Ui, key: i32, files: Vec<String>, by: isize) {
    let view = view();
    let mut shots = view.shots.borrow_mut();
    let index = shot_index(shots.0 == key, shots.1, files.len(), by);
    let state = ui.global::<Page>();
    let image = files.get(index).and_then(|file| Image::load_from_path(std::path::Path::new(file)).ok());
    state.set_shot(image.unwrap_or_default());
    state.set_shot_count(files.len() as i32);
    state.set_shot_index(index as i32);
    *shots = (key, index, files);
}

/// La vista de una extensión, si la utilidad tiene una abierta.
fn show_page(ui: &Ui, feature: &dyn Feature) {
    let state = ui.global::<Page>();
    let Some(page) = feature.page() else {
        state.set_locked(false);
        state.set_detail(false);
        state.set_form(false);
        form::drop_it();
        show_shot(ui, 0, Vec::new(), 0);
        return;
    };
    let files = match &page.content {
        Content::Detail { sheet: Some(sheet), .. } => sheet.shots.clone(),
        _ => Vec::new(),
    };
    show_shot(ui, page.key as i32, files, 0);
    let state_name = page.title.clone();
    state.set_title(page.title.into());
    state.set_key(page.key as i32);
    match page.content {
        Content::List => {
            state.set_detail(false);
            state.set_form(false);
            form::drop_it();
        }
        Content::Form { fields, submit, busy, status, failed } => {
            form::show(ui, page.key, fields, busy);
            state.set_enter(submit.into());
            state.set_status(status.into());
            state.set_failed(failed);
            state.set_detail(false);
            state.set_form(true);
        }
        Content::Detail { blocks, status, failed, sheet } => {
            state.set_sheet(sheet.is_some());
            if let Some(sheet) = sheet {
                state.set_title(sheet.section.into());
                let icon = sheet.icon.as_deref().map(|id| picture(ui, id));
                state.set_has_icon(icon.is_some());
                state.set_icon(icon.unwrap_or_default());
                state.set_name(state_name.into());
                state.set_subtitle(sheet.subtitle.into());
                let facts = sheet.facts.into_iter().map(|(title, text)| Fact { title: title.into(), text: text.into() });
                state.set_facts(ModelRc::new(VecModel::from_iter(facts)));
            }
            form::drop_it();
            state.set_form(false);
            // Enter solo hace algo si la primera entrada es la principal.
            let enter = feature.actions(&page.id).first().filter(|a| a.key == OPEN).map(|a| a.label.to_string()).unwrap_or_default();
            state.set_enter(enter.into());
            let blocks: Vec<Block> = blocks.into_iter().map(block).collect();
            state.set_blocks(ModelRc::new(VecModel::from(blocks)));
            state.set_status(status.into());
            state.set_failed(failed);
            state.set_detail(true);
        }
    }
    state.set_locked(true);
}

/// El Markdown en línea lo entiende Slint; lo que no (HTML, por ejemplo) se ve tal cual.
fn rich(text: &str) -> StyledText {
    StyledText::from_markdown(text).unwrap_or_else(|_| StyledText::from_plain_text(text))
}

fn block(block: Markdown) -> Block {
    match block {
        // En negrita, salvo que ya traiga la suya.
        Markdown::Heading(level, text) => Block { kind: 0, level: level.into(), text: rich(&if text.contains("**") { text } else { format!("**{text}**") }), ..Default::default() },
        Markdown::Text(text) => Block { kind: 1, text: rich(&text), ..Default::default() },
        Markdown::Code(code) => Block { kind: 2, code: code.into(), ..Default::default() },
        Markdown::Item { depth, marker, text } => Block { kind: 4, level: depth.into(), code: marker.into(), text: rich(&text), ..Default::default() },
        Markdown::Rule => Block { kind: 5, ..Default::default() },
        Markdown::Table { head, rows, widths } => {
            let row = |cells: Vec<String>, head: bool| TableRow {
                cells: ModelRc::new(VecModel::from_iter(cells.iter().zip(&widths).map(|(text, &width)| DetailCell { text: rich(text), width }))),
                head,
            };
            // La cabecera, en negrita.
            let head = head.into_iter().map(|h| if h.is_empty() || h.contains("**") { h } else { format!("**{h}**") }).collect();
            let rows: Vec<TableRow> = std::iter::once(row(head, true)).chain(rows.into_iter().map(|r| row(r, false))).collect();
            Block { kind: 3, rows: ModelRc::new(VecModel::from(rows)), ..Default::default() }
        }
    }
}

/// Las mismas que en `ui/theme.slint`.
const ROW_HEIGHT: f32 = 40.0;
const SECTION_HEIGHT: f32 = 36.0;

/// Medidas de la rejilla; las mismas que usa `ui/emoji_grid.slint`.
const GRID_WIDTH: f32 = 726.0;
const GRID_GAP: f32 = 8.0;
const HEADER_HEIGHT: f32 = 30.0;

fn show_grid(ui: &Ui, items: Vec<Item>) {
    let columns = view().settings.borrow().as_ref().map_or(8, |s| s.settings.get().emoji_columns) as usize;
    let side = (GRID_WIDTH - (columns - 1) as f32 * GRID_GAP) / columns as f32;
    let sections: Vec<&str> = items.iter().map(|i| i.expression.as_deref().unwrap_or_default()).collect();
    let lines = grid::lines(&sections, columns);
    let mut top = 0.0;
    let model: Vec<GridLine> = lines
        .iter()
        .map(|line| {
            let height = if line.header.is_some() { HEADER_HEIGHT } else { side + GRID_GAP };
            let (title, count) = line.header.clone().unwrap_or_default();
            let glyphs: Vec<SharedString> =
                items[line.first..line.first + line.len].iter().map(|i| i.detail.as_str().into()).collect();
            let row = GridLine {
                title: title.as_str().into(),
                count: count as i32,
                top,
                height,
                first: line.first as i32,
                glyphs: ModelRc::new(VecModel::from(glyphs)),
            };
            top += height;
            row
        })
        .collect();
    // En la casilla caben dos líneas; un código más largo se recorta por el final y se
    // enseña entero junto al nombre.
    let fits = 2 * ((side - 6.0) / 5.6) as usize;
    let (names, codes): (Vec<SharedString>, Vec<SharedString>) = items
        .iter()
        .map(|i| {
            if i.code.chars().count() <= fits {
                (i.title.as_str().into(), i.code.as_str().into())
            } else {
                let short: String = i.code.chars().take(fits - 1).collect();
                (format!("{}\n{}", i.title, i.code).into(), format!("{short}…").into())
            }
        })
        .unzip();
    ui.set_codes(ModelRc::new(VecModel::from(codes)));
    ui.set_cell_side(side);
    ui.set_grid_height(top);
    ui.set_names(ModelRc::new(VecModel::from(names)));
    ui.set_lines(ModelRc::new(VecModel::from(model)));
    *view().lines.borrow_mut() = lines;
    *view().items.borrow_mut() = items;
}

/// Muestra la opción elegida del desplegable.
fn show_filter(ui: &Ui, n: i32) {
    let filters = current().map(|f| f.filters()).unwrap_or_default();
    ui.set_filter(n);
    let names: Vec<SharedString> = filters.iter().map(|&f| f.into()).collect();
    ui.set_filters(ModelRc::new(VecModel::from(names)));
}

/// Por si Windows ha cambiado de tema desde la última vez.
fn follow_theme(ui: &Ui) {
    if let Some(services) = view().settings.borrow().as_ref() {
        settings::apply_theme(ui, &services.settings);
    }
}

/// Zona del monitor elegido en los ajustes; `active` es la ventana que se estaba usando.
fn target_area(active: isize) -> screen::Area {
    let chosen = view().settings.borrow().as_ref().map(|s| s.settings.get().screen);
    let screen = match chosen.as_deref() {
        Some("mouse") => Screen::Mouse,
        Some("window") => Screen::ActiveWindow,
        _ => Screen::Primary,
    };
    screen::area(screen, active)
}

/// Ajusta la ventana a ese monitor y la coloca en su centro.
fn place_on(ui: &Ui, area: &screen::Area) {
    ui.set_screen_height(area.logical_height());
    let (x, y) = area.launcher_position(ui.get_window_width(), ui.get_window_height());
    ui.window().set_position(slint::PhysicalPosition::new(x, y));
}

/// Al cambiar de tamaño, la ventana se vuelve a centrar en el monitor en el que está.
fn center(ui: &Ui) {
    let Some(ours) = hwnd(ui) else { return };
    place_on(ui, &screen::area(Screen::ActiveWindow, ours));
}

/// Aviso flotante con los colores del tema.
fn notify(ui: &Ui, notice: Notice) {
    follow_theme(ui);
    let theme = ui.global::<Theme>();
    let bgr = |c: slint::Color| u32::from_le_bytes([c.red(), c.green(), c.blue(), 0]);
    // El aviso no quita el foco: la ventana activa es la que hay ahora mismo.
    toast::show(notice.glyph, notice.text, bgr(theme.get_background()), bgr(theme.get_text()), target_area(window::foreground()));
}

/// Abre el diálogo de confirmación de una acción del sistema.
fn ask(ui: &Ui, action: Action, close_window: bool) {
    let Some(question) = action.question() else { return };
    let dialog = ui.global::<Dialog>();
    dialog.set_title(question.title.into());
    dialog.set_message(question.message.into());
    dialog.set_action(question.action.into());
    dialog.set_danger(question.danger);
    dialog.set_key(action.name().into());
    dialog.set_close_window(close_window);
    // Cancelar de entrada: un Enter de más no apaga nada.
    dialog.set_choice(0);
    dialog.set_open(true);
}

/// Hace lo que la utilidad haya decidido.
fn apply(ui: &Ui, outcome: Outcome) {
    let mut typed = None;
    let paste = match outcome {
        Outcome::Stay => return,
        Outcome::Approve(id) => return ask_approval(ui, &id),
        Outcome::Switch(next) => return switch(ui, next),
        Outcome::Confirm(action) => return ask(ui, action, false),
        Outcome::PickColor => {
            hide(ui);
            return pick_color(ui);
        }
        Outcome::ColorPanel => {
            view().back.borrow_mut().extend(current());
            return color::open(ui);
        }
        Outcome::Tile => {
            view().back.borrow_mut().extend(current());
            return tiler::open(ui);
        }
        Outcome::CheckUpdates => return check_now(ui),
        Outcome::Window(command) => {
            // Primero se oculta: la ventana a mover recupera el foco.
            hide(ui);
            return tiler::run(ui, &command, view().previous.get());
        }
        Outcome::SaveLayout => {
            view().back.borrow_mut().extend(current());
            return tiler::open_to_save_layout(ui);
        }
        Outcome::Configure(tab) => {
            let services = view().settings.borrow().clone();
            if let Some(services) = services {
                settings::open(ui, &services);
                ui.global::<SettingsState>().set_tab(tab);
                ui.invoke_focus_keys();
            }
            return;
        }
        Outcome::Refresh { clear } => {
            if clear {
                ui.set_query(SharedString::default());
                ui.set_selected(0);
            }
            refresh(ui);
            ui.set_selected(ui.get_selected().min(view().items.borrow().len() as i32 - 1).max(0));
            return ui.invoke_reveal();
        }
        Outcome::Close => false,
        Outcome::Notify(notice) => {
            notify(ui, notice);
            false
        }
        Outcome::Paste => true,
        Outcome::Type(text) => {
            typed = Some(text);
            true
        }
    };
    hide(ui);
    if paste {
        let previous = view().previous.get();
        // Da tiempo a que la ventana termine de ocultarse.
        slint::Timer::single_shot(Duration::from_millis(60), move || match typed {
            Some(text) => window::type_into(previous, &text),
            None => window::paste_into(previous),
        });
    }
}

fn ask_approval(ui: &Ui, id: &str) {
    let services = view().settings.borrow().clone();
    if let Some(services) = services {
        settings::ask_approval(ui, &services, id);
        ui.invoke_focus_keys();
    }
}

/// Vuelve a la vista anterior de la extensión, o cierra si es la primera.
fn go_back(ui: &Ui) {
    form::drop_it();
    if current().is_some_and(|f| f.back()) {
        refresh(ui);
    } else {
        dismiss(ui);
    }
}

/// `Esc`: vuelve a lo de antes, o cierra si no se vino de ningún sitio.
fn dismiss(ui: &Ui) {
    // Con un formulario a medias solo se cierra el panel de encima: se vuelve a él.
    if form::keep() {
        ui.global::<Tiler>().set_open(false);
        ui.global::<ColorPanel>().set_open(false);
        return;
    }
    let mut back = view().back.take();
    match back.pop() {
        Some(previous) => open(ui, previous, back),
        None => hide(ui),
    }
}

fn open_link(ui: &Ui, url: &str) {
    if shell::open_uri(url) {
        hide(ui);
    }
}

/// Las acciones del resultado `n`, en un menú. Devuelve si hay alguna.
fn load_menu(ui: &Ui, n: i32) -> bool {
    let (Some(feature), Some(id)) = (current(), selected_id(n)) else { return false };
    let actions = feature.actions(&id);
    if actions.is_empty() {
        return false;
    }
    let title = match feature.page() {
        Some(page) if matches!(page.content, Content::Detail { .. }) => page.title,
        _ => view().items.borrow().get(n as usize).map(|i| i.title.clone()).unwrap_or_default(),
    };
    ui.global::<Actions>().set_title(title.into());
    *view().menu.borrow_mut() = (id, actions);
    true
}

/// Las que coinciden con lo escrito en su buscador.
fn fill_menu(ui: &Ui, query: &str) {
    let query = query.trim().to_lowercase();
    let view = view();
    let menu = view.menu.borrow();
    let shown: Vec<usize> = (0..menu.1.len()).filter(|&n| menu.1[n].label.to_lowercase().contains(&query)).collect();
    let (mut top, mut group) = (0.0, None);
    let rows: Vec<ActionRow> = shown
        .iter()
        .map(|&n| {
            let a = &menu.1[n];
            let line = group.is_some_and(|g| g != a.group);
            group = Some(a.group);
            let start = top;
            top += if line { 41.0 } else { 32.0 };
            let keys = a.keys.split(' ').filter(|k| !k.is_empty()).map(SharedString::from);
            ActionRow { label: a.label.as_ref().into(), keys: ModelRc::new(VecModel::from_iter(keys)), danger: a.danger, line, top: start }
        })
        .collect();
    let state = ui.global::<Actions>();
    state.set_rows(ModelRc::new(VecModel::from(rows)));
    state.set_height(top);
    state.set_chosen(0);
    drop(menu);
    *view.menu_shown.borrow_mut() = shown;
}

/// Ejecuta una acción del menú cargado, preguntando antes si hace falta.
fn choose(ui: &Ui, key: &str) {
    ui.global::<Actions>().set_open(false);
    let view = view();
    let menu = view.menu.borrow();
    let id = menu.0.clone();
    let Some(action) = menu.1.iter().find(|a| a.key == key) else { return };
    if id == tiler::MENU {
        let key = action.key;
        drop(menu);
        return tiler::chosen(ui, key);
    }
    let (key, label, danger, confirm) = (action.key, action.label.clone(), action.danger, action.confirm.clone());
    drop(menu);
    let Some(question) = confirm else { return perform(ui, &id, key) };
    *view.pending.borrow_mut() = Some((id, key));
    let dialog = ui.global::<Dialog>();
    dialog.set_title(question.as_ref().into());
    dialog.set_message(SharedString::default());
    dialog.set_action(label.as_ref().into());
    dialog.set_danger(danger);
    dialog.set_key("menu".into());
    dialog.set_close_window(false);
    dialog.set_choice(0);
    dialog.set_open(true);
}

fn perform(ui: &Ui, id: &str, key: &str) {
    let Some(feature) = current() else { return };
    apply(ui, if key == OPEN { feature.run(id) } else { feature.act(id, key) });
}

fn selected_id(n: i32) -> Option<String> {
    // En un detalle no hay filas: las acciones son las de la página.
    if let Some(page) = current().and_then(|f| f.page()).filter(|p| matches!(p.content, Content::Detail { .. })) {
        return Some(page.id);
    }
    view().items.borrow().get(n as usize).map(|i| i.id.clone())
}

/// Si se estaba grabando un atajo, se cancela.
fn end_recording(ui: &Ui) {
    let services = view().settings.borrow().clone();
    if let Some(services) = services {
        settings::stop_recording(ui, &services.settings);
    }
}

fn hide(ui: &Ui) {
    view().back.borrow_mut().clear();
    form::drop_it();
    end_recording(ui);
    ui.global::<Actions>().set_open(false);
    ui.global::<Dialog>().set_open(false);
    ui.global::<Tiler>().set_open(false);
    ui.global::<ColorPanel>().set_open(false);
    view().focus_watch.stop();
    if let Some(feature) = current() {
        feature.closed();
    }
    let _ = ui.window().hide();
}

fn hwnd(ui: &Ui) -> Option<isize> {
    match ui.window().window_handle().window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

/// Abre una utilidad desde fuera de la ventana: un atajo o la bandeja.
fn show(ui: &Ui, feature: Arc<dyn Feature>) {
    open(ui, feature, Vec::new());
}

/// Entra en otra utilidad desde la que se está viendo.
fn switch(ui: &Ui, next: Arc<dyn Feature>) {
    let mut back = view().back.take();
    back.extend(current());
    open(ui, next, back);
}

fn open(ui: &Ui, feature: Arc<dyn Feature>, back: Vec<Arc<dyn Feature>>) {
    end_recording(ui);
    ui.global::<Dialog>().set_open(false);
    ui.global::<Tiler>().set_open(false);
    ui.global::<ColorPanel>().set_open(false);
    follow_theme(ui);
    // Con un formulario a medias se vuelve a él tal como estaba.
    if form::keep() && ui.show().is_ok() {
        if let Some(handle) = hwnd(ui) {
            window::present(handle);
        }
        return hide_on_focus_loss(ui);
    }
    form::drop_it();
    *view().back.borrow_mut() = back;
    if !window::we_have_focus() {
        view().previous.set(window::foreground());
    }
    view().focus_watch.stop();
    feature.opened();
    let previous = view().feature.replace(Some(feature.clone()));
    if let Some(previous) = previous.filter(|p| !Arc::ptr_eq(p, &feature)) {
        previous.closed();
    }
    ui.invoke_reset();
    ui.set_filter(0);
    retitle(ui);
    refresh(ui);
    let services = view().settings.borrow().clone();
    if let Some(services) = services {
        settings::welcome(ui, &services);
    }
    // Se calcula una vez: entre tanto el ratón puede moverse.
    let area = target_area(view().previous.get());
    let place = move |ui: &Ui| {
        // Con el panel de ventanas abierto manda su monitor, no el elegido para el buscador.
        let area = if ui.global::<Tiler>().get_open() { screen::area(Screen::ActiveWindow, view().previous.get()) } else { area };
        place_on(ui, &area);
    };
    // Antes de mostrar, para que no se vea saltar de un monitor a otro.
    place(ui);
    if ui.show().is_err() {
        return;
    }
    // La ventana nativa puede no existir hasta la siguiente vuelta del bucle.
    let weak = ui.as_weak();
    slint::Timer::single_shot(Duration::from_millis(10), move || {
        let Some(ui) = weak.upgrade() else { return };
        if let Some(handle) = hwnd(&ui) {
            window::present(handle);
            // Otra vez: al cambiar de monitor, Windows puede haberla reajustado.
            place(&ui);
        }
        ui.invoke_reset();
        release_stale_modifiers(&ui);
        hide_on_focus_loss(&ui);
    });
}

/// Si se suelta el atajo antes de que la ventana reciba el teclado, la interfaz no se entera
/// y sigue creyendo que Ctrl o Alt están pulsadas: las letras no se escriben.
fn release_stale_modifiers(ui: &Ui) {
    use slint::platform::{Key, WindowEvent};
    let keys = [
        [Key::Control, Key::ControlR],
        [Key::Alt, Key::AltGr],
        [Key::Shift, Key::ShiftR],
        [Key::Meta, Key::MetaR],
    ];
    for (pair, up) in keys.into_iter().zip(keyboard::modifiers_up()) {
        if up {
            for key in pair {
                ui.window().dispatch_event(WindowEvent::KeyReleased { text: key.into() });
            }
        }
    }
}

fn hide_on_focus_loss(ui: &Ui) {
    let (weak, had) = (ui.as_weak(), Cell::new(false));
    view().focus_watch.start(slint::TimerMode::Repeated, Duration::from_millis(150), move || {
        if window::we_have_focus() {
            // Otra vez con el foco ya asentado, por si se soltaron justo al abrir.
            if !had.replace(true) {
                if let Some(ui) = weak.upgrade() {
                    release_stale_modifiers(&ui);
                }
            }
        } else if had.get() && !form::keep() {
            // La bienvenida no se esconde al hacer clic fuera.
            if let Some(ui) = weak.upgrade().filter(|ui| !ui.global::<SettingsState>().get_welcome()) {
                hide(&ui);
            }
        }
    });
}

pub fn run(updated: bool) -> Result<(), Box<dyn std::error::Error>> {
    let data = std::env::var("LOCALAPPDATA").unwrap_or_default();
    if !instance::only_one(&format!("zasbar {data}")) {
        return Ok(());
    }
    let ui = Ui::new()?;
    ui.set_version(format!("v{VERSION}").into());
    ui.set_can_install(update::can_install());
    let config = Arc::new(Settings::load());
    settings::apply_language(&config);
    settings::apply_theme(&ui, &config);
    let usage = Arc::new(Usage::load());
    let apps = Arc::new(Apps::new(usage.clone()));
    let history = Arc::new(Clipboard::load());
    let files = Arc::new(Files::new(usage.clone(), config.clone()));
    if config.get().files {
        files.refresh();
    }
    ui.set_loading(true);

    connect_window(&ui);

    let emojis = Arc::new(Emojis::new(usage.clone(), config.clone()));
    let todo = Arc::new(Todo::load());
    let favorites = Arc::new(Marks::load("favoritos.txt"));
    let hidden = Arc::new(Marks::load("ocultos.txt"));
    *view().layouts.borrow_mut() = Arc::new(Layouts::load());
    let extensions = Extensions::load();
    let watched = extensions.clone();
    let weak = ui.as_weak();
    extensions.on_change(Arc::new(move || {
        let _ = weak.upgrade_in_event_loop(|ui| {
            refresh(&ui);
            let services = view().settings.borrow().clone();
            if let Some(services) = services.filter(|_| ui.global::<SettingsState>().get_open()) {
                settings::update_programs(&ui, &services);
            }
            // La tienda acaba de instalar una: se pide permiso como desde Configuración.
            if let Some(id) = current().and_then(|f| f.approval()).filter(|_| ui.window().is_visible()) {
                ask_approval(&ui, &id);
            }
        });
    }));
    let shop = Arc::new(Shop::new(extensions.clone(), Arc::new(catalog::fetch)));
    let launcher: Arc<dyn Feature> = Arc::new(Launcher {
        extensions: extensions.clone(),
        shop: shop.clone(),
        usage: usage.clone(),
        favorites: favorites.clone(),
        hidden: hidden.clone(),
        layouts: view().layouts.borrow().clone(),
        todo: todo.clone(),
        emojis: emojis.clone(),
        apps: apps.clone(),
        files: files.clone(),
        clipboard: history.clone(),
        settings: config.clone(),
    });
    for old in OLD_NAMES {
        if autostart::is_enabled(old) {
            autostart::set_enabled(old, false);
            autostart::set_enabled(APP_NAME, true);
        }
    }
    let tray = tray_icon(&ui, launcher.clone())?;

    let (weak, feature) = (ui.as_weak(), shop.clone());
    ui.global::<SettingsState>().on_open_store(move |id| {
        let Some(ui) = weak.upgrade() else { return };
        ui.global::<SettingsState>().set_open(false);
        switch(&ui, feature.clone());
        if !id.is_empty() {
            let outcome = feature.run(&id);
            apply(&ui, outcome);
        }
    });
    let services = settings::Services {
        settings: config.clone(),
        clipboard: history.clone(),
        files,
        usage,
        todo: todo.clone(),
        hidden,
        favorites,
        extensions,
    };
    *view().settings.borrow_mut() = Some(services.clone());
    settings::connect(&ui, &tray.as_weak(), services.clone());
    let (weak, feature, s) = (ui.as_weak(), launcher.clone(), services.clone());
    tray.on_settings(move || {
        if let Some(ui) = weak.upgrade() {
            show(&ui, feature.clone());
            if !s.settings.pending() {
                settings::open(&ui, &s);
            }
        }
    });

    let warning = connect_shortcuts(&ui, &services, launcher.clone(), emojis)?;
    connect_requests(&ui, launcher.clone(), config.clone());
    let config_pending = config.pending();

    connect_dialogs(&ui);
    color::connect(&ui);

    watch_updates(ui.as_weak(), config.clone(), watched);

    start_background(&ui, config, history, apps);

    // La primera vez se pregunta el atajo; si no, y alguno no se pudo registrar, se enseña dónde
    // cambiarlo.
    if config_pending {
        show(&ui, launcher);
        ui.global::<SettingsState>().set_message(warning.unwrap_or_default().into());
    } else if let Some(warning) = warning {
        show(&ui, launcher);
        settings::open(&ui, &services);
        let state = ui.global::<SettingsState>();
        state.set_tab(1);
        state.set_message(warning.into());
    } else if updated {
        show(&ui, launcher);
    }
    if updated {
        let text = tr("Zasbar has been updated to version {}").replace("{}", VERSION);
        notify(&ui, Notice { glyph: '\u{E73E}', text: text.leak() });
    }

    slint::run_event_loop_until_quit()?;
    Ok(())
}

/// Lo que se hace con el teclado y el ratón en la ventana.
fn connect_window(ui: &Ui) {
    let weak = ui.as_weak();
    ui.on_edited(move || {
        if let Some(ui) = weak.upgrade() {
            refresh(&ui);
        }
    });

    let weak = ui.as_weak();
    ui.on_launch(move |n| {
        let (Some(ui), Some(feature)) = (weak.upgrade(), current()) else { return };
        // Si lo que hace Enter pide confirmación, se pregunta como desde el menú.
        if load_menu(&ui, n) && view().menu.borrow().1.first().is_some_and(|a| a.key == OPEN && a.confirm.is_some()) {
            choose(&ui, OPEN);
        } else if let Some(id) = selected_id(n) {
            apply(&ui, feature.run(&id));
        }
    });

    let weak = ui.as_weak();
    ui.on_open_menu(move |n| {
        let Some(ui) = weak.upgrade() else { return };
        if load_menu(&ui, n) {
            fill_menu(&ui, "");
            ui.global::<Actions>().set_open(true);
        }
    });

    let weak = ui.as_weak();
    ui.on_action_shortcut(move |key| {
        let Some(ui) = weak.upgrade() else { return };
        if load_menu(&ui, ui.get_selected()) {
            choose(&ui, &key);
        }
    });

    let weak = ui.as_weak();
    ui.global::<Page>().on_back(move || {
        let Some(ui) = weak.upgrade() else { return };
        if form::dirty() {
            let dialog = ui.global::<Dialog>();
            dialog.invoke_ask(tr("Discard what you wrote?").into(), SharedString::default(), tr("Discard").into(), true, "discard".into());
            ui.invoke_focus_keys();
        } else {
            go_back(&ui);
        }
    });

    let page = ui.global::<Page>();
    page.on_typed(|n, text| form::edit(n, form::Edit::Text(text.into())));
    page.on_switched(|n| form::edit(n, form::Edit::Switch));
    page.on_chosen(|n, i| form::edit(n, form::Edit::Choose(i as usize)));
    page.on_checked(|n, i| form::edit(n, form::Edit::Check(i as usize)));
    page.on_calendar(|n, days, months| form::edit(n, form::Edit::Move(days, months)));
    page.on_day_picked(|n, day| form::edit(n, form::Edit::Day(day as u32)));
    page.on_cleared(|n| form::edit(n, form::Edit::Clear));

    let weak = ui.as_weak();
    let turning = ui.as_weak();
    ui.global::<Page>().on_turn(move |by| {
        let Some(ui) = turning.upgrade() else { return };
        let (key, _, files) = view().shots.borrow().clone();
        show_shot(&ui, key, files, by as isize);
    });
    ui.global::<Page>().on_submit(move || {
        let (Some(ui), Some(feature)) = (weak.upgrade(), current()) else { return };
        match form::values() {
            Some(values) => {
                apply(&ui, feature.submit(values));
                refresh(&ui);
            }
            None => {
                let page = ui.global::<Page>();
                page.set_status(tr("Fill in the required fields").into());
                page.set_failed(true);
            }
        }
    });

    let weak = ui.as_weak();
    ui.global::<Page>().on_link(move |url| {
        let (Some(ui), Some(feature)) = (weak.upgrade(), current()) else { return };
        match feature.link(&url) {
            Link::Ignore => {}
            Link::Open => open_link(&ui, &url),
            Link::Ask(question) => {
                *view().link.borrow_mut() = url.into();
                let dialog = ui.global::<Dialog>();
                dialog.invoke_ask(question.into(), SharedString::default(), tr("Open in browser").into(), false, "link".into());
                ui.invoke_focus_keys();
            }
        }
    });

    let weak = ui.as_weak();
    ui.global::<Actions>().on_search(move |query| {
        if let Some(ui) = weak.upgrade() {
            fill_menu(&ui, &query);
        }
    });

    let weak = ui.as_weak();
    ui.global::<Actions>().on_run(move |row| {
        let Some(ui) = weak.upgrade() else { return };
        let n = view().menu_shown.borrow().get(row as usize).copied();
        let key = n.and_then(|n| view().menu.borrow().1.get(n).map(|a| a.key));
        if let Some(key) = key {
            choose(&ui, key);
        }
    });

    let weak = ui.as_weak();
    ui.on_move_in_grid(move |direction| {
        let Some(ui) = weak.upgrade() else { return };
        let step = match direction {
            0 => grid::Step::Left,
            1 => grid::Step::Right,
            2 => grid::Step::Up,
            _ => grid::Step::Down,
        };
        let next = grid::step(&view().lines.borrow(), ui.get_selected() as usize, step);
        ui.set_selected(next as i32);
        ui.invoke_reveal();
    });

    let weak = ui.as_weak();
    ui.on_choose_filter(move |n| {
        let (Some(ui), Some(feature)) = (weak.upgrade(), current()) else { return };
        feature.set_filter(n as usize);
        ui.set_filter(n);
        ui.set_selected(0);
        refresh(&ui);
        ui.invoke_reveal();
    });

    let weak = ui.as_weak();
    ui.on_dismiss(move || {
        if let Some(ui) = weak.upgrade() {
            dismiss(&ui);
        }
    });
    // Alt+F4 solo oculta; se sale desde la bandeja.
    ui.window().on_close_requested(|| {
        view().focus_watch.stop();
        slint::CloseRequestResponse::HideWindow
    });
}

/// El icono de la bandeja y su menú, salvo Configuración.
fn tray_icon(ui: &Ui, launcher: Arc<dyn Feature>) -> Result<Tray, slint::PlatformError> {
    let tray = Tray::new()?;
    tray.set_autostart(autostart::is_enabled(APP_NAME));
    let (weak, feature) = (ui.as_weak(), launcher);
    tray.on_open(move || {
        if let Some(ui) = weak.upgrade() {
            show(&ui, feature.clone());
        }
    });
    let weak = tray.as_weak();
    tray.on_toggle_autostart(move || {
        if let Some(tray) = weak.upgrade() {
            autostart::set_enabled(APP_NAME, !tray.get_autostart());
            tray.set_autostart(autostart::is_enabled(APP_NAME));
        }
    });
    tray.on_quit(|| {
        let _ = slint::quit_event_loop();
    });
    tray.show()?;
    Ok(tray)
}

/// La lupa para elegir un color; al hacer clic se copia y se avisa.
fn pick_color(ui: &Ui) {
    let weak = ui.as_weak();
    picker::start(move |color| {
        let _ = weak.upgrade_in_event_loop(move |ui| notify(&ui, picker::copy(&color)));
    });
}

/// Lo que pide el conector de Claude Code, que es otro proceso.
fn connect_requests(ui: &Ui, launcher: Arc<dyn Feature>, config: Arc<Settings>) {
    let weak = ui.as_weak();
    instance::listen(&instance::event(instance::OPEN), move || {
        let launcher = launcher.clone();
        let _ = weak.upgrade_in_event_loop(move |ui| show(&ui, launcher));
    });
    let weak = ui.as_weak();
    instance::listen(&instance::event(instance::MAGNIFIER), move || {
        let config = config.clone();
        let _ = weak.upgrade_in_event_loop(move |_| magnifier::toggle(config.get().magnifier_zoom));
    });
}

/// Los atajos globales y los de la tecla Windows. Devuelve el aviso de los que no se pudieron
/// registrar.
fn connect_shortcuts(ui: &Ui, services: &settings::Services, launcher: Arc<dyn Feature>, emojis: Arc<Emojis>) -> Result<Option<String>, Box<dyn std::error::Error>> {
    let config = &services.settings;
    let hotkeys = Hotkeys::new()?;
    let ids = hotkeys.ids();
    *view().hotkeys.borrow_mut() = Some(hotkeys);
    let warning = settings::apply_hotkeys(config);
    let (main, clipboard, todo) = (launcher, services.clipboard.clone(), services.todo.clone());
    let lens_settings = config.clone();
    let act = move |ui: &Ui, target| match target {
        Target::Open => show(ui, main.clone()),
        Target::Clipboard => show(ui, clipboard.clone()),
        Target::Emoji => show(ui, emojis.clone()),
        Target::Todo => show(ui, todo.clone()),
        Target::Magnifier => magnifier::toggle(lens_settings.get().magnifier_zoom),
        Target::Picker => pick_color(ui),
        Target::Colors => {
            show(ui, main.clone());
            color::open(ui);
        }
        Target::Window(command) => {
            // Con el lanzador delante, la ventana es la que había antes de abrirlo.
            let window = if window::we_have_focus() { view().previous.get() } else { window::foreground() };
            tiler::run(ui, command, window);
        }
        Target::Saved(n) => {
            let saved = view().layouts.borrow().all().into_iter().nth(n);
            if let Some(saved) = saved {
                let window = if window::we_have_focus() { view().previous.get() } else { window::foreground() };
                tiler::run(ui, &format!("@{}", saved.name), window);
            }
        }
        Target::Tiler => {
            show(ui, main.clone());
            tiler::open(ui);
        }
        Target::System(action) if action.question().is_some() => {
            show(ui, main.clone());
            ask(ui, action, true);
        }
        Target::System(action) => {
            if let Some(notice) = action.perform() {
                notify(ui, notice);
            }
        }
    };

    // Combinaciones con la tecla Windows.
    let (weak, s, on_key) = (ui.as_weak(), services.clone(), act.clone());
    hook::install(move |chord| {
        let Some(ui) = weak.upgrade() else { return false };
        // Fuera del gancho, que debe volver enseguida.
        if ui.global::<SettingsState>().get_recording() != 0 {
            let s = s.clone();
            let _ = weak.upgrade_in_event_loop(move |ui| settings::record(&ui, &s, chord));
            return true;
        }
        let target = view().hotkeys.borrow().as_ref().and_then(|h| h.hooked(&chord.text()));
        let Some(target) = target else { return false };
        let act = on_key.clone();
        let _ = weak.upgrade_in_event_loop(move |ui| act(&ui, target));
        true
    });

    let weak = ui.as_weak();
    GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
        if e.state != HotKeyState::Pressed {
            return;
        }
        let target = ids.lock().unwrap().iter().find(|(id, _)| *id == e.id).map(|(_, t)| *t);
        let Some(target) = target else { return };
        let act = act.clone();
        let _ = weak.upgrade_in_event_loop(move |ui| act(&ui, target));
    }));
    Ok(warning)
}

/// Los botones del diálogo de confirmación y los del panel de ventanas.
fn connect_dialogs(ui: &Ui) {
    let weak = ui.as_weak();
    ui.on_run_action(move |name| {
        let Some(ui) = weak.upgrade() else { return };
        if name == "menu" {
            let pending = view().pending.borrow_mut().take();
            if let Some((id, key)) = pending {
                perform(&ui, &id, key);
            }
            return;
        }
        if name == "discard" {
            return go_back(&ui);
        }
        if name == "link" {
            let url = view().link.take();
            open_link(&ui, &url);
            return;
        }
        if name == "extension" {
            let services = view().settings.borrow().clone();
            if let Some(services) = services {
                settings::approve_extension(&ui, &services);
                refresh(&ui);
            }
            return;
        }
        if name == "uninstall-extension" {
            let services = view().settings.borrow().clone();
            if let Some(services) = services {
                settings::uninstall_extension(&ui, &services);
            }
            return;
        }
        if name == "update-page" {
            shell::open_uri(&update::page());
            return hide(&ui);
        }
        if name == "update" {
            ui.set_updating(true);
            let (weak, version) = (ui.as_weak(), ui.get_update().to_string());
            std::thread::spawn(move || {
                if !update::install(&version) {
                    let _ = weak.upgrade_in_event_loop(|ui| {
                        ui.set_updating(false);
                        notify(&ui, Notice { glyph: '\u{E783}', text: tr("Could not download the update") });
                    });
                }
            });
            return;
        }
        if name == "overwrite" {
            tiler::replace(&ui);
            return;
        }
        let Some(action) = Action::ALL.into_iter().find(|a| a.name() == name.as_str()) else { return };
        hide(&ui);
        if let Some(notice) = action.perform() {
            notify(&ui, notice);
        }
    });

    let weak = ui.as_weak();
    ui.global::<Tiler>().on_press(move |key| {
        if let Some(ui) = weak.upgrade() {
            tiler::press(&ui, &key);
        }
    });
    let weak = ui.as_weak();
    ui.global::<Tiler>().on_choose_window(move |n| {
        if let Some(ui) = weak.upgrade() {
            tiler::choose_window(&ui, n);
        }
    });
    let weak = ui.as_weak();
    ui.global::<Tiler>().on_menu(move || {
        if let Some(ui) = weak.upgrade() {
            tiler::menu(&ui);
        }
    });
    let weak = ui.as_weak();
    ui.global::<Tiler>().on_choose_grid(move |n| {
        if let Some(ui) = weak.upgrade() {
            tiler::choose_grid(&ui, n);
        }
    });
    let weak = ui.as_weak();
    ui.global::<Tiler>().on_save(move |name| {
        if let Some(ui) = weak.upgrade() {
            tiler::save(&ui, &name);
        }
    });
    let weak = ui.as_weak();
    ui.global::<Tiler>().on_draw(move |c0, r0, c1, r1| {
        if let Some(ui) = weak.upgrade() {
            tiler::draw(&ui, (c0, r0), (c1, r1));
        }
    });
}

/// El portapapeles y la lista de apps, fuera del hilo de la interfaz.
fn start_background(ui: &Ui, config: Arc<Settings>, history: Arc<Clipboard>, apps: Arc<Apps>) {
    let weak = ui.as_weak();
    std::thread::spawn(move || loop {
        // Esta vuelta sirve también para avisar de lo que no se haya podido guardar.
        if let Some(notice) = features::save_failure() {
            let _ = weak.upgrade_in_event_loop(move |ui| notify(&ui, notice));
        }
        if config.get().record_clipboard {
            history.poll();
        } else {
            history.skip();
        }
        std::thread::sleep(Duration::from_millis(400));
    });

    let weak = ui.as_weak();
    std::thread::spawn(move || {
        apps.load();
        let _ = weak.upgrade_in_event_loop(|ui| {
            ui.set_loading(false);
            refresh(&ui);
        });
    });
}
