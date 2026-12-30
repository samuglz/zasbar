//! El formulario de una extensión: lo escrito se guarda mientras la vista sea la misma.

use super::{view, Check, FormField, Page, Ui};
use crate::features::{extensions::fields::{self, Field, Kind}, i18n::tr};
use crate::platform::locale;
use serde_json::{json, Map, Value};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::rc::Rc;

type Date = (i32, u32, u32);

/// Un cambio en un campo.
pub enum Edit {
    Text(String),
    Switch,
    Choose(usize),
    Check(usize),
    /// Días y meses que se mueve el calendario.
    Move(i32, i32),
    Day(u32),
    Clear,
}

/// Lo que hay en un campo y el día en que está su calendario.
pub struct State {
    field: Field,
    value: Value,
    cursor: Date,
}

impl State {
    pub fn new(field: Field, value: Value) -> Self {
        let cursor = value.as_str().and_then(date).unwrap_or_else(locale::today);
        Self { field, value, cursor }
    }

    pub fn value(&self) -> &Value {
        &self.value
    }

    pub fn edit(&mut self, edit: Edit) {
        match (edit, &self.field.kind) {
            (Edit::Text(text), _) => self.value = text.into(),
            (Edit::Switch, _) => self.value = (self.value != true).into(),
            (Edit::Choose(n), Kind::Select(options)) => self.value = options.get(n).map_or(Value::Null, |o| o.value.as_str().into()),
            (Edit::Check(n), Kind::MultiSelect(options)) => {
                // En el orden de las opciones, no en el que se marcan.
                let had = |v: &str| self.value.as_array().is_some_and(|a| a.iter().any(|x| x == v));
                let chosen: Vec<&str> = options.iter().enumerate().filter(|(i, o)| had(&o.value) != (*i == n)).map(|(_, o)| o.value.as_str()).collect();
                self.value = json!(chosen);
            }
            (Edit::Move(days, months), _) => self.cursor = fields::shift(self.cursor, days, months),
            (Edit::Day(day), _) => {
                self.cursor.2 = day;
                let (y, m, d) = self.cursor;
                self.value = format!("{y:04}-{m:02}-{d:02}").into();
            }
            (Edit::Clear, _) => self.value = Value::Null,
            _ => {}
        }
    }

    pub fn row(&self, invalid: bool) -> FormField {
        let text = self.value.as_str().unwrap_or_default();
        let mut row = FormField {
            title: self.field.title.as_str().into(),
            help: self.field.help.as_str().into(),
            required: self.field.required,
            invalid,
            text: text.into(),
            ..Default::default()
        };
        row.kind = match &self.field.kind {
            Kind::Text => 0,
            Kind::TextArea => 1,
            Kind::Password => 2,
            Kind::Toggle => {
                row.on = self.value == true;
                3
            }
            Kind::Date => {
                let (year, month, day) = self.cursor;
                let (blanks, days) = fields::month(year, month);
                row.month = format!("{} {year}", month_name(month)).into();
                row.days = model(std::iter::repeat_n(SharedString::default(), blanks as usize).chain((1..=days).map(|d| d.to_string().into())));
                row.cursor = day as i32;
                4
            }
            Kind::Select(options) => {
                row.options = model(options.iter().map(|o| o.title.as_str().into()));
                row.chosen = options.iter().position(|o| o.value == text).unwrap_or(options.len()) as i32;
                5
            }
            Kind::MultiSelect(options) => {
                let chosen = |v: &str| self.value.as_array().is_some_and(|a| a.iter().any(|x| x == v));
                row.checks = model(options.iter().map(|o| Check { title: o.title.as_str().into(), checked: chosen(&o.value) }));
                6
            }
        };
        row
    }
}

fn model<T: Clone + 'static>(items: impl Iterator<Item = T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from_iter(items))
}

fn date(text: &str) -> Option<Date> {
    let mut parts = text.split('-').map(str::parse::<u32>);
    Some((parts.next()?.ok()? as i32, parts.next()?.ok()?, parts.next()?.ok()?))
}

fn month_name(month: u32) -> &'static str {
    match month {
        1 => tr("January"),
        2 => tr("February"),
        3 => tr("March"),
        4 => tr("April"),
        5 => tr("May"),
        6 => tr("June"),
        7 => tr("July"),
        8 => tr("August"),
        9 => tr("September"),
        10 => tr("October"),
        11 => tr("November"),
        _ => tr("December"),
    }
}

pub struct Form {
    key: u32,
    states: Vec<State>,
    rows: Rc<VecModel<FormField>>,
    busy: bool,
    dirty: bool,
}

/// Hay algo escrito o enviándose: la ventana no se esconde sola.
pub fn keep() -> bool {
    view().form.borrow().as_ref().is_some_and(|f| f.dirty || f.busy)
}

pub fn dirty() -> bool {
    view().form.borrow().as_ref().is_some_and(|f| f.dirty)
}

pub fn drop_it() {
    view().form.borrow_mut().take();
}

/// Pone los campos de la vista `key`; si ya estaban, deja lo escrito.
pub fn show(ui: &Ui, key: u32, fields: Vec<Field>, busy: bool) {
    let page = ui.global::<Page>();
    let view = view();
    let mut form = view.form.borrow_mut();
    if form.as_ref().is_none_or(|f| f.key != key) {
        let states: Vec<State> = fields.into_iter().map(|f| State::new(f.clone(), f.value.clone())).collect();
        let rows = Rc::new(VecModel::from_iter(states.iter().map(|s| s.row(false))));
        page.set_fields(ModelRc::from(rows.clone()));
        *form = Some(Form { key, states, rows, busy, dirty: false });
    } else if let Some(form) = form.as_mut() {
        form.busy = busy;
    }
    page.set_busy(busy);
}

pub fn edit(n: i32, edit: Edit) {
    let view = view();
    let mut form = view.form.borrow_mut();
    let Some(form) = form.as_mut().filter(|f| !f.busy) else { return };
    let Some(state) = form.states.get_mut(n as usize) else { return };
    let moving = matches!(edit, Edit::Move(..));
    state.edit(edit);
    form.dirty |= !moving;
    form.rows.set_row_data(n as usize, state.row(false));
}

/// Lo escrito, si no falta nada; si falta, marca los campos.
pub fn values() -> Option<Map<String, Value>> {
    let view = view();
    let form = view.form.borrow();
    let form = form.as_ref().filter(|f| !f.busy)?;
    let fields: Vec<Field> = form.states.iter().map(|s| s.field.clone()).collect();
    let values: Map<String, Value> = form.states.iter().map(|s| (s.field.name.clone(), s.value.clone())).collect();
    let missing = fields::missing(&fields, &values);
    for (n, state) in form.states.iter().enumerate() {
        form.rows.set_row_data(n, state.row(missing.contains(&state.field.name)));
    }
    missing.is_empty().then_some(values)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn los_cambios_de_un_campo() {
        let field = fields::parse(&json!({"type": "multiselect", "name": "m", "title": "M", "options": ["a", "b"]})).unwrap();
        let mut many = State::new(field, Value::Null);
        many.edit(Edit::Check(1));
        many.edit(Edit::Check(0));
        assert_eq!(many.value(), &json!(["a", "b"]));
        many.edit(Edit::Check(1));
        assert_eq!(many.value(), &json!(["a"]));

        let field = fields::parse(&json!({"type": "date", "name": "d", "title": "D", "value": "2026-12-31"})).unwrap();
        let mut day = State::new(field.clone(), field.value);
        day.edit(Edit::Move(1, 0));
        day.edit(Edit::Day(5));
        assert_eq!(day.value(), &json!("2027-01-05"));
    }
}
