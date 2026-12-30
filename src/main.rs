// features/  qué hace cada utilidad (sin Slint ni ventanas)
// platform/  llamadas a Windows (sin Slint)
// ui/*.slint aspecto
// app/       une las tres
#![windows_subsystem = "windows"]

mod app;
mod features;
mod platform;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|a| a == "--extension") {
        // El proceso de una extensión: ni interfaz ni instancia única.
        if let Some(dir) = args.next() {
            features::extensions::host::run(std::path::Path::new(&dir));
        }
        return Ok(());
    }
    app::run()
}
