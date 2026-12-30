//! Los mensajes entre Zasbar y el proceso de la extensión: un JSON por línea. Lo que llega del
//! proceso no es de fiar: se comprueba la forma, los tamaños y las direcciones.

use super::memory::{Change, Values, MAX_BYTES};
use super::texts::Texts;
use super::{
    engine::{Action, Body, Entry, Failure, Reply, View},
    fields,
};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

pub const MAX_LINE: usize = 8 * 1024 * 1024;
const MAX_ENTRIES: usize = 50;
const MAX_CHANGES: usize = 32;
const MAX_TEXT: usize = 200;
const MAX_COPY: usize = 100_000;
const MAX_URL: usize = 2000;
const MAX_RUNS: usize = 5;
const MAX_VIEWS: u64 = 8;
const MAX_FIELDS: usize = 20;
/// Un poco más de lo que se pinta, para que se note que se ha recortado.
const MAX_MARKDOWN: usize = 100 * 1024 + 1;

/// Lo primero que recibe el proceso. Los dominios son los que aprobó el usuario, no los que
/// ponga ahora el manifiesto.
#[derive(Debug, PartialEq)]
pub struct Init {
    /// El idioma de Zasbar y lo que la extensión trae traducido a él.
    pub language: String,
    pub texts: Texts,
    pub network: Vec<String>,
    pub preferences: BTreeMap<String, Value>,
    pub memory: Values,
    /// Nombre de cada programa declarado → su ruta.
    pub programs: BTreeMap<String, String>,
    /// El de acceso, si la extensión inicia sesión. El de renovación nunca sale de Zasbar.
    pub token: Option<String>,
}

#[derive(Debug, PartialEq)]
pub struct Query {
    pub seq: u64,
    pub command: String,
    pub query: String,
    pub op: Op,
}

#[derive(Debug, PartialEq)]
pub enum Op {
    /// Abrir el comando con lo escrito.
    Search,
    Act { view: u32, id: u32 },
    Submit { view: u32, values: Map<String, Value> },
}

#[derive(Debug, PartialEq)]
pub struct Answer {
    pub seq: u64,
    pub result: Result<Reply, Failure>,
    /// Lo que la extensión ha guardado u olvidado, haya ido bien o no.
    pub memory: Vec<Change>,
}

pub fn encode_init(init: &Init) -> String {
    json!({"network": init.network, "preferences": init.preferences, "language": init.language, "texts": init.texts, "memory": init.memory, "programs": init.programs, "token": init.token}).to_string()
}

pub fn decode_init(line: &str) -> Option<Init> {
    let value: Value = serde_json::from_str(line).ok()?;
    let network = value["network"].as_array()?.iter().map(|d| d.as_str().map(Into::into)).collect::<Option<_>>()?;
    let preferences = value["preferences"].as_object()?.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    let language = value["language"].as_str()?.into();
    let texts = serde_json::from_value(value["texts"].clone()).ok()?;
    let memory = serde_json::from_value(value["memory"].clone()).unwrap_or_default();
    let programs = serde_json::from_value(value["programs"].clone()).unwrap_or_default();
    let token = value["token"].as_str().map(Into::into);
    Some(Init { network, preferences, language, texts, memory, programs, token })
}

pub fn encode_query(query: &Query) -> String {
    let op = match &query.op {
        Op::Search => Value::Null,
        Op::Act { view, id } => json!({"type": "act", "view": view, "id": id}),
        Op::Submit { view, values } => json!({"type": "submit", "view": view, "values": values}),
    };
    json!({"seq": query.seq, "command": query.command, "query": query.query, "op": op}).to_string()
}

pub fn decode_query(line: &str) -> Option<Query> {
    let value: Value = serde_json::from_str(line).ok()?;
    let number = |v: &Value| u32::try_from(v.as_u64()?).ok();
    let op = &value["op"];
    let op = match op["type"].as_str() {
        None => Op::Search,
        Some("act") => Op::Act { view: number(&op["view"])?, id: number(&op["id"])? },
        Some("submit") => Op::Submit { view: number(&op["view"])?, values: op["values"].as_object()?.clone() },
        Some(_) => return None,
    };
    Some(Query { seq: value["seq"].as_u64()?, command: value["command"].as_str()?.into(), query: value["query"].as_str()?.into(), op })
}

pub fn encode_answer(answer: &Answer) -> String {
    let mut value = match &answer.result {
        Ok(reply) => json!({"seq": answer.seq, "ok": {"depth": reply.depth, "view": reply.view.as_ref().map(encode_view)}}),
        Err(failure) => {
            let (kind, detail) = match failure {
                Failure::Network => ("network", ""),
                Failure::Permission(host) => ("permission", host.as_str()),
                Failure::Script(message) => ("script", message.as_str()),
                Failure::Timeout => ("timeout", ""),
            };
            json!({"seq": answer.seq, "error": {"kind": kind, "detail": detail}})
        }
    };
    if !answer.memory.is_empty() {
        value["memory"] = answer.memory.iter().map(|c| json!({"name": c.name, "value": c.value, "minutes": c.minutes})).collect();
    }
    value.to_string()
}

fn encode_view(view: &View) -> Value {
    let mut value = match &view.body {
        Body::List(entries) => {
            let items: Vec<Value> = entries.iter().map(|e| json!({"title": e.title, "detail": e.detail, "actions": encode_actions(&e.actions)})).collect();
            json!({"type": "list", "items": items})
        }
        Body::Detail { markdown, actions } => json!({"type": "detail", "markdown": markdown, "actions": encode_actions(actions)}),
        Body::Form { fields, submit } => {
            json!({"type": "form", "fields": fields.iter().map(fields::encode).collect::<Vec<_>>(), "submitTitle": submit})
        }
    };
    value["id"] = view.id.into();
    value["title"] = view.title.clone().into();
    value
}

fn encode_actions(actions: &[Action]) -> Vec<Value> {
    actions
        .iter()
        .map(|a| match a {
            Action::Open(url) => json!({"type": "open", "url": url}),
            Action::Copy { text, secret } => json!({"type": "copy", "text": text, "secret": secret}),
            Action::Run { id, title, confirm, danger } => {
                json!({"type": "run", "id": id, "title": title, "confirm": confirm, "danger": danger})
            }
        })
        .collect()
}
pub fn decode_answer(line: &str) -> Option<Answer> {
    if line.len() > MAX_LINE {
        return None;
    }
    let value: Value = serde_json::from_str(line).ok()?;
    let seq = value["seq"].as_u64()?;
    let result = match value.get("error") {
        Some(error) => {
            let detail = cut(error["detail"].as_str().unwrap_or_default(), MAX_TEXT);
            Err(match error["kind"].as_str()? {
                "network" => Failure::Network,
                "permission" => Failure::Permission(detail),
                "timeout" => Failure::Timeout,
                _ => Failure::Script(detail),
            })
        }
        None => Ok(reply(&value["ok"])?),
    };
    Some(Answer { seq, result, memory: changes(&value["memory"]) })
}

/// Los cambios de memoria, con tope de cuántos y de tamaño.
pub fn changes(value: &Value) -> Vec<Change> {
    let change = |c: &Value| {
        let name = c["name"].as_str().filter(|n| n.len() <= MAX_BYTES)?.to_string();
        let value = c["value"].as_str();
        if value.is_some_and(|v| v.len() > MAX_BYTES) {
            return None;
        }
        let value = value.map(String::from);
        Some(Change { name, value, minutes: c["minutes"].as_u64().unwrap_or_default() })
    };
    value.as_array().map(Vec::as_slice).unwrap_or_default().iter().take(MAX_CHANGES).filter_map(change).collect()
}

/// Lo que responde una petición. `None` si no tiene esa forma.
pub fn reply(value: &Value) -> Option<Reply> {
    let depth = value["depth"].as_u64().filter(|d| *d <= MAX_VIEWS)? as usize;
    let view = match &value["view"] {
        Value::Null => None,
        other => Some(view(other)?),
    };
    // Una vista nueva ocupa alguna profundidad.
    (view.is_none() || depth > 0).then_some(Reply { depth, view })
}

/// Lo que devuelven `list`, `detail` y `form`, recortado.
fn view(value: &Value) -> Option<View> {
    let body = match value["type"].as_str()? {
        "list" => Body::List(value["items"].as_array()?.iter().take(MAX_ENTRIES).map(entry).collect::<Option<_>>()?),
        "detail" => Body::Detail { markdown: cut(value["markdown"].as_str()?, MAX_MARKDOWN), actions: actions(&value["actions"]) },
        "form" => {
            let list = value["fields"].as_array()?.iter().take(MAX_FIELDS);
            let fields: Vec<fields::Field> = list.map(fields::parse).collect::<Option<_>>()?;
            // Dos campos con el mismo nombre se pisarían al enviar.
            if fields.iter().enumerate().any(|(n, f)| fields[..n].iter().any(|g| g.name == f.name)) {
                return None;
            }
            Body::Form { fields, submit: cut(value["submitTitle"].as_str().unwrap_or_default(), MAX_TEXT) }
        }
        _ => return None,
    };
    let title = cut(value["title"].as_str().unwrap_or_default(), MAX_TEXT);
    Some(View { id: value["id"].as_u64()?.try_into().ok()?, title, body })
}

fn entry(value: &Value) -> Option<Entry> {
    let title = cut(value["title"].as_str()?, MAX_TEXT);
    let detail = cut(value["detail"].as_str().unwrap_or_default(), MAX_TEXT);
    Some(Entry { title, detail, actions: actions(&value["actions"]) })
}

fn actions(value: &Value) -> Vec<Action> {
    let mut actions: Vec<Action> = Vec::new();
    for action in value.as_array().map(Vec::as_slice).unwrap_or_default() {
        let action = match action["type"].as_str() {
            Some("open") => action["url"].as_str().filter(|u| is_web(u)).map(|u| Action::Open(u.into())),
            Some("copy") => action["text"].as_str().map(|t| Action::Copy { text: cut(t, MAX_COPY), secret: action["secret"] == true }),
            Some("run") => run_action(action),
            _ => None,
        };
        // Una de abrir y una de copiar como mucho; de código, hasta MAX_RUNS.
        if let Some(action) = action.filter(|a| {
            let same = actions.iter().filter(|b| std::mem::discriminant(a) == std::mem::discriminant(*b)).count();
            same < if matches!(a, Action::Run { .. }) { MAX_RUNS } else { 1 }
        }) {
            actions.push(action);
        }
    }
    actions
}
fn run_action(value: &Value) -> Option<Action> {
    let title = cut(value["title"].as_str()?, MAX_TEXT);
    if title.trim().is_empty() {
        return None;
    }
    let confirm = value["confirm"].as_str().filter(|q| !q.trim().is_empty()).map(|q| cut(q, MAX_TEXT));
    Some(Action::Run { id: value["id"].as_u64()?.try_into().ok()?, title, confirm, danger: value["danger"] == true })
}

fn cut(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// Solo páginas web: nunca un fichero, un programa ni otro protocolo.
pub fn is_web(url: &str) -> bool {
    url.len() <= MAX_URL
        && !url.chars().any(|c| c <= ' ' || c.is_control() || c == '"')
        && ["https://", "http://"].iter().any(|scheme| url.strip_prefix(scheme).is_some_and(|rest| !rest.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_valor_enorme_no_borra_el_anterior() {
        let value = json!([{"name": "k", "value": "x".repeat(MAX_BYTES + 1)}, {"name": "l", "value": null}]);
        let names: Vec<_> = changes(&value).into_iter().map(|c| c.name).collect();
        assert_eq!(names, ["l"]);
    }

    #[test]
    fn el_secreto_viaja_marcado() {
        let found = actions(&json!([{"type": "copy", "text": "x", "secret": true}]));
        assert_eq!(found, [Action::Copy { text: "x".into(), secret: true }]);
        assert_eq!(actions(&Value::Array(encode_actions(&found))), found);
        assert_eq!(actions(&json!([{"type": "copy", "text": "x"}])), [Action::Copy { text: "x".into(), secret: false }]);
    }

    #[test]
    fn el_arranque_va_y_vuelve() {
        let init = Init { network: vec!["a.com".into()], preferences: Default::default(), language: "es".into(), texts: [("A".into(), "B".into())].into(), memory: [("k".into(), ("v".into(), 7))].into(), programs: [("p".into(), "c".into())].into(), token: Some("t".into()) };
        assert_eq!(decode_init(&encode_init(&init)), Some(init));
    }
}
