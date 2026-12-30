//! Lo que una extensión guarda durante un rato (una clave de sesión). Solo en memoria.

use std::{
    collections::{BTreeMap, HashMap},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_VALUES: usize = 8;
pub const MAX_BYTES: usize = 4096;
const MINUTES: u64 = 15;
const MAX_MINUTES: u64 = 60;

/// Sin `value`, se olvida. `minutes` a cero es el plazo de siempre.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub name: String,
    pub value: Option<String>,
    pub minutes: u64,
}

/// Nombre → valor y cuándo caduca, en milisegundos.
pub type Values = BTreeMap<String, (String, u64)>;

#[derive(Default)]
pub struct Memory(Mutex<HashMap<String, Values>>);

/// La hora del reloj: así cuenta también el tiempo en suspensión.
pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

impl Memory {
    pub fn apply(&self, id: &str, changes: &[Change], now: u64) {
        let mut all = self.0.lock().unwrap();
        let values = all.entry(id.into()).or_default();
        values.retain(|_, (_, expires)| *expires > now);
        for change in changes {
            let Some(value) = &change.value else {
                values.remove(&change.name);
                continue;
            };
            let full = values.len() >= MAX_VALUES && !values.contains_key(&change.name);
            if full || value.len() > MAX_BYTES || change.name.len() > MAX_BYTES {
                continue;
            }
            let minutes = if change.minutes == 0 { MINUTES } else { change.minutes.min(MAX_MINUTES) };
            values.insert(change.name.clone(), (value.clone(), now + minutes * 60_000));
        }
    }

    pub fn values(&self, id: &str, now: u64) -> Values {
        let mut all = self.0.lock().unwrap();
        let Some(values) = all.get_mut(id) else { return Values::new() };
        values.retain(|_, (_, expires)| *expires > now);
        values.clone()
    }

    pub fn clear(&self, id: &str) {
        self.0.lock().unwrap().remove(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(name: &str, value: &str, minutes: u64) -> Change {
        Change { name: name.into(), value: Some(value.into()), minutes }
    }

    #[test]
    fn caduca_y_tiene_topes() {
        let memory = Memory::default();
        memory.apply("a", &[set("k", "v", 0), set("long", "v", 600)], 0);
        assert_eq!(memory.values("a", 15 * 60_000 - 1)["k"].0, "v");
        assert!(!memory.values("a", 15 * 60_000).contains_key("k"));
        assert!(memory.values("a", 60 * 60_000 - 1).contains_key("long"));
        assert!(memory.values("a", 60 * 60_000).is_empty());

        let many: Vec<Change> = (0..9).map(|n| set(&n.to_string(), "v", 1)).chain([set("0", &"x".repeat(4097), 1)]).collect();
        memory.apply("a", &many, 0);
        let found = memory.values("a", 0);
        assert_eq!((found.len(), found.contains_key("8"), found["0"].0.as_str()), (8, false, "v"));
        memory.apply("a", &[Change { name: "0".into(), value: None, minutes: 0 }], 0);
        assert_eq!(memory.values("a", 0).len(), 7);
        assert!(memory.values("b", 0).is_empty());
        memory.clear("a");
        assert!(memory.values("a", 0).is_empty());
    }
}
