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
    let first = args.next();
    if first.as_ref().is_some_and(|a| a == "--check") {
        // Para la tienda: solo se ve si la salida se recoge, porque Zasbar no tiene consola.
        let (report, ok) = features::extensions::check::run(args.next().as_deref().unwrap_or_default().as_ref());
        println!("{report:#}");
        std::process::exit(if ok { 0 } else { 1 });
    }
    if first.as_ref().is_some_and(|a| a == "--mcp") {
        // El conector de Claude Code: tampoco es la instancia única.
        features::connector::run();
        return Ok(());
    }
    if first.as_ref().is_some_and(|a| a == "--extension") {
        // El proceso de una extensión: ni interfaz ni instancia única.
        if let Some(dir) = args.next() {
            features::extensions::host::run(std::path::Path::new(&dir));
        }
        return Ok(());
    }
    // Así lo abre el instalador al terminar una actualización.
    app::run(first.is_some_and(|a| a == "--updated"))
}
