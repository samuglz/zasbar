//! Favoritos y ocultos: listas de resultados marcados, una línea `id<tab>título` por cada uno.

use super::{data_file, read_data, write_data};
use std::{path::PathBuf, sync::Mutex};

/// Por defecto solo vive en memoria; `load` la conserva entre arranques.
#[derive(Default)]
pub struct Marks {
    entries: Mutex<Vec<(String, String)>>,
    file: Option<PathBuf>,
}

impl Marks {
    pub fn load(name: &str) -> Self {
        let (text, file) = read_data(data_file(name));
        Self { entries: Mutex::new(parse(&text)), file }
    }

    pub fn contains(&self, id: &str) -> bool {
        self.entries.lock().unwrap().iter().any(|(i, _)| i == id)
    }

    /// En el orden en que se marcaron.
    pub fn all(&self) -> Vec<(String, String)> {
        self.entries.lock().unwrap().clone()
    }

    pub fn add(&self, id: &str, title: &str) {
        self.change(|entries| {
            if !entries.iter().any(|(i, _)| i == id) {
                entries.push((id.into(), title.replace(['\t', '\n', '\r'], " ")));
            }
        });
    }

    /// Cambia el id y el título de una marca, si la hay.
    pub fn rename(&self, old: &str, new: &str, title: &str) {
        self.change(|entries| {
            if let Some(entry) = entries.iter_mut().find(|(i, _)| i == old) {
                *entry = (new.into(), title.into());
            }
        });
    }

    pub fn remove(&self, id: &str) {
        self.change(|entries| entries.retain(|(i, _)| i != id));
    }

    fn change(&self, change: impl FnOnce(&mut Vec<(String, String)>)) {
        let mut entries = self.entries.lock().unwrap();
        change(&mut entries);
        if let Some(file) = &self.file {
            write_data(file, &serialize(&entries));
        }
    }
}

fn parse(text: &str) -> Vec<(String, String)> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .filter(|(id, _)| !id.is_empty())
        .map(|(id, title)| (id.into(), title.into()))
        .collect()
}

fn serialize(entries: &[(String, String)]) -> String {
    entries.iter().map(|(id, title)| format!("{id}\t{title}\n")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marca_una_vez_quita_y_persiste() {
        let marks = Marks::default();
        marks.add("chrome", "Google\tChrome");
        marks.add("chrome", "otra vez");
        marks.add(r"*C:\a.txt", "a.txt");
        assert_eq!(marks.all()[0], ("chrome".into(), "Google Chrome".into()));
        assert_eq!(parse(&serialize(&marks.all())), marks.all());
        marks.rename("chrome", "brave", "Brave");
        marks.rename("no está", "x", "x");
        assert_eq!(marks.all()[0], ("brave".into(), "Brave".into()));
        marks.remove("brave");
        assert!(!marks.contains("brave") && marks.contains(r"*C:\a.txt"));
    }
}
