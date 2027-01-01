//! Búsqueda difusa común a todas las utilidades.

/// Cuanto menor, mejor coincide.
pub const PREFIX: u8 = 0;
pub const WORD: u8 = 1; // empieza una palabra o son las iniciales
pub const INSIDE: u8 = 2;
const JUMPS: u8 = 3; // trozos que empiezan palabra: «vscode», «pathex»
const LOOSE: u8 = 4; // letras en orden con huecos: «chrm»

/// Nombre preparado para comparar: sin mayúsculas ni tildes y sabiendo dónde empieza
/// cada palabra.
struct Name {
    chars: Vec<char>,
    starts: Vec<bool>,
}

fn fold(c: char) -> char {
    match c.to_lowercase().next().unwrap_or(c) {
        'á' | 'à' | 'ä' | 'â' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        other => other,
    }
}

impl Name {
    fn new(text: &str) -> Self {
        let mut previous = ' ';
        let (mut chars, mut starts) = (Vec::with_capacity(text.len()), Vec::with_capacity(text.len()));
        for c in text.chars() {
            let start = c.is_alphanumeric()
                && (!previous.is_alphanumeric()
                    || (previous.is_lowercase() && c.is_uppercase())
                    || (previous.is_alphabetic() && c.is_numeric()));
            chars.push(fold(c));
            starts.push(start);
            previous = c;
        }
        Self { chars, starts }
    }

    fn tier(&self, word: &[char], loose: bool) -> Option<u8> {
        if self.chars.starts_with(word) {
            return Some(PREFIX);
        }
        // Sin listas intermedias: esto corre por cada archivo y cada letra escrita.
        let mut inside = false;
        let mut at_start = false;
        for (at, w) in self.chars.windows(word.len()).enumerate() {
            if w == word {
                inside = true;
                at_start |= self.starts[at];
            }
        }
        let mut initials = self.chars.iter().zip(&self.starts).filter_map(|(c, start)| start.then_some(c));
        if at_start || word.iter().all(|w| initials.next() == Some(w)) {
            Some(WORD)
        } else if inside {
            Some(INSIDE)
        } else if self.jumps(word) {
            Some(JUMPS)
        } else {
            (loose && word.len() >= 3 && self.in_order(word)).then_some(LOOSE)
        }
    }

    /// Cada letra sigue a la anterior o empieza otra palabra.
    fn jumps(&self, word: &[char]) -> bool {
        // Dónde puede caer la letra actual, letra a letra: sin probar cada combinación, que con
        // muchas palabras crece sin medida.
        let mut ends = vec![false; self.chars.len()];
        for (n, &wanted) in word.iter().enumerate() {
            let (mut before, mut previous) = (n == 0, false);
            for (at, end) in ends.iter_mut().enumerate() {
                let was = *end;
                *end = self.chars[at] == wanted && (previous || (self.starts[at] && before));
                before |= was;
                previous = was;
            }
        }
        ends.contains(&true)
    }

    /// La primera letra empieza palabra y el resto aparece en orden.
    fn in_order(&self, word: &[char]) -> bool {
        let Some(first) = (0..self.chars.len())
            .find(|&at| self.starts[at] && self.chars[at] == word[0])
        else {
            return false;
        };
        let mut rest = self.chars[first + 1..].iter();
        word[1..].iter().all(|wanted| rest.any(|c| c == wanted))
    }
}

/// Palabras de una consulta, listas para comparar.
pub struct Query(Vec<Vec<char>>);

impl Query {
    pub fn new(text: &str) -> Self {
        Self(text.split_whitespace().map(|w| w.chars().map(fold).collect()).collect())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Descarte rápido, sin reservar memoria: las letras de cada palabra están en orden.
    pub fn may_match(&self, name: &str) -> bool {
        self.0.iter().all(|word| {
            let mut chars = name.chars().map(fold);
            word.iter().all(|w| chars.any(|c| c == *w))
        })
    }

    /// `None` si alguna palabra no está. `loose` admite letras sueltas con huecos.
    pub fn score(&self, name: &str, loose: bool) -> Option<u8> {
        let name = Name::new(name);
        let mut worst = PREFIX;
        for word in &self.0 {
            worst = worst.max(name.tier(word, loose)?);
        }
        Some(worst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn score(name: &str, query: &str) -> Option<u8> {
        Query::new(query).score(name, true)
    }

    #[test]
    fn un_nombre_con_muchas_palabras_no_se_eterniza() {
        // Probando cada combinación, esto no terminaría nunca.
        let name = "a_".repeat(60) + "xb";
        assert_eq!(score(&name, &("a".repeat(20) + "b")), Some(LOOSE));
    }

    #[test]
    fn coincide_como_se_espera() {
        for (name, query, tier) in [
            ("Path of Exile 2", "poe", WORD),
            ("Path of Exile 2", "poe2", WORD),
            ("Path of Exile 2", "exile", WORD),
            ("Path of Exile 2", "pathex", JUMPS),
            ("Visual Studio Code", "vsc", WORD),
            ("Visual Studio Code", "vscode", JUMPS),
            ("PowerPoint", "pp", WORD),
            ("Google Chrome", "chrm", LOOSE),
            ("Administración de equipos", "administracion", PREFIX),
            ("Informe anual.pdf", "anual inf", WORD),
        ] {
            assert_eq!(score(name, query), Some(tier), "{query} en {name}");
        }
        assert_eq!(score("Bloc de notas", "poe"), None);
        assert_eq!(Query::new("chrm").score("Google Chrome", false), None);
    }
}
