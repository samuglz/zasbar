//! El icono que trae una extensión: un archivo de un tercero que luego pinta Zasbar.

use std::{fs, path::Path};

const MAX_FILE: u64 = 64 * 1024;
const MAX_SIDE: u32 = 128;
// Una captura se pinta entera: estos límites son la memoria que ocupa.
pub const MAX_SHOT: u64 = 500 * 1024;
const SHOT: (u32, u32) = (1000, 625);

/// Si se puede pintar sin riesgo.
pub fn valid(path: &Path) -> bool {
    let small = path.metadata().is_ok_and(|m| m.len() <= MAX_FILE);
    let Some(bytes) = small.then(|| fs::read(path).ok()).flatten() else { return false };
    match path.extension().and_then(|e| e.to_str()) {
        Some("svg") => std::str::from_utf8(&bytes).is_ok_and(self_contained),
        Some("png") => fits(&bytes, (MAX_SIDE, MAX_SIDE)),
        _ => false,
    }
}

/// Una captura de la ficha de la tienda.
pub fn screenshot(path: &Path) -> bool {
    let small = path.metadata().is_ok_and(|m| m.len() <= MAX_SHOT);
    path.extension().is_some_and(|e| e == "png") && small && fs::read(path).is_ok_and(|bytes| fits(&bytes, SHOT))
}

fn fits(png: &[u8], (width, height): (u32, u32)) -> bool {
    let side = |at: usize| png.get(at..at + 4).and_then(|b| b.try_into().ok()).map(u32::from_be_bytes);
    png.starts_with(b"\x89PNG\r\n\x1a\n") && png.get(12..16) == Some(b"IHDR") && [(16, width), (20, height)].into_iter().all(|(at, max)| side(at).is_some_and(|n| (1..=max).contains(&n)))
}

/// Un SVG que no abre archivos del equipo (el lector lo haría) ni puede multiplicarse al pintarlo.
fn self_contained(svg: &str) -> bool {
    let element = |tag: &str| {
        let name = tag.split(|c: char| c.is_whitespace() || c == '/' || c == '>').next().unwrap_or_default();
        matches!(name.rsplit(':').next(), Some("image" | "use" | "marker" | "pattern"))
    };
    let outside = |after: &str| {
        let value = after.trim_start().strip_prefix('=').map(str::trim_start);
        !value.and_then(|v| v.strip_prefix(['"', '\''])).is_some_and(|v| v.starts_with('#'))
    };
    !svg.contains("<!DOCTYPE") && !svg.contains("<!ENTITY") && !svg.split('<').skip(1).any(element) && !svg.split("href").skip(1).any(outside)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(name: &str, bytes: &[u8]) -> bool {
        let file = std::env::temp_dir().join(format!("zasbar-icono-{}-{name}", std::process::id()));
        fs::write(&file, bytes).unwrap();
        let ok = valid(&file);
        fs::remove_file(&file).unwrap();
        ok
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        [b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".as_slice(), &width.to_be_bytes(), &height.to_be_bytes()].concat()
    }

    #[test]
    fn rechaza_iconos_peligrosos_o_grandes() {
        assert!(check("a.svg", br##"<?xml version="1.0"?><!-- ok --><svg><path id="a"/><g href="#a"/></svg>"##));
        assert!(check("b.png", &png(128, 128)));
        assert!(!check("c.png", &png(129, 1)));
        assert!(!check("d.png", b"<svg/>"));
        assert!(!check("e.svg", format!("<svg>{}</svg>", " ".repeat(65 * 1024)).as_bytes()));
        for (n, bad) in ["<svg><image/></svg>", "<svg><svg:image/></svg>", "<svg><use href=\"#a\"/></svg>", "<!DOCTYPE svg><svg/>",
            "<svg><a href=\"a.png\"/></svg>", "<svg><marker id=\"a\"/></svg>", "<svg><pattern id=\"a\"/></svg>", "<svg><a xlink:href = 'data:x'/></svg>", "<svg><a href/></svg>"]
        .iter()
        .enumerate()
        {
            assert!(!check(&format!("{n}.svg"), bad.as_bytes()), "{bad}");
        }
        assert!(!check("f.svg", &[0x1f, 0x8b, 0x08, 0x00]));
        assert!(!check("g.ico", &png(16, 16)));
    }

    #[test]
    fn limita_las_capturas() {
        let shot = |name: &str, bytes: &[u8]| {
            let file = std::env::temp_dir().join(format!("zasbar-captura-{}-{name}", std::process::id()));
            fs::write(&file, bytes).unwrap();
            let ok = screenshot(&file);
            fs::remove_file(&file).unwrap();
            ok
        };
        assert!(shot("a.png", &png(1000, 625)));
        assert!(!shot("b.png", &png(1001, 625)));
        assert!(!shot("c.png", &png(1000, 626)));
        assert!(!shot("d.png", &[png(10, 10), vec![0; 500 * 1024]].concat()));
        assert!(!shot("e.svg", b"<svg/>"));
    }
}
