use super::{
    actions::{self, action, MenuAction}, marks::Marks, usage::Usage,
    apps::Apps, layouts::Layouts, calculator::Calculator, clipboard::Clipboard, emoji::Emojis, files::Files, i18n::{every, tr}, magnifier, matching::Query, pages, picker, settings::Settings, system::{self, Action}, todo::Todo, Feature, Hint, Item, Outcome,
};
use super::tiler;
use super::extensions::{shop::Shop, CommandRow, Extensions, PREFIX as EXTENSION};
use crate::platform::shell;
use std::{path::Path, sync::Arc};

const MAX_RESULTS: usize = 8;
/// Huecos que se guardan para archivos aunque sobren apps.
const FILE_SLOTS: usize = 3;
/// La tarjeta de la calculadora ocupa lo que cuatro filas.
const CARD_ROWS: usize = 4;
/// Con menos letras casi cualquier archivo coincide.
const MIN_FILE_QUERY: usize = 2;
const HISTORY: &str = "Clipboard History";

// Marcas para saber de qué utilidad es cada resultado; ningún id de app empieza así.
const CALC: char = '=';
/// Delante del buscador (su número en `ENGINES`) y lo escrito, para buscarlo en la web.
const WEB: char = '?';
const ENGINES: [(&str, &str); 2] = [("Google", "https://www.google.com/search?q="), ("DuckDuckGo", "https://duckduckgo.com/?q=")];
const FILE: char = '*';
const COMMAND: &str = ">portapapeles";
const INDEXING: &str = ">indexando";
const EMOJIS: &str = "Emoji & Symbols";
const EMOJIS_ID: &str = ">emojis";
const SYSTEM: &str = ">sistema";
const VOLUME: &str = ">volumen:";
const TODO: &str = "Todo List";
const TODO_ID: &str = ">tareas";
const WINDOWS: &str = "Window Management";
const WINDOWS_ID: &str = ">ventanas";
const MAGNIFIER: &str = "Magnifier";
const MAGNIFIER_ID: &str = ">lupa";
const MAGNIFIER_GLYPH: char = '\u{E8A3}';
/// Delante del id de un comando de ventanas.
const PLACE: &str = ">ventana:";
const PLACE_GLYPH: char = '\u{E7F4}';
/// Delante del id de una página de Ajustes de Windows.
const PAGE: &str = ">ajustes:";
const PAGE_GLYPH: char = '\u{E713}';
const PICKER: &str = "Pick Color from Screen";
const PICKER_ID: &str = ">color";
const COLORS: &str = "Color Picker";
const COLORS_ID: &str = ">colores";
const COLORS_GLYPH: char = '\u{E790}';
/// Cuántos comandos de ventanas caben en una búsqueda sin tapar lo demás.
const MAX_PLACES: usize = 6;

/// Delante del nombre de una posición o disposición guardada.
const SAVED: &str = ">propia:";
const SAVE_LAYOUT: &str = "Save Window Layout";
const SAVE_LAYOUT_ID: &str = ">guardar-disposicion";
const SHOP: &str = "Extension Store";
const SHOP_ID: &str = ">tienda";
const SHOP_GLYPH: char = '\u{E719}';
const UPDATES: &str = "Check for Updates";
const UPDATES_ID: &str = ">actualizaciones";
const UPDATES_GLYPH: char = '\u{E72C}';
const EXTENSION_GLYPH: char = '\u{EA86}';
/// El id del resultado de una posición o disposición guardada.
pub fn saved_id(name: &str) -> String {
    format!("{SAVED}{name}")
}

/// La caja principal: busca en todo a la vez.
pub struct Launcher {
    pub apps: Arc<Apps>,
    pub files: Arc<Files>,
    pub clipboard: Arc<Clipboard>,
    pub emojis: Arc<Emojis>,
    pub todo: Arc<Todo>,
    pub settings: Arc<Settings>,
    pub usage: Arc<Usage>,
    pub favorites: Arc<Marks>,
    pub hidden: Arc<Marks>,
    pub layouts: Arc<Layouts>,
    pub extensions: Arc<Extensions>,
    pub shop: Arc<Shop>,
}

impl Feature for Launcher {
    fn placeholder(&self) -> &'static str {
        tr("Search apps and files, or calculate…")
    }

    fn compact(&self) -> bool {
        self.settings.get().compact
    }

    fn hints(&self) -> Vec<Hint> {
        vec![(tr("Open or copy"), "↵"), (tr("Close"), "Esc")]
    }

    fn opened(&self) {
        self.extensions.rescan();
        self.apps.refresh();
        if self.settings.get().files {
            self.files.refresh();
        }
    }

    fn search(&self, query: &str) -> Vec<Item> {
        let enabled = self.settings.get();
        let mut head = if enabled.calculator { Calculator { rem_px: enabled.rem_px }.search(query) } else { Vec::new() };
        head.iter_mut().for_each(|i| i.id.insert(0, CALC));
        let commands = [(HISTORY, COMMAND, '\u{E77F}'), (EMOJIS, EMOJIS_ID, '\u{E76E}'), (TODO, TODO_ID, '\u{E9D5}'), (WINDOWS, WINDOWS_ID, '\u{E7F4}'), (SAVE_LAYOUT, SAVE_LAYOUT_ID, PLACE_GLYPH), (MAGNIFIER, MAGNIFIER_ID, MAGNIFIER_GLYPH), (PICKER, PICKER_ID, picker::GLYPH), (COLORS, COLORS_ID, COLORS_GLYPH)];
        for (name, id, glyph) in commands {
            if matches_command(query, name) {
                head.push(command(id.into(), tr(name), glyph));
            }
        }
        // Solo al escribir: sin nada quitaría el sitio a las apps.
        if finds_shop(query) {
            head.push(command(SHOP_ID.into(), tr(SHOP), SHOP_GLYPH));
        }
        if query.trim().chars().count() >= 2 && matches_command(query, UPDATES) {
            head.push(command(UPDATES_ID.into(), tr(UPDATES), UPDATES_GLYPH));
        }
        let typed = Query::new(query);
        // Solo al escribir: sin nada quitarían el sitio a las apps.
        let commands = if query.trim().is_empty() { Vec::new() } else { self.extensions.commands() };
        for row in commands {
            if found_by(&typed, &row) {
                head.push(extension_row(row));
            }
        }
        for (n, action) in Action::ALL.into_iter().enumerate() {
            // Apagar y compañía solo si se empieza a escribir su nombre, no por letras sueltas.
            let found = if action.is_power() { starts_command(query, action.name()) } else { matches_command(query, action.name()) };
            if found {
                head.push(command(format!("{SYSTEM}{n}"), tr(action.name()), action.glyph()));
            }
        }
        if let Some(level) = system::volume_of(query) {
            let title = tr("Set volume to {}%").replace("{}", &level.to_string());
            head.push(command(format!("{VOLUME}{level}"), &title, '\u{E767}'));
        }
        if query.trim().chars().count() >= 2 {
            let typed = Query::new(query);
            let saved = self.layouts.all().into_iter().filter(|s| typed.score(&s.name, false).is_some()).take(MAX_PLACES);
            head.extend(saved.map(|s| command(saved_id(&s.name), &s.name, PLACE_GLYPH)));
        }
        // Con menos de tres letras casi todos coincidirían.
        if query.trim().chars().count() >= 3 {
            let places = tiler::COMMANDS.iter().filter(|c| matches_command(query, c.name)).take(MAX_PLACES);
            head.extend(places.map(|c| command(format!("{PLACE}{}", c.id), tr(c.name), PLACE_GLYPH)));
        }
        let mut files = if !enabled.files || query.trim().chars().count() < MIN_FILE_QUERY {
            Vec::new()
        } else {
            self.files.search(query)
        };
        files.iter_mut().for_each(|i| i.id.insert(0, FILE));
        if enabled.files && files.is_empty() && !query.trim().is_empty() && self.files.first_scan_pending() {
            head.push(Item { glyph: None, done: None,
                id: INDEXING.into(),
                title: tr("Indexing files…").into(),
                detail: String::new(),
                code: String::new(), expression: None,
                icon: None,
            });
        }
        let mut apps = self.apps.search(query);
        // Detrás de las apps, para no taparlas.
        if enabled.windows_pages {
            apps.extend(pages::search(query).into_iter().map(page_row));
        }
        // Sin nada escrito, los favoritos van aparte y arriba.
        let favorites: Vec<Item> = if query.is_empty() {
            self.favorites
                .all()
                .into_iter()
                .filter(|(id, _)| enabled.windows_pages || !id.starts_with(PAGE))
                .filter_map(|(id, title)| if id.starts_with(EXTENSION) { self.extension_favorite(&id) } else { favorite(id, title) })
                .collect()
        } else {
            Vec::new()
        };
        for list in [&mut head, &mut apps, &mut files] {
            list.retain(|i| !self.hidden.contains(&i.id) && !favorites.iter().any(|f| f.id == i.id));
        }
        let mut list: Vec<Item> = favorites.into_iter().chain(merge(head, apps, files)).collect();
        if list.is_empty() && !query.trim().is_empty() {
            list.extend((0..ENGINES.len()).map(|n| web_search(n, query.trim())));
        }
        list
    }

    fn heading(&self, item: &Item, query: &str) -> Option<&'static str> {
        if !query.is_empty() || self.favorites.all().is_empty() {
            return None;
        }
        Some(if self.favorites.contains(&item.id) { tr("Favorites") } else { tr("Suggestions") })
    }

    fn actions(&self, id: &str) -> Vec<MenuAction> {
        if id == INDEXING {
            return Vec::new();
        }
        if id.starts_with(WEB) {
            return vec![actions::open(tr("Search on the web"))];
        }
        if id.starts_with(CALC) {
            return vec![actions::open(tr("Copy result"))];
        }
        let mut list = vec![actions::open(tr("Open"))];
        let command = id.starts_with('>');
        let file = id.strip_prefix(FILE);
        if !command {
            let path = target(id);
            if path.as_deref().is_some_and(runs) || (path.is_none() && shell::store_app_as_admin(id, false)) {
                list.push(action(0, "admin", tr("Run as administrator"), "Ctrl Shift ↵"));
            }
            if path.is_some() {
                list.push(action(0, "reveal", tr("Show in Explorer"), ""));
            }
        }
        let favorite = if self.favorites.contains(id) { tr("Remove from favorites") } else { tr("Add to favorites") };
        list.push(action(1, "favorite", favorite, "Ctrl Shift F"));
        if !command {
            if target(id).is_some() {
                list.push(action(2, "copy_path", tr("Copy path"), "Ctrl Alt C"));
            }
            list.push(action(2, "copy_name", tr("Copy name"), "Alt Shift C"));
            list.push(action(3, "forget", tr("Reset ranking"), ""));
        } else {
            list.push(action(3, "configure", tr("Configure"), "Ctrl Shift ,"));
        }
        list.push(MenuAction { danger: true, confirm: Some(tr("Hide it from the results?").into()), ..action(4, "hide", tr("Hide from results"), "") });
        if !command && file.is_none() {
            list.push(MenuAction { danger: true, ..action(4, "uninstall", tr("Uninstall…"), "") });
        }
        list
    }

    fn act(&self, id: &str, key: &str) -> Outcome {
        let done = |ok: bool| if ok { Outcome::Close } else { Outcome::Stay };
        match key {
            "admin" => done(target(id).map_or_else(|| shell::store_app_as_admin(id, true), |p| shell::run_as_admin(&p))),
            "reveal" => done(target(id).is_some_and(|p| shell::reveal(&p))),
            "copy_path" => target(id).map_or(Outcome::Stay, |p| actions::copy(&p.display().to_string())),
            "copy_name" => actions::copy(&self.title(id)),
            "favorite" => {
                if self.favorites.contains(id) {
                    self.favorites.remove(id);
                } else {
                    self.favorites.add(id, &self.title(id));
                }
                Outcome::Refresh { clear: false }
            }
            "forget" => {
                self.usage.forget(id.strip_prefix(FILE).unwrap_or(id));
                Outcome::Refresh { clear: false }
            }
            "hide" => {
                self.hidden.add(id, &self.title(id));
                self.favorites.remove(id);
                Outcome::Refresh { clear: false }
            }
            "uninstall" => done(shell::open_uri("ms-settings:appsfeatures")),
            "configure" => Outcome::Configure(match id {
                UPDATES_ID => 0,
                SHOP_ID => 12,
                COMMAND => 3,
                EMOJIS_ID => 4,
                TODO_ID => 7,
                WINDOWS_ID | SAVE_LAYOUT_ID => 8,
                id if id.starts_with(SAVED) => 8,
                id if id.starts_with(PLACE) => 8,
                id if id.starts_with(EXTENSION) => 12,
                MAGNIFIER_ID => 9,
                PICKER_ID | COLORS_ID => 10,
                _ => 6,
            }),
            _ => Outcome::Stay,
        }
    }

    fn run(&self, id: &str) -> Outcome {
        if let Some(query) = id.strip_prefix(WEB) {
            let opened = web_url(query).is_some_and(|url| shell::open_uri(&url));
            return if opened { Outcome::Close } else { Outcome::Stay };
        }
        if id.starts_with(EXTENSION) {
            return self.extensions.open(id).map_or(Outcome::Stay, Outcome::Switch);
        }
        if id == INDEXING {
            Outcome::Stay
        } else if let Some(n) = id.strip_prefix(SYSTEM) {
            match n.parse().ok().and_then(|n: usize| Action::ALL.get(n).copied()) {
                Some(action) if action.question().is_some() => Outcome::Confirm(action),
                Some(action) => action.perform().map_or(Outcome::Close, Outcome::Notify),
                None => Outcome::Stay,
            }
        } else if let Some(level) = id.strip_prefix(VOLUME).and_then(|n| n.parse().ok()) {
            Outcome::Notify(system::set_volume(level))
        } else if let Some(page) = windows_page(id) {
            if pages::open(page) {
                Outcome::Close
            } else {
                Outcome::Stay
            }
        } else if let Some(place) = window_command(id) {
            Outcome::Window(place.id.into())
        } else if let Some(name) = id.strip_prefix(SAVED) {
            Outcome::Window(format!("@{name}"))
        } else if id == SAVE_LAYOUT_ID {
            Outcome::SaveLayout
        } else if id == SHOP_ID {
            Outcome::Switch(self.shop.clone())
        } else if id == UPDATES_ID {
            Outcome::CheckUpdates
        } else if id == WINDOWS_ID {
            Outcome::Tile
        } else if id == MAGNIFIER_ID {
            magnifier::toggle(self.settings.get().magnifier_zoom);
            Outcome::Close
        } else if id == PICKER_ID {
            Outcome::PickColor
        } else if id == COLORS_ID {
            Outcome::ColorPanel
        } else if id == TODO_ID {
            Outcome::Switch(self.todo.clone())
        } else if id == EMOJIS_ID {
            self.emojis.opened();
            Outcome::Switch(self.emojis.clone())
        } else if id == COMMAND {
            Outcome::Switch(self.clipboard.clone())
        } else if let Some(result) = id.strip_prefix(CALC) {
            Calculator { rem_px: self.settings.get().rem_px }.run(result)
        } else if let Some(path) = id.strip_prefix(FILE) {
            self.files.run(path)
        } else {
            self.apps.run(id)
        }
    }
}

impl Launcher {
    /// La fila de un comando de extensión, si sigue instalada y activada.
    fn extension_favorite(&self, id: &str) -> Option<Item> {
        self.extensions.commands().into_iter().find(|c| c.id == id).map(extension_row)
    }

    /// El nombre de un resultado a partir de su id.
    fn title(&self, id: &str) -> String {
        if let Some(path) = id.strip_prefix(FILE) {
            return Path::new(path).file_name().map_or_else(|| path.into(), |n| n.to_string_lossy().into_owned());
        }
        if let Some((_, title)) = self.favorites.all().into_iter().find(|(i, _)| i == id) {
            return title;
        }
        if let Some(name) = id.strip_prefix(SAVED) {
            return name.into();
        }
        if let Some(row) = self.extension_favorite(id) {
            return row.title;
        }
        // La lista de comandos o de apps, según el caso.
        match known_command(id) {
            Some((name, _)) => tr(name).into(),
            None => self.apps.title(id).unwrap_or_else(|| id.into()),
        }
    }
}

fn window_command(id: &str) -> Option<&'static tiler::Command> {
    let id = id.strip_prefix(PLACE)?;
    tiler::COMMANDS.iter().find(|c| c.id == id)
}

fn windows_page(id: &str) -> Option<&'static pages::Page> {
    pages::get(id.strip_prefix(PAGE)?)
}

fn page_row(page: &pages::Page) -> Item {
    Item { detail: tr("Windows Settings").into(), ..command(format!("{PAGE}{}", page.id), tr(page.name), PAGE_GLYPH) }
}

/// Nombre en inglés y símbolo de un comando.
fn known_command(id: &str) -> Option<(&'static str, char)> {
    match id {
        COMMAND => Some((HISTORY, '\u{E77F}')),
        EMOJIS_ID => Some((EMOJIS, '\u{E76E}')),
        TODO_ID => Some((TODO, '\u{E9D5}')),
        WINDOWS_ID => Some((WINDOWS, '\u{E7F4}')),
        SAVE_LAYOUT_ID => Some((SAVE_LAYOUT, PLACE_GLYPH)),
        UPDATES_ID => Some((UPDATES, UPDATES_GLYPH)),
        SHOP_ID => Some((SHOP, SHOP_GLYPH)),
        MAGNIFIER_ID => Some((MAGNIFIER, MAGNIFIER_GLYPH)),
        PICKER_ID => Some((PICKER, picker::GLYPH)),
        COLORS_ID => Some((COLORS, COLORS_GLYPH)),
        _ if id.starts_with(PLACE) => window_command(id).map(|c| (c.name, PLACE_GLYPH)),
        _ if id.starts_with(PAGE) => windows_page(id).map(|p| (p.name, PAGE_GLYPH)),
        _ => {
            let action = Action::ALL.get(id.strip_prefix(SYSTEM)?.parse::<usize>().ok()?)?;
            Some((action.name(), action.glyph()))
        }
    }
}

/// La fila de un favorito; `None` si era un archivo que ya no está.
fn favorite(id: String, title: String) -> Option<Item> {
    // Las de extensiones las resuelve `Launcher`: sin su extensión no hay fila.
    if id.starts_with(EXTENSION) {
        return None;
    }
    if id.starts_with(SAVED) {
        return Some(command(id, &title, PLACE_GLYPH));
    }
    if let Some(page) = windows_page(&id) {
        return Some(page_row(page));
    }
    if let Some((name, glyph)) = known_command(&id) {
        return Some(command(id, tr(name), glyph));
    }
    let (detail, icon) = match id.strip_prefix(FILE) {
        Some(path) => (Path::new(path).parent()?.display().to_string(), Path::new(path).exists().then(|| path.to_string())?),
        None => (String::new(), format!("shell:AppsFolder\\{id}")),
    };
    Some(Item { glyph: None, done: None, id, title, detail, code: String::new(), expression: None, icon: Some(icon) })
}

/// El archivo que hay detrás de un resultado, si lo hay.
fn target(id: &str) -> Option<std::path::PathBuf> {
    match id.strip_prefix(FILE) {
        Some(path) => Some(path.into()),
        None => shell::app_path(id),
    }
}

/// Se puede ejecutar como administrador.
fn runs(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| ["exe", "msi", "msc", "bat", "cmd"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Lo que se ofrece cuando no se encuentra nada.
fn web_search(engine: usize, query: &str) -> Item {
    let title = tr("Search “{}” on {engine}").replace("{engine}", ENGINES[engine].0).replace("{}", query);
    Item { detail: tr("Web").into(), ..command(format!("{WEB}{engine}{query}"), &title, '\u{E721}') }
}

/// La dirección de un resultado web, a partir de su id sin la marca.
fn web_url(id: &str) -> Option<String> {
    let mut rest = id.chars();
    let (_, address) = ENGINES.get(rest.next()?.to_digit(10)? as usize)?;
    let encoded: String = rest
        .as_str()
        .bytes()
        .map(|b| if b.is_ascii_alphanumeric() { char::from(b).to_string() } else { format!("%{b:02X}") })
        .collect();
    Some(format!("{address}{encoded}"))
}

fn found_by(typed: &Query, row: &CommandRow) -> bool {
    [&row.title, &row.extension].into_iter().chain(&row.names).any(|t| typed.score(t, false).is_some())
}

fn extension_row(row: CommandRow) -> Item {
    Item { detail: row.extension, icon: row.picture, ..command(row.id, &row.title, EXTENSION_GLYPH) }
}

fn command(id: String, title: &str, glyph: char) -> Item {
    Item { glyph: Some(glyph), done: None,
        id,
        title: title.into(),
        detail: tr("Command").into(),
        code: String::new(), expression: None,
        icon: None,
    }
}

/// Un comando se encuentra por su nombre en cualquier idioma, se muestre en el que se muestre.
fn matches_command(query: &str, name: &'static str) -> bool {
    let query = Query::new(query);
    every(name).any(|n| query.score(n, false).is_some())
}

/// Con menos letras saldría casi siempre.
fn finds_shop(query: &str) -> bool {
    query.trim().chars().count() >= 3 && matches_command(query, SHOP)
}

fn starts_command(query: &str, name: &'static str) -> bool {
    let query = query.trim().to_lowercase();
    query.len() >= 2 && every(name).any(|n| n.to_lowercase().starts_with(&query))
}

/// Primero `head`, luego las apps y los archivos, sin que unas tapen a los otros.
fn merge(mut head: Vec<Item>, apps: Vec<Item>, files: Vec<Item>) -> Vec<Item> {
    let card = head.iter().filter(|i| i.expression.is_some()).count() * (CARD_ROWS - 1);
    let max = MAX_RESULTS - card;
    let room = max.saturating_sub(head.len());
    let for_apps = room - files.len().min(FILE_SLOTS).min(room);
    head.extend(apps.into_iter().take(for_apps));
    let left = max.saturating_sub(head.len());
    head.extend(files.into_iter().take(left));
    head
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(prefix: &str, count: usize) -> Vec<Item> {
        (0..count)
            .map(|n| Item { glyph: None, done: None,
                id: format!("{prefix}{n}"),
                title: String::new(),
                detail: String::new(),
                code: String::new(), expression: None,
                icon: None,
            })
            .collect()
    }

    /// Los tests corren en inglés.
    #[test]
    fn los_comandos_se_buscan_en_los_dos_idiomas() {
        for (typed, name) in [("tienda", SHOP), ("historial", HISTORY), ("tareas", TODO), ("actualizaciones", UPDATES), ("window", WINDOWS), ("ventanas", WINDOWS)] {
            assert!(matches_command(typed, name), "{typed}");
        }
        assert!(starts_command("apag", "Shut Down") && starts_command("shut", "Shut Down"));
    }

    #[test]
    fn apagar_hay_que_nombrarlo() {
        assert!(starts_command("Shut", "Shut Down"));
        assert!(!starts_command("s", "Shut Down"));
        assert!(!starts_command("std", "Shut Down"));
        assert!(!starts_command("", "Restart"));
    }

    #[test]
    fn reconoce_comandos_favoritos_y_ejecutables() {
        assert_eq!(favorite(COMMAND.into(), String::new()).unwrap().glyph, Some('\u{E77F}'));
        assert_eq!(known_command(">sistema2").unwrap().0, "Shut Down");
        assert!(finds_shop("store") && finds_shop("Tien") && !finds_shop("st") && !finds_shop("notepad"));
        assert_eq!(known_command(UPDATES_ID).unwrap().0, "Check for Updates");
        assert!(favorite(r"*Z:\no\existe.txt".into(), "existe.txt".into()).is_none());
        assert!(favorite(">ext:no:existe".into(), "x".into()).is_none());
        assert!(runs(Path::new("a.EXE")) && runs(Path::new("services.msc")) && !runs(Path::new("a.txt")));
    }

    #[test]
    fn un_comando_de_extension_se_encuentra_en_los_dos_idiomas() {
        let row = CommandRow {
            id: "x".into(),
            title: "Buscar código".into(),
            extension: "Forja".into(),
            names: vec!["Search Code".into(), "Forge".into()],
            picture: None,
        };
        for typed in ["buscar", "search", "forja", "forge"] {
            assert!(found_by(&Query::new(typed), &row), "{typed}");
        }
        assert!(!found_by(&Query::new("zzz"), &row));
    }

    #[test]
    fn la_busqueda_web_va_codificada() {
        assert_eq!(web_url("0a b&c=ñ").unwrap(), "https://www.google.com/search?q=a%20b%26c%3D%C3%B1");
        assert_eq!(web_url("12 3").unwrap(), "https://duckduckgo.com/?q=2%203");
        assert_eq!(web_url("9x"), None);
    }

    #[test]
    fn reparte_los_huecos() {
        let ids = |apps, files| {
            merge(Vec::new(), items("a", apps), items("f", files))
                .into_iter()
                .map(|i| i.id)
                .collect::<String>()
        };
        assert_eq!(ids(8, 8), "a0a1a2a3a4f0f1f2");
        assert_eq!(ids(8, 0), "a0a1a2a3a4a5a6a7");
        assert_eq!(ids(1, 8), "a0f0f1f2f3f4f5f6");

        let mut card = items("c", 1);
        card[0].expression = Some("1+1".into());
        assert_eq!(merge(card, items("a", 8), items("f", 8)).len(), 8 - 3);
    }
}
