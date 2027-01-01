//! Posiciones y disposiciones guardadas, en `disposiciones.txt`: una línea por ventana, con los
//! campos separados por tabuladores.

use super::{data_file, read_data, tiler, write_data};
use crate::platform::{arrange, screen::Area};
use std::{path::{Path, PathBuf}, sync::Mutex};

/// Dónde va una ventana.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    /// Monitor, contando de izquierda a derecha.
    pub screen: usize,
    pub maximized: bool,
    /// Qué fracción de la zona útil ocupa: x, y, ancho y alto.
    pub part: [f32; 4],
    /// Ruta del ejecutable o identificador de la app; vacío en una posición suelta.
    pub app: String,
    /// Nombre de la app para enseñarlo.
    pub label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub name: String,
    pub spots: Vec<Spot>,
}

impl Saved {
    /// Varias apps; si no, una posición para la ventana que haya delante.
    pub fn is_layout(&self) -> bool {
        self.spots.iter().any(|s| !s.app.is_empty())
    }
}

/// Por defecto solo vive en memoria; `load` la conserva entre arranques.
#[derive(Default)]
pub struct Layouts {
    entries: Mutex<Vec<Saved>>,
    file: Option<PathBuf>,
}

impl Layouts {
    pub fn load() -> Self {
        let (text, file) = read_data(data_file("disposiciones.txt"));
        Self { entries: Mutex::new(parse(&text)), file }
    }

    /// En el orden en que se guardaron.
    pub fn all(&self) -> Vec<Saved> {
        self.entries.lock().unwrap().clone()
    }

    pub fn get(&self, name: &str) -> Option<Saved> {
        self.entries.lock().unwrap().iter().find(|e| e.name == name).cloned()
    }

    /// Si ya había una con ese nombre, la sustituye.
    pub fn save(&self, name: &str, spots: Vec<Spot>) {
        self.change(|entries| {
            let saved = Saved { name: name.into(), spots };
            match entries.iter_mut().find(|e| e.name == name) {
                Some(old) => *old = saved,
                None => entries.push(saved),
            }
        });
    }

    pub fn remove(&self, name: &str) {
        self.change(|entries| entries.retain(|e| e.name != name));
    }

    /// Falso si el nombre nuevo ya está usado.
    pub fn rename(&self, old: &str, new: &str) -> bool {
        let mut done = false;
        self.change(|entries| {
            if entries.iter().all(|e| e.name != new) {
                if let Some(entry) = entries.iter_mut().find(|e| e.name == old) {
                    entry.name = new.into();
                    done = true;
                }
            }
        });
        done
    }

    /// Quita una ventana de una disposición; sin ninguna, se borra entera.
    pub fn remove_spot(&self, name: &str, n: usize) {
        self.change(|entries| {
            if let Some(entry) = entries.iter_mut().find(|e| e.name == name && n < e.spots.len()) {
                entry.spots.remove(n);
            }
            entries.retain(|e| !e.spots.is_empty());
        });
    }

    fn change(&self, change: impl FnOnce(&mut Vec<Saved>)) {
        let mut entries = self.entries.lock().unwrap();
        change(&mut entries);
        if let Some(file) = &self.file {
            write_data(file, &serialize(&entries));
        }
    }
}

/// El nombre de la app a partir de su ejecutable o de su identificador
/// (`Microsoft.WindowsTerminal_8wekyb3d8bbwe!App` es `WindowsTerminal`).
pub fn label(app: &str) -> String {
    let path = Path::new(app);
    if path.is_absolute() {
        return path.file_stem().map_or_else(|| app.into(), |n| n.to_string_lossy().into_owned());
    }
    let package = app.split(['!', '_']).next().unwrap_or(app);
    package.rsplit('.').next().unwrap_or(package).into()
}

/// Dónde está ahora el ejecutable guardado. Hay apps (Discord, Slack) que cambian de carpeta en
/// cada versión: se busca en las carpetas hermanas que solo difieren en los números, y manda la
/// versión más alta.
pub fn locate(saved: &Path) -> Option<PathBuf> {
    if saved.is_file() {
        return Some(saved.into());
    }
    let (file, folder) = (saved.file_name()?, saved.parent()?);
    let split = |name: &std::ffi::OsStr| {
        let name = name.to_string_lossy().to_lowercase();
        let words: String = name.chars().filter(|c| !c.is_ascii_digit() && *c != '.').collect();
        let version: Vec<u64> = name.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect();
        (words, version)
    };
    let (words, version) = split(folder.file_name()?);
    if version.is_empty() {
        return None;
    }
    std::fs::read_dir(folder.parent()?)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let (other, version) = split(&entry.file_name());
            let found = entry.path().join(file);
            (other == words && found.is_file()).then_some((version, found))
        })
        .max()
        .map(|(_, path)| path)
}

/// Un nombre que quepa en el archivo y en el de ajustes.
pub fn clean(name: &str) -> String {
    name.replace(['\t', '\n', '\r', '='], " ").trim().into()
}

/// Pone una ventana donde dice un hueco.
pub fn put(window: isize, spot: &Spot, area: &Area) -> bool {
    let part = spot.part.map(f64::from);
    // Primero al sitio, también si va maximizada: así se maximiza en su monitor.
    arrange::place(window, tiler::rect(part, area, tiler::Gaps::default())) && (!spot.maximized || arrange::maximize(window))
}

/// Junta lo que falta de una disposición nueva con lo que aún se espera: de las apps que están
/// en las dos manda la nueva.
pub fn queue(waiting: &mut Vec<Spot>, layout: &[Spot], missing: Vec<Spot>) {
    waiting.retain(|old| !layout.iter().any(|new| new.app == old.app));
    waiting.extend(missing);
}

/// Qué ventana abierta le toca a cada hueco: primero la misma app y, si cambió de carpeta al
/// actualizarse, una con el mismo nombre de ejecutable. Cada ventana se usa una vez.
pub fn assign(spots: &[Spot], open: &[String]) -> Vec<Option<usize>> {
    let file = |app: &str| Path::new(app).file_name().map(|n| n.to_ascii_lowercase());
    let mut found = vec![None; spots.len()];
    let mut used = vec![false; open.len()];
    let exact: fn(&str, &str) -> bool = |a, b| a.eq_ignore_ascii_case(b);
    for by_file in [false, true] {
        for (n, spot) in spots.iter().enumerate() {
            if found[n].is_some() {
                continue;
            }
            let matches = |app: &str| if by_file { Path::new(app).is_absolute() && file(app) == file(&spot.app) } else { exact(app, &spot.app) };
            if let Some(window) = (0..open.len()).find(|&w| !used[w] && matches(&open[w])) {
                used[window] = true;
                found[n] = Some(window);
            }
        }
    }
    found
}

fn parse(text: &str) -> Vec<Saved> {
    let mut entries: Vec<Saved> = Vec::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        let [name, screen, maximized, x, y, w, h, app, label] = fields[..] else { continue };
        let number = |text: &str| text.parse::<f32>().ok().filter(|n| (0.0..=1.0).contains(n));
        let (Ok(screen), Some(x), Some(y), Some(w), Some(h)) = (screen.parse(), number(x), number(y), number(w), number(h)) else { continue };
        let spot = Spot { screen, maximized: maximized == "1", part: [x, y, w, h], app: app.into(), label: label.into() };
        match entries.iter_mut().find(|e| e.name == name) {
            Some(entry) => entry.spots.push(spot),
            None if !name.is_empty() => entries.push(Saved { name: name.into(), spots: vec![spot] }),
            None => {}
        }
    }
    entries
}

fn serialize(entries: &[Saved]) -> String {
    let mut text = String::new();
    for entry in entries {
        for s in &entry.spots {
            let [x, y, w, h] = s.part;
            let label = clean(&s.label);
            text += &format!("{}\t{}\t{}\t{x}\t{y}\t{w}\t{h}\t{}\t{label}\n", entry.name, s.screen, u8::from(s.maximized), s.app);
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot(app: &str) -> Spot {
        Spot { screen: 1, maximized: false, part: [0.0, 0.0, 0.5, 1.0], app: app.into(), label: "x".into() }
    }

    #[test]
    fn guarda_renombra_y_persiste() {
        let layouts = Layouts::default();
        layouts.save("Lectura", vec![spot("")]);
        layouts.save("Trabajo", vec![spot(r"C:\a\a.exe"), spot("Pkg!App")]);
        assert!(!layouts.get("Lectura").unwrap().is_layout() && layouts.get("Trabajo").unwrap().is_layout());
        assert_eq!(parse(&serialize(&layouts.all())), layouts.all());
        assert!(!layouts.rename("Lectura", "Trabajo"));
        assert!(layouts.rename("Lectura", "Leer"));
        layouts.remove_spot("Trabajo", 0);
        layouts.remove_spot("Trabajo", 0);
        layouts.remove("Leer");
        assert!(layouts.all().is_empty());
        assert_eq!(clean(" a=b\tc "), "a b c");
        assert_eq!(label("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"), "WindowsTerminal");
        assert_eq!(label(r"C:\x\brave.exe"), "brave");
    }

    #[test]
    fn encuentra_la_app_en_la_carpeta_de_la_version_nueva() {
        let root = std::env::temp_dir().join(format!("zasbar-version-{}", std::process::id()));
        for folder in ["app-1.0.9", "app-1.0.10", "app-1.0.11", "otra-2.0.0"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        for file in ["app-1.0.9/d.exe", "app-1.0.10/d.exe", "otra-2.0.0/d.exe"] {
            std::fs::write(root.join(file), "").unwrap();
        }
        // La que sigue ahí es la suya; si no, la versión más alta que tenga el ejecutable.
        assert_eq!(locate(&root.join("app-1.0.9/d.exe")), Some(root.join("app-1.0.9/d.exe")));
        assert_eq!(locate(&root.join("app-1.0.8/d.exe")), Some(root.join("app-1.0.10/d.exe")));
        // Otra carpeta con un ejecutable del mismo nombre no es esta app.
        assert_eq!(locate(&root.join("nada-1.0/d.exe")), None);
        assert_eq!(locate(&root.join("app-1.0.8/falta.exe")), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn dos_disposiciones_se_esperan_juntas() {
        let mut waiting = vec![spot("a"), spot("b")];
        queue(&mut waiting, &[spot("b"), spot("c")], vec![spot("c")]);
        assert_eq!(waiting, [spot("a"), spot("c")]);
    }

    #[test]
    fn reparte_las_ventanas_abiertas() {
        let spots = [spot(r"C:\app-1.0\chat.exe"), spot(r"C:\x\edit.exe"), spot(r"C:\x\edit.exe"), spot("Pkg!App")];
        let open = [r"C:\x\EDIT.exe", r"C:\app-1.1\chat.exe"].map(String::from);
        assert_eq!(assign(&spots, &open), [Some(1), Some(0), None, None]);
    }
}
