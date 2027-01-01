//! Los dos temas de `ui/theme.slint` tienen que poderse leer (WCAG AA).

use std::collections::HashMap;

/// Rojo, verde, azul y opacidad.
fn rgba(hex: &str) -> [f64; 4] {
    let byte = |n: usize| hex.get(n..n + 2).map_or(255, |h| u8::from_str_radix(h, 16).unwrap()) as f64 / 255.0;
    [byte(0), byte(2), byte(4), byte(6)]
}

fn over(top: [f64; 4], back: [f64; 4]) -> [f64; 4] {
    let mix = |n: usize| top[n] * top[3] + back[n] * (1.0 - top[3]);
    [mix(0), mix(1), mix(2), 1.0]
}

fn ratio(a: [f64; 4], b: [f64; 4]) -> f64 {
    let light = |c: [f64; 4]| {
        let l = |v: f64| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * l(c[0]) + 0.7152 * l(c[1]) + 0.0722 * l(c[2])
    };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Los colores de `name: light ? #claro : #oscuro;`, del tema que se pida.
fn theme(light: bool) -> HashMap<&'static str, [f64; 4]> {
    include_str!("../ui/theme.slint")
        .lines()
        .filter_map(|line| {
            let (name, value) = line.trim().strip_prefix("out property <color> ")?.split_once(": light ? #")?;
            let (yes, no) = value.strip_suffix(';')?.split_once(" : #")?;
            Some((name, rgba(if light { yes } else { no })))
        })
        .collect()
}

#[test]
fn los_dos_temas_se_leen() {
    for light in [false, true] {
        let t = theme(light);
        assert_eq!(t.len(), 13, "colores sin las dos versiones");
        let background = t["background"];
        let selected = over(t["selected"], background);
        // Fondo, ratón encima, fila elegida y recuadro dentro de la fila elegida.
        let backs = [background, over(t["hover"], background), selected, over(t["selected"], selected)];
        for name in ["text", "muted", "warning", "danger-text", "link"] {
            for (n, back) in backs.into_iter().enumerate() {
                let r = ratio(t[name], back);
                assert!(r >= 4.5, "claro={light}: {name} sobre el fondo {n} da {r:.2}");
            }
        }
        // El borde de una caja, contra la ventana y contra su propio relleno.
        for back in [background, over(t["hover"], background)] {
            let r = ratio(t["outline"], back);
            assert!(r >= 3.0, "claro={light}: el borde de las cajas da {r:.2}");
        }
        assert!(ratio(rgba("ffffff"), t["accent"]) >= 4.5, "claro={light}: blanco sobre acento");
        assert!(ratio(t["accent"], background) >= 3.0, "claro={light}: acento sobre fondo");
        assert!(ratio(rgba("ffffff"), t["danger"]) >= 4.5, "claro={light}: blanco sobre peligro");
        assert!(ratio(t["danger"], background) >= 3.0, "claro={light}: peligro sobre fondo");
    }
}
