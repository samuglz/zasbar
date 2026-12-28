//! Si Windows está en modo claro para las aplicaciones.

use windows::{core::w, Win32::System::Registry::*};

pub fn system_is_light() -> bool {
    let (mut value, mut size) = (0u32, size_of::<u32>() as u32);
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
        .ok()
        .is_ok()
            && value != 0
    }
}
