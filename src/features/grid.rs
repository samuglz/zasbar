//! Reparto de una rejilla con secciones: en qué línea cae cada elemento y cómo moverse.

#[derive(Debug, PartialEq)]
pub struct Line {
    /// Título y número de elementos, si la línea es una cabecera.
    pub header: Option<(String, usize)>,
    /// Primer elemento y cuántos hay en la línea.
    pub first: usize,
    pub len: usize,
}

pub enum Step {
    Left,
    Right,
    Up,
    Down,
}

/// `sections` es la sección de cada elemento; los de una misma van seguidos.
pub fn lines(sections: &[&str], columns: usize) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut first = 0;
    for group in sections.chunk_by(|a, b| a == b) {
        lines.push(Line { header: Some((group[0].into(), group.len())), first, len: 0 });
        for start in (0..group.len()).step_by(columns) {
            lines.push(Line { header: None, first: first + start, len: columns.min(group.len() - start) });
        }
        first += group.len();
    }
    lines
}

/// Elemento seleccionado tras moverse desde `selected`.
pub fn step(lines: &[Line], selected: usize, step: Step) -> usize {
    let cells: Vec<&Line> = lines.iter().filter(|l| l.header.is_none()).collect();
    let Some(row) = cells.iter().position(|l| (l.first..l.first + l.len).contains(&selected)) else {
        return 0;
    };
    let column = selected - cells[row].first;
    let at = |line: &Line| line.first + column.min(line.len - 1);
    let last = cells.last().map_or(0, |l| l.first + l.len - 1);
    match step {
        Step::Left => selected.saturating_sub(1),
        Step::Right => (selected + 1).min(last),
        Step::Up => row.checked_sub(1).map_or(selected, |r| at(cells[r])),
        Step::Down => cells.get(row + 1).map_or(selected, |l| at(l)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reparte_y_mueve_entre_secciones() {
        let lines = lines(&["a", "a", "a", "a", "a", "b", "b"], 3);
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[3].header, Some(("b".into(), 2)));
        assert_eq!(step(&lines, 2, Step::Down), 4);
        assert_eq!(step(&lines, 4, Step::Down), 6);
        assert_eq!(step(&lines, 6, Step::Up), 4);
        assert_eq!(step(&lines, 6, Step::Right), 6);
        assert_eq!(step(&lines, 0, Step::Left), 0);
    }
}