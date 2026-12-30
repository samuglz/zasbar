//! El motor de JavaScript de una extensión, con sus límites de memoria, pila y tiempo.

use super::{
    fetch::{fetch, Refused, Request, Transport},
    protocol,
};
use serde_json::Value;
use rquickjs::{CatchResultExt, CaughtError, Context, Ctx, Exception, Function, Module, Object, Persistent, Promise, Runtime};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    rc::Rc,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const API: &str = include_str!("api.js");
const MEMORY: usize = 32 * 1024 * 1024;
const STACK: usize = 512 * 1024;
/// Lo que puede tardar cargar o una búsqueda, red incluida.
const LIMIT: Duration = Duration::from_secs(20);

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Open(String),
    Copy(String),
    /// Código de la extensión; `id` es su número en la última lista.
    Run { id: u32, title: String, confirm: Option<String>, danger: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub title: String,
    pub detail: String,
    pub actions: Vec<Action>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    Network,
    Permission(String),
    Script(String),
    Timeout,
}

#[derive(Default)]
struct Clock {
    deadline: Option<Instant>,
    expired: bool,
}

/// El último `fetch` rechazado: su mensaje de error y lo que significa.
type Rejection = Rc<RefCell<Option<(String, Failure)>>>;

pub struct Engine {
    // Lo guardado del motor va antes que él: se suelta primero.
    extension: Persistent<Object<'static>>,
    run: Persistent<Function<'static>>,
    act: Persistent<Function<'static>>,
    context: Context,
    _runtime: Runtime,
    clock: Arc<Mutex<Clock>>,
    rejection: Rejection,
    limit: Duration,
}

impl Engine {
    pub fn load(source: &str, network: Vec<String>, preferences: BTreeMap<String, Value>, send: Box<Transport<'static>>) -> Result<Engine, Failure> {
        Self::with_limit(source, network, preferences, send, LIMIT)
    }

    fn with_limit(source: &str, network: Vec<String>, preferences: BTreeMap<String, Value>, send: Box<Transport<'static>>, limit: Duration) -> Result<Engine, Failure> {
        let failed = |e: rquickjs::Error| Failure::Script(e.to_string());
        let runtime = Runtime::new().map_err(failed)?;
        runtime.set_memory_limit(MEMORY);
        runtime.set_max_stack_size(STACK);
        let clock = Arc::new(Mutex::new(Clock { deadline: Some(Instant::now() + limit), expired: false }));
        let watched = clock.clone();
        runtime.set_interrupt_handler(Some(Box::new(move || {
            let mut clock = watched.lock().unwrap();
            let expired = clock.deadline.is_some_and(|d| Instant::now() > d);
            clock.expired |= expired;
            expired
        })));
        let context = Context::full(&runtime).map_err(failed)?;
        let rejection = Rejection::default();
        let preferences = serde_json::json!(preferences).to_string();
        let loaded = context.with(|ctx| {
            let (refused, send) = (rejection.clone(), Rc::new(RefCell::new(send)));
            let native = Function::new(ctx.clone(), move |ctx: Ctx<'_>, method: String, url: String, headers: Vec<Vec<String>>, body: String| {
                let headers = headers.into_iter().filter_map(|mut h| Some((h.pop()?, h.pop()?))).map(|(value, name)| (name, value)).collect();
                let request = Request { method, url, headers, body };
                match fetch(&network, request, &mut **send.borrow_mut()) {
                    Ok(response) => Ok(vec![response.status.to_string(), response.body]),
                    Err(reason) => {
                        let (message, failure) = describe(reason);
                        *refused.borrow_mut() = Some((message.clone(), failure));
                        Err(Exception::throw_message(&ctx, &message))
                    }
                }
            })?;
            ctx.globals().set("__send", native)?;
            ctx.globals().set("__preferences", ctx.json_parse(preferences)?)?;
            let (api, ready) = Module::declare(ctx.clone(), "zasbar", API)?.eval()?;
            ready.finish::<()>()?;
            let (extension, ready) = Module::declare(ctx.clone(), "extension", source)?.eval()?;
            ready.finish::<()>()?;
            let run: Function = api.get("run")?;
            let act: Function = api.get("act")?;
            Ok::<_, rquickjs::Error>((Persistent::save(&ctx, extension.namespace()?), Persistent::save(&ctx, run), Persistent::save(&ctx, act)))
        });
        let (extension, run, act) = match loaded {
            Ok(loaded) => loaded,
            Err(e) if clock.lock().unwrap().expired => {
                let _ = e;
                return Err(Failure::Timeout);
            }
            Err(e) => return Err(Failure::Script(context.with(|ctx| message(&ctx, e)))),
        };
        Ok(Engine { extension, run, act, context, _runtime: runtime, clock, rejection, limit })
    }

    pub fn search(&mut self, command: &str, query: &str) -> Result<Vec<Entry>, Failure> {
        let json = self.call(|engine, ctx| {
            let extension = engine.extension.clone().restore(ctx)?;
            engine.run.clone().restore(ctx)?.call::<_, Promise>((extension, command, query))?.finish()
        })?;
        serde_json::from_str(&json)
            .ok()
            .and_then(|value| protocol::entries(&value))
            .ok_or_else(|| Failure::Script("The command did not return a list".into()))
    }

    /// Ejecuta la acción con ese número de la última lista.
    pub fn act(&mut self, id: u32) -> Result<(), Failure> {
        self.call(|engine, ctx| engine.act.clone().restore(ctx)?.call::<_, Promise>((id,))?.finish())?;
        Ok(())
    }

    /// Una llamada a la extensión, con su plazo, y su error ya clasificado.
    fn call(&self, run: impl for<'js> FnOnce(&Self, &Ctx<'js>) -> rquickjs::Result<String>) -> Result<String, Failure> {
        *self.clock.lock().unwrap() = Clock { deadline: Some(Instant::now() + self.limit), expired: false };
        *self.rejection.borrow_mut() = None;
        let result = self.context.with(|ctx| {
            run(self, &ctx).catch(&ctx).map_err(|e| match e {
                CaughtError::Error(rquickjs::Error::WouldBlock) => "The command never finished".to_string(),
                e => e.to_string(),
            })
        });
        result.map_err(|message| match self.rejection.borrow().as_ref() {
            _ if self.clock.lock().unwrap().expired => Failure::Timeout,
            Some((refused, failure)) if message.contains(refused) => failure.clone(),
            _ => {
                let first = message.lines().next().unwrap_or_default();
                // El aviso ya dice que es un error de la extensión.
                Failure::Script(first.strip_prefix("Error: ").unwrap_or(first).chars().take(200).collect())
            }
        })
    }
}

fn message(ctx: &Ctx<'_>, error: rquickjs::Error) -> String {
    let text = Err::<(), _>(error).catch(ctx).map_or_else(|e| e.to_string(), |_| String::new());
    text.lines().next().unwrap_or_default().chars().take(200).collect()
}

fn describe(reason: Refused) -> (String, Failure) {
    match reason {
        Refused::Host(host) => (format!("Permission denied: {host}"), Failure::Permission(host)),
        Refused::Network => ("Network error".into(), Failure::Network),
        other => {
            let message = format!("Request refused: {other:?}");
            (message.clone(), Failure::Script(message))
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::extensions::protocol::{decode_answer, encode_answer, Answer};
    use crate::platform::http::Reply;

    fn engine(source: &str) -> Result<Engine, Failure> {
        let preferences = [("token".to_string(), "tk".into())].into();
        let send = Box::new(|_: &crate::features::extensions::fetch::Request, _: &str, _: &str| {
            Some(Reply { status: 200, location: None, body: br#"{"n":7}"#.to_vec() })
        });
        Engine::with_limit(source, vec!["api.github.com".into()], preferences, send, Duration::from_secs(1))
    }

    fn run(source: &str) -> Result<Vec<Entry>, Failure> {
        engine(&format!("import {{ list, open, copy, preferences }} from \"zasbar\";\n{source}"))?.search("c", "café")
    }

    #[test]
    fn devuelve_la_lista() {
        let got = run(r#"export async function c(q) {
            const r = await fetch("https://api.github.com/x");
            return list([{ title: q + " " + (await r.json()).n + " " + preferences.token, detail: "ñ",
                           actions: [open("https://a.b"), copy("x"), open("https://c.d")] }]);
        }"#)
        .unwrap();
        assert_eq!(got[0].title, "café 7 tk");
        assert_eq!(got[0].actions, [Action::Open("https://a.b".into()), Action::Copy("x".into())]);
    }

    #[test]
    fn la_basura_no_rompe_nada() {
        for body in ["return null", "return list(null)", "return list([{ title: 5 }])", "throw new Error('x')", "return new Promise(() => {})"] {
            assert!(run(&format!("export function c() {{ {body} }}")).is_err(), "{body}");
        }
        assert!(run("export function otra() {}").is_err());
        assert!(run("esto no es javascript").is_err());
        assert_eq!(run("export function c() { return list(Array.from({length: 10000}, () => ({ title: 't' }))) }").unwrap().len(), 50);
        let got = run(r#"export function c() { return list([{ title: "t", actions: [open("file:///c:/x.exe"), open("calc.exe")] }]) }"#).unwrap();
        assert!(got[0].actions.is_empty());
        // Una comilla rompería el argumento con el que se abre en el Explorador.
        let got = run(r#"export function c() { return list([{ title: "t", actions: [open('https://a.b/"/root,C:\\x.exe')] }]) }"#).unwrap();
        assert!(got[0].actions.is_empty());
    }

    #[test]
    fn corta_lo_que_no_acaba() {
        assert!(matches!(run("export function c() { for(;;){} }"), Err(Failure::Timeout)));
        assert!(matches!(run("for(;;){}"), Err(Failure::Timeout)));
        assert!(run("export function c() { const a=[]; for(;;) a.push(new Array(1e5).fill(1)) }").is_err());
    }

    #[test]
    fn sin_permiso_no_sale() {
        let got = run(r#"export async function c() { await fetch("https://example.com/") }"#);
        assert_eq!(got.unwrap_err(), Failure::Permission("example.com".into()));
    }

    #[test]
    fn sin_acceso_al_sistema() {
        let got = run("export function c() { return list([{ title: [typeof process, typeof require, typeof std, typeof os, typeof __send].join() }]) }").unwrap();
        assert_eq!(got[0].title, "undefined,undefined,undefined,undefined,undefined");
    }

    #[test]
    fn las_acciones_ejecutan_codigo() {
        let mut engine = engine(r#"import { list, action } from "zasbar";
            let closed = 0;
            export function c() {
                return list([{ title: "cerradas " + closed, actions: [
                    action("Cerrar", async () => { await fetch("https://api.github.com/x", { method: "PATCH" }); closed++; }, { confirm: "¿Seguro?", danger: true }),
                    action("Falla", () => fetch("https://example.com/"))] }]);
            }"#)
        .unwrap();
        let got = engine.search("c", "").unwrap();
        assert_eq!(got[0].actions[0], Action::Run { id: 0, title: "Cerrar".into(), confirm: Some("¿Seguro?".into()), danger: true });
        assert_eq!(got[0].actions[1], Action::Run { id: 1, title: "Falla".into(), confirm: None, danger: false });
        engine.act(0).unwrap();
        assert_eq!(engine.search("c", "").unwrap()[0].title, "cerradas 1");
        assert_eq!(engine.act(1), Err(Failure::Permission("example.com".into())));
        assert!(engine.act(99).is_err());
        let answer = Answer { seq: 1, result: Ok(got) };
        assert_eq!(decode_answer(&encode_answer(&answer)), Some(answer));
    }

    #[test]
    fn el_ejemplo_funciona() {
        let source = include_str!("../../../examples/extensions/github/index.js");
        let load = |token: &str| {
            let send = Box::new(|_: &crate::features::extensions::fetch::Request, _: &str, path: &str| {
                let body: &[u8] = if path.starts_with("/search/repositories") {
                    br#"{"items":[{"full_name":"a/b","stargazers_count":3,"html_url":"https://github.com/a/b"}]}"#
                } else {
                    br#"{"items":[{"title":"Fix it","number":4,"repository_url":"https://api.github.com/repos/a/b","html_url":"https://github.com/a/b/pull/4"}]}"#
                };
                Some(Reply { status: 200, location: None, body: body.to_vec() })
            });
            let preferences = [("token".to_string(), token.to_string())].into_iter().filter(|p| !p.1.is_empty()).map(|(k, v)| (k, v.into())).collect();
            Engine::load(source, vec!["api.github.com".into()], preferences, send).unwrap()
        };
        let mut anonymous = load("");
        assert!(anonymous.search("searchRepos", "").unwrap()[0].actions.is_empty());
        let repo = &anonymous.search("searchRepos", "a").unwrap()[0];
        assert_eq!((repo.title.as_str(), repo.detail.as_str()), ("a/b", "★ 3"));
        assert_eq!(repo.actions[0], Action::Open("https://github.com/a/b".into()));
        assert!(matches!(anonymous.search("myPullRequests", ""), Err(Failure::Script(m)) if m.starts_with("Add your token")));
        let pr = &load("t").search("myPullRequests", "").unwrap()[0];
        assert_eq!((pr.title.as_str(), pr.detail.as_str()), ("Fix it", "a/b #4"));
    }

    #[test]
    fn ida_y_vuelta_del_protocolo() {
        let entry = Entry { title: "café\nx".into(), detail: "ñ".into(), actions: vec![Action::Copy("a\nb".into()), Action::Open("https://a.b".into())] };
        let answer = Answer { seq: 3, result: Ok(vec![entry]) };
        let line = encode_answer(&answer);
        assert!(!line.contains('\n'));
        assert_eq!(decode_answer(&line), Some(answer));
        let failed = Answer { seq: 4, result: Err(Failure::Permission("x.com".into())) };
        assert_eq!(decode_answer(&encode_answer(&failed)), Some(failed));
        let bad = r#"{"seq":1,"ok":{"type":"list","items":[{"title":"t","actions":[{"type":"open","url":"file:///x"}]}]}}"#;
        assert!(decode_answer(bad).unwrap().result.unwrap()[0].actions.is_empty());
        assert!(decode_answer(&" ".repeat(9 * 1024 * 1024)).is_none());
    }
}
