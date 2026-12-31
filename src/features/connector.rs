//! Conector para Claude Code (`zasbar.exe --mcp`): un servidor MCP por la entrada y salida
//! estándar, un mensaje JSON-RPC por línea. A propósito no apaga, no vacía la papelera y no lee
//! el portapapeles.

use super::{
    apps::Apps, files::Files, layouts::{self, Layouts, Spot}, settings::Settings, tiler::{self, Gaps, COMMANDS}, todo::Todo,
    usage::Usage, Feature, Item,
};
use crate::platform::{arrange, instance, screen, shell};
use serde_json::{json, Value};
use std::{
    io::{BufRead, Write},
    path::{Component, Path, Prefix},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

/// Lo único que abre `open_file` además de carpetas: documentos e imágenes, nada que se ejecute.
const DOCUMENTS: [&str; 27] = [
    "txt", "md", "log", "json", "csv", "pdf", "rtf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "png", "jpg",
    "jpeg", "gif", "webp", "bmp", "mp3", "wav", "mp4", "mkv", "mov",
];

pub fn run() {
    screen::dpi_aware();
    let mut server = Server::default();
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let Some(reply) = server.handle(&line) else { continue };
        if writeln!(out, "{reply}").and_then(|_| out.flush()).is_err() {
            break;
        }
    }
}

/// Lo que cuesta cargar se carga al primer uso.
#[derive(Default)]
struct Server {
    apps: Option<Apps>,
    files: Option<Files>,
}

impl Server {
    /// `None` si el mensaje no espera respuesta.
    fn handle(&mut self, line: &str) -> Option<Value> {
        let Ok(message) = serde_json::from_str::<Value>(line) else {
            return Some(failure(Value::Null, -32700, "Parse error"));
        };
        let id = message.get("id")?.clone();
        let params = &message["params"];
        let result = match message["method"].as_str()? {
            "initialize" => json!({
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "zasbar", "version": env!("CARGO_PKG_VERSION")},
            }),
            "ping" => json!({}),
            "tools/list" => json!({"tools": tools()}),
            "tools/call" => {
                let name = params["name"].as_str().unwrap_or_default();
                let (text, error) = match self.call(name, &params["arguments"]) {
                    Ok(text) => (text, false),
                    Err(text) => (text, true),
                };
                json!({"content": [{"type": "text", "text": text}], "isError": error})
            }
            _ => return Some(failure(id, -32601, "Method not found")),
        };
        Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
    }

    fn call(&mut self, tool: &str, args: &Value) -> Result<String, String> {
        match tool {
            "list_windows" => Ok(list_windows()),
            "move_window" => move_window(args),
            "list_layouts" => Ok(list_layouts()),
            "apply_layout" => apply_layout(args),
            "search_apps" => Ok(found(self.apps().search(text(args, "query")?))),
            "open_app" => {
                let id = text(args, "id")?;
                let title = self.apps().title(id).ok_or("No app has that id. Use search_apps.")?;
                done(shell::open_app(id), format!("Opened {title}"), "Could not open it")
            }
            "search_files" => Ok(found(self.files()?.search(text(args, "query")?))),
            "open_file" => {
                let path = document(text(args, "path")?)?;
                done(shell::open_path(path), format!("Opened {}", path.display()), "Could not open it")
            }
            "list_tasks" => {
                let tasks: Vec<Value> = Todo::load().list().into_iter().map(|(done, text)| json!({"text": text, "done": done})).collect();
                Ok(Value::Array(tasks).to_string())
            }
            "add_task" => {
                let task = text(args, "text")?.replace(['\r', '\n'], " ");
                Todo::load().add(task.trim());
                Ok("Task added".into())
            }
            "toggle_magnifier" => signal(instance::MAGNIFIER, "Magnifier toggled"),
            "show_zasbar" => signal(instance::OPEN, "Zasbar is on screen"),
            _ => Err(format!("Unknown tool: {tool}")),
        }
    }

    fn apps(&mut self) -> &Apps {
        self.apps.get_or_insert_with(|| {
            let apps = Apps::new(Arc::new(Usage::load()));
            apps.load();
            apps
        })
    }

    /// Con las carpetas y exclusiones elegidas en Zasbar. La primera vez espera al índice.
    fn files(&mut self) -> Result<&Files, String> {
        let settings = Arc::new(Settings::load());
        if !settings.get().files {
            return Err("File search is turned off in Zasbar's settings".into());
        }
        let files = self.files.get_or_insert_with(|| Files::new(Arc::new(Usage::load()), settings));
        files.refresh();
        let start = Instant::now();
        while files.first_scan_pending() {
            if start.elapsed() > Duration::from_secs(60) {
                return Err("Still indexing files, try again".into());
            }
            thread::sleep(Duration::from_millis(50));
        }
        Ok(files)
    }
}

fn failure(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({"name": name, "description": description, "inputSchema": {"type": "object", "properties": properties, "required": required}})
}

fn tools() -> Vec<Value> {
    let string = |description: &str| json!({"type": "string", "description": description});
    let positions: Vec<&str> = COMMANDS.iter().map(|c| c.id).filter(|id| !["next", "previous", "undo"].contains(id)).collect();
    vec![
        tool("list_windows", "Open windows, front first, with their id, app, title and screen (1 is the leftmost).", json!({}), &[]),
        tool(
            "move_window",
            "Places a window on a part of the screen and/or moves it to another screen. Give a position, a screen or both.",
            json!({
                "window": {"type": "integer", "description": "Id from list_windows"},
                "position": {"type": "string", "enum": positions},
                "screen": {"type": "integer", "description": "1 is the leftmost"},
            }),
            &["window"],
        ),
        tool("list_layouts", "Positions and layouts the user saved in Zasbar.", json!({}), &[]),
        tool(
            "apply_layout",
            "Applies a saved layout, opening the missing apps. A saved single position needs a window id.",
            json!({"name": string("Name from list_layouts"), "window": {"type": "integer"}}),
            &["name"],
        ),
        tool("search_apps", "Searches installed apps by name.", json!({"query": string("Part of the name")}), &["query"]),
        tool("open_app", "Opens an installed app.", json!({"id": string("Id from search_apps")}), &["id"]),
        tool("search_files", "Searches files and folders by name in the folders indexed by Zasbar.", json!({"query": string("Words of the name")}), &["query"]),
        tool("open_file", "Opens a folder, document, image or video with its default program. Never programs or scripts.", json!({"path": string("Full path")}), &["path"]),
        tool("list_tasks", "The user's to-do list in Zasbar.", json!({}), &[]),
        tool("add_task", "Adds a task to the to-do list.", json!({"text": string("The task")}), &["text"]),
        tool("toggle_magnifier", "Shows or hides the magnifier that follows the cursor. Needs Zasbar running.", json!({}), &[]),
        tool("show_zasbar", "Opens the Zasbar search bar on screen. Needs Zasbar running.", json!({}), &[]),
    ]
}

/// Un texto obligatorio.
fn text<'a>(args: &'a Value, name: &str) -> Result<&'a str, String> {
    args[name].as_str().map(str::trim).filter(|t| !t.is_empty()).ok_or_else(|| format!("Missing: {name}"))
}

fn done(ok: bool, yes: String, no: &str) -> Result<String, String> {
    if ok { Ok(yes) } else { Err(no.into()) }
}

fn signal(name: &str, yes: &str) -> Result<String, String> {
    done(instance::signal(&instance::event(name)), yes.into(), "Zasbar is not running")
}

fn found(items: Vec<Item>) -> String {
    let list: Vec<Value> = items.into_iter().map(|i| json!({"id": i.id, "name": i.title})).collect();
    Value::Array(list).to_string()
}

/// Solo carpetas y documentos de una unidad local: una ruta de red mandaría las credenciales.
fn document(path: &str) -> Result<&Path, String> {
    let path = Path::new(path);
    let local = matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)));
    if !local || !path.is_absolute() || !path.exists() {
        return Err("Give the full path of an existing local file or folder".into());
    }
    let allowed = path.extension().and_then(|e| e.to_str()).is_some_and(|e| DOCUMENTS.iter().any(|d| d.eq_ignore_ascii_case(e)));
    if path.is_dir() || allowed {
        Ok(path)
    } else {
        Err("Only folders, documents, images and videos can be opened".into())
    }
}

fn list_windows() -> String {
    let screens = screen::areas();
    let list: Vec<Value> = arrange::list()
        .into_iter()
        .map(|w| {
            let here = screen::area(screen::Screen::ActiveWindow, w.hwnd);
            let number = screens.iter().position(|a| *a == here).unwrap_or(0) + 1;
            json!({"id": w.hwnd, "app": layouts::label(&w.app), "title": arrange::title(w.hwnd), "screen": number, "minimized": w.minimized})
        })
        .collect();
    Value::Array(list).to_string()
}

/// Una ventana de la lista, para no tocar cualquier cosa.
fn window(args: &Value) -> Result<isize, String> {
    let id = args["window"].as_i64().ok_or("Missing: window")? as isize;
    arrange::list().iter().any(|w| w.hwnd == id).then_some(id).ok_or_else(|| "No window has that id. Use list_windows.".into())
}

fn move_window(args: &Value) -> Result<String, String> {
    let hwnd = window(args)?;
    let position = args["position"].as_str();
    let screens = screen::areas();
    let wanted = match args["screen"].as_u64() {
        Some(n) => Some(*screens.get((n as usize).wrapping_sub(1)).ok_or("There is no screen with that number")?),
        None => None,
    };
    if position.is_none() && wanted.is_none() {
        return Err("Give a position, a screen or both".into());
    }
    let now = arrange::snapshot(hwnd).ok_or("That window cannot be moved")?;
    let here = screen::area(screen::Screen::ActiveWindow, hwnd);
    let area = wanted.unwrap_or(here);
    let moved = match position {
        None => arrange::place(hwnd, tiler::transfer(now.frame, &here, &area)) && (!now.maximized || arrange::maximize(hwnd)),
        Some(id) => {
            let values = Settings::load().get();
            let gaps = Gaps::scaled(values.screen_gap, values.window_gap, area.dpi);
            let to = tiler::placed(id, tiler::transfer(now.frame, &here, &area), &area, gaps).ok_or("Unknown position")?;
            if id == "maximize" {
                // Primero a su monitor, para que se maximice ahí.
                arrange::place(hwnd, to) && arrange::maximize(hwnd)
            } else {
                arrange::place(hwnd, to)
            }
        }
    };
    done(moved, "Window moved".into(), "Windows doesn't let this window be moved (is it running as administrator?)")
}

fn list_layouts() -> String {
    let list: Vec<Value> = Layouts::load()
        .all()
        .into_iter()
        .map(|s| {
            let apps: Vec<&str> = s.spots.iter().filter(|w| !w.app.is_empty()).map(|w| w.label.as_str()).collect();
            json!({"name": s.name, "kind": if s.is_layout() { "layout" } else { "position" }, "apps": apps})
        })
        .collect();
    Value::Array(list).to_string()
}

fn apply_layout(args: &Value) -> Result<String, String> {
    let saved = Layouts::load().get(text(args, "name")?).ok_or("No layout has that name. Use list_layouts.")?;
    let screens = screen::areas();
    let area = |spot: &Spot| screens.get(spot.screen.min(screens.len().saturating_sub(1)));
    if !saved.is_layout() {
        let hwnd = window(args)?;
        let here = screen::area(screen::Screen::ActiveWindow, hwnd);
        let ok = saved.spots.first().is_some_and(|spot| layouts::put(hwnd, spot, &here));
        return done(ok, "Position applied".into(), "Windows doesn't let this window be moved");
    }
    let mut missing = saved.spots.clone();
    let (mut used, mut launched) = (Vec::new(), Vec::new());
    let start = Instant::now();
    loop {
        let open: Vec<_> = arrange::list().into_iter().filter(|w| !used.contains(&w.hwnd)).collect();
        let matched = layouts::assign(&missing, &open.iter().map(|w| w.app.clone()).collect::<Vec<_>>());
        // De atrás adelante, para que queden apiladas como se guardaron.
        for n in (0..missing.len()).rev() {
            let Some(hwnd) = matched[n].map(|w| open[w].hwnd) else { continue };
            let spot = missing.remove(n);
            used.push(hwnd);
            if let Some(area) = area(&spot) {
                layouts::put(hwnd, &spot, area);
                arrange::raise(hwnd);
            }
        }
        if missing.is_empty() {
            return Ok("Layout applied".into());
        }
        if start.elapsed() > Duration::from_secs(20) {
            let names: Vec<&str> = missing.iter().map(|s| s.label.as_str()).collect();
            return Err(format!("Applied, but these did not show up: {}", names.join(", ")));
        }
        for spot in &missing {
            if launched.contains(&spot.app) {
                continue;
            }
            launched.push(spot.app.clone());
            if Path::new(&spot.app).is_absolute() {
                shell::open_path(Path::new(&spot.app));
            } else {
                shell::open_app(&spot.app);
            }
        }
        thread::sleep(Duration::from_millis(500));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(message: Value) -> Option<Value> {
        Server::default().handle(&message.to_string())
    }

    #[test]
    fn habla_mcp() {
        let hello = ask(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}})).unwrap();
        assert_eq!(hello["result"]["protocolVersion"], "2025-03-26");
        assert!(ask(json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).is_none());
        assert_eq!(ask(json!({"id": 2, "method": "resources/list"})).unwrap()["error"]["code"], -32601);
        assert_eq!(Server::default().handle("{").unwrap()["error"]["code"], -32700);
        let unknown = ask(json!({"id": 3, "method": "tools/call", "params": {"name": "shutdown"}})).unwrap();
        assert_eq!(unknown["result"]["isError"], true);
    }

    #[test]
    fn solo_ofrece_lo_acordado() {
        let list = ask(json!({"id": 1, "method": "tools/list"})).unwrap();
        let names: Vec<&str> = list["result"]["tools"].as_array().unwrap().iter().filter_map(|t| t["name"].as_str()).collect();
        assert_eq!(
            names,
            ["list_windows", "move_window", "list_layouts", "apply_layout", "search_apps", "open_app", "search_files", "open_file",
             "list_tasks", "add_task", "toggle_magnifier", "show_zasbar"]
        );
    }

    #[test]
    fn no_abre_programas_ni_rutas_de_red() {
        let dir = std::env::temp_dir().join(format!("zasbar-mcp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = |name: &str| {
            let path = dir.join(name);
            std::fs::write(&path, "").unwrap();
            path.display().to_string()
        };
        assert!(document(&file("nota.TXT")).is_ok());
        assert!(document(&dir.display().to_string()).is_ok());
        for name in ["virus.exe", "script.ps1", "acceso.lnk", "sin-extension"] {
            assert!(document(&file(name)).is_err(), "{name}");
        }
        for path in [r"\\servidor\carpeta\a.txt", "a.txt", "https://example.com/a.pdf"] {
            assert!(document(path).is_err(), "{path}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
