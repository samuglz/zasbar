use windows::Win32::Globalization::GetUserDefaultUILanguage;

/// Código del idioma en que está Windows, entre los que conocemos.
pub fn ui_language() -> &'static str {
    const SPANISH: u16 = 0x0A;
    match unsafe { GetUserDefaultUILanguage() } & 0x3FF {
        SPANISH => "es",
        _ => "en",
    }
}

/// Hoy en la hora del equipo: año, mes y día.
pub fn today() -> (i32, u32, u32) {
    // SAFETY: GetLocalTime no tiene parámetros ni puede fallar.
    let now = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    (now.wYear.into(), now.wMonth.into(), now.wDay.into())
}
