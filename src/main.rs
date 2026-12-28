// Alt+Shift+Espacio: todo. Alt+Shift+V: atajo directo al portapapeles.
//
// features/  qué hace cada utilidad (sin Slint ni ventanas)
// platform/  llamadas a Windows (sin Slint)
// ui/*.slint aspecto
// app.rs     une las tres
#![windows_subsystem = "windows"]

mod app;
mod features;
mod platform;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    app::run()
}
