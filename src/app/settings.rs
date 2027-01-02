//! Une la pantalla de configuración con los ajustes.

use super::{
    hide_on_focus_loss, hwnd,
    hotkeys::Target,
    form, picture, view, Dialog, ExtensionEntry, ExtensionPreference, ExtensionProgram, ExtensionAccount, SettingsState, Shortcut, Theme, Tray, Ui, SavedEntry, WindowCommand, APP_NAME,
};
use crate::{
    features::{
        clipboard::Clipboard, extensions::{self, fields::Kind, manifest::{Invalid, Manifest}, approval, Extensions, oauth::App, ProgramState, SignState}, files::Files, i18n::{self, tr}, launcher::saved_id, layouts, settings::{pixels, Settings, Values, GRIDS}, tiler::{COMMANDS, GAPS}, system::Action, todo::Todo, usage::Usage, marks::Marks,
    },
    platform::{appearance, autostart, dialog, keyboard::{self, Chord}, locale, shell},
};
use crate::features::extensions::fields::Field;
use slint::{Model, ComponentHandle, ModelRc, SharedString, VecModel};
use std::{path::PathBuf, sync::Arc};

/// Lo que la configuración puede cambiar.
#[derive(Clone)]
pub struct Services {
    pub settings: Arc<Settings>,
    pub clipboard: Arc<Clipboard>,
    pub files: Arc<Files>,
    pub usage: Arc<Usage>,
    pub todo: Arc<Todo>,
    pub hidden: Arc<Marks>,
    pub favorites: Arc<Marks>,
    pub extensions: Arc<Extensions>,
}

/// Lo guardado con ese nombre ya no existe: fuera su atajo, su favorito y su oculto.
fn forget_saved(services: &Services, name: &str) {
    services.settings.update(|v| {
        v.window_shortcuts.remove(&format!("@{name}"));
    });
    services.favorites.remove(&saved_id(name));
    services.hidden.remove(&saved_id(name));
}

fn show_folders(ui: &Ui, folders: &[PathBuf]) {
    let names: Vec<SharedString> = folders.iter().map(|f| f.display().to_string().into()).collect();
    ui.global::<SettingsState>().set_folders(ModelRc::new(VecModel::from(names)));
}

fn show_ignored(ui: &Ui, patterns: &[String]) {
    let names: Vec<SharedString> = patterns.iter().map(|p| p.as_str().into()).collect();
    ui.global::<SettingsState>().set_ignored(ModelRc::new(VecModel::from(names)));
}

/// Super+Period se lee mejor como Win + ..
fn readable(shortcut: &str) -> Shortcut {
    let parts: Vec<SharedString> = shortcut
        .split('+')
        .filter(|p| !p.is_empty())
        .map(|p| match p {
            "Super" => "Win",
            "Period" => ".",
            "Comma" => ",",
            "Minus" => "-",
            "Equal" => "=",
            other => other,
        })
        .map(SharedString::from)
        .collect();
    let text = parts.iter().map(SharedString::as_str).collect::<Vec<_>>().join(" + ");
    Shortcut { text: text.into(), keys: ModelRc::new(VecModel::from(parts)) }
}

/// Aplica el idioma elegido a las utilidades y a la interfaz. Con la interfaz ya creada.
pub fn apply_language(settings: &Settings) {
    let chosen = settings.get().language;
    i18n::set(if chosen == "auto" { locale::ui_language() } else { &chosen });
    // En inglés, el original, no hay nada empaquetado que elegir.
    let _ = slint::select_bundled_translation(i18n::code());
}

/// Pone el tema elegido; en automático, el de Windows en este momento.
pub fn apply_theme(ui: &Ui, settings: &Settings) {
    let light = match settings.get().theme.as_str() {
        "light" => true,
        "dark" => false,
        _ => appearance::system_is_light(),
    };
    ui.global::<Theme>().set_light(light);
}

const FIRST_COMMAND: i32 = 100;
const FIRST_SAVED: i32 = 200;

/// La clave del atajo de la posición guardada con ese número.
fn saved_key(n: usize) -> Option<String> {
    view().layouts.borrow().all().get(n).map(|s| format!("@{}", s.name))
}

const SCREENS: [&str; 3] = ["primary", "mouse", "window"];

/// En el mismo orden que el desplegable.
const THEMES: [&str; 3] = ["auto", "dark", "light"];

/// Las opciones del desplegable: el de Windows y cada idioma disponible.
fn language_options() -> Vec<(&'static str, &'static str)> {
    [("auto", tr("Automatic"))].into_iter().chain(i18n::languages()).collect()
}

/// Copia a la pantalla los valores actuales.
fn load(ui: &Ui, services: &Services) {
    let values = services.settings.get();
    let state = ui.global::<SettingsState>();
    state.set_autostart(autostart::is_enabled(APP_NAME));
    state.set_check_updates(values.check_updates);
    let options = language_options();
    let chosen = options.iter().position(|(code, _)| *code == values.language).unwrap_or(0);
    let names: Vec<SharedString> = options.iter().map(|&(_, name)| name.into()).collect();
    state.set_languages(ModelRc::new(VecModel::from(names)));
    state.set_language(chosen as i32);
    let themes: Vec<SharedString> = [tr("Automatic"), tr("Dark"), tr("Light")].into_iter().map(Into::into).collect();
    state.set_themes(ModelRc::new(VecModel::from(themes)));
    state.set_theme(THEMES.iter().position(|&t| t == values.theme).unwrap_or(0) as i32);
    let screens: Vec<SharedString> =
        [tr("Primary screen"), tr("Screen with the mouse"), tr("Screen with the active window")].into_iter().map(Into::into).collect();
    state.set_screens(ModelRc::new(VecModel::from(screens)));
    state.set_screen(SCREENS.iter().position(|&s| s == values.screen).unwrap_or(0) as i32);
    let hidden: Vec<SharedString> = services.hidden.all().into_iter().map(|(_, title)| title.into()).collect();
    state.set_hidden(ModelRc::new(VecModel::from(hidden)));
    let modes: Vec<SharedString> = [tr("Expanded"), tr("Compact")].into_iter().map(Into::into).collect();
    state.set_window_modes(ModelRc::new(VecModel::from(modes)));
    state.set_window_mode(i32::from(values.compact));
    state.set_calculator(values.calculator);
    state.set_rem_px(values.rem_px.to_string().into());
    state.set_files(values.files);
    state.set_windows_pages(values.windows_pages);
    state.set_record_clipboard(values.record_clipboard);
    state.set_include_hidden(values.include_hidden);
    state.set_index_status(services.files.status().into());
    show_ignored(ui, &services.files.ignored());
    state.set_open_shortcut(readable(&values.open_shortcut));
    state.set_clipboard_shortcut(readable(&values.clipboard_shortcut));
    state.set_emoji_shortcut(readable(&values.emoji_shortcut));
    state.set_microphone_shortcut(readable(&values.microphone_shortcut));
    state.set_speakers_shortcut(readable(&values.speakers_shortcut));
    state.set_todo_shortcut(readable(&values.todo_shortcut));
    let grids: Vec<SharedString> = GRIDS.iter().map(|(columns, rows)| format!("{}  ({columns} × {rows})", columns * rows).into()).collect();
    state.set_grids(ModelRc::new(VecModel::from(grids)));
    state.set_grid(GRIDS.iter().position(|&g| g == values.tiler_grid).unwrap_or(0) as i32);
    state.set_tiler_minimized(values.tiler_minimized);
    let gap_names: Vec<SharedString> = GAPS.iter().map(|&n| if n == 0 { tr("None").into() } else { format!("{n} px").into() }).collect();
    state.set_gaps(ModelRc::new(VecModel::from(gap_names)));
    let gap = |value: u8| GAPS.iter().position(|&g| g == value).unwrap_or(0) as i32;
    state.set_screen_gap(gap(values.screen_gap));
    state.set_window_gap(gap(values.window_gap));
    let commands: Vec<WindowCommand> = COMMANDS
        .iter()
        .map(|c| WindowCommand { name: tr(c.name).into(), shortcut: readable(values.window_shortcuts.get(c.id).map_or("", String::as_str)) })
        .collect();
    state.set_window_commands(ModelRc::new(VecModel::from(commands)));
    let saved: Vec<SavedEntry> = view()
        .layouts
        .borrow()
        .all()
        .into_iter()
        .map(|s| {
            let apps: Vec<SharedString> = s.spots.iter().filter(|_| s.is_layout()).map(|w| w.label.as_str().into()).collect();
            let shortcut = readable(values.window_shortcuts.get(&format!("@{}", s.name)).map_or("", String::as_str));
            SavedEntry { name: s.name.into(), shortcut, apps: ModelRc::new(VecModel::from(apps)) }
        })
        .collect();
    state.set_saved(ModelRc::new(VecModel::from(saved)));
    state.set_tiler_shortcut(readable(&values.tiler_shortcut));
    state.set_shutdown_shortcut(readable(&values.shutdown_shortcut));
    state.set_restart_shortcut(readable(&values.restart_shortcut));
    state.set_hibernate_shortcut(readable(&values.hibernate_shortcut));
    state.set_lock_shortcut(readable(&values.lock_shortcut));
    state.set_sleep_shortcut(readable(&values.sleep_shortcut));
    state.set_bin_shortcut(readable(&values.bin_shortcut));
    state.set_picker_shortcut(readable(&values.picker_shortcut));
    state.set_colors_shortcut(readable(&values.colors_shortcut));
    let actions: Vec<WindowCommand> = Action::EXTRA
        .iter()
        .map(|a| WindowCommand { name: tr(a.name()).into(), shortcut: readable(values.system_shortcuts.get(a.name()).map_or("", String::as_str)) })
        .collect();
    state.set_system_commands(ModelRc::new(VecModel::from(actions)));
    state.set_emoji_columns(values.emoji_columns.into());
    state.set_emoji_tone(values.emoji_tone.into());
    state.set_magnifier_shortcut(readable(&values.magnifier_shortcut));
    state.set_magnifier_zoom(values.magnifier_zoom.into());
    show_folders(ui, &services.files.folders());
    show_extensions(ui, services);
}

fn preference(state: &form::State, field: &Field, saved: bool) -> ExtensionPreference {
    let mut row = state.row(false);
    let kind = &field.kind;
    row.placeholder = match kind {
        Kind::Password if saved => tr("Saved").into(),
        Kind::Text | Kind::Password => tr("Type it and press Enter").into(),
        _ => SharedString::default(),
    };
    // En los ajustes no se marca lo obligatorio con asterisco: se guarda según se cambia.
    row.required = field.required && *kind == Kind::Date;
    ExtensionPreference { name: field.name.as_str().into(), saved, field: row }
}

/// Aplica un cambio a un ajuste, lo guarda y repinta su fila.
fn edit_preference(ui: &Ui, services: &Services, manifest: &Manifest, name: &str, op: i32, (a, b): (i32, i32), text: String) {
    let Some(field) = manifest.preferences.iter().find(|p| p.name == name) else { return };
    let secret = field.kind == Kind::Password;
    // Un Enter sin nada en una contraseña no borra la guardada: para eso está el botón.
    if secret && op == 0 && text.is_empty() {
        return;
    }
    let view = view();
    let mut preferences = view.preferences.borrow_mut();
    let Some(state) = preferences.get_mut(&(manifest.id.clone(), name.to_string())) else { return };
    state.edit(match op {
        0 => form::Edit::Text(text),
        1 => form::Edit::Switch,
        2 => form::Edit::Choose(a as usize),
        3 => form::Edit::Check(a as usize),
        4 => form::Edit::Move(a, b),
        5 => form::Edit::Day(a as u32),
        // 6 quita la fecha y 7, un texto.
        _ => form::Edit::Clear,
    });
    let store = services.extensions.store();
    if op != 4 {
        store.set_preference(manifest, name, state.value().clone());
    }
    let saved = store.preferences(manifest).contains_key(name);
    if secret {
        state.edit(form::Edit::Clear);
    }
    let row = preference(state, field, saved);
    drop(preferences);
    let entries = ui.global::<SettingsState>().get_extensions();
    let Some(entry) = entries.iter().find(|e| e.id == manifest.id.as_str()) else { return };
    if let Some(n) = entry.preferences.iter().position(|p| p.name == name) {
        entry.preferences.set_row_data(n, row);
    }
}

fn show_extensions(ui: &Ui, services: &Services) {
    services.extensions.rescan();
    let store = services.extensions.store();
    view().preferences.borrow_mut().clear();
    let entries: Vec<ExtensionEntry> = services
        .extensions
        .all()
        .into_iter()
        .map(|found| match found.translated().ok_or(&found.manifest) {
            Ok(m) => {
                let saved = store.preferences(&m);
                let preferences: Vec<ExtensionPreference> = m
                    .preferences
                    .iter()
                    .map(|p| {
                        let secret = p.kind == Kind::Password;
                        let value = saved.get(&p.name).filter(|_| !secret).cloned().unwrap_or_default();
                        let state = form::State::new(p.clone(), value);
                        let row = preference(&state, p, saved.contains_key(&p.name));
                        view().preferences.borrow_mut().insert((m.id.clone(), p.name.clone()), state);
                        row
                    })
                    .collect();
                let removed = services.extensions.removed(&m.id);
                ExtensionEntry {
                    removed,
                    programs: program_rows(services, &m),
                    account: account(services, &m),
                    update: services.extensions.update_for(&m.id).is_some(),
                    icon: m.icon.as_ref().map(|i| picture(ui, &extensions::picture(&found.dir, i))).unwrap_or_default(),
                    enabled: store.enabled(&m),
                    domains: approval::domains(&m).into(),
                    problem: if removed { tr("Removed from the store").into() } else { SharedString::default() },
                    preferences: ModelRc::new(VecModel::from(preferences)),
                    id: found.id.into(),
                    title: m.title.into(),
                    description: m.description.into(),
                }
            }
            Err(why) => ExtensionEntry {
                title: found.id.as_str().into(),
                id: found.id.into(),
                problem: match why {
                    Err(Invalid::Api) => tr("Made for another version of Zasbar").into(),
                    _ => tr("The manifest is not valid").into(),
                },
                ..Default::default()
            },
        })
        .collect();
    ui.global::<SettingsState>().set_extensions(ModelRc::new(VecModel::from(entries)));
}

fn account(services: &Services, m: &Manifest) -> ExtensionAccount {
    let Some(provider) = &m.oauth else { return ExtensionAccount::default() };
    let (status, action) = match services.extensions.sign_state(&m.id) {
        SignState::Ready => (tr("Signed in").into(), tr("Sign out")),
        SignState::NeedsApp => (tr("Set your own app first").into(), ""),
        SignState::SignedOut => (tr("Not signed in").into(), tr("Sign in")),
        SignState::SigningIn(Some((code, _))) => (tr("Enter the code {code} on the page that opened").replace("{code}", &code), tr("Cancel")),
        SignState::SigningIn(None) => (tr("Waiting for the browser…").into(), tr("Cancel")),
        SignState::Failed(_) => (tr("The sign-in failed").into(), tr("Sign in")),
    };
    // Sin activar no hay sesión que iniciar.
    let action = if services.extensions.store().enabled(m) { action } else { "" };
    let own = services.extensions.store().own_app(m);
    ExtensionAccount {
        name: provider.name.as_str().into(),
        status: status.into(),
        action: action.into(),
        has_secret: own.as_ref().is_some_and(|a| a.secret.is_some()),
        custom: own.is_some(),
        client_id: own.map(|a| a.id.into()).unwrap_or_default(),
    }
}

fn program_rows(services: &Services, m: &Manifest) -> ModelRc<ExtensionProgram> {
    let extensions = &services.extensions;
    let rows: Vec<ExtensionProgram> = m
        .programs
        .iter()
        .map(|p| {
            let custom = extensions.store().program_path(&m.id, &p.name);
            let status = match extensions.program_state(&m.id, p) {
                ProgramState::Ready(_) if custom.is_some() => custom.as_ref().map(|c| c.display().to_string()).unwrap_or_default(),
                ProgramState::Ready(_) => tr("Downloaded and checked").into(),
                ProgramState::Downloading => tr("Downloading…").into(),
                ProgramState::Failed => tr("The download failed").into(),
                ProgramState::Missing => tr("Not downloaded").into(),
            };
            ExtensionProgram { name: p.name.as_str().into(), status: status.into(), custom: custom.is_some() }
        })
        .collect();
    ModelRc::new(VecModel::from(rows))
}

/// El estado de las descargas, sin rehacer la página: no se pierde lo que se esté escribiendo.
pub fn update_programs(ui: &Ui, services: &Services) {
    let entries = ui.global::<SettingsState>().get_extensions();
    for n in 0..entries.row_count() {
        let Some(mut entry) = entries.row_data(n) else { continue };
        let found = manifest_of(services, &entry.id).filter(|m| !m.programs.is_empty() || m.oauth.is_some());
        if let Some(manifest) = found {
            entry.programs = program_rows(services, &manifest);
            entry.account = account(services, &manifest);
            entries.set_row_data(n, entry);
        }
    }
}

/// El manifiesto de la extensión con ese id, si se puede usar.
fn manifest_of(services: &Services, id: &str) -> Option<Manifest> {
    services.extensions.all().into_iter().find(|f| f.id == id)?.translated()
}

/// Lo que va a poder hacer, antes de activarla.
pub fn ask_approval(ui: &Ui, services: &Services, id: &str) {
    let Some(manifest) = manifest_of(services, id) else { return };
    let dialog = ui.global::<Dialog>();
    dialog.set_title(tr("Turn on {}?").replace("{}", &manifest.title).into());
    let forgets = services.extensions.store().would_forget(&manifest);
    dialog.set_message(approval::message(&manifest, forgets).into());
    dialog.set_action(tr("Turn on").into());
    dialog.set_danger(forgets || !manifest.programs.is_empty());
    dialog.set_key("extension".into());
    dialog.set_close_window(false);
    dialog.set_choice(0);
    dialog.set_open(true);
    *view().approving.borrow_mut() = Some(manifest);
}

pub fn uninstall_extension(ui: &Ui, services: &Services) {
    let shown = view().approving.borrow_mut().take();
    if let Some(manifest) = shown {
        services.extensions.uninstall(&manifest.id);
    }
    load(ui, services);
}

/// Se ha confirmado el diálogo: se aprueba lo que se enseñó, no lo que haya ahora en la carpeta.
pub fn approve_extension(ui: &Ui, services: &Services) {
    let shown = view().approving.borrow_mut().take();
    if let Some(manifest) = shown {
        services.extensions.store().enable(&manifest);
        services.extensions.prepare(&manifest.id);
    }
    load(ui, services);
}

/// Los atajos fijos, en el orden de los números con que se graban (desde 1).
const FIXED: [Target; 16] = [
    Target::Open,
    Target::Clipboard,
    Target::Emoji,
    Target::System(Action::Microphone),
    Target::System(Action::Speakers),
    Target::Todo,
    Target::System(Action::Shutdown),
    Target::System(Action::Restart),
    Target::System(Action::Hibernate),
    Target::Tiler,
    Target::Magnifier,
    Target::System(Action::Lock),
    Target::System(Action::Sleep),
    Target::System(Action::EmptyBin),
    Target::Picker,
    Target::Colors,
];

/// Desde este número, cada acción de `Action::EXTRA`.
const FIRST_EXTRA: i32 = 50;

/// El atajo que se graba con ese número: los fijos; las acciones; desde FIRST_COMMAND, cada comando de
/// ventanas; desde FIRST_SAVED, cada posición guardada.
fn target_of(n: i32) -> Option<Target> {
    let index = |first: i32| usize::try_from(n - first).ok();
    if n >= FIRST_SAVED {
        index(FIRST_SAVED).map(Target::Saved)
    } else if n >= FIRST_COMMAND {
        COMMANDS.get(index(FIRST_COMMAND)?).map(|c| Target::Window(c.id))
    } else if n >= FIRST_EXTRA {
        Action::EXTRA.get(index(FIRST_EXTRA)?).map(|a| Target::System(*a))
    } else {
        FIXED.get(index(1)?).copied()
    }
}

fn all_targets() -> impl Iterator<Item = Target> {
    let saved = view().layouts.borrow().all().len();
    FIXED.into_iter().chain(Action::EXTRA.iter().map(|a| Target::System(*a))).chain(COMMANDS.iter().map(|c| Target::Window(c.id))).chain((0..saved).map(Target::Saved))
}

/// Dónde se guarda el atajo de cada cosa.
fn slot(values: &mut Values, target: Target) -> &mut String {
    match target {
        Target::Open => &mut values.open_shortcut,
        Target::Clipboard => &mut values.clipboard_shortcut,
        Target::Emoji => &mut values.emoji_shortcut,
        Target::Todo => &mut values.todo_shortcut,
        Target::Magnifier => &mut values.magnifier_shortcut,
        Target::Picker => &mut values.picker_shortcut,
        Target::Colors => &mut values.colors_shortcut,
        Target::Tiler => &mut values.tiler_shortcut,
        Target::System(Action::Microphone) => &mut values.microphone_shortcut,
        Target::System(Action::Speakers) => &mut values.speakers_shortcut,
        Target::System(Action::Shutdown) => &mut values.shutdown_shortcut,
        Target::System(Action::Restart) => &mut values.restart_shortcut,
        Target::System(Action::Hibernate) => &mut values.hibernate_shortcut,
        Target::System(Action::Lock) => &mut values.lock_shortcut,
        Target::System(Action::Sleep) => &mut values.sleep_shortcut,
        Target::System(Action::EmptyBin) => &mut values.bin_shortcut,
        Target::System(action) => values.system_shortcuts.entry(action.name().into()).or_default(),
        Target::Window(id) => values.window_shortcuts.entry(id.into()).or_default(),
        Target::Saved(n) => values.window_shortcuts.entry(saved_key(n).unwrap_or_default()).or_default(),
    }
}

/// Registra los atajos guardados. Devuelve los que no se pudieron, con su combinación.
fn register(settings: &Settings) -> Vec<(Target, String)> {
    let mut values = settings.get();
    let wanted: Vec<(Target, String)> = all_targets().map(|t| (t, slot(&mut values, t).clone())).collect();
    let borrowed: Vec<(Target, &str)> = wanted.iter().map(|(t, keys)| (*t, keys.as_str())).collect();
    let view = view();
    let failed = view.hotkeys.borrow_mut().as_mut().map(|h| h.apply(&borrowed)).unwrap_or_default();
    wanted.into_iter().filter(|(t, _)| failed.contains(t)).collect()
}

fn warning(failed: &[(Target, String)]) -> Option<String> {
    let (_, keys) = failed.first()?;
    Some(tr("Can't use {}: another application has it (is it already open?)").replace("{}", keys))
}

/// Registra los atajos guardados. Devuelve un aviso si alguno no se pudo.
pub fn apply_hotkeys(settings: &Settings) -> Option<String> {
    warning(&register(settings))
}
/// Deja de grabar y recupera los atajos.
pub fn stop_recording(ui: &Ui, settings: &Settings) {
    let state = ui.global::<SettingsState>();
    if state.get_recording() == 0 {
        return;
    }
    state.set_recording(0);
    state.set_message(apply_hotkeys(settings).unwrap_or_default().into());
}

/// Pone o quita la bienvenida según quede algo por confirmar.
pub fn welcome(ui: &Ui, services: &Services) {
    let pending = services.settings.pending();
    if pending {
        load(ui, services);
    }
    ui.global::<SettingsState>().set_welcome(pending);
    if pending {
        ui.invoke_focus_keys();
    }
}

/// Confirma el primer arranque, si el atajo para abrir se puede usar.
fn start(ui: &Ui, services: &Services) {
    let failed = register(&services.settings);
    if failed.iter().any(|(t, _)| *t == Target::Open) {
        ui.global::<SettingsState>().set_message(warning(&failed).unwrap_or_default().into());
        return;
    }
    services.settings.confirm();
    welcome(ui, services);
    super::center(ui);
}

pub fn open(ui: &Ui, services: &Services) {
    let state = ui.global::<SettingsState>();
    state.set_message(SharedString::default());
    load(ui, services);
    state.set_tab(0);
    state.set_renaming(-1);
    state.set_extension(SharedString::default());
    state.set_open(true);
    super::center(ui);
}

/// Intenta guardar la combinación pulsada como atajo.
pub fn record(ui: &Ui, services: &Services, chord: Chord) {
    let state = ui.global::<SettingsState>();
    let number = state.get_recording();
    let (Some(key), Some(target)) = (&chord.key, target_of(number)) else { return };

    if key == "Backspace" && !(chord.ctrl || chord.alt || chord.win) {
        if target != Target::Open {
            services.settings.update(|v| slot(v, target).clear());
            stop_recording(ui, &services.settings);
            load(ui, services);
        }
        return;
    }
    if !(chord.ctrl || chord.alt || chord.win) {
        state.set_message(tr("The shortcut needs Ctrl, Alt or Win").into());
        return;
    }
    let shortcut = chord.text();

    let before = services.settings.get();
    let mut others = before.clone();
    if all_targets().any(|other| other != target && *slot(&mut others, other) == shortcut) {
        state.set_message(tr("Another action already uses that shortcut").into());
        return;
    }
    services.settings.update(|v| *slot(v, target) = shortcut.clone());
    state.set_recording(0);
    let mut failed = register(&services.settings);
    // Solo se vuelve atrás si es el nuevo el que no vale; que otro esté ocupado no impide cambiar.
    let mut refused = None;
    if failed.iter().any(|(t, _)| *t == target) {
        refused = warning(&[(target, shortcut)]);
        services.settings.update(|v| *v = before.clone());
        failed = register(&services.settings);
    }
    state.set_message(refused.or_else(|| warning(&failed)).unwrap_or_default().into());
    load(ui, services);
}

pub fn connect(ui: &Ui, tray: &slint::Weak<Tray>, services: Services) {
    connect_general(ui, tray, &services);
    connect_extensions(ui, &services);
    connect_windows(ui, &services);
    connect_search(ui, &services);
}

/// Abrir y cerrar Configuración, los interruptores, el aspecto y la grabación de atajos.
fn connect_general(ui: &Ui, tray: &slint::Weak<Tray>, services: &Services) {
    let state = ui.global::<SettingsState>();

    let (weak, s) = (ui.as_weak(), services.clone());
    ui.on_open_settings(move || {
        if let Some(ui) = weak.upgrade() {
            open(&ui, &s);
        }
    });

    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_start(move || {
        if let Some(ui) = weak.upgrade() {
            start(&ui, &s);
        }
    });

    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_close(move || {
        if let Some(ui) = weak.upgrade() {
            stop_recording(&ui, &s.settings);
            ui.global::<SettingsState>().set_open(false);
            super::center(&ui);
            super::retitle(&ui);
            super::refresh(&ui);
        }
    });

    let (weak, s, tray) = (ui.as_weak(), services.clone(), tray.clone());
    state.on_toggle(move |name| {
        let Some(ui) = weak.upgrade() else { return };
        match name.as_str() {
            "autostart" => {
                autostart::set_enabled(APP_NAME, !autostart::is_enabled(APP_NAME));
                if let Some(tray) = tray.upgrade() {
                    tray.set_autostart(autostart::is_enabled(APP_NAME));
                }
            }
            "calculator" => s.settings.update(|v| v.calculator = !v.calculator),
            "windows-pages" => s.settings.update(|v| v.windows_pages = !v.windows_pages),
            "updates" => {
                s.settings.update(|v| v.check_updates = !v.check_updates);
                if !s.settings.get().check_updates {
                    ui.set_update(SharedString::default());
                }
            }
            "tiler-minimized" => s.settings.update(|v| v.tiler_minimized = !v.tiler_minimized),
            "clipboard" => s.settings.update(|v| v.record_clipboard = !v.record_clipboard),
            "hidden" => {
                s.settings.update(|v| v.include_hidden = !v.include_hidden);
                if s.settings.get().files {
                    s.files.rescan();
                }
            }
            columns if columns.starts_with("columns-") => {
                let n = columns[8..].parse().unwrap_or(8);
                s.settings.update(|v| v.emoji_columns = n);
            }
            tone if tone.starts_with("tone-") => {
                let n = tone[5..].parse().unwrap_or(0);
                s.settings.update(|v| v.emoji_tone = n);
            }
            zoom if zoom.starts_with("zoom-") => {
                let n = zoom[5..].parse().unwrap_or(2);
                s.settings.update(|v| v.magnifier_zoom = n);
            }
            "files" => {
                s.settings.update(|v| v.files = !v.files);
                if s.settings.get().files {
                    s.files.refresh();
                } else {
                    s.files.unload();
                }
            }
            _ => {}
        }
        load(&ui, &s);
    });

    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_choose_language(move |n| {
        let Some(ui) = weak.upgrade() else { return };
        let Some(&(code, _)) = language_options().get(n as usize) else { return };
        s.settings.update(|v| v.language = code.into());
        apply_language(&s.settings);
        // La lista que tenía el foco desaparece: se devuelve a la ventana.
        ui.invoke_focus_keys();
        load(&ui, &s);
    });

    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_choose_theme(move |n| {
        let Some(ui) = weak.upgrade() else { return };
        let Some(&code) = THEMES.get(n as usize) else { return };
        s.settings.update(|v| v.theme = code.into());
        apply_theme(&ui, &s.settings);
        // La lista que tenía el foco desaparece: se devuelve a la ventana.
        ui.invoke_focus_keys();
        load(&ui, &s);
    });

    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_set_rem(move |text| {
        let Some(ui) = weak.upgrade() else { return };
        let state = ui.global::<SettingsState>();
        match pixels(&text) {
            Some(value) => {
                s.settings.update(|v| v.rem_px = value);
                state.set_message(SharedString::default());
            }
            None => state.set_message(tr("Type a number greater than 0").into()),
        }
        load(&ui, &s);
    });

    let weak = ui.as_weak();
    state.on_record(move |target| {
        let Some(ui) = weak.upgrade() else { return };
        // Soltados mientras se graba, para poder repetir el que ya está puesto.
        if let Some(hotkeys) = view().hotkeys.borrow_mut().as_mut() {
            hotkeys.suspend();
        }
        let state = ui.global::<SettingsState>();
        state.set_message(tr("Esc cancels").into());
        state.set_recording(target);
        ui.invoke_focus_keys();
    });

    let (weak, s) = (ui.as_weak(), services.clone());
    ui.on_record_key(move || {
        if let Some(ui) = weak.upgrade() {
            record(&ui, &s, keyboard::pressed());
        }
    });

    let (weak, s) = (ui.as_weak(), services.clone());
    ui.on_cancel_record(move || {
        if let Some(ui) = weak.upgrade() {
            stop_recording(&ui, &s.settings);
        }
    });

}

fn connect_extensions(ui: &Ui, services: &Services) {
    let state = ui.global::<SettingsState>();

    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_toggle_extension(move |id| {
        let (Some(ui), Some(manifest)) = (weak.upgrade(), manifest_of(&s, &id)) else { return };
        if s.extensions.store().enabled(&manifest) {
            s.extensions.disable(&id);
            return load(&ui, &s);
        }
        ask_approval(&ui, &s, &id);
    });

    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_reset_program(move |id, name| {
        let Some(ui) = weak.upgrade() else { return };
        s.extensions.store().set_program_path(&id, &name, None);
        s.extensions.prepare(&id);
        update_programs(&ui, &s);
    });

    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_choose_program(move |id, name| {
        let Some(ui) = weak.upgrade() else { return };
        let Some(owner) = hwnd(&ui) else { return };
        // El diálogo tapa la ventana: no ocultarla mientras tanto.
        view().focus_watch.stop();
        let (weak, s) = (weak.clone(), s.clone());
        std::thread::spawn(move || {
            let chosen = dialog::pick_program(owner);
            let _ = weak.upgrade_in_event_loop(move |ui| {
                if let Some(path) = chosen {
                    s.extensions.store().set_program_path(&id, &name, Some(&path));
                    update_programs(&ui, &s);
                }
                hide_on_focus_loss(&ui);
            });
        });
    });

    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_account_action(move |id| {
        let Some(ui) = weak.upgrade() else { return };
        match s.extensions.sign_state(&id) {
            SignState::Ready => s.extensions.sign_out(&id),
            SignState::SigningIn(_) => s.extensions.cancel_sign_in(&id),
            _ => s.extensions.sign_in(&id),
        }
        update_programs(&ui, &s);
    });

    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_save_app(move |id, client, secret| {
        let Some(ui) = weak.upgrade() else { return };
        let (client, secret) = (client.trim(), secret.trim());
        let saved = manifest_of(&s, &id).and_then(|m| s.extensions.store().own_app(&m));
        // La clave no vuelve a la interfaz: en blanco, se conserva la del mismo ID.
        let kept = saved.filter(|a| a.id == client).and_then(|a| a.secret);
        let secret = (!secret.is_empty()).then(|| secret.to_string()).or(kept);
        let app = (!client.is_empty()).then(|| App { id: client.into(), secret });
        s.extensions.set_own_app(&id, app.as_ref());
        update_programs(&ui, &s);
    });

    // Las retiradas ya no salen en la tienda: se quitan desde aquí.
    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_uninstall_extension(move |id| {
        let (Some(ui), Some(manifest)) = (weak.upgrade(), manifest_of(&s, &id)) else { return };
        let title = tr("Uninstall it? Its settings and passwords are erased.").into();
        ui.global::<Dialog>().invoke_ask(title, SharedString::default(), tr("Uninstall").into(), true, "uninstall-extension".into());
        *view().approving.borrow_mut() = Some(manifest);
    });

    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_edit_preference(move |id, name, op, a, b, text| {
        let (Some(ui), Some(manifest)) = (weak.upgrade(), manifest_of(&s, &id)) else { return };
        edit_preference(&ui, &s, &manifest, &name, op, (a, b), text.into());
    });
    let s = services.clone();
    state.on_open_extensions(move || {
        if let Some(folder) = s.extensions.folder() {
            let _ = std::fs::create_dir_all(folder);
            shell::open_uri(&folder.display().to_string());
        }
    });

}

/// Lo oculto, las posiciones guardadas y cómo se colocan las ventanas.
fn connect_windows(ui: &Ui, services: &Services) {
    let state = ui.global::<SettingsState>();

    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_unhide(move |n| {
        let Some(ui) = weak.upgrade() else { return };
        if let Some((id, _)) = s.hidden.all().get(n as usize) {
            s.hidden.remove(id);
        }
        load(&ui, &s);
    });

    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_rename_saved(move |n, name| {
        let Some(ui) = weak.upgrade() else { return };
        let layouts = view().layouts.borrow().clone();
        let Some(old) = layouts.all().get(n as usize).map(|saved| saved.name.clone()) else { return };
        let name = layouts::clean(&name);
        if !name.is_empty() && name != old {
            if layouts.rename(&old, &name) {
                // El atajo, el favorito y el oculto se van con el nombre.
                for marks in [&s.favorites, &s.hidden] {
                    marks.rename(&saved_id(&old), &saved_id(&name), &name);
                }
                s.settings.update(|v| {
                    if let Some(keys) = v.window_shortcuts.remove(&format!("@{old}")) {
                        v.window_shortcuts.insert(format!("@{name}"), keys);
                    }
                });
            } else {
                ui.global::<SettingsState>().set_message(tr("That name is already used").into());
                return;
            }
        }
        ui.global::<SettingsState>().set_renaming(-1);
        ui.invoke_focus_keys();
        load(&ui, &s);
    });

    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_delete_saved(move |n| {
        let Some(ui) = weak.upgrade() else { return };
        let layouts = view().layouts.borrow().clone();
        let Some(name) = layouts.all().get(n as usize).map(|saved| saved.name.clone()) else { return };
        layouts.remove(&name);
        forget_saved(&s, &name);
        // Los atajos van por número: se vuelven a registrar.
        apply_hotkeys(&s.settings);
        ui.global::<SettingsState>().set_renaming(-1);
        load(&ui, &s);
    });

    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_remove_saved_app(move |n, app| {
        let Some(ui) = weak.upgrade() else { return };
        let layouts = view().layouts.borrow().clone();
        let Some(name) = layouts.all().get(n as usize).map(|saved| saved.name.clone()) else { return };
        layouts.remove_spot(&name, app as usize);
        // Sin ninguna app, se ha borrado entera.
        if layouts.get(&name).is_none() {
            forget_saved(&s, &name);
        }
        apply_hotkeys(&s.settings);
        load(&ui, &s);
    });
    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_choose_gap(move |windows, n| {
        let Some(ui) = weak.upgrade() else { return };
        let Some(&gap) = GAPS.get(n as usize) else { return };
        s.settings.update(|v| if windows { v.window_gap = gap } else { v.screen_gap = gap });
        ui.invoke_focus_keys();
        load(&ui, &s);
    });

    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_choose_grid(move |n| {
        let Some(ui) = weak.upgrade() else { return };
        let Some(&grid) = GRIDS.get(n as usize) else { return };
        s.settings.update(|v| v.tiler_grid = grid);
        ui.invoke_focus_keys();
        load(&ui, &s);
    });

    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_choose_window_mode(move |n| {
        let Some(ui) = weak.upgrade() else { return };
        s.settings.update(|v| v.compact = n == 1);
        ui.invoke_focus_keys();
        load(&ui, &s);
        super::retitle(&ui);
    });

    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_choose_screen(move |n| {
        let Some(ui) = weak.upgrade() else { return };
        let Some(&code) = SCREENS.get(n as usize) else { return };
        s.settings.update(|v| v.screen = code.into());
        ui.invoke_focus_keys();
        load(&ui, &s);
    });
}

/// Las carpetas donde se busca y lo que se borra del historial.
fn connect_search(ui: &Ui, services: &Services) {
    let state = ui.global::<SettingsState>();

    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_add_folder(move || {
        let Some(ui) = weak.upgrade() else { return };
        let Some(owner) = hwnd(&ui) else { return };
        // El diálogo tapa la ventana: no ocultarla mientras tanto.
        view().focus_watch.stop();
        let (weak, files) = (weak.clone(), s.files.clone());
        std::thread::spawn(move || {
            let chosen = dialog::pick_folder(owner);
            let _ = weak.upgrade_in_event_loop(move |ui| {
                if let Some(folder) = chosen {
                    let mut folders = files.folders();
                    if !folders.contains(&folder) {
                        folders.push(folder);
                        files.set_folders(&folders);
                    }
                    show_folders(&ui, &folders);
                }
                hide_on_focus_loss(&ui);
            });
        });
    });

    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_remove_folder(move |n| {
        let Some(ui) = weak.upgrade() else { return };
        let mut folders = s.files.folders();
        if (n as usize) < folders.len() {
            folders.remove(n as usize);
            s.files.set_folders(&folders);
            show_folders(&ui, &folders);
        }
    });

    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_add_ignored(move |pattern| {
        let Some(ui) = weak.upgrade() else { return };
        let pattern = pattern.trim().to_string();
        let mut patterns = s.files.ignored();
        if !pattern.is_empty() && !patterns.contains(&pattern) {
            patterns.push(pattern);
            s.files.set_ignored(&patterns);
            show_ignored(&ui, &patterns);
        }
    });

    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_remove_ignored(move |n| {
        let Some(ui) = weak.upgrade() else { return };
        let mut patterns = s.files.ignored();
        if (n as usize) < patterns.len() {
            patterns.remove(n as usize);
            s.files.set_ignored(&patterns);
            show_ignored(&ui, &patterns);
        }
    });

    let (weak, s) = (ui.as_weak(), services.clone());
    state.on_clear_clipboard(move || {
        s.clipboard.clear();
        if let Some(ui) = weak.upgrade() {
            ui.global::<SettingsState>().set_message(tr("History cleared").into());
        }
    });

    let (weak, todo) = (ui.as_weak(), services.todo.clone());
    state.on_clear_done(move || {
        todo.clear_done();
        if let Some(ui) = weak.upgrade() {
            ui.global::<SettingsState>().set_message(tr("Done tasks deleted").into());
        }
    });

    let (weak, usage) = (ui.as_weak(), services.usage.clone());
    state.on_clear_usage(move || {
        usage.clear();
        if let Some(ui) = weak.upgrade() {
            ui.global::<SettingsState>().set_message(tr("Order forgotten").into());
        }
    });
}
