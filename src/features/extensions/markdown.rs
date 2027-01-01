//! El Markdown de un detalle, troceado en bloques. El texto con marcas en línea lo pinta Slint,
//! que no entiende títulos, código, tablas ni HTML: eso se separa o se quita aquí.
const MAX_BYTES: usize = 100 * 1024;
// Cada elemento de lista es un bloque.
const MAX_BLOCKS: usize = 600;
const MAX_ROWS: usize = 100;
/// Con más columnas la tabla no se lee: cada fila pasa a ser una ficha.
const MAX_COLUMNS: usize = 6;
/// Más de esto se descarta: cada celda ocupa memoria aunque la tabla se pinte como fichas.
const MAX_FIELDS: usize = 30;
const MIN_WIDTH: f32 = 0.08;

#[derive(Debug, PartialEq)]
pub enum Block {
    Heading(u8, String),
    Text(String),
    /// Un elemento de lista, con su nivel de anidado y su viñeta o número.
    Item { depth: u8, marker: String, text: String },
    Rule,
    Code(String),
    /// `widths` son las fracciones del ancho de cada columna.
    Table { head: Vec<String>, rows: Vec<Vec<String>>, widths: Vec<f32> },
}

/// Los bloques y si se ha recortado algo.
pub fn blocks(source: &str) -> (Vec<Block>, bool) {
    let mut end = source.len().min(MAX_BYTES);
    while !source.is_char_boundary(end) {
        end -= 1;
    }
    let mut truncated = end < source.len();
    let lines: Vec<&str> = source[..end].lines().collect();
    let mut found = Vec::new();
    let mut paragraph: Vec<&str> = Vec::new();
    let mut n = 0;
    while n < lines.len() && found.len() <= MAX_BLOCKS {
        // Una cita se lee como texto normal.
        let quoted = lines[n].trim_start().starts_with('>');
        let line = lines[n].trim_start().trim_start_matches('>').trim();
        let next = lines.get(n + 1).map(|l| l.trim()).unwrap_or_default();
        n += 1;
        // Los avisos de GitHub: `> [!WARNING]`.
        let alert = line.strip_prefix("[!").and_then(|l| l.strip_suffix(']')).filter(|_| quoted);
        if let Some(title) = alert.and_then(|a| ["Note", "Tip", "Important", "Warning", "Caution"].into_iter().find(|t| t.eq_ignore_ascii_case(a))) {
            flush(&mut found, &mut paragraph);
            found.push(Block::Text(format!("**{title}**")));
        } else if let Some(fence) = ["```", "~~~"].into_iter().find(|f| line.starts_with(f)) {
            flush(&mut found, &mut paragraph);
            let close = lines[n..].iter().position(|l| l.trim_start().starts_with(fence)).unwrap_or(lines.len() - n);
            found.push(Block::Code(lines[n..n + close].join("\n")));
            n += close + 1;
        } else if let Some((level, title)) = heading(line) {
            flush(&mut found, &mut paragraph);
            found.push(Block::Heading(level, clean(title)));
        } else if line.contains('|') && is_separator(next) {
            flush(&mut found, &mut paragraph);
            let mut head = cells(line);
            truncated |= head.len() > MAX_FIELDS;
            head.truncate(MAX_FIELDS);
            let mut rows = Vec::new();
            n += 1;
            while let Some(row) = lines.get(n).filter(|l| l.contains('|')) {
                rows.push(cells(row.trim()));
                n += 1;
            }
            truncated |= rows.len() > MAX_ROWS;
            rows.truncate(MAX_ROWS);
            table(&mut found, head, rows);
        } else if !paragraph.is_empty() && !line.is_empty() && (line.chars().all(|c| c == '=') || line.chars().all(|c| c == '-')) {
            let title = paragraph.pop().unwrap_or_default();
            flush(&mut found, &mut paragraph);
            found.push(Block::Heading(if line.starts_with('=') { 1 } else { 2 }, clean(title)));
        } else if is_rule(line) {
            flush(&mut found, &mut paragraph);
            found.push(Block::Rule);
        } else if line.is_empty() {
            flush(&mut found, &mut paragraph);
        } else {
            // Con su sangría: es lo que anida las listas.
            paragraph.push(if lines[n - 1].trim_start().starts_with('>') { line } else { lines[n - 1] });
        }
    }
    flush(&mut found, &mut paragraph);
    truncated |= found.len() > MAX_BLOCKS;
    found.truncate(MAX_BLOCKS);
    (found, truncated)
}

fn flush(found: &mut Vec<Block>, paragraph: &mut Vec<&str>) {
    let text = clean(&join(paragraph));
    paragraph.clear();
    push_text(found, &text);
}

/// Separa los elementos de lista, que se dibujan uno a uno, del texto corriente.
fn push_text(found: &mut Vec<Block>, text: &str) {
    let mut plain: Vec<&str> = Vec::new();
    let add = |found: &mut Vec<Block>, plain: &mut Vec<&str>| {
        if !plain.is_empty() {
            found.push(Block::Text(plain.join("\n")));
            plain.clear();
        }
    };
    for line in text.lines() {
        match item(line) {
            Some(item) => {
                add(found, &mut plain);
                found.push(item);
            }
            None => plain.push(line),
        }
    }
    add(found, &mut plain);
}

fn item(line: &str) -> Option<Block> {
    let start = line.trim_start();
    let depth = ((line.len() - start.len()) / 2).min(3) as u8;
    let (marker, text) = match ["- ", "* ", "+ "].iter().find_map(|m| start.strip_prefix(m)) {
        Some(text) => ("•".to_string(), text),
        None => {
            let (number, text) = start.split_once(". ")?;
            if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            (format!("{number}."), text)
        }
    };
    Some(Block::Item { depth, marker, text: text.trim().to_string() })
}

/// Un salto de línea suelto es un espacio; se conserva ante un elemento de lista y si la línea
/// acaba en dos espacios o en `\`.
fn join(lines: &[&str]) -> String {
    let mut text = String::new();
    let mut hard = false;
    for line in lines {
        let start = line.trim_start();
        let number = start.trim_start_matches(|c: char| c.is_ascii_digit());
        let item = ["- ", "* ", "+ "].iter().any(|m| start.starts_with(m)) || (number.len() < start.len() && number.starts_with(". "));
        let body = if text.is_empty() || item || hard {
            if !text.is_empty() {
                text.push('\n');
            }
            line.trim_end()
        } else {
            text.push(' ');
            line.trim()
        };
        hard = line.ends_with("  ") || body.ends_with('\\');
        text.push_str(body.strip_suffix('\\').unwrap_or(body));
    }
    text
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let level = line.bytes().take_while(|b| *b == b'#').count();
    let title = line[level..].strip_prefix(' ')?;
    (1..=6).contains(&level).then(|| (level as u8, title.trim().trim_end_matches('#').trim_end()))
}

fn is_rule(line: &str) -> bool {
    let marks: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    marks.len() >= 3 && ['-', '*', '_'].iter().any(|m| marks.chars().all(|c| c == *m))
}

fn is_separator(line: &str) -> bool {
    line.contains('-') && line.contains('|') && line.chars().all(|c| "|-: ".contains(c))
}

fn cells(line: &str) -> Vec<String> {
    let line = line.strip_prefix('|').unwrap_or(line);
    let line = if line.ends_with("\\|") { line } else { line.strip_suffix('|').unwrap_or(line) };
    line.replace("\\|", "\u{1}").split('|').map(|c| clean(&c.replace('\u{1}', "|"))).collect()
}

fn table(found: &mut Vec<Block>, head: Vec<String>, mut rows: Vec<Vec<String>>) {
    for row in &mut rows {
        row.resize(head.len(), String::new());
    }
    if head.len() > MAX_COLUMNS {
        for row in rows {
            if found.len() > MAX_BLOCKS {
                break;
            }
            let lines: Vec<String> = head.iter().zip(row).map(|(h, v)| format!("- **{h}:** {v}")).collect();
            push_text(found, &lines.join("\n"));
        }
        return;
    }
    // Según lo más largo de cada columna, sin que ninguna desaparezca ni se coma las demás.
    let weights: Vec<f32> = (0..head.len())
        .map(|n| rows.iter().map(|r| &r[n]).chain([&head[n]]).map(|c| c.chars().count()).max().unwrap_or(0).clamp(4, 40) as f32)
        .collect();
    let (total, free) = (weights.iter().sum::<f32>(), 1.0 - MIN_WIDTH * head.len() as f32);
    let widths = weights.iter().map(|w| MIN_WIDTH + free * w / total).collect();
    found.push(Block::Table { head, rows, widths });
}

/// Sin HTML ni imágenes; lo que va entre comillas invertidas no se toca.
fn clean(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if c == '`' {
            if let Some(close) = rest[1..].find('`') {
                out.push_str(&rest[..close + 2]);
                rest = &rest[close + 2..];
                continue;
            }
        } else if rest.starts_with("<!--") {
            rest = rest.find("-->").map_or("", |end| &rest[end + 3..]);
            continue;
        } else if c == '<' && rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!') {
            if let Some(end) = rest.find('>') {
                if rest.starts_with("<http") {
                    out.push_str(&rest[..end + 1]);
                }
                rest = &rest[end + 1..];
                continue;
            }
        } else if rest.starts_with("![") {
            if let Some(after) = after_link(&rest[1..]) {
                rest = after;
                continue;
            }
        } else if rest.starts_with("[![") {
            // Una insignia: una imagen que además es enlace.
            if let Some(after) = after_link(&rest[2..]).and_then(|r| r.strip_prefix(']')).and_then(after_target) {
                rest = after;
                continue;
            }
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out.lines().filter(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("\n").trim().to_string()
}

/// Lo que queda tras `[texto](destino)`.
fn after_link(text: &str) -> Option<&str> {
    let close = text.strip_prefix('[')?.find(']')?;
    after_target(&text[close + 2..])
}

fn after_target(text: &str) -> Option<&str> {
    let text = text.strip_prefix('(')?;
    Some(&text[text.find(')')? + 1..])
}
#[cfg(test)]
mod tests {
    use super::*;

    fn all(source: &str) -> Vec<Block> {
        blocks(source).0
    }

    fn text(s: &str) -> Block {
        Block::Text(s.into())
    }

    fn bullet(s: &str) -> Block {
        Block::Item { depth: 0, marker: "•".into(), text: s.into() }
    }

    #[test]
    fn una_tabla_con_demasiadas_columnas_se_corta() {
        let source = format!("{}\n|-|\n{}", "a|".repeat(31), "x|\n".repeat(2));
        let (got, truncated) = blocks(&source);
        // Dos filas de 30 datos cada una.
        assert!(truncated);
        assert_eq!(got.len(), 60);
    }

    #[test]
    fn las_listas_se_anidan_y_la_raya_se_conserva() {
        let nested = Block::Item { depth: 1, marker: "•".into(), text: "b".into() };
        assert_eq!(all("- a\n  - b\n\n***\n\n2027. año\nfin de 1.5"), [bullet("a"), nested, Block::Rule, Block::Item { depth: 0, marker: "2027.".into(), text: "año fin de 1.5".into() }]);
    }

    #[test]
    fn titulos_parrafos_y_codigo() {
        let got = all("# Uno #\nDos\n===\n\n- a\n- b\n\n```js\n# no | es\n\n<b>\n```\n> cita\n---\nfin");
        assert_eq!(got, [Block::Heading(1, "Uno".into()), Block::Heading(1, "Dos".into()), bullet("a"), bullet("b"), Block::Code("# no | es\n\n<b>".into()), Block::Heading(2, "cita".into()), text("fin")]);
    }

    #[test]
    fn un_salto_suelto_es_un_espacio() {
        let got = all("uno\ndos  \ntres\\\ncuatro\n\n- a\n  sigue\n- b\n12. c");
        let last = Block::Item { depth: 0, marker: "12.".into(), text: "c".into() };
        assert_eq!(got, [text("uno dos\ntres\ncuatro"), bullet("a sigue"), bullet("b"), last]);
    }

    #[test]
    fn los_avisos_de_github_tienen_titulo() {
        assert_eq!(all("> [!WARNING]\n> Cuidado\n> con esto\n\n[!NOTE]"), [text("**Warning**"), text("Cuidado con esto"), text("[!NOTE]")]);
    }

    #[test]
    fn codigo_sin_cerrar_llega_al_final() {
        assert_eq!(all("~~~\n# a\n|b|\n|-|"), [Block::Code("# a\n|b|\n|-|".into())]);
    }

    #[test]
    fn quita_html_e_imagenes() {
        assert_eq!(all("[![badge](a.png)](https://x.y) ![logo](l.png)"), []);
        assert_eq!(all("<!-- no\nse ve -->\n<p align=\"center\">x</p>\n<img\n  src=\"a\">"), [text("x")]);
        assert_eq!(all("a < b y `<div>` en <https://a.b/c>"), [text("a < b y `<div>` en <https://a.b/c>")]);
        assert_eq!(all("ver [aquí](https://a.b) ya"), [text("ver [aquí](https://a.b) ya")]);
    }

    #[test]
    fn tabla_con_barra_escapada_y_celdas_de_menos() {
        let got = all("| A | Descripción larga de la columna |\n|:--|---:|\n| x \\| y |\n| 1 | 2 | 3 |\n\nfin");
        let Block::Table { head, rows, widths } = &got[0] else { panic!("{got:?}") };
        assert_eq!(head, &["A", "Descripción larga de la columna"]);
        assert_eq!(rows, &[vec!["x | y".to_string(), String::new()], vec!["1".to_string(), "2".to_string()]]);
        assert!(widths[0] < widths[1] && widths[0] >= 0.08 && (widths.iter().sum::<f32>() - 1.0).abs() < 0.001);
        assert_eq!(got[1], text("fin"));
    }

    #[test]
    fn mas_de_6_columnas_son_fichas() {
        let got = all("|a|b|c|d|e|f|g|\n|-|-|-|-|-|-|-|\n|1|2|3|4|5|6|7|");
        assert_eq!(got.len(), 7);
        assert_eq!(got[6], bullet("**g:** 7"));
    }

    #[test]
    fn recorta_a_100_kb_sin_partir_un_caracter() {
        let (got, truncated) = blocks(&"ñ".repeat(60_000));
        assert!(truncated && matches!(&got[0], Block::Text(t) if t.len() <= 100 * 1024));
        let (got, truncated) = blocks(&"x\n\n".repeat(700));
        assert!(truncated && got.len() == 600);
        assert!(!blocks("x").1);
    }
}