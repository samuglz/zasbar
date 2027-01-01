//! El motor de JavaScript de una extensión, con sus límites de memoria, pila y tiempo.

use super::{
    fetch::{fetch, Refused, Request, Transport},
    fields::Field,
    memory::Change,
    protocol::{self, Init},
};
use crate::platform::{hash, process};
use serde_json::Value;
use rquickjs::{CatchResultExt, CaughtError, Context, Ctx, Exception, Function, Module, Object, Persistent, Promise, Runtime};
use std::{
    cell::RefCell,
    path::Path,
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
    /// `secret`: fuera de los historiales y se borra solo.
    Copy { text: String, secret: bool },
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

#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    List(Vec<Entry>),
    Detail { markdown: String, actions: Vec<Action> },
    /// `submit` es el texto del botón; vacío, el de siempre.
    Form { fields: Vec<Field>, submit: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// Lo pone la extensión; con él se piden sus acciones y se envía.
    pub id: u32,
    pub title: String,
    pub body: Body,
}

/// Cuántas vistas quedan abiertas y la de arriba; sin ella, la que hubiera no cambia.
#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub depth: usize,
    pub view: Option<View>,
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
    api: Persistent<Object<'static>>,
    context: Context,
    _runtime: Runtime,
    clock: Arc<Mutex<Clock>>,
    rejection: Rejection,
    limit: Duration,
}

impl Engine {
    pub fn load(source: &str, init: Init, send: Box<Transport<'static>>) -> Result<Engine, Failure> {
        Self::with_limit(source, init, send, LIMIT)
    }

    fn with_limit(source: &str, init: Init, send: Box<Transport<'static>>, limit: Duration) -> Result<Engine, Failure> {
        let Init { network, preferences, language, texts, memory, programs, token } = init;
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
            let timer = clock.clone();
            let run = Function::new(ctx.clone(), move |ctx: Ctx<'_>, name: String, args: Vec<String>, env: Vec<Vec<String>>, input: String| {
                let Some(path) = programs.get(&name) else { return Err(Exception::throw_message(&ctx, &format!("Unknown program: {name}"))) };
                let env: Vec<(String, String)> = env.into_iter().filter_map(|mut e| Some((e.pop()?, e.pop()?))).map(|(value, name)| (name, value)).collect();
                // Le queda lo que le quede a la llamada.
                let left = timer.lock().unwrap().deadline.map_or(limit, |d| d.saturating_duration_since(Instant::now()));
                match process::run(Path::new(path), &args, &env, input.as_bytes(), left) {
                    Ok(out) => Ok(vec![out.code.to_string(), out.stdout, out.stderr]),
                    Err(why) => Err(Exception::throw_message(&ctx, match why {
                        process::RunError::Start => "The program could not be started",
                        process::RunError::Timeout => "The program took too long",
                        process::RunError::TooBig => "The program wrote too much",
                    })),
                }
            })?;
            let random = Function::new(ctx.clone(), |ctx: Ctx<'_>, count: usize| {
                // Se pide siempre el máximo, que es poco, y se entrega lo pedido.
                match hash::random::<1024>() {
                    Some(bytes) => Ok(bytes[..count.min(1024)].to_vec()),
                    None => Err(Exception::throw_message(&ctx, "No random bytes available")),
                }
            })?;
            ctx.globals().set("__random", random)?;
            ctx.globals().set("__run", run)?;
            ctx.globals().set("__send", native)?;
            ctx.globals().set("__preferences", ctx.json_parse(preferences)?)?;
            ctx.globals().set("__language", language)?;
            ctx.globals().set("__texts", ctx.json_parse(serde_json::json!(texts).to_string())?)?;
            ctx.globals().set("__token", token)?;
            ctx.globals().set("__memory", ctx.json_parse(serde_json::json!(memory).to_string())?)?;
            let (api, ready) = Module::declare(ctx.clone(), "zasbar", API)?.eval()?;
            ready.finish::<()>()?;
            let (extension, ready) = Module::declare(ctx.clone(), "extension", source)?.eval()?;
            ready.finish::<()>()?;
            Ok::<_, rquickjs::Error>((Persistent::save(&ctx, extension.namespace()?), Persistent::save(&ctx, api.namespace()?)))
        });
        let (extension, api) = match loaded {
            Ok(loaded) => loaded,
            Err(_) if clock.lock().unwrap().expired => return Err(Failure::Timeout),
            Err(e) => return Err(Failure::Script(context.with(|ctx| message(&ctx, e)))),
        };
        Ok(Engine { extension, api, context, _runtime: runtime, clock, rejection, limit })
    }

    /// Abre un comando: lo que hubiera abierto se olvida.
    pub fn search(&mut self, command: &str, query: &str) -> Result<Reply, Failure> {
        let reply = self.reply(|engine, ctx| {
            let extension = engine.extension.clone().restore(ctx)?;
            engine.function(ctx, "start")?.call::<_, Promise>((extension, command, query))?.finish()
        })?;
        // Un comando tiene que enseñar algo.
        if reply.view.is_none() {
            return Err(not_a_view());
        }
        Ok(reply)
    }

    /// Ejecuta la acción `id` de la vista `view`.
    pub fn act(&mut self, view: u32, id: u32) -> Result<Reply, Failure> {
        self.reply(|engine, ctx| engine.function(ctx, "act")?.call::<_, Promise>((view, id))?.finish())
    }

    pub fn submit(&mut self, view: u32, values: &serde_json::Map<String, Value>) -> Result<Reply, Failure> {
        let values = serde_json::json!(values).to_string();
        self.reply(|engine, ctx| engine.function(ctx, "submit")?.call::<_, Promise>((view, values))?.finish())
    }

    /// Lo guardado u olvidado desde la última vez.
    pub fn take_memory(&mut self) -> Vec<Change> {
        let json = self.call(|engine, ctx| engine.function(ctx, "changes")?.call::<_, String>(()));
        let value = json.ok().and_then(|json| serde_json::from_str(&json).ok()).unwrap_or(Value::Null);
        protocol::changes(&value)
    }

    fn function<'js>(&self, ctx: &Ctx<'js>, name: &str) -> rquickjs::Result<Function<'js>> {
        self.api.clone().restore(ctx)?.get(name)
    }

    fn reply(&self, run: impl for<'js> FnOnce(&Self, &Ctx<'js>) -> rquickjs::Result<String>) -> Result<Reply, Failure> {
        let json = self.call(run)?;
        serde_json::from_str(&json)
            .ok()
            .and_then(|value| protocol::reply(&value))
            .ok_or_else(not_a_view)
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

fn not_a_view() -> Failure {
    Failure::Script("The command did not return a list, a detail or a form".into())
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
    use std::collections::BTreeMap;
    use crate::features::extensions::{fields, protocol::{decode_answer, encode_answer, Answer}};
    use crate::platform::http::Reply as Response;

    fn init(preferences: BTreeMap<String, Value>) -> Init {
        let texts = [("Created #{number}".to_string(), "Creada #{number}".to_string())].into();
        let memory = [("old".to_string(), ("v".to_string(), 1))].into();
        Init { network: vec!["api.github.com".into()], preferences, language: "es".into(), texts, memory, programs: programs(), token: Some("tk".into()) }
    }

    #[test]
    fn la_memoria_se_lee_y_los_cambios_salen_aunque_falle() {
        let source = r#"import { list, memory, oauth } from "zasbar";
            export function c() {
                memory.set("key", "s1", { minutes: 5 });
                memory.remove("gone");
                return list([memory.get("key"), memory.get("old"), memory.get("gone"), oauth.token].map(v => ({ title: String(v) })));
            }
            export function bad() { memory.set("b", "1"); throw new Error("no"); }"#;
        let mut engine = engine(source).unwrap();
        let titles: Vec<String> = entries(engine.search("c", "").unwrap()).into_iter().map(|e| e.title).collect();
        assert_eq!(titles, ["s1", "undefined", "undefined", "tk"]);
        let changes = engine.take_memory();
        assert_eq!((changes[0].value.as_deref(), changes[0].minutes, changes[1].value.as_deref()), (Some("s1"), 5, None));
        assert!(engine.search("bad", "").is_err());
        assert_eq!(engine.take_memory()[0].name, "b");
        assert!(engine.take_memory().is_empty());
    }

    fn programs() -> BTreeMap<String, String> {
        [("cmd".to_string(), crate::platform::shell::system(r"System32\cmd.exe").to_string_lossy().into_owned())].into()
    }

    #[test]
    fn solo_ejecuta_los_programas_declarados() {
        let source = r#"import { list, run } from "zasbar";
            export async function c() {
                const out = await run("cmd", ["/d", "/c", "echo", "a b", "%X%"], { env: { X: "y" } });
                return list([{ title: out.code + " " + out.stdout.trim() }]);
            }
            export async function other() { await run("powershell", []); }
            export async function slow() { await run("cmd", ["/d", "/c", "ping -n 30 127.0.0.1"]); }"#;
        let mut engine = engine(source).unwrap();
        assert_eq!(entries(engine.search("c", "").unwrap())[0].title, "0 \"a b\" y");
        assert_eq!(engine.search("other", ""), Err(Failure::Script("Unknown program: powershell".into())));
        let started = Instant::now();
        assert!(engine.search("slow", "").is_err() && started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn copiar_como_secreto() {
        let found = run("export const c = () => list([{ title: 'a', actions: [copy('x', { secret: true })] }]);").unwrap();
        assert_eq!(found[0].actions, [Action::Copy { text: "x".into(), secret: true }]);
    }

    #[test]
    fn el_codigo_traduce() {
        let source = r#"import { list, t, language } from "zasbar";
            export const c = () => list([t("Created #{number}", { number: 7 }), t("Nope {x}"), t("constructor"), language].map(title => ({ title })));"#;
        let titles: Vec<String> = entries(engine(source).unwrap().search("c", "").unwrap()).into_iter().map(|e| e.title).collect();
        assert_eq!(titles, ["Creada #7", "Nope {x}", "constructor", "es"]);
    }

    fn engine(source: &str) -> Result<Engine, Failure> {
        let preferences = [("token".to_string(), "tk".into())].into();
        let send = Box::new(|_: &crate::features::extensions::fetch::Request, _: &str, _: &str| {
            Some(Response { status: 200, location: None, body: br#"{"n":7}"#.to_vec() })
        });
        Engine::with_limit(source, init(preferences), send, Duration::from_secs(1))
    }

    fn run(source: &str) -> Result<Vec<Entry>, Failure> {
        engine(&format!("import {{ list, open, copy, preferences }} from \"zasbar\";\n{source}"))?.search("c", "café").map(entries)
    }

    /// La vista de arriba como lista.
    fn entries(reply: Reply) -> Vec<Entry> {
        match reply.view.map(|v| v.body) {
            Some(Body::List(entries)) => entries,
            other => panic!("no es una lista: {other:?}"),
        }
    }

    const VIEWS: &str = r#"import { list, detail, form, action, text, toggle } from "zasbar";
        let made = [], reads = 0;
        export function c() {
            reads++;
            return list([{ title: "lecturas " + reads + " " + made.join(), actions: [
                action("Ver", () => detail({ title: "D", markdown: "uno", actions: [action("Más", () => detail({ markdown: "dos" })), action("Nada", () => {})] })),
                action("Nuevo", () => form({ title: "F", submitTitle: "Crear", fields: [text("t", "T", { required: true }), toggle("b", "B")],
                    submit: v => { if (v.t === "mal") throw new Error("no vale"); made.push(v.t); } })),
                action("Nada", () => {})] }]);
        }
        export function solo() { return form({ title: "S", fields: [], submit: () => {} }); }"#;

    fn id(reply: &Reply) -> u32 {
        reply.view.as_ref().unwrap().id
    }

    fn values(t: &str) -> serde_json::Map<String, Value> {
        [("t".to_string(), Value::from(t))].into_iter().collect()
    }

    #[test]
    fn una_accion_apila_un_detalle_y_una_vista_antigua_descarta_las_de_encima() {
        let mut engine = engine(VIEWS).unwrap();
        let root = engine.search("c", "").unwrap();
        let first = engine.act(id(&root), 0).unwrap();
        assert_eq!((first.depth, first.view.as_ref().unwrap().title.as_str()), (2, "D"));
        assert!(matches!(&first.view.as_ref().unwrap().body, Body::Detail { markdown, actions } if markdown == "uno" && actions.len() == 2));
        assert_eq!(engine.act(id(&first), 0).unwrap().depth, 3);
        // Sin resultado: se vuelve a pedir la de esa profundidad, con el mismo número.
        let again = engine.act(id(&first), 1).unwrap();
        assert_eq!((again.depth, id(&again)), (2, id(&first)));
        let again = engine.act(id(&root), 2).unwrap();
        assert_eq!((again.depth, id(&again)), (1, id(&root)));
        assert!(entries(again)[0].title.starts_with("lecturas 2"));
        assert!(engine.act(id(&first), 1).is_err());
    }

    #[test]
    fn enviar_quita_el_formulario_y_refresca() {
        let mut engine = engine(VIEWS).unwrap();
        let root = engine.search("c", "").unwrap();
        let form = engine.act(id(&root), 1).unwrap();
        assert!(matches!(&form.view.as_ref().unwrap().body, Body::Form { fields, submit } if fields.len() == 2 && submit == "Crear"));
        assert!(engine.submit(id(&form), &values("mal")).is_err());
        let after = engine.submit(id(&form), &values("hola")).unwrap();
        assert_eq!((after.depth, id(&after)), (1, id(&root)));
        assert!(entries(after)[0].title.ends_with("hola"));
        assert!(engine.submit(id(&form), &values("otra")).is_err());
        let alone = engine.search("solo", "").unwrap();
        assert_eq!(engine.submit(id(&alone), &Default::default()).unwrap(), Reply { depth: 0, view: None });
    }

    #[test]
    fn no_mas_de_8_vistas() {
        let mut engine = engine(r#"import { detail, action } from "zasbar";
            const more = () => detail({ markdown: "m", actions: [action("Más", more)] });
            export const c = more;"#).unwrap();
        let mut top = engine.search("c", "").unwrap();
        for _ in 0..7 {
            top = engine.act(id(&top), 0).unwrap();
        }
        assert_eq!(top.depth, 8);
        assert!(engine.act(id(&top), 0).is_err());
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
        assert_eq!(got[0].actions, [Action::Open("https://a.b".into()), Action::Copy { text: "x".into(), secret: false }]);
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
    fn da_bytes_al_azar() {
        let got = run(r#"import { random } from "zasbar";
            export function c() {
                const [a, b] = [random(32), random(32)];
                return list([{ title: [a.length, random(5000).length, random(-1).length, a.join() !== b.join(), a.every(n => n >= 0 && n < 256)].join() }]);
            }"#)
        .unwrap();
        assert_eq!(got[0].title, "32,1024,0,true,true");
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
        let reply = engine.search("c", "").unwrap();
        let view = id(&reply);
        let got = entries(reply.clone());
        assert_eq!(got[0].actions[0], Action::Run { id: 0, title: "Cerrar".into(), confirm: Some("¿Seguro?".into()), danger: true });
        assert_eq!(got[0].actions[1], Action::Run { id: 1, title: "Falla".into(), confirm: None, danger: false });
        assert_eq!(entries(engine.act(view, 0).unwrap())[0].title, "cerradas 1");
        assert_eq!(engine.act(view, 1), Err(Failure::Permission("example.com".into())));
        assert!(engine.act(view, 99).is_err());
        let answer = Answer { seq: 1, result: Ok(reply), memory: vec![] };
        assert_eq!(decode_answer(&encode_answer(&answer)), Some(answer));
    }

    #[test]
    fn el_ejemplo_funciona() {
        let source = include_str!("../../../examples/extensions/github/index.js");
        let load = |token: &str| {
            let send = Box::new(|_: &crate::features::extensions::fetch::Request, _: &str, path: &str| {
                let body: &[u8] = if path == "/repos/a/b/readme" {
                    b"# a/b"
                } else if path == "/repos/a/b/issues" {
                    br#"{"number":7,"html_url":"https://github.com/a/b/issues/7"}"#
                } else if path.starts_with("/search/repositories") {
                    br#"{"items":[{"full_name":"a/b","stargazers_count":3,"html_url":"https://github.com/a/b"}]}"#
                } else {
                    br#"{"items":[{"title":"Fix it","number":4,"repository_url":"https://api.github.com/repos/a/b","html_url":"https://github.com/a/b/pull/4"}]}"#
                };
                Some(Response { status: 200, location: None, body: body.to_vec() })
            });
            let preferences = [("token".to_string(), token.to_string())].into_iter().filter(|p| !p.1.is_empty()).map(|(k, v)| (k, v.into())).collect();
            Engine::load(source, init(preferences), send).unwrap()
        };
        let mut anonymous = load("");
        assert!(entries(anonymous.search("searchRepos", "").unwrap())[0].actions.is_empty());
        let repo = &entries(anonymous.search("searchRepos", "a").unwrap())[0];
        assert_eq!((repo.title.as_str(), repo.detail.as_str()), ("a/b", "★ 3"));
        assert_eq!(repo.actions[0], Action::Open("https://github.com/a/b".into()));
        assert!(matches!(anonymous.search("myPullRequests", ""), Err(Failure::Script(m)) if m.starts_with("Add your token")));
        let pr = &entries(load("t").search("myPullRequests", "").unwrap())[0];
        assert_eq!((pr.title.as_str(), pr.detail.as_str()), ("Fix it", "a/b #4"));

        // Ver el README abre un detalle y crear una incidencia es un formulario.
        let mut engine = load("t");
        let found = engine.search("searchRepos", "a").unwrap();
        let readme = engine.act(found.view.as_ref().unwrap().id, 0).unwrap().view.unwrap();
        assert!(matches!(readme.body, Body::Detail { markdown, .. } if markdown == "# a/b"));
        let empty = engine.search("createIssue", "").unwrap().view.unwrap();
        assert!(matches!(&empty.body, Body::Form { fields, .. } if fields.len() == 3));
        let values = serde_json::json!({"repo": "a/b", "title": "T"});
        let created = engine.submit(empty.id, values.as_object().unwrap()).unwrap().view.unwrap();
        assert!(matches!(created.body, Body::Detail { markdown, .. } if markdown.contains("#7")));

        // En español: todo lo que pasa por `t` está en el archivo, y los iconos valen.
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/extensions/github");
        let texts = crate::features::extensions::texts::load(&dir, "es");
        let mut keys = 0;
        for after in source.split("t(\"").collect::<Vec<_>>().windows(2) {
            if !after[0].ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                let key = after[1].split('"').next().unwrap();
                assert!(texts.contains_key(key), "{key}");
                keys += 1;
            }
        }
        assert!(keys > 5);
        let send = Box::new(|_: &crate::features::extensions::fetch::Request, _: &str, _: &str| {
            Some(Response { status: 200, location: None, body: br#"{"items":[{"full_name":"a/b","html_url":"https://github.com/a/b"}]}"#.to_vec() })
        });
        let mut spanish = Engine::load(source, Init { texts, ..init([("token".to_string(), "t".into())].into()) }, send).unwrap();
        let actions = entries(spanish.search("searchRepos", "a").unwrap())[0].actions.clone();
        assert!(actions.iter().any(|a| matches!(a, Action::Run { title, .. } if title == "Ver README")), "{actions:?}");
        assert_eq!(spanish.search("createIssue", "").unwrap().view.unwrap().title, "Crear incidencia");
        for icon in ["icon.svg", "icon-dark.svg"] {
            assert!(crate::features::extensions::picture::valid(&dir.join(icon)), "{icon}");
        }
    }

    #[test]
    fn ida_y_vuelta_del_protocolo() {
        let entry = Entry { title: "café\nx".into(), detail: "ñ".into(), actions: vec![Action::Copy { text: "a\nb".into(), secret: false }, Action::Open("https://a.b".into())] };
        let field = fields::parse(&serde_json::json!({"type": "select", "name": "s", "title": "S", "options": ["a"], "value": "a"})).unwrap();
        for body in [
            Body::List(vec![entry]),
            Body::Detail { markdown: "# m".into(), actions: vec![Action::Copy { text: "c".into(), secret: false }] },
            Body::Form { fields: vec![field], submit: "Ir".into() },
        ] {
            let answer = Answer { seq: 3, result: Ok(Reply { depth: 2, view: Some(View { id: 7, title: "T".into(), body }) }), memory: vec![] };
            let line = encode_answer(&answer);
            assert!(!line.contains('\n'));
            assert_eq!(decode_answer(&line), Some(answer));
        }
        let failed = Answer { seq: 4, result: Err(Failure::Permission("x.com".into())), memory: vec![] };
        assert_eq!(decode_answer(&encode_answer(&failed)), Some(failed));
        let ok = |view: &str| format!(r#"{{"seq":1,"ok":{{"depth":1,"view":{view}}}}}"#);
        let bad = ok(r#"{"id":1,"type":"detail","markdown":"m","actions":[{"type":"open","url":"file:///x"}]}"#);
        let Ok(Reply { view: Some(View { body: Body::Detail { actions, .. }, .. }), .. }) = decode_answer(&bad).unwrap().result else { panic!() };
        assert!(actions.is_empty());
        assert!(decode_answer(&ok(r#"{"id":1,"type":"form","fields":[{"type":"file","name":"a","title":"A"}]}"#)).is_none());
        assert!(decode_answer(r#"{"seq":1,"ok":{"depth":9,"view":null}}"#).is_none());
        assert!(decode_answer(&" ".repeat(9 * 1024 * 1024)).is_none());
    }
}
