//! Las formas de escribir un color, para el panel Selector de color. Es un panel, no una lista:
//! aquí solo están sus cuentas.

/// HEX, RGBA, HSL y CMYK de un color dado por tono (0 a 360), saturación, brillo y opacidad
/// (0 a 1). La opacidad solo se escribe en HEX y HSL si no es total; CMYK no la tiene.
pub fn formats(hue: f32, saturation: f32, value: f32, alpha: f32) -> [String; 4] {
    let rgb = rgb(hue, saturation, value);
    let [r, g, b] = rgb.map(|c| (c * 255.0).round() as u8);
    let alpha = (alpha.clamp(0.0, 1.0) * 100.0).round() / 100.0;
    let solid = alpha >= 1.0;

    let mut hex = format!("#{r:02X}{g:02X}{b:02X}");
    if !solid {
        hex += &format!("{:02X}", (alpha * 255.0).round() as u8);
    }

    let (max, min) = (rgb.into_iter().fold(0.0, f32::max), rgb.into_iter().fold(1.0, f32::min));
    let lightness = (max + min) / 2.0;
    // Un gris no tiene tono ni saturación.
    let (h, s) = if max - min < 1e-6 { (0.0, 0.0) } else { (hue.rem_euclid(360.0), (max - min) / (1.0 - (2.0 * lightness - 1.0).abs())) };
    let [h, s, l] = [h, s * 100.0, lightness * 100.0].map(|n| n.round() as u32);
    let hsl = if solid { format!("hsl({h}, {s}%, {l}%)") } else { format!("hsla({h}, {s}%, {l}%, {alpha})") };

    let black = 1.0 - max;
    let ink = |c: f32| if max <= 0.0 { 0.0 } else { (max - c) / max };
    let [c, m, y, k] = [ink(rgb[0]), ink(rgb[1]), ink(rgb[2]), black].map(|n| (n * 100.0).round() as u32);

    [hex, format!("rgba({r}, {g}, {b}, {alpha})"), hsl, format!("cmyk({c}%, {m}%, {y}%, {k}%)")]
}

/// De 0 a 1.
fn rgb(hue: f32, saturation: f32, value: f32) -> [f32; 3] {
    let (saturation, value) = (saturation.clamp(0.0, 1.0), value.clamp(0.0, 1.0));
    let chroma = value * saturation;
    let sector = hue.rem_euclid(360.0) / 60.0;
    let second = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
    let [r, g, b] = match sector as u32 {
        0 => [chroma, second, 0.0],
        1 => [second, chroma, 0.0],
        2 => [0.0, chroma, second],
        3 => [0.0, second, chroma],
        4 => [second, 0.0, chroma],
        _ => [chroma, 0.0, second],
    };
    let base = value - chroma;
    [r + base, g + base, b + base]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_color_en_sus_cuatro_formas() {
        let found = formats(214.8387, 155.0 / 213.0, 213.0 / 255.0, 1.0);
        assert_eq!(found, ["#3A7BD5", "rgba(58, 123, 213, 1)", "hsl(215, 65%, 53%)", "cmyk(73%, 42%, 0%, 16%)"]);
    }

    #[test]
    fn con_transparencia_negro_y_la_vuelta_completa() {
        assert_eq!(formats(360.0, 1.0, 1.0, 0.5), ["#FF000080", "rgba(255, 0, 0, 0.5)", "hsla(0, 100%, 50%, 0.5)", "cmyk(0%, 100%, 100%, 0%)"]);
        assert_eq!(formats(120.0, 1.0, 0.0, 1.0), ["#000000", "rgba(0, 0, 0, 1)", "hsl(0, 0%, 0%)", "cmyk(0%, 0%, 0%, 100%)"]);
    }
}
