//! Cuántas veces se ha abierto cada cosa, para poner primero lo más usado.

use super::{data_file, matching, read_data, write_data};
use std::{cmp::Reverse, collections::HashMap, path::PathBuf, sync::Mutex};

/// Por defecto solo vive en memoria; `load` lo conserva entre arranques.
#[derive(Default)]
pub struct Usage {
    counts: Mutex<HashMap<String, u32>>,
    file: Option<PathBuf>,
}

impl Usage {
    pub fn load() -> Self {
        let (text, file) = read_data(data_file("uso.txt"));
        Self { counts: Mutex::new(parse(&text)), file }
    }

    // shortcut: solo cuenta veces, sin olvidar lo antiguo; añadir caducidad si algo que
    // ya no usas se queda arriba.
    pub fn hit(&self, id: &str) {
        let mut counts = self.counts.lock().unwrap();
        *counts.entry(id.to_owned()).or_default() += 1;
        if let Some(file) = &self.file {
            write_data(file, &serialize(&counts));
        }
    }

    pub fn forget(&self, id: &str) {
        let mut counts = self.counts.lock().unwrap();
        counts.remove(id);
        if let Some(file) = &self.file {
            write_data(file, &serialize(&counts));
        }
    }

    pub fn clear(&self) {
        let mut counts = self.counts.lock().unwrap();
        counts.clear();
        if let Some(file) = &self.file {
            write_data(file, "");
        }
    }

    /// Las veces de todo lo que empieza por `prefix`, sin él.
    pub fn counts(&self, prefix: &str) -> HashMap<String, u32> {
        let counts = self.counts.lock().unwrap();
        counts.iter().filter_map(|(id, n)| Some((id.strip_prefix(prefix)?.to_owned(), *n))).collect()
    }

    /// Nombres de archivo de lo que se ha abierto.
    pub fn file_names(&self) -> std::collections::HashSet<String> {
        let counts = self.counts.lock().unwrap();
        counts
            .keys()
            .filter_map(|id| std::path::Path::new(id).file_name()?.to_str().map(String::from))
            .collect()
    }

    /// Clave de orden: entre las coincidencias buenas manda el uso; las flojas van detrás
    /// por mucho que se usen.
    pub fn rank(&self, tier: u8, id: &str) -> (u8, Reverse<u32>, u8) {
        let count = self.counts.lock().unwrap().get(id).copied().unwrap_or(0);
        (tier.max(matching::WORD), Reverse(count), tier)
    }
}

/// Una línea por entrada: veces, tabulador, id.
fn parse(text: &str) -> HashMap<String, u32> {
    text.lines()
        .filter_map(|l| l.split_once('\t'))
        .filter_map(|(count, id)| Some((id.to_owned(), count.parse().ok()?)))
        .collect()
}

fn serialize(counts: &HashMap<String, u32>) -> String {
    counts.iter().map(|(id, count)| format!("{count}\t{id}\n")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuenta_ordena_y_persiste() {
        let usage = Usage::default();
        usage.hit("poe2");
        usage.hit("flojo");
        usage.hit("flojo");
        assert!(usage.rank(matching::WORD, "poe2") < usage.rank(matching::PREFIX, "overlay"));
        assert!(usage.rank(matching::PREFIX, "overlay") < usage.rank(matching::INSIDE, "flojo"));
        let counts = usage.counts.lock().unwrap();
        assert_eq!(parse(&serialize(&counts)), *counts);
    }
}
