//! Dónde va una ventana según la tecla pulsada. Las teclas dicen el sitio; repetirlas, el tamaño.

use crate::platform::{arrange::Rect, screen::Area};

/// Trozo de la zona útil: x, y, ancho y alto, de 0 a 1.
type Part = [f64; 4];

const HALF: f64 = 1.0 / 2.0;
const THIRD: f64 = 1.0 / 3.0;
const TWO: f64 = 2.0 / 3.0;
const FULL: Part = [0.0, 0.0, 1.0, 1.0];
const ALMOST: Part = [0.05, 0.05, 0.9, 0.9];
/// Los píxeles que una ventana puede desviarse y seguir contando como colocada.
const SLACK: i32 = 8;

/// Las teclas del panel, en el orden en que se dibujan.
pub const SPOTS: [&str; 9] = ["q", "w", "e", "a", "s", "d", "z", "x", "c"];

/// Los tamaños por los que pasa una tecla.
fn parts(key: &str) -> Vec<Part> {
    let side = |right: bool| {
        [HALF, THIRD, TWO, 0.25, 0.75].map(|w| [if right { 1.0 - w } else { 0.0 }, 0.0, w, 1.0]).to_vec()
    };
    let row = |bottom: bool| {
        let y = |h: f64| if bottom { 1.0 - h } else { 0.0 };
        let mut list = [HALF, THIRD, TWO, 0.75].map(|h| [0.0, y(h), 1.0, h]).to_vec();
        // Sexto y dos tercios del centro.
        list.extend([THIRD, TWO].map(|w| [(1.0 - w) / 2.0, y(HALF), w, HALF]));
        list
    };
    let corner = |right: bool, bottom: bool| {
        [HALF, THIRD, TWO].map(|w| [if right { 1.0 - w } else { 0.0 }, if bottom { HALF } else { 0.0 }, w, HALF]).to_vec()
    };
    match key {
        "a" => side(false),
        "d" => side(true),
        "w" => row(false),
        "x" => row(true),
        "q" => corner(false, false),
        "e" => corner(true, false),
        "z" => corner(false, true),
        "c" => corner(true, true),
        _ => Vec::new(),
    }
}

/// Los bordes se redondean por separado para que dos vecinas no dejen hueco.
fn rect(part: Part, area: &Area) -> Rect {
    let edge = |from: i32, size: i32, at: f64| from + (size as f64 * at).round() as i32;
    let (left, top) = (edge(area.left, area.width, part[0]), edge(area.top, area.height, part[1]));
    Rect {
        left,
        top,
        width: edge(area.left, area.width, part[0] + part[2]) - left,
        height: edge(area.top, area.height, part[1] + part[3]) - top,
    }
}

fn same(a: Rect, b: Rect) -> bool {
    let near = |x: i32, y: i32| (x - y).abs() <= SLACK;
    near(a.left, b.left) && near(a.top, b.top) && near(a.width, b.width) && near(a.height, b.height)
}

/// Mete la ventana en la zona, encogiéndola si no cabe.
fn inside(r: Rect, area: &Area) -> Rect {
    let (width, height) = (r.width.min(area.width), r.height.min(area.height));
    Rect {
        left: r.left.clamp(area.left, area.left + area.width - width),
        top: r.top.clamp(area.top, area.top + area.height - height),
        width,
        height,
    }
}

/// Mismo tamaño, en el centro.
fn centered(r: Rect, area: &Area) -> Rect {
    let r = inside(r, area);
    Rect { left: area.left + (area.width - r.width) / 2, top: area.top + (area.height - r.height) / 2, ..r }
}

/// Si la ventana ya está en uno de la lista, el siguiente que la mueva; si no, el primero.
fn cycle(list: &[Rect], current: Rect) -> Option<Rect> {
    // Desde el final: centrar sin más (el primero) puede coincidir con uno de los tamaños.
    match list.iter().rposition(|&r| same(r, current)) {
        None => list.first().copied(),
        Some(i) => (1..list.len()).map(|n| list[(i + n) % list.len()]).find(|&r| !same(r, current)),
    }
}

/// Toda la zona útil.
pub fn full(area: &Area) -> Rect {
    rect(FULL, area)
}

/// Dónde queda la ventana que está en `current` al pulsar `key`.
pub fn target(key: &str, current: Rect, area: &Area) -> Option<Rect> {
    let step = (area.width / 10, area.height / 10);
    let resize = |sign: i32| {
        let width = (current.width + sign * step.0).max(step.0 * 2);
        let height = (current.height + sign * step.1).max(step.1 * 2);
        inside(Rect { left: current.left - (width - current.width) / 2, top: current.top - (height - current.height) / 2, width, height }, area)
    };
    let pushed = |left: i32, top: i32| inside(Rect { left, top, ..current }, area);
    Some(match key {
        "s" => {
            let mut list = vec![centered(current, area)];
            list.extend([HALF, THIRD, TWO, 0.75].map(|w| rect([(1.0 - w) / 2.0, 0.0, w, 1.0], area)));
            return cycle(&list, current);
        }
        "max" if same(current, full(area)) => rect(ALMOST, area),
        "max" => full(area),
        "width" => inside(Rect { left: area.left, width: area.width, ..current }, area),
        "height" => inside(Rect { top: area.top, height: area.height, ..current }, area),
        "grow" => resize(1),
        "shrink" => resize(-1),
        "left" => pushed(area.left, current.top),
        "right" => pushed(area.left + area.width, current.top),
        "up" => pushed(current.left, area.top),
        "down" => pushed(current.left, area.top + area.height),
        _ => return cycle(&parts(key).into_iter().map(|p| rect(p, area)).collect::<Vec<_>>(), current),
    })
}

/// Una casilla de la rejilla de dibujo, o el rectángulo entre dos.
pub fn drawn(from: (i32, i32), to: (i32, i32), columns: i32, rows: i32, area: &Area) -> Rect {
    let (x0, x1) = (from.0.min(to.0).max(0), from.0.max(to.0).min(columns - 1));
    let (y0, y1) = (from.1.min(to.1).max(0), from.1.max(to.1).min(rows - 1));
    let part = [x0 as f64 / columns as f64, y0 as f64 / rows as f64, (x1 - x0 + 1) as f64 / columns as f64, (y1 - y0 + 1) as f64 / rows as f64];
    rect(part, area)
}

/// El mismo sitio, en proporción, en otro monitor.
pub fn transfer(r: Rect, from: &Area, to: &Area) -> Rect {
    let part = fraction(r, from).map(f64::from);
    inside(rect(part, to), to)
}

/// Para dibujarlo: qué trozo de la zona ocupa.
pub fn fraction(r: Rect, area: &Area) -> [f32; 4] {
    let (w, h) = (area.width.max(1) as f32, area.height.max(1) as f32);
    [(r.left - area.left) as f32 / w, (r.top - area.top) as f32 / h, r.width as f32 / w, r.height as f32 / h]
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Area = Area { left: 0, top: 0, width: 1200, height: 800, middle: 400, dpi: 96 };

    fn r(left: i32, top: i32, width: i32, height: i32) -> Rect {
        Rect { left, top, width, height }
    }

    #[test]
    fn repetir_cambia_el_tamano() {
        let mut at = r(100, 100, 500, 300);
        let mut widths = Vec::new();
        for _ in 0..6 {
            at = target("a", at, &AREA).unwrap();
            widths.push(at.width);
        }
        assert_eq!(widths, [600, 400, 800, 300, 900, 600]);
        assert_eq!(target("c", at, &AREA).unwrap(), r(600, 400, 600, 400));
        assert_eq!(target("x", at, &AREA).unwrap(), r(0, 400, 1200, 400));
    }

    #[test]
    fn centrar_y_luego_cambiar_de_tamano() {
        let mut at = r(0, 0, 500, 300);
        let mut seen = Vec::new();
        for _ in 0..6 {
            at = target("s", at, &AREA).unwrap();
            seen.push((at.left, at.width));
        }
        assert_eq!(seen, [(350, 500), (300, 600), (400, 400), (200, 800), (150, 900), (300, 600)]);
    }

    #[test]
    fn maximizar_mover_y_cambiar_sin_salirse() {
        assert_eq!(target("max", r(0, 0, 10, 10), &AREA).unwrap(), full(&AREA));
        assert_eq!(target("max", full(&AREA), &AREA).unwrap(), r(60, 40, 1080, 720));
        assert_eq!(target("right", r(10, 20, 500, 300), &AREA).unwrap(), r(700, 20, 500, 300));
        assert_eq!(target("grow", full(&AREA), &AREA).unwrap(), full(&AREA));
        assert_eq!(target("shrink", full(&AREA), &AREA).unwrap(), r(60, 40, 1080, 720));
        assert_eq!(target("nada", full(&AREA), &AREA), None);
        assert_eq!(drawn((3, 1), (1, 0), 6, 4, &AREA), r(200, 0, 600, 400));
        let other = Area { left: -1920, width: 1920, height: 1040, ..AREA };
        assert_eq!(transfer(r(600, 0, 600, 800), &AREA, &other), r(-960, 0, 960, 1040));
    }
}
