use windows::Win32::Globalization::GetUserDefaultUILanguage;

/// Código del idioma en que está Windows, entre los que conocemos.
pub fn ui_language() -> &'static str {
    const SPANISH: u16 = 0x0A;
    match unsafe { GetUserDefaultUILanguage() } & 0x3FF {
        SPANISH => "es",
        _ => "en",
    }
}
