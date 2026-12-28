//! Emojis y símbolos, con nombres en varios idiomas.

use super::{actions::{self, MenuAction}, i18n::{self, tr}, matching::Query, settings::Settings, usage::Usage, Feature, Hint, Item, Outcome};
use std::{
    cmp::Reverse,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
};

const GLYPHS: &str = include_str!("emojis.tsv");
/// Una lista por idioma, en el orden de `emojis.tsv`. Se busca en todos.
const NAMES: [&str; 2] = [include_str!("names_en.tsv"), include_str!("names_es.tsv")];
/// Índice en `NAMES` del idioma en que se muestra el nombre.
fn shown() -> usize {
    usize::from(i18n::code() == "es")
}

const FREQUENT: &str = "Frequently used";
pub(super) const CATEGORIES: [&str; 8] = [
    "Smileys & People",
    "Animals & Nature",
    "Food & Drink",
    "Travel & Places",
    "Activities",
    "Objects",
    "Symbols",
    "Flags",
];

pub struct Emojis {
    usage: Arc<Usage>,
    settings: Arc<Settings>,
    /// 0 todas, 1 frecuentes, 2.. cada categoría.
    filter: AtomicUsize,
}

struct Emoji {
    glyph: &'static str,
    /// Las cinco variantes de piel, separadas por espacios, o vacío.
    tones: &'static str,
    category: usize,
    names: [&'static str; 2],
    /// Separados por espacios; puede estar vacío.
    codes: &'static str,
}

/// Códigos `:así:` de cada uno, en el orden de `emojis.tsv`.
const CODES: &str = include_str!("codes.tsv");

fn all() -> impl Iterator<Item = Emoji> {
    let mut names = NAMES.map(str::lines);
    let mut codes = CODES.lines();
    GLYPHS.lines().map(move |line| {
        let mut fields = line.split('\t');
        let mut next = || fields.next().unwrap_or_default();
        let (glyph, tones, category) = (next(), next(), next().parse().unwrap_or(0));
        Emoji { glyph, tones, category, names: names.each_mut().map(|l| l.next().unwrap_or_default()), codes: codes.next().unwrap_or_default() }
    })
}

/// `tone` de 1 a 5; 0 es el amarillo.
fn toned(glyph: &'static str, tones: &'static str, tone: u8) -> &'static str {
    (tone as usize)
        .checked_sub(1)
        .and_then(|n| tones.split(' ').nth(n))
        .filter(|t| !t.is_empty())
        .unwrap_or(glyph)
}

/// Nombre, código o palabra clave, en cualquier idioma. Menor es mejor.
fn score(query: &Query, emoji: &Emoji) -> Option<u8> {
    emoji
        .names
        .iter()
        .filter(|text| query.may_match(text))
        .filter_map(|text| {
            let (name, words) = text.split_once('\t').unwrap_or((text, ""));
            // En el nombre gana a la misma coincidencia en las palabras clave.
            query.score(name, false).map(|t| t * 2).or_else(|| query.score(words, false).map(|t| t * 2 + 1))
        })
        .chain(query.score(emoji.codes, false).map(|t| t * 2))
        .min()
}

impl Emojis {
    pub fn new(usage: Arc<Usage>, settings: Arc<Settings>) -> Self {
        Self { usage, settings, filter: AtomicUsize::new(0) }
    }

    fn uses(&self, glyph: &str) -> u32 {
        let (_, Reverse(count), _) = self.usage.rank(0, &format!("emoji:{glyph}"));
        count
    }

    fn item(&self, e: &Emoji, section: &str, tone: u8) -> Item {
        Item { glyph: None, done: None,
            id: e.glyph.into(),
            title: e.names[shown()].split('\t').next().unwrap_or_default().into(),
            detail: toned(e.glyph, e.tones, tone).into(),
            code: e.codes.split(' ').next().filter(|c| !c.is_empty()).map_or_else(String::new, |c| format!(":{c}:")),
            expression: Some(section.into()),
            icon: None,
        }
    }
}

impl Feature for Emojis {
    fn placeholder(&self) -> &'static str {
        tr("Search emojis and symbols…")
    }

    fn hints(&self) -> Vec<Hint> {
        vec![(tr("Paste"), "↵"), (tr("Category"), "Ctrl P"), (tr("Close"), "Esc")]
    }

    fn grid(&self) -> bool {
        true
    }

    fn filters(&self) -> Vec<&'static str> {
        [tr("All categories"), tr("Frequently used")].into_iter().chain(CATEGORIES.map(tr)).collect()
    }

    fn set_filter(&self, n: usize) {
        self.filter.store(n, Ordering::Relaxed);
    }

    fn opened(&self) {
        self.set_filter(0);
    }

    /// En cada resultado, `id` es el emoji sin tono, `title` su nombre, `detail` lo que se
    /// pinta y `expression` la sección.
    fn search(&self, query: &str) -> Vec<Item> {
        let tone = self.settings.get().emoji_tone;
        let filter = self.filter.load(Ordering::Relaxed);
        let in_filter = |e: &Emoji| match filter {
            0 => true,
            1 => self.uses(e.glyph) > 0,
            n => e.category == n - 2,
        };
        // `:heart:` se busca como `heart`; un `:` suelto es el propio símbolo.
        let text = Some(query.trim().trim_matches(':')).filter(|t| !t.is_empty()).unwrap_or(query);
        let query = Query::new(text);

        if !query.is_empty() {
            let mut hits: Vec<_> = all()
                .filter(in_filter)
                .filter_map(|e| {
                    let tier = score(&query, &e)?;
                    // El código exacto, el primero.
                    let exact = e.codes.split(' ').any(|c| c == text);
                    Some(((!exact, tier.max(3), Reverse(self.uses(e.glyph)), tier), e))
                })
                .collect();
            // Estable: a igualdad queda el orden de Unicode.
            hits.sort_by_key(|(key, _)| *key);
            return hits.iter().map(|(_, e)| self.item(e, tr("Results"), tone)).collect();
        }

        let mut frequent: Vec<_> = all().map(|e| (self.uses(e.glyph), e)).filter(|(n, _)| *n > 0).collect();
        frequent.sort_by_key(|(n, _)| Reverse(*n));
        let mut items: Vec<Item> = Vec::new();
        if filter <= 1 {
            let shown = if filter == 0 { self.settings.get().emoji_columns as usize } else { usize::MAX };
            items.extend(frequent.iter().take(shown).map(|(_, e)| self.item(e, tr(FREQUENT), tone)));
        }
        if filter != 1 {
            let mut rest: Vec<_> = all().filter(in_filter).collect();
            rest.sort_by_key(|e| e.category);
            items.extend(rest.iter().map(|e| self.item(e, tr(CATEGORIES[e.category]), tone)));
        }
        items
    }

    fn actions(&self, id: &str) -> Vec<MenuAction> {
        let mut list = vec![actions::open(tr("Paste")), actions::action(1, "copy", tr("Copy"), "")];
        if all().any(|e| e.glyph == id && !e.codes.is_empty()) {
            list.push(actions::action(1, "copy_code", tr("Copy :code:"), ""));
        }
        list
    }

    fn act(&self, id: &str, key: &str) -> Outcome {
        let Some(e) = all().find(|e| e.glyph == id) else { return Outcome::Stay };
        match key {
            "copy" => actions::copy(toned(e.glyph, e.tones, self.settings.get().emoji_tone)),
            "copy_code" => e.codes.split(' ').next().map_or(Outcome::Stay, |c| actions::copy(&format!(":{c}:"))),
            _ => Outcome::Stay,
        }
    }

    fn run(&self, id: &str) -> Outcome {
        let Some(e) = all().find(|e| e.glyph == id) else { return Outcome::Stay };
        self.usage.hit(&format!("emoji:{id}"));
        Outcome::Type(toned(e.glyph, e.tones, self.settings.get().emoji_tone).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busca_filtra_y_aplica_el_tono() {
        let lines = GLYPHS.lines().count();
        assert!(NAMES.iter().all(|n| n.lines().count() == lines));
        assert!(all().all(|e| e.category < CATEGORIES.len()));

        let settings = Arc::new(Settings::default());
        let emojis = Emojis::new(Arc::default(), settings.clone());
        let found = |q: &str, glyph: &str| emojis.search(q).iter().take(30).any(|i| i.id == glyph);
        assert!(found("corazón rojo", "❤️"));
        assert!(found("red heart", "❤️"));
        assert!(found("euro", "€"));
        assert_eq!(CODES.lines().count(), lines);
        let heart = &emojis.search(":heart:")[0];
        assert_eq!((heart.id.as_str(), heart.code.as_str()), ("❤️", ":heart:"));
        assert_eq!(emojis.search("heart_eyes")[0].id, "😍");
        assert_eq!(emojis.search("").len(), lines);

        settings.update(|v| v.emoji_tone = 3);
        assert!(matches!(emojis.run("✋"), Outcome::Type(t) if t == "✋🏽"));
        // Lo usado sale primero, en su sección, y sigue en su categoría.
        let all = emojis.search("");
        assert_eq!((all[0].detail.as_str(), all[0].expression.as_deref()), ("✋🏽", Some(FREQUENT)));
        assert_eq!(all.len(), lines + 1);

        emojis.set_filter(1);
        assert_eq!(emojis.search("").len(), 1);
        emojis.set_filter(3);
        assert!(emojis.search("").iter().all(|i| i.expression.as_deref() == Some(CATEGORIES[1])));
    }
}