//! Atajos globales: registrarlos, soltarlos mientras se graba uno y saber cuál se pulsó.

use crate::features::system::Action;
use global_hotkey::{hotkey::HotKey, GlobalHotKeyManager};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Open,
    Clipboard,
    Emoji,
    Todo,
    Magnifier,
    Picker,
    Colors,
    Tiler,
    /// Un comando de ventanas, por su id.
    Window(&'static str),
    /// Una posición o disposición guardada, por su número.
    Saved(usize),
    System(Action),
}

pub struct Hotkeys {
    manager: GlobalHotKeyManager,
    registered: Vec<(HotKey, Target)>,
    /// Copia para el hilo que recibe las pulsaciones.
    ids: Arc<Mutex<Vec<(u32, Target)>>>,
    /// Los que llevan la tecla Windows: los reconoce el gancho de teclado.
    hooked: Vec<(String, Target)>,
}

impl Hotkeys {
    pub fn new() -> Result<Self, global_hotkey::Error> {
        Ok(Self { manager: GlobalHotKeyManager::new()?, registered: Vec::new(), ids: Arc::default(), hooked: Vec::new() })
    }

    pub fn ids(&self) -> Arc<Mutex<Vec<(u32, Target)>>> {
        self.ids.clone()
    }

    pub fn hooked(&self, shortcut: &str) -> Option<Target> {
        self.hooked.iter().find(|(text, _)| text == shortcut).map(|(_, t)| *t)
    }

    pub fn suspend(&mut self) {
        self.hooked.clear();
        for (key, _) in self.registered.drain(..) {
            let _ = self.manager.unregister(key);
        }
        self.ids.lock().unwrap().clear();
    }

    /// Sustituye los atajos. Devuelve los que no se pudieron registrar.
    pub fn apply(&mut self, wanted: &[(Target, &str)]) -> Vec<Target> {
        self.suspend();
        let mut failed = Vec::new();
        for &(target, text) in wanted.iter().filter(|(_, text)| !text.is_empty()) {
            if text.split('+').any(|part| part == "Super") {
                self.hooked.push((text.into(), target));
                continue;
            }
            match text.parse::<HotKey>() {
                Ok(key) if self.manager.register(key).is_ok() => {
                    self.registered.push((key, target));
                    self.ids.lock().unwrap().push((key.id(), target));
                }
                _ => failed.push(target),
            }
        }
        failed
    }
}
