//! Si Windows está en modo claro para las aplicaciones.

use windows::{
    core::w,
    Win32::{
        Foundation::{LPARAM, WPARAM},
        System::Registry::*,
        UI::WindowsAndMessaging::{SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE},
    },
};

const PERSONALIZE: windows::core::PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");

/// Cambia Windows y las apps entre claro y oscuro. Devuelve si ha quedado en claro.
pub fn toggle_theme() -> Option<bool> {
    let light = !system_is_light();
    let value = u32::from(light);
    for name in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] {
        unsafe {
            RegSetKeyValueW(HKEY_CURRENT_USER, PERSONALIZE, name, REG_DWORD.0, Some((&raw const value).cast()), size_of::<u32>() as u32)
                .ok()
                .ok()?;
        }
    }
    // Para que las ventanas abiertas se enteren; en otro hilo, que una colgada no frene la interfaz.
    std::thread::spawn(|| unsafe {
        let area = w!("ImmersiveColorSet");
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(area.as_ptr() as isize), SMTO_ABORTIFHUNG, 200, None);
    });
    Some(light)
}

pub fn system_is_light() -> bool {
    let (mut value, mut size) = (0u32, size_of::<u32>() as u32);
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PERSONALIZE,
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
