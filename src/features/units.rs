//! Conversiones entre unidades: `10 km to mi`, `23 c a f`. Todo sin internet.

use super::calculator::{card, number, short};
use super::Item;

#[derive(PartialEq)]
enum Kind { Length, Weight, Temperature, Volume, Area, Speed, Data, Time }
use Kind::*;

struct Unit {
    kind: Kind,
    /// Cómo se escribe en el resultado.
    symbol: &'static str,
    /// Cómo se puede escribir al buscar, en inglés y en español, separado por `|`.
    names: &'static str,
    /// Lo que vale en la unidad base de su tipo: `valor * factor + offset`.
    factor: f64,
    offset: f64,
}

const fn unit(kind: Kind, symbol: &'static str, names: &'static str, factor: f64) -> Unit {
    Unit { kind, symbol, names, factor, offset: 0.0 }
}

const UNITS: &[Unit] = &[
    // Longitud, en metros.
    unit(Length, "mm", "mm|millimeter|millimeters|milimetro|milimetros", 0.001),
    unit(Length, "cm", "cm|centimeter|centimeters|centimetro|centimetros", 0.01),
    unit(Length, "m", "m|meter|meters|metre|metres|metro|metros", 1.0),
    unit(Length, "km", "km|kilometer|kilometers|kilometro|kilometros", 1000.0),
    unit(Length, "in", "in|inch|inches|\"|pulgada|pulgadas", 0.0254),
    unit(Length, "ft", "ft|foot|feet|'|pie|pies", 0.3048),
    unit(Length, "yd", "yd|yard|yards|yarda|yardas", 0.9144),
    unit(Length, "mi", "mi|mile|miles|milla|millas", 1609.344),
    unit(Length, "nmi", "nmi|nautical mile|nautical miles|milla nautica|millas nauticas", 1852.0),
    // Peso, en gramos.
    unit(Weight, "mg", "mg|milligram|milligrams|miligramo|miligramos", 0.001),
    unit(Weight, "g", "g|gram|grams|gramo|gramos", 1.0),
    unit(Weight, "kg", "kg|kilo|kilos|kilogram|kilograms|kilogramo|kilogramos", 1000.0),
    unit(Weight, "t", "t|tonne|tonnes|tonelada|toneladas", 1_000_000.0),
    unit(Weight, "oz", "oz|ounce|ounces|onza|onzas", 28.349523125),
    unit(Weight, "lb", "lb|lbs|pound|pounds|libra|libras", 453.59237),
    unit(Weight, "st", "st|stone|stones", 6350.29318),
    // Temperatura, en kelvin.
    Unit { kind: Temperature, symbol: "°C", names: "c|°c|ºc|celsius|centigrados|grados|grados celsius", factor: 1.0, offset: 273.15 },
    Unit { kind: Temperature, symbol: "°F", names: "f|°f|ºf|fahrenheit|grados fahrenheit", factor: 5.0 / 9.0, offset: 459.67 * 5.0 / 9.0 },
    unit(Temperature, "K", "k|kelvin", 1.0),
    // Volumen, en litros; las medidas de cocina y el galón son los de EE. UU.
    unit(Volume, "ml", "ml|milliliter|milliliters|mililitro|mililitros", 0.001),
    unit(Volume, "cl", "cl|centiliter|centiliters|centilitro|centilitros", 0.01),
    unit(Volume, "l", "l|liter|liters|litre|litres|litro|litros", 1.0),
    unit(Volume, "m³", "m3|m³|cubic meter|cubic meters|metro cubico|metros cubicos", 1000.0),
    unit(Volume, "tsp", "tsp|teaspoon|teaspoons|cucharadita|cucharaditas", 0.00492892159375),
    unit(Volume, "tbsp", "tbsp|tablespoon|tablespoons|cucharada|cucharadas", 0.01478676478125),
    unit(Volume, "fl oz", "floz|fl oz|fluid ounce|fluid ounces|onza liquida|onzas liquidas", 0.0295735295625),
    unit(Volume, "cup", "cup|cups|taza|tazas", 0.2365882365),
    unit(Volume, "pt", "pt|pint|pints|pinta|pintas", 0.473176473),
    unit(Volume, "qt", "qt|quart|quarts", 0.946352946),
    unit(Volume, "gal", "gal|gallon|gallons|galon|galones", 3.785411784),
    // Área, en metros cuadrados.
    unit(Area, "cm²", "cm2|cm²|square centimeters|centimetros cuadrados", 0.0001),
    unit(Area, "m²", "m2|m²|square meter|square meters|metro cuadrado|metros cuadrados", 1.0),
    unit(Area, "km²", "km2|km²|square kilometers|kilometros cuadrados", 1_000_000.0),
    unit(Area, "ha", "ha|hectare|hectares|hectarea|hectareas", 10_000.0),
    unit(Area, "acre", "acre|acres", 4046.8564224),
    unit(Area, "ft²", "ft2|ft²|sqft|square foot|square feet|pie cuadrado|pies cuadrados", 0.09290304),
    unit(Area, "in²", "in2|in²|square inches|pulgadas cuadradas", 0.00064516),
    // Velocidad, en metros por segundo.
    unit(Speed, "m/s", "m/s|mps|meters per second|metros por segundo", 1.0),
    unit(Speed, "km/h", "km/h|kmh|kph|kilometers per hour|kilometros por hora", 1.0 / 3.6),
    unit(Speed, "mph", "mph|mi/h|miles per hour|millas por hora", 0.44704),
    unit(Speed, "kn", "kn|knot|knots|nudo|nudos", 1852.0 / 3600.0),
    // Datos, en bytes: KB son 1000 y KiB, 1024.
    unit(Data, "bit", "bit|bits", 0.125),
    unit(Data, "B", "b|byte|bytes", 1.0),
    unit(Data, "KB", "kb|kilobyte|kilobytes", 1e3),
    unit(Data, "MB", "mb|megabyte|megabytes|mega|megas", 1e6),
    unit(Data, "GB", "gb|gigabyte|gigabytes|giga|gigas", 1e9),
    unit(Data, "TB", "tb|terabyte|terabytes|tera|teras", 1e12),
    unit(Data, "KiB", "kib", 1024.0),
    unit(Data, "MiB", "mib", 1_048_576.0),
    unit(Data, "GiB", "gib", 1_073_741_824.0),
    unit(Data, "TiB", "tib", 1_099_511_627_776.0),
    // Tiempo, en segundos.
    unit(Time, "ms", "ms|millisecond|milliseconds|milisegundo|milisegundos", 0.001),
    unit(Time, "s", "s|sec|secs|second|seconds|segundo|segundos", 1.0),
    unit(Time, "min", "min|mins|minute|minutes|minuto|minutos", 60.0),
    unit(Time, "h", "h|hr|hrs|hour|hours|hora|horas", 3600.0),
    unit(Time, "d", "d|day|days|dia|dias", 86_400.0),
    unit(Time, "wk", "wk|week|weeks|semana|semanas", 604_800.0),
    unit(Time, "yr", "yr|year|years|año|años", 31_557_600.0),
];

/// Las palabras que separan lo que se tiene de lo que se quiere.
pub(super) const TO: [&str; 4] = [" to ", " in ", " a ", " en "];

fn find(name: &str) -> Option<&'static Unit> {
    UNITS.iter().find(|u| u.names.split('|').any(|n| n == name))
}

/// A qué se pasa una medida escrita sola (`12m`). Datos y tiempo no: «3d» es una búsqueda.
const USUAL: [(&str, &str); 24] = [
    ("mm", "in"), ("cm", "in"), ("m", "ft"), ("km", "mi"), ("in", "cm"), ("ft", "m"), ("yd", "m"), ("mi", "km"),
    ("g", "oz"), ("kg", "lb"), ("oz", "g"), ("lb", "kg"),
    ("°C", "°F"), ("°F", "°C"),
    ("ml", "fl oz"), ("l", "gal"), ("fl oz", "ml"), ("cup", "ml"), ("gal", "l"),
    ("km/h", "mph"), ("mph", "km/h"), ("kn", "km/h"),
    ("m²", "ft²"), ("ft²", "m²"),
];

fn shown_as(from: &Unit, to: &Unit, value: f64) -> Option<Item> {
    let result = (value * from.factor + from.offset - to.offset) / to.factor;
    let shown = short(result)?;
    Some(card(format!("{} {}", short(value)?, from.symbol), format!("{shown} {}", to.symbol), shown))
}

/// `text` llega en minúsculas y sin tildes.
pub(super) fn convert(text: &str) -> Option<Item> {
    let (value, rest) = number(text)?;
    if let Some(from) = find(rest.trim()) {
        let (_, to) = USUAL.iter().find(|(symbol, _)| *symbol == from.symbol)?;
        return shown_as(from, UNITS.iter().find(|u| u.symbol == *to)?, value);
    }
    // Se prueba cada separador: en «10 in in cm» el primer `in` son pulgadas.
    TO.iter().flat_map(|to| rest.match_indices(to).map(move |(at, _)| (at, to.len()))).find_map(|(at, len)| {
        let from = find(rest[..at].trim())?;
        let to = find(rest[at + len..].trim()).filter(|u| u.kind == from.kind)?;
        shown_as(from, to, value)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convierte_unidades() {
        for (text, expected) in [
            ("10 km to mi", "6,21371 mi"),
            ("10km a millas", "6,21371 mi"),
            ("23 c to f", "73,4 °F"),
            ("32 f en c", "0 °C"),
            ("10 in in cm", "25,4 cm"),
            ("5 gb to mb", "5000 MB"),
            ("1 gib a mib", "1024 MiB"),
            ("2 horas en minutos", "120 min"),
            ("100 km/h to mph", "62,1371 mph"),
            ("1 mm to mi", "6,21371e-7 mi"),
            ("-40 c to f", "-40 °F"),
        ] {
            assert_eq!(convert(text).map(|i| i.title).as_deref(), Some(expected), "{text}");
        }
        for (text, expected) in [("12m", "39,3701 ft"), ("70 kg", "154,3236 lb"), ("23c", "73,4 °F"), ("10 millas", "16,0934 km"), ("2 gal", "7,57082 l")] {
            assert_eq!(convert(text).map(|i| i.title).as_deref(), Some(expected), "{text}");
        }
        for (from, to) in USUAL {
            let kind = |symbol| UNITS.iter().find(|u| u.symbol == symbol).map(|u| &u.kind);
            assert!(kind(from).is_some() && kind(from) == kind(to), "{from} → {to}");
        }
        for text in ["3d", "2 h", "5 gb", "12", "4k"] {
            assert!(convert(text).is_none(), "{text}");
        }
        for text in ["10 km to kg", "10 km to", "km to mi", "10 pepinos a kg", "7-zip", "10 a"] {
            assert!(convert(text).is_none(), "{text}");
        }
    }
}
