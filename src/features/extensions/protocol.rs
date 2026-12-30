//! Los mensajes entre Zasbar y el proceso de la extensión: un JSON por línea. Lo que llega del
//! proceso no es de fiar: se comprueba la forma, los tamaños y las direcciones.

use super::engine::{Action, Entry, Failure};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const MAX_LINE: usize = 8 * 1024 * 1024;
const MAX_ENTRIES: usize = 50;
const MAX_TEXT: usize = 200;
const MAX_COPY: usize = 100_000;
const MAX_URL: usize = 2000;
const MAX_RUNS: usize = 5;

/// Lo primero que recibe el proceso. Los dominios son los que aprobó el usuario, no los que
/// ponga ahora el manifiesto.
#[derive(Debug, PartialEq)]
pub struct Init {
    pub network: Vec<String>,
    pub preferences: BTreeMap<String, String>,
}

#[derive(Debug, PartialEq)]
pub struct Query {
    pub seq: u64,
    pub command: String,
    pub query: String,
    /// Antes de buscar, ejecutar esta acción: la lista en la que estaba y su número.
    pub act: Option<(u64, u32)>,
}

#[derive(Debug, PartialEq)]
pub struct Answer {
    pub seq: u64,
    pub result: Result<Vec<Entry>, Failure>,
}

pub fn encode_init(init: &Init) -> String {
    json!({"network": init.network, "preferences": init.preferences}).to_string()
}

pub fn decode_init(line: &str) -> Option<Init> {
    let value: Value = serde_json::from_str(line).ok()?;
    let network = value["network"].as_array()?.iter().map(|d| d.as_str().map(Into::into)).collect::<Option<_>>()?;
    let preferences = value["preferences"].as_object()?.iter().map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect::<Option<_>>()?;
    Some(Init { network, preferences })
}

pub fn encode_query(query: &Query) -> String {
    let act = query.act.map(|(list, id)| json!({"list": list, "id": id}));
    json!({"seq": query.seq, "command": query.command, "query": query.query, "act": act}).to_string()
}

pub fn decode_query(line: &str) -> Option<Query> {
    let value: Value = serde_json::from_str(line).ok()?;
    let act = match &value["act"] {
        Value::Null => None,
        act => Some((act["list"].as_u64()?, act["id"].as_u64()?.try_into().ok()?)),
    };
    Some(Query { seq: value["seq"].as_u64()?, command: value["command"].as_str()?.into(), query: value["query"].as_str()?.into(), act })
}

pub fn encode_answer(answer: &Answer) -> String {
    match &answer.result {
        Ok(entries) => {
            let items: Vec<Value> = entries
                .iter()
                .map(|e| {
                    let actions: Vec<Value> = e
                        .actions
                        .iter()
                        .map(|a| match a {
                            Action::Open(url) => json!({"type": "open", "url": url}),
                            Action::Copy(text) => json!({"type": "copy", "text": text}),
                            Action::Run { id, title, confirm, danger } => {
                                json!({"type": "run", "id": id, "title": title, "confirm": confirm, "danger": danger})
                            }
                        })
                        .collect();
                    json!({"title": e.title, "detail": e.detail, "actions": actions})
                })
                .collect();
            json!({"seq": answer.seq, "ok": {"type": "list", "items": items}})
        }
        Err(failure) => {
            let (kind, detail) = match failure {
                Failure::Network => ("network", ""),
                Failure::Permission(host) => ("permission", host.as_str()),
                Failure::Script(message) => ("script", message.as_str()),
                Failure::Timeout => ("timeout", ""),
            };
            json!({"seq": answer.seq, "error": {"kind": kind, "detail": detail}})
        }
    }
    .to_string()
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
        None => Ok(entries(&value["ok"])?),
    };
    Some(Answer { seq, result })
}

/// Lo que devuelve `list(...)`, recortado. `None` si no tiene esa forma.
pub fn entries(value: &Value) -> Option<Vec<Entry>> {
    if value["type"] != "list" {
        return None;
    }
    value["items"].as_array()?.iter().take(MAX_ENTRIES).map(entry).collect()
}

fn entry(value: &Value) -> Option<Entry> {
    let title = cut(value["title"].as_str()?, MAX_TEXT);
    let detail = cut(value["detail"].as_str().unwrap_or_default(), MAX_TEXT);
    let mut actions: Vec<Action> = Vec::new();
    for action in value["actions"].as_array().map(Vec::as_slice).unwrap_or_default() {
        let action = match action["type"].as_str() {
            Some("open") => action["url"].as_str().filter(|u| is_web(u)).map(|u| Action::Open(u.into())),
            Some("copy") => action["text"].as_str().map(|t| Action::Copy(cut(t, MAX_COPY))),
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
    Some(Entry { title, detail, actions })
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
