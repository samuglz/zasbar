//! Los campos de un formulario y de los ajustes: los declara la extensión, así que se comprueba
//! todo, tanto la declaración como cada valor.

use super::manifest::name;
use serde_json::{json, Map, Value};

const MAX_TEXT: usize = 200;
const MAX_VALUE: usize = 10_000;
const MAX_OPTIONS: usize = 200;

#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub value: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Text,
    TextArea,
    Password,
    Toggle,
    Date,
    Select(Vec<Choice>),
    MultiSelect(Vec<Choice>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub name: String,
    pub title: String,
    pub help: String,
    pub required: bool,
    pub kind: Kind,
    /// El inicial, ya validado; `Null` es vacío.
    pub value: Value,
}

pub fn parse(value: &Value) -> Option<Field> {
    let options = || options(&value["options"]);
    let kind = match value["type"].as_str().unwrap_or("text") {
        "text" => Kind::Text,
        "textarea" => Kind::TextArea,
        "password" => Kind::Password,
        "toggle" => Kind::Toggle,
        "date" => Kind::Date,
        "select" => Kind::Select(options()?),
        "multiselect" => Kind::MultiSelect(options()?),
        _ => return None,
    };
    Some(Field {
        name: name(&value["name"])?,
        title: Some(text(&value["title"])).filter(|t| !t.trim().is_empty())?,
        help: text(&value["help"]),
        required: value["required"] == true,
        value: clean(&kind, &value["value"]),
        kind,
    })
}

/// Como lo declara la extensión, para mandarlo a Zasbar.
pub fn encode(field: &Field) -> Value {
    let (kind, options) = match &field.kind {
        Kind::Text => ("text", None),
        Kind::TextArea => ("textarea", None),
        Kind::Password => ("password", None),
        Kind::Toggle => ("toggle", None),
        Kind::Date => ("date", None),
        Kind::Select(o) => ("select", Some(o)),
        Kind::MultiSelect(o) => ("multiselect", Some(o)),
    };
    let options: Option<Vec<Value>> = options.map(|o| o.iter().map(|c| json!({"value": c.value, "title": c.title})).collect());
    json!({"type": kind, "name": field.name, "title": field.title, "help": field.help,
           "required": field.required, "value": field.value, "options": options})
}

/// El valor si encaja en ese campo; si no, o está vacío, `Null`.
pub fn clean(kind: &Kind, value: &Value) -> Value {
    let known = |options: &[Choice], v: &str| options.iter().any(|c| c.value == v);
    let fits = match kind {
        Kind::Toggle => value.is_boolean(),
        Kind::Date => value.as_str().is_some_and(is_date),
        Kind::Select(options) => value.as_str().is_some_and(|v| known(options, v)),
        Kind::Text | Kind::TextArea | Kind::Password => value.as_str().is_some_and(|v| !v.is_empty() && v.chars().count() <= MAX_VALUE),
        Kind::MultiSelect(options) => {
            let chosen: Vec<&str> = value.as_array().into_iter().flatten().filter_map(Value::as_str).filter(|v| known(options, v)).collect();
            return if chosen.is_empty() { Value::Null } else { json!(chosen) };
        }
    };
    if fits { value.clone() } else { Value::Null }
}

/// Los nombres de los campos obligatorios sin rellenar.
pub fn missing(fields: &[Field], values: &Map<String, Value>) -> Vec<String> {
    let empty = |field: &Field| {
        let value = values.get(&field.name).map_or(Value::Null, |v| clean(&field.kind, v));
        match field.kind {
            Kind::Toggle => value != true,
            _ => value.is_null() || value.as_str().is_some_and(|v| v.trim().is_empty()),
        }
    };
    fields.iter().filter(|f| f.required && empty(f)).map(|f| f.name.clone()).collect()
}

/// Lo que se manda: solo los campos del formulario que tienen algo.
pub fn filled(fields: &[Field], values: &Map<String, Value>) -> Map<String, Value> {
    fields
        .iter()
        .filter_map(|f| Some((f.name.clone(), clean(&f.kind, values.get(&f.name)?))))
        .filter(|(_, value)| !value.is_null())
        .collect()
}

/// Mueve una fecha tantos meses y días.
pub fn shift((year, month_, day): (i32, u32, u32), days: i32, months: i32) -> (i32, u32, u32) {
    let total = year * 12 + month_ as i32 - 1 + months;
    let (mut y, mut m) = (total.div_euclid(12), total.rem_euclid(12) as u32 + 1);
    let mut d = day.min(month(y, m).1) as i32 + days;
    while d < 1 {
        (y, m) = if m == 1 { (y - 1, 12) } else { (y, m - 1) };
        d += month(y, m).1 as i32;
    }
    while d > month(y, m).1 as i32 {
        d -= month(y, m).1 as i32;
        (y, m) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    }
    (y, m, d as u32)
}

/// Huecos antes del día 1 (la semana empieza en lunes) y cuántos días tiene el mes.
pub fn month(year: i32, month: u32) -> (u32, u32) {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 => 28 + u32::from(leap),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    // Sakamoto: 0 es domingo.
    let y = if month < 3 { year - 1 } else { year };
    let offset = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4][(month.clamp(1, 12) - 1) as usize];
    let first = (y + y / 4 - y / 100 + y / 400 + offset + 1).rem_euclid(7);
    (((first + 6) % 7) as u32, days)
}

/// `AAAA-MM-DD` de un día que existe.
fn is_date(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    let [y, m, d] = parts[..] else { return false };
    let digits = |p: &str, n: usize| p.len() == n && p.bytes().all(|b| b.is_ascii_digit());
    if !(digits(y, 4) && digits(m, 2) && digits(d, 2)) {
        return false;
    }
    let (Ok(y), Ok(m), Ok(d)) = (y.parse(), m.parse::<u32>(), d.parse::<u32>()) else { return false };
    (1..=12).contains(&m) && (1..=month(y, m).1).contains(&d)
}

/// Opciones como textos sueltos o como `{ value, title }`.
fn options(value: &Value) -> Option<Vec<Choice>> {
    let list = value.as_array().filter(|l| !l.is_empty() && l.len() <= MAX_OPTIONS)?;
    list.iter()
        .map(|o| {
            let value = o.as_str().or_else(|| o["value"].as_str())?.chars().take(MAX_TEXT).collect::<String>();
            let title = Some(text(&o["title"])).filter(|t| !t.is_empty()).unwrap_or_else(|| value.clone());
            Some(Choice { value, title })
        })
        .collect()
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().chars().take(MAX_TEXT).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(json: Value) -> Option<Field> {
        parse(&json)
    }

    #[test]
    fn valor_inicial_fuera_de_las_opciones_queda_vacio() {
        let select = field(json!({"type": "select", "name": "r", "title": "R", "options": ["a", {"value": "b", "title": "B"}], "value": "z"})).unwrap();
        assert_eq!(select.value, Value::Null);
        assert_eq!(clean(&select.kind, &json!("b")), json!("b"));
        let many = field(json!({"type": "multiselect", "name": "m", "title": "M", "options": ["a"], "value": ["z", "a"]})).unwrap();
        assert_eq!(many.value, json!(["a"]));
        assert_eq!(parse(&encode(&many)), Some(many));
    }

    #[test]
    fn limites_de_opciones_y_nombres() {
        let many: Vec<String> = (0..201).map(|n| n.to_string()).collect();
        assert!(field(json!({"type": "select", "name": "r", "title": "R", "options": many})).is_none());
        assert!(field(json!({"type": "select", "name": "r", "title": "R"})).is_none());
        assert!(field(json!({"name": "a b", "title": "R"})).is_none());
        assert!(field(json!({"name": "a", "title": " "})).is_none());
        assert!(field(json!({"type": "file", "name": "a", "title": "A"})).is_none());
    }

    #[test]
    fn fecha_invalida_es_vacia() {
        for bad in ["2026-02-30", "2026-13-01", "26-1-1", "2026-01-01x"] {
            assert_eq!(clean(&Kind::Date, &json!(bad)), Value::Null, "{bad}");
        }
        assert_eq!(clean(&Kind::Date, &json!("2028-02-29")), json!("2028-02-29"));
    }

    fn form() -> Vec<Field> {
        [
            json!({"name": "t", "title": "T", "required": true}),
            json!({"type": "toggle", "name": "b", "title": "B", "required": true}),
            json!({"type": "multiselect", "name": "m", "title": "M", "options": ["a"], "required": true}),
            json!({"name": "o", "title": "O"}),
        ]
        .iter()
        .map(|j| parse(j).unwrap())
        .collect()
    }

    fn map(json: Value) -> Map<String, Value> {
        json.as_object().unwrap().clone()
    }

    #[test]
    fn obligatorio_vacio_no_se_envia() {
        assert_eq!(missing(&form(), &map(json!({"t": "  ", "b": false, "m": []}))), ["t", "b", "m"]);
        assert!(missing(&form(), &map(json!({"t": "x", "b": true, "m": ["a"]}))).is_empty());
    }

    #[test]
    fn los_valores_vacios_no_viajan() {
        let sent = filled(&form(), &map(json!({"t": "x", "o": "", "m": [], "otro": 1})));
        assert_eq!(Value::Object(sent), json!({"t": "x"}));
    }

    #[test]
    fn mueve_fechas_entre_meses_y_anos() {
        assert_eq!(shift((2026, 12, 31), 1, 0), (2027, 1, 1));
        assert_eq!(shift((2028, 3, 1), -1, 0), (2028, 2, 29));
        assert_eq!(shift((2026, 1, 31), 0, 1), (2026, 2, 28));
        assert_eq!(shift((2026, 1, 15), -7, -1), (2025, 12, 8));
    }

    #[test]
    fn mes_de_febrero() {
        assert_eq!(month(2028, 2), (1, 29));
        assert_eq!(month(2026, 2), (6, 28));
        assert_eq!(month(2026, 6), (0, 30));
    }
}