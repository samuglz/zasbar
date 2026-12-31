//! Lista de tareas, en `tareas.txt` (una por línea: `1` hecha o `0` pendiente, y el texto).

use super::i18n::tr;
use super::{actions::{self, MenuAction}, data_file, read_data, write_data, Feature, Hint, Item, Outcome};
use std::{path::PathBuf, sync::{Mutex, MutexGuard}};

#[derive(Debug, PartialEq)]
struct Task {
    done: bool,
    text: String,
}

// Marcas de los ids: añadir el texto que sigue, o la tarea con ese estado (`0` o `1`) y texto.
// Por número no: la lista puede haber cambiado desde que se pintó.
const ADD: char = '+';
const TASK: char = 't';

/// Por defecto solo vive en memoria; `load` la conserva entre arranques.
#[derive(Default)]
pub struct Todo {
    /// La más nueva primero.
    tasks: Mutex<Vec<Task>>,
    file: Option<PathBuf>,
}

impl Todo {
    pub fn load() -> Self {
        let (text, file) = read_data(data_file("tareas.txt"));
        Self { tasks: Mutex::new(parse(&text)), file }
    }

    pub fn clear_done(&self) {
        self.change(|tasks| tasks.retain(|t| !t.done));
    }

    /// Con la más nueva primero.
    pub fn list(&self) -> Vec<(bool, String)> {
        self.tasks().iter().map(|t| (t.done, t.text.clone())).collect()
    }

    pub fn add(&self, text: &str) {
        self.change(|tasks| tasks.insert(0, Task { done: false, text: text.into() }));
    }

    /// El conector de Claude Code escribe el mismo archivo: se relee antes de usarlo.
    // shortcut: sin cerrojo entre procesos; si los dos guardan a la vez, gana el último.
    fn tasks(&self) -> MutexGuard<'_, Vec<Task>> {
        let mut tasks = self.tasks.lock().unwrap();
        if let Some(Ok(text)) = self.file.as_ref().map(std::fs::read_to_string) {
            *tasks = parse(&text);
        }
        tasks
    }

    fn change(&self, change: impl FnOnce(&mut Vec<Task>)) {
        let mut tasks = self.tasks();
        change(&mut tasks);
        if let Some(file) = &self.file {
            write_data(file, &serialize(&tasks));
        }
    }
}

impl Feature for Todo {
    fn placeholder(&self) -> &'static str {
        tr("Write a task or search…")
    }

    fn hints(&self) -> Vec<Hint> {
        vec![(tr("Add or check"), "↵"), (tr("Delete"), tr("⇧ Del")), (tr("Close"), "Esc")]
    }

    /// Primero la opción de añadir lo escrito; luego las pendientes y al final las hechas.
    fn search(&self, query: &str) -> Vec<Item> {
        let query = query.trim();
        let wanted = query.to_lowercase();
        let item = |id: String, title: String, done| Item { glyph: None, done, id, title, detail: String::new(), code: String::new(), expression: None, icon: None };
        let add = (!query.is_empty()).then(|| item(format!("{ADD}{query}"), format!("＋  {}", tr("Add “{}”").replace("{}", query)), None));
        let tasks = self.tasks();
        let listed = |done: bool| {
            let wanted = &wanted;
            tasks
                .iter()
                .filter(move |t| t.done == done && t.text.to_lowercase().contains(wanted.as_str()))
                .map(move |t| item(format!("{TASK}{}{}", u8::from(done), t.text), t.text.clone(), Some(done)))
        };
        add.into_iter().chain(listed(false)).chain(listed(true)).collect()
    }

    fn run(&self, id: &str) -> Outcome {
        if let Some(text) = id.strip_prefix(ADD) {
            self.add(text);
            return Outcome::Refresh { clear: true };
        }
        if id.starts_with(TASK) {
            self.change(|tasks| {
                if let Some(task) = position(tasks, id).and_then(|n| tasks.get_mut(n)) {
                    task.done = !task.done;
                }
            });
        }
        Outcome::Refresh { clear: false }
    }

    fn actions(&self, id: &str) -> Vec<MenuAction> {
        if !id.starts_with(TASK) {
            return vec![actions::open(tr("Add task"))];
        }
        vec![actions::open(tr("Check or uncheck")), actions::delete(tr("Delete this task?"))]
    }

    fn act(&self, id: &str, key: &str) -> Outcome {
        if key != "delete" || !id.starts_with(TASK) {
            return Outcome::Stay;
        }
        self.change(|tasks| {
            if let Some(n) = position(tasks, id) {
                tasks.remove(n);
            }
        });
        Outcome::Refresh { clear: false }
    }

    fn heading(&self, item: &Item, _query: &str) -> Option<&'static str> {
        item.done.map(|done| if done { tr("Completed") } else { tr("To do") })
    }
}

/// Las repetidas son iguales: vale cualquiera.
fn position(tasks: &[Task], id: &str) -> Option<usize> {
    let id = id.strip_prefix(TASK)?;
    tasks.iter().position(|t| id.strip_prefix(if t.done { '1' } else { '0' }) == Some(t.text.as_str()))
}

fn parse(text: &str) -> Vec<Task> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|line| line.split_once(' '))
        .filter(|(_, text)| !text.trim().is_empty())
        .map(|(done, text)| Task { done: done == "1", text: text.into() })
        .collect()
}

fn serialize(tasks: &[Task]) -> String {
    tasks.iter().map(|t| format!("{} {}\n", u8::from(t.done), t.text)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anadir_marcar_borrar_y_guardar() {
        let todo = Todo::default();
        let titles = |query| todo.search(query).into_iter().map(|i| (i.title, i.done == Some(true))).collect::<Vec<_>>();
        todo.run("+pan");
        todo.run("+Leche");
        assert_eq!(titles(""), [("Leche".into(), false), ("pan".into(), false)]);

        todo.run("t0Leche");
        assert_eq!(titles(""), [("pan".into(), false), ("Leche".into(), true)]);
        assert_eq!(titles(" LEC ").len(), 2);
        assert_eq!(todo.search(" LEC ")[0].id, "+LEC");

        let tasks = todo.tasks.lock().unwrap();
        assert_eq!(parse(&serialize(&tasks)), *tasks);
        drop(tasks);

        todo.clear_done();
        assert_eq!(titles(""), [("pan".into(), false)]);
        todo.act("t0pan", "delete");
        todo.act("t0no existe", "delete");
        assert!(titles("").is_empty());
    }
}
