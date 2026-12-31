use super::i18n::tr;
use super::{dates, units, Feature, Hint, Item, Outcome};
use crate::platform::clipboard;

/// Límite de la expresión; también acota la recursión de los paréntesis.
const MAX_CHARS: usize = 200;

/// Si lo escrito es una operación, ofrece el resultado. Admite + - * / ^ %, paréntesis y
/// funciones, con coma o punto decimal (sin separador de miles). También porcentajes escritos,
/// bases, unidades, px/rem/em, fechas y horas del mundo.
pub struct Calculator {
    /// Píxeles que mide 1 rem o 1 em.
    pub rem_px: f64,
}

impl Feature for Calculator {
    fn placeholder(&self) -> &'static str {
        tr("Calculate…")
    }

    fn hints(&self) -> Vec<Hint> {
        vec![(tr("Copy"), "↵"), (tr("Close"), "Esc")]
    }

    fn search(&self, query: &str) -> Vec<Item> {
        let text = plain(query);
        let other = convert(query, self.rem_px)
            .or_else(|| percentage(&text))
            .or_else(|| base(&text))
            .or_else(|| units::convert(&text))
            .or_else(|| dates::answer(&text));
        if let Some(item) = other {
            return vec![item];
        }
        evaluate(query)
            .map(|value| {
                let result = format(value);
                Item { glyph: None, done: None,
                    title: result.clone(),
                    id: result,
                    detail: String::new(),
                    code: String::new(), expression: Some(query.trim().replace('*', "×").replace('/', "÷")),
                    icon: None,
                }
            })
            .into_iter()
            .collect()
    }

    fn run(&self, id: &str) -> Outcome {
        if clipboard::write_text(id) {
            Outcome::Close
        } else {
            Outcome::Stay
        }
    }
}

/// `12px` se ofrece en rem; `12rem` y `12em`, en píxeles. En la tarjeta, `detail` lleva
/// los nombres de las dos unidades separados por `|`.
fn convert(query: &str, rem_px: f64) -> Option<Item> {
    let text: String = query.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
    // `rem` antes que `em`, que es su final.
    let (number, unit) = ["px", "rem", "em"].iter().find_map(|&u| Some((text.strip_suffix(u)?, u)))?;
    if !number.ends_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let value: f64 = number.replace(',', ".").parse().ok().filter(|v: &f64| v.is_finite())?;
    let (result, target, from, to) = match unit {
        "px" => (value / rem_px, "rem", tr("Pixel"), "Rem"),
        "rem" => (value * rem_px, "px", "Rem", tr("Pixel")),
        _ => (value * rem_px, "px", "Em", tr("Pixel")),
    };
    let shown = format(result);
    Some(Item { glyph: None, done: None,
        // Se copia con punto decimal, que es lo que entiende CSS.
        id: format!("{}{target}", shown.replace(',', ".")),
        title: format!("{shown}{target}"),
        detail: format!("{from}|{to}"),
        code: String::new(),
        expression: Some(format!("{}{unit}", format(value))),
        icon: None,
    })
}

/// En minúsculas, sin tildes y con un solo espacio entre palabras.
fn plain(query: &str) -> String {
    if query.chars().count() > MAX_CHARS {
        return String::new();
    }
    let lower = query.to_lowercase().replace('á', "a").replace('é', "e").replace('í', "i").replace('ó', "o").replace('ú', "u");
    lower.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// El número con el que empieza y lo que le sigue.
pub(super) fn number(text: &str) -> Option<(f64, &str)> {
    let end = text.char_indices().find(|&(n, c)| !(c.is_ascii_digit() || ".,".contains(c) || (n == 0 && c == '-'))).map_or(text.len(), |(n, _)| n);
    let value = text[..end].replace(',', ".").parse().ok().filter(|v: &f64| v.is_finite())?;
    Some((value, text[end..].trim_start()))
}

fn only_number(text: &str) -> Option<f64> {
    number(text.trim()).filter(|(_, rest)| rest.is_empty()).map(|(value, _)| value)
}

/// Unas seis cifras, que en una conversión sobra con eso.
pub(super) fn short(value: f64) -> Option<String> {
    if !value.is_finite() {
        return None;
    }
    let magnitude = if value == 0.0 { 0 } else { value.abs().log10().floor() as i32 };
    let digits = (5 - magnitude).clamp(4, 12) as usize;
    Some(format(format!("{value:.digits$}").parse().ok()?))
}

/// La tarjeta: lo que se ha entendido, el resultado y lo que copia Enter.
pub(super) fn card(expression: String, title: String, copy: String) -> Item {
    Item { glyph: None, done: None, id: copy, title, detail: String::new(), code: String::new(), expression: Some(expression), icon: None }
}

/// `20% off 80`, `32% de 5` y `750 as % of 3000`.
fn percentage(text: &str) -> Option<Item> {
    let done = |expression: String, value: f64, suffix: &str| {
        let shown = short(value)?;
        Some(card(expression, format!("{shown}{suffix}"), shown))
    };
    if let Some((part, whole)) = [" as % of ", " como % de "].iter().find_map(|word| text.split_once(word)) {
        let (part, whole) = (only_number(part)?, only_number(whole)?);
        return done(text.into(), part / whole * 100.0, "%");
    }
    let (percent, rest) = text.split_once('%')?;
    let (percent, rest) = (only_number(percent)? / 100.0, rest.trim_start());
    let (factor, amount) = ["off ", "menos de "]
        .iter()
        .find_map(|w| Some((1.0 - percent, rest.strip_prefix(w)?)))
        .or_else(|| ["of ", "de "].iter().find_map(|w| Some((percent, rest.strip_prefix(w)?))))?;
    done(text.into(), factor * only_number(amount)?, "")
}

/// `255 to hex`, `0b1010 a dec` y `10 to base 7`.
fn base(text: &str) -> Option<Item> {
    let (from, to) = units::TO.iter().find_map(|to| text.split_once(to))?;
    let radix = match to {
        "hex" | "hexadecimal" => 16,
        "bin" | "binary" | "binario" => 2,
        "oct" | "octal" => 8,
        "dec" | "decimal" => 10,
        _ => to.strip_prefix("base ")?.parse().ok().filter(|n| (2..=36).contains(n))?,
    };
    let (digits, read) = [("0x", 16), ("0b", 2), ("0o", 8)].iter().find_map(|&(p, r)| Some((from.strip_prefix(p)?, r))).unwrap_or((from, 10));
    let mut value = u64::from_str_radix(digits, read).ok()?;
    let mut written = Vec::new();
    loop {
        written.push(char::from_digit((value % radix) as u32, radix as u32)?.to_ascii_uppercase());
        value /= radix;
        if value == 0 {
            break;
        }
    }
    let prefix = match radix { 16 => "0x", 2 => "0b", 8 => "0o", _ => "" };
    let shown = format!("{prefix}{}", written.into_iter().rev().collect::<String>());
    Some(card(from.into(), shown.clone(), shown))
}

/// `None` si no es una operación completa: un número suelto tampoco cuenta.
fn evaluate(text: &str) -> Option<f64> {
    // En una función, los argumentos se separan con «, » o «;»: la coma sola es la decimal.
    let chars: Vec<char> = text.to_lowercase().replace(", ", ";").chars().filter(|c| !c.is_whitespace()).collect();
    let has_operator = chars.iter().skip(1).any(|c| "+-*/^%".contains(*c));
    let has_function = chars.contains(&'(') && chars.iter().any(|c| c.is_ascii_alphabetic());
    if !(has_operator || has_function) || chars.len() > MAX_CHARS {
        return None;
    }
    let mut parser = Parser { chars: &chars, at: 0 };
    let value = parser.sum()?;
    (parser.at == chars.len() && value.is_finite()).then_some(value)
}

struct Parser<'a> {
    chars: &'a [char],
    at: usize,
}

impl Parser<'_> {
    fn eat(&mut self, expected: char) -> bool {
        let found = self.chars.get(self.at) == Some(&expected);
        self.at += found as usize;
        found
    }

    fn sum(&mut self) -> Option<f64> {
        let (mut value, _) = self.product()?;
        loop {
            let sign = if self.eat('+') {
                1.0
            } else if self.eat('-') {
                -1.0
            } else {
                return Some(value);
            };
            let (term, percent) = self.product()?;
            // «200+15%» suma el 15 % de 200.
            value += sign * if percent { value * term } else { term };
        }
    }

    /// El `bool` indica que el término es un porcentaje suelto.
    fn product(&mut self) -> Option<(f64, bool)> {
        let (mut value, mut percent) = self.signed()?;
        loop {
            if self.eat('*') {
                value *= self.signed()?.0;
            } else if self.eat('/') {
                value /= self.signed()?.0;
            } else {
                return Some((value, percent));
            }
            percent = false;
        }
    }

    fn signed(&mut self) -> Option<(f64, bool)> {
        if self.eat('-') {
            let (value, percent) = self.signed()?;
            return Some((-value, percent));
        }
        let mut value = self.atom()?;
        if self.eat('^') {
            value = value.powf(self.signed()?.0);
        }
        let percent = self.eat('%');
        if percent {
            value /= 100.0;
        }
        Some((value, percent))
    }

    fn atom(&mut self) -> Option<f64> {
        if self.eat('(') {
            let value = self.sum()?;
            return self.eat(')').then_some(value);
        }
        if self.chars.get(self.at).is_some_and(char::is_ascii_alphabetic) {
            return self.named();
        }
        let start = self.at;
        while self.chars.get(self.at).is_some_and(|c| c.is_ascii_digit() || ".,".contains(*c)) {
            self.at += 1;
        }
        let number: String = self.chars[start..self.at].iter().collect();
        number.replace(',', ".").parse().ok()
    }

    /// `pi` o una función con sus argumentos.
    fn named(&mut self) -> Option<f64> {
        let start = self.at;
        while self.chars.get(self.at).is_some_and(char::is_ascii_alphabetic) {
            self.at += 1;
        }
        let name: String = self.chars[start..self.at].iter().collect();
        if name == "pi" {
            return Some(std::f64::consts::PI);
        }
        if !self.eat('(') {
            return None;
        }
        let mut args = vec![self.sum()?];
        while self.eat(';') {
            args.push(self.sum()?);
        }
        if !self.eat(')') {
            return None;
        }
        let one = (args.len() == 1).then(|| args[0]);
        match name.as_str() {
            "sqrt" | "raiz" => one.map(f64::sqrt),
            "abs" => one.map(f64::abs),
            "round" => one.map(f64::round),
            "floor" => one.map(f64::floor),
            "ceil" => one.map(f64::ceil),
            "min" => args.into_iter().reduce(f64::min),
            "max" => args.into_iter().reduce(f64::max),
            _ => None,
        }
    }
}

/// Coma decimal y sin los restos del coma flotante (0,1+0,2 = 0,3).
fn format(value: f64) -> String {
    let text = if value != 0.0 && value.abs() < 1e-6 {
        format!("{value:e}")
    } else {
        let fixed = format!("{value:.10}");
        fixed.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    if text == "-0" { "0".into() } else { text.replace('.', ",") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(text: &str) -> Option<String> {
        evaluate(text).map(format)
    }

    #[test]
    fn calcula() {
        for (text, expected) in [
            ("12*3,5", "42"),
            ("2+3*4", "14"),
            ("(2+3)*4", "20"),
            ("-2^2", "-4"),
            ("2^3^2", "512"),
            ("0.1+0.2", "0,3"),
            ("200+15%", "230"),
            ("200*15%", "30"),
            ("10/4", "2,5"),
        ] {
            assert_eq!(result(text).as_deref(), Some(expected), "{text}");
        }
    }

    #[test]
    fn convierte_px_rem_y_em() {
        let converted = |q: &str| convert(q, 16.0).map(|i| (i.title, i.id));
        let pair = |a: &str, b: &str| Some((a.to_string(), b.to_string()));
        assert_eq!(converted("12px"), pair("0,75rem", "0.75rem"));
        assert_eq!(converted("12 REM"), pair("192px", "192px"));
        assert_eq!(converted("1,5em"), pair("24px", "24px"));
        assert_eq!(convert("20px", 10.0).unwrap().title, "2rem");
        for text in ["px", "rem", "system", "12", "12pxx", "a12px", "infpx"] {
            assert_eq!(converted(text), None, "{text}");
        }
    }

    #[test]
    fn funciones_porcentajes_y_bases() {
        for (text, expected) in [("sqrt(625)", "25"), ("max(3, 5, 1)+1", "6"), ("min(3,5)*2", "7"), ("round(2,6)", "3"), ("2*pi", "6,2831853072")] {
            assert_eq!(result(text).as_deref(), Some(expected), "{text}");
        }
        for text in ["sqrt(-1)", "sqrt(1, 2)", "nada(3)", "pi", "sqrt"] {
            assert_eq!(result(text), None, "{text}");
        }
        let shown = |q: &str| Calculator { rem_px: 16.0 }.search(q).pop().map(|i| i.title);
        for (text, expected) in [
            ("20% off 80", "64"),
            ("32% de 5", "1,6"),
            ("750 as % of 3000", "25%"),
            ("255 to hex", "0xFF"),
            ("0b1010 a dec", "10"),
            ("10 to base 7", "13"),
            ("0 en bin", "0b0"),
        ] {
            assert_eq!(shown(text).as_deref(), Some(expected), "{text}");
        }
        for text in ["20% off", "a% of 3", "1,5 to hex", "10 to base 99", "go to dec"] {
            assert_eq!(shown(text), None, "{text}");
        }
    }

    #[test]
    fn ignora_lo_que_no_es_una_operacion() {
        for text in ["", "42", "-5", "chrome", "7-zip", "2+", "(2+3", "1/0", "1,2,3+1"] {
            assert_eq!(result(text), None, "{text}");
        }
        assert_eq!(result(&format!("{}1+1", "(".repeat(5000))), None);
    }
}
