use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, VIRTUAL_KEY,
};

// Las teclas multimedia.
pub const NEXT_TRACK: u16 = 0xB0;
pub const PREVIOUS_TRACK: u16 = 0xB1;
pub const PLAY_PAUSE: u16 = 0xB3;
pub const VOLUME_DOWN: u16 = 0xAE;
pub const VOLUME_UP: u16 = 0xAF;

/// Pulsa y suelta una tecla multimedia.
pub fn tap(key: u16) {
    let event = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(key), dwFlags: flags, ..Default::default() } },
    };
    let inputs = [event(KEYEVENTF_EXTENDEDKEY), event(KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP)];
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
}

/// Ctrl, Alt, Shift y Win: cuáles no están pulsadas físicamente ahora mismo.
pub fn modifiers_up() -> [bool; 4] {
    let up = |vk: u16| unsafe { GetAsyncKeyState(vk.into()) >= 0 };
    [up(0x11), up(0x12), up(0x10), up(0x5B) && up(0x5C)]
}

/// Lo que está pulsado ahora mismo, para grabar un atajo sea cual sea la distribución.
#[derive(Default)]
pub struct Chord {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// Nombre de la tecla que no es modificadora, si hay alguna.
    pub key: Option<String>,
}

impl Chord {
    /// Como se guarda un atajo: `Ctrl+Alt+Shift+Super+Tecla`.
    pub fn text(&self) -> String {
        let mut parts: Vec<&str> = [(self.ctrl, "Ctrl"), (self.alt, "Alt"), (self.shift, "Shift"), (self.win, "Super")]
            .into_iter()
            .filter_map(|(on, name)| on.then_some(name))
            .collect();
        parts.extend(self.key.as_deref());
        parts.join("+")
    }
}

/// Nombre de una tecla que puede formar un atajo.
pub fn name(vk: u16) -> Option<String> {
    Some(match vk {
        0x30..=0x39 | 0x41..=0x5A => char::from(vk as u8).to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0x20 => "Space".into(),
        0x08 => "Backspace".into(),
        0xBB => "Equal".into(),
        0xBC => "Comma".into(),
        0xBD => "Minus".into(),
        0xBE => "Period".into(),
        _ => return None,
    })
}

fn down(vk: u16) -> bool {
    unsafe { GetKeyState(vk.into()) < 0 }
}

pub fn pressed() -> Chord {
    Chord {
        ctrl: down(0x11),
        alt: down(0x12),
        shift: down(0x10),
        win: down(0x5B) || down(0x5C),
        key: (0x08..=0xBE).filter(|&vk| down(vk)).find_map(name),
    }
}