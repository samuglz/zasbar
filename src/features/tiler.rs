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

/// Lo que se deja libre, en píxeles: con el borde de la pantalla y entre dos ventanas.
#[derive(Clone, Copy, Default)]
pub struct Gaps {
    pub screen: i32,
    pub window: i32,
}

impl Gaps {
    /// De puntos lógicos a los píxeles de un monitor.
    pub fn scaled(screen: u8, window: u8, dpi: u32) -> Self {
        let pixels = |points: u8| (u32::from(points) * dpi / 96) as i32;
        Self { screen: pixels(screen), window: pixels(window) }
    }
}

/// Los márgenes que se pueden elegir, en puntos lógicos.
pub const GAPS: [u8; 7] = [0, 4, 8, 12, 16, 24, 32];

#[derive(Clone, Copy)]
pub enum Place {
    At(Part),
    /// Lo que no es un sitio fijo: `maximize`, `almost`, `center`, `next`, `previous` y `undo`.
    Do,
}

/// Una posición con nombre, para el buscador y los atajos directos.
pub struct Command {
    pub id: &'static str,
    /// En inglés; se traduce al usarlo.
    pub name: &'static str,
    pub place: Place,
}

const fn at(id: &'static str, name: &'static str, part: Part) -> Command {
    Command { id, name, place: Place::At(part) }
}

const fn does(id: &'static str, name: &'static str) -> Command {
    Command { id, name, place: Place::Do }
}

pub const COMMANDS: [Command; 20] = [
    at("left-half", "Left Half", [0.0, 0.0, HALF, 1.0]),
    at("right-half", "Right Half", [HALF, 0.0, HALF, 1.0]),
    at("top-half", "Top Half", [0.0, 0.0, 1.0, HALF]),
    at("bottom-half", "Bottom Half", [0.0, HALF, 1.0, HALF]),
    at("top-left", "Top Left Quarter", [0.0, 0.0, HALF, HALF]),
    at("top-right", "Top Right Quarter", [HALF, 0.0, HALF, HALF]),
    at("bottom-left", "Bottom Left Quarter", [0.0, HALF, HALF, HALF]),
    at("bottom-right", "Bottom Right Quarter", [HALF, HALF, HALF, HALF]),
    at("first-third", "First Third", [0.0, 0.0, THIRD, 1.0]),
    at("center-third", "Center Third", [THIRD, 0.0, THIRD, 1.0]),
    at("last-third", "Last Third", [TWO, 0.0, THIRD, 1.0]),
    at("first-two-thirds", "First Two Thirds", [0.0, 0.0, TWO, 1.0]),
    at("last-two-thirds", "Last Two Thirds", [THIRD, 0.0, TWO, 1.0]),
    at("center-half", "Center Half", [0.25, 0.0, HALF, 1.0]),
    does("maximize", "Maximize Window"),
    does("almost", "Almost Maximize"),
    does("center", "Center Window"),
    does("next", "Next Screen"),
    does("previous", "Previous Screen"),
    does("undo", "Restore Window"),
];

/// Dónde deja la ventana un comando; `None` si no depende solo de la zona (otro monitor, deshacer).
pub fn placed(id: &str, current: Rect, area: &Area, gaps: Gaps) -> Option<Rect> {
    let command = COMMANDS.iter().find(|c| c.id == id)?;
    match command.place {
        Place::At(part) => Some(rect(part, area, gaps)),
        Place::Do => match id {
            "maximize" => Some(full(area)),
            "almost" => Some(rect(ALMOST, area, Gaps::default())),
            "center" => Some(centered(current, area)),
            _ => None,
        },
    }
}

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

/// Los bordes se redondean por separado para que dos vecinas no dejen hueco. El margen entre
/// ventanas se reparte entre las dos.
pub fn rect(part: Part, area: &Area, gaps: Gaps) -> Rect {
    let edge = |from: i32, size: i32, at: f64| from + (size as f64 * at).round() as i32;
    let near = |at: f64| if at < 0.001 { gaps.screen } else { gaps.window / 2 };
    let far = |at: f64| if at > 0.999 { gaps.screen } else { gaps.window - gaps.window / 2 };
    let (end_x, end_y) = (part[0] + part[2], part[1] + part[3]);
    let left = edge(area.left, area.width, part[0]) + near(part[0]);
    let top = edge(area.top, area.height, part[1]) + near(part[1]);
    Rect {
        left,
        top,
        width: edge(area.left, area.width, end_x) - far(end_x) - left,
        height: edge(area.top, area.height, end_y) - far(end_y) - top,
    }
}

/// La zona útil sin el margen de la pantalla.
fn within(area: &Area, gap: i32) -> Area {
    Area { left: area.left + gap, top: area.top + gap, width: area.width - 2 * gap, height: area.height - 2 * gap, ..*area }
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
    rect(FULL, area, Gaps::default())
}

/// Dónde queda la ventana que está en `current` al pulsar `key`.
pub fn target(key: &str, current: Rect, area: &Area, gaps: Gaps) -> Option<Rect> {
    let inner = within(area, gaps.screen);
    let step = (area.width / 10, area.height / 10);
    let resize = |sign: i32| {
        let width = (current.width + sign * step.0).max(step.0 * 2);
        let height = (current.height + sign * step.1).max(step.1 * 2);
        inside(Rect { left: current.left - (width - current.width) / 2, top: current.top - (height - current.height) / 2, width, height }, &inner)
    };
    let pushed = |left: i32, top: i32| inside(Rect { left, top, ..current }, &inner);
    Some(match key {
        "s" => {
            let mut list = vec![centered(current, area)];
            list.extend([HALF, THIRD, TWO, 0.75].map(|w| rect([(1.0 - w) / 2.0, 0.0, w, 1.0], area, gaps)));
            return cycle(&list, current);
        }
        "max" if same(current, full(area)) => rect(ALMOST, area, Gaps::default()),
        "max" => full(area),
        "width" => inside(Rect { left: inner.left, width: inner.width, ..current }, &inner),
        "height" => inside(Rect { top: inner.top, height: inner.height, ..current }, &inner),
        "grow" => resize(1),
        "shrink" => resize(-1),
        "left" => pushed(inner.left, current.top),
        "right" => pushed(inner.left + inner.width, current.top),
        "up" => pushed(current.left, inner.top),
        "down" => pushed(current.left, inner.top + inner.height),
        _ => return cycle(&parts(key).into_iter().map(|p| rect(p, area, gaps)).collect::<Vec<_>>(), current),
    })
}

/// Una casilla de la rejilla de dibujo, o el rectángulo entre dos.
pub fn drawn(from: (i32, i32), to: (i32, i32), columns: i32, rows: i32, area: &Area, gaps: Gaps) -> Rect {
    let (x0, x1) = (from.0.min(to.0).max(0), from.0.max(to.0).min(columns - 1));
    let (y0, y1) = (from.1.min(to.1).max(0), from.1.max(to.1).min(rows - 1));
    let part = [x0 as f64 / columns as f64, y0 as f64 / rows as f64, (x1 - x0 + 1) as f64 / columns as f64, (y1 - y0 + 1) as f64 / rows as f64];
    rect(part, area, gaps)
}

/// Si la ventana se ha quedado mayor que lo pedido: cada programa fija su tamaño mínimo.
pub fn too_big(asked: Rect, got: Rect) -> bool {
    got.width > asked.width + 4 || got.height > asked.height + 4
}

/// El mismo sitio, en proporción, en otro monitor.
pub fn transfer(r: Rect, from: &Area, to: &Area) -> Rect {
    let part = fraction(r, from).map(f64::from);
    inside(rect(part, to, Gaps::default()), to)
}

/// Para dibujarlo: qué trozo de la zona ocupa.
pub fn fraction(r: Rect, area: &Area) -> [f32; 4] {
    let (w, h) = (area.width.max(1) as f32, area.height.max(1) as f32);
    [(r.left - area.left) as f32 / w, (r.top - area.top) as f32 / h, r.width as f32 / w, r.height as f32 / h]
}

/// La ventana que toca al avanzar o retroceder en una lista de `count`, dando la vuelta. Sin
/// ninguna elegida se empieza por un extremo.
pub fn step(current: Option<usize>, count: usize, forward: bool) -> Option<usize> {
    let last = count.checked_sub(1)?;
    Some(match current {
        None => if forward { 0 } else { last },
        Some(n) => (n + if forward { 1 } else { last }) % count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorre_las_ventanas_dando_la_vuelta() {
        assert_eq!(step(Some(0), 3, true), Some(1));
        assert_eq!(step(Some(2), 3, true), Some(0));
        assert_eq!(step(Some(0), 3, false), Some(2));
        assert_eq!(step(None, 3, true), Some(0));
        assert_eq!(step(None, 3, false), Some(2));
        assert_eq!(step(Some(0), 0, true), None);
    }

    const AREA: Area = Area { left: 0, top: 0, width: 1200, height: 800, middle: 400, dpi: 96 };

    const NONE: Gaps = Gaps { screen: 0, window: 0 };

    fn r(left: i32, top: i32, width: i32, height: i32) -> Rect {
        Rect { left, top, width, height }
    }

    #[test]
    fn repetir_cambia_el_tamano() {
        let mut at = r(100, 100, 500, 300);
        let mut widths = Vec::new();
        for _ in 0..6 {
            at = target("a", at, &AREA, NONE).unwrap();
            widths.push(at.width);
        }
        assert_eq!(widths, [600, 400, 800, 300, 900, 600]);
        assert_eq!(target("c", at, &AREA, NONE).unwrap(), r(600, 400, 600, 400));
        assert_eq!(target("x", at, &AREA, NONE).unwrap(), r(0, 400, 1200, 400));
    }

    #[test]
    fn centrar_y_luego_cambiar_de_tamano() {
        let mut at = r(0, 0, 500, 300);
        let mut seen = Vec::new();
        for _ in 0..6 {
            at = target("s", at, &AREA, NONE).unwrap();
            seen.push((at.left, at.width));
        }
        assert_eq!(seen, [(350, 500), (300, 600), (400, 400), (200, 800), (150, 900), (300, 600)]);
    }

    #[test]
    fn maximizar_mover_y_cambiar_sin_salirse() {
        assert_eq!(target("max", r(0, 0, 10, 10), &AREA, NONE).unwrap(), full(&AREA));
        assert_eq!(target("max", full(&AREA), &AREA, NONE).unwrap(), r(60, 40, 1080, 720));
        assert_eq!(target("right", r(10, 20, 500, 300), &AREA, NONE).unwrap(), r(700, 20, 500, 300));
        assert_eq!(target("grow", full(&AREA), &AREA, NONE).unwrap(), full(&AREA));
        assert_eq!(target("shrink", full(&AREA), &AREA, NONE).unwrap(), r(60, 40, 1080, 720));
        assert_eq!(target("nada", full(&AREA), &AREA, NONE), None);
        assert_eq!(drawn((3, 1), (1, 0), 6, 4, &AREA, NONE), r(200, 0, 600, 400));
        // La ventana con ancho o alto mínimos se queda mayor que lo pedido; un píxel de redondeo, no.
        assert!(too_big(r(0, 0, 120, 800), r(0, 0, 600, 800)));
        assert!(too_big(r(0, 0, 600, 100), r(0, 0, 600, 300)));
        assert!(!too_big(r(0, 0, 600, 400), r(0, 0, 601, 399)));
        let other = Area { left: -1920, width: 1920, height: 1040, ..AREA };
        assert_eq!(transfer(r(600, 0, 600, 800), &AREA, &other), r(-960, 0, 960, 1040));
    }

    #[test]
    fn comandos_y_margenes() {
        let gaps = Gaps { screen: 10, window: 6 };
        let none = r(0, 0, 100, 100);
        assert_eq!(placed("left-half", none, &AREA, gaps).unwrap(), r(10, 10, 587, 780));
        assert_eq!(placed("right-half", none, &AREA, gaps).unwrap(), r(603, 10, 587, 780));
        assert_eq!(placed("maximize", none, &AREA, gaps).unwrap(), full(&AREA));
        assert_eq!(placed("next", none, &AREA, gaps), None);
        assert_eq!(target("right", none, &AREA, gaps).unwrap().left, 1090);
        // Repetir sigue cambiando de tamaño con márgenes puestos.
        let half = target("a", none, &AREA, gaps).unwrap();
        assert!(target("a", half, &AREA, gaps).unwrap().width < half.width);
        let mut ids: Vec<_> = COMMANDS.iter().map(|c| c.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), COMMANDS.len());
    }
}
