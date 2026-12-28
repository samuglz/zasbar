use super::i18n::tr;
use super::{Feature, Hint, Item, Outcome};
use crate::platform::clipboard;

/// Límite de la expresión; también acota la recursión de los paréntesis.
const MAX_CHARS: usize = 200;

/// Si lo escrito es una operación, ofrece el resultado. Admite + - * / ^ % y paréntesis,
/// con coma o punto decimal (sin separador de miles). También convierte entre px, rem y em.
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
        if let Some(item) = convert(query, self.rem_px) {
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

/// `None` si no es una operación completa: un número suelto tampoco cuenta.
fn evaluate(text: &str) -> Option<f64> {
    let chars: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    let has_operator = chars.iter().skip(1).any(|c| "+-*/^%".contains(*c));
    if !has_operator || chars.len() > MAX_CHARS {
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
        let start = self.at;
        while self.chars.get(self.at).is_some_and(|c| c.is_ascii_digit() || ".,".contains(*c)) {
            self.at += 1;
        }
        let number: String = self.chars[start..self.at].iter().collect();
        number.replace(',', ".").parse().ok()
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
    fn ignora_lo_que_no_es_una_operacion() {
        for text in ["", "42", "-5", "chrome", "7-zip", "2+", "(2+3", "1/0", "1,2,3+1"] {
            assert_eq!(result(text), None, "{text}");
        }
        assert_eq!(result(&format!("{}1+1", "(".repeat(5000))), None);
    }
}
