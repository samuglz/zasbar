//! OAuth 2.0 de las extensiones: navegador con PKCE (RFC 8252) o código en pantalla (RFC 8628).
//! La red, el navegador y la espera se reciben de fuera.

use super::{fetch, memory};
use crate::{features::i18n::tr, platform::hash};
use serde_json::Value;
use std::{
    io::{ErrorKind, Read, Write},
    net::{TcpListener, TcpStream},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const MAX_SCOPES: usize = 20;
/// Lo que pone Zasbar en la dirección: el manifiesto no puede cambiarlo.
const RESERVED: [&str; 7] = ["response_type", "client_id", "redirect_uri", "scope", "state", "code_challenge", "code_challenge_method"];

#[derive(Clone, Debug, PartialEq)]
pub enum Start {
    Browser(String),
    Device(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Provider {
    pub name: String,
    pub start: Start,
    pub token: String,
    pub app: Option<App>,
    pub scopes: Vec<String>,
    pub params: Vec<(String, String)>,
    pub port: Option<u16>,
}

/// La aplicación registrada en el proveedor.
#[derive(Clone, Debug, PartialEq)]
pub struct App {
    pub id: String,
    pub secret: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tokens {
    pub access: String,
    pub refresh: Option<String>,
    pub expires_ms: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Failed {
    Network,
    /// La sesión ya no vale.
    Rejected,
    /// El proveedor ha contestado con otro fallo: la sesión se conserva.
    Refused,
    Denied,
    Timeout,
    Cancelled,
    Port,
}

/// POST de un formulario pidiendo JSON: estado y cuerpo.
pub type Post<'a> = dyn Fn(&str, &[(&str, &str)]) -> Option<(u16, String)> + 'a;

impl Provider {
    /// Los dominios con los que se habla para iniciar sesión, para enseñarlos.
    pub fn hosts(&self) -> Vec<String> {
        let (Start::Browser(start) | Start::Device(start)) = &self.start;
        let mut hosts: Vec<String> = [start, &self.token].iter().filter_map(|u| fetch::split(u).map(|(host, _)| host)).collect();
        hosts.dedup();
        hosts
    }
}

/// El proveedor del manifiesto; `None` si no vale, `Some(None)` si no declara ninguno.
pub fn parse(value: &Value) -> Option<Option<Provider>> {
    if value.is_null() {
        return Some(None);
    }
    let value = value.as_object()?;
    let get = |key: &str| value.get(key).unwrap_or(&Value::Null);
    // Ni saltos de línea de Unicode: en el diálogo parecerían texto de Zasbar.
    let odd = |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}');
    let line = |v: &Value, max: usize| v.as_str().filter(|t| !t.trim().is_empty() && t.len() <= max && !t.chars().any(odd)).map(String::from);
    let url = |v: &Value| line(v, 500).filter(|u| fetch::split(u).is_some());
    let start = match (get("authorize"), get("device")) {
        (a, Value::Null) => Start::Browser(url(a)?),
        (Value::Null, d) => Start::Device(url(d)?),
        _ => return None,
    };
    let app = match (get("clientId"), get("clientSecret")) {
        (Value::Null, Value::Null) => None,
        (id, secret) => Some(App { id: line(id, 300)?, secret: if secret.is_null() { None } else { Some(line(secret, 300)?) } }),
    };
    let scopes = get("scopes").as_array().filter(|s| s.len() <= MAX_SCOPES)?;
    let scopes = scopes.iter().map(|s| line(s, 200).filter(|s| s.bytes().all(|b| b.is_ascii_graphic()))).collect::<Option<_>>()?;
    let params = match get("params") {
        Value::Null => Vec::new(),
        other => other.as_object()?.iter().map(|(k, v)| Some((k.clone(), line(v, 200)?)).filter(|_| !RESERVED.contains(&k.as_str()))).collect::<Option<_>>()?,
    };
    let port = match get("port") {
        Value::Null => None,
        other => Some(u16::try_from(other.as_u64()?).ok().filter(|p| *p >= 1024)?),
    };
    Some(Some(Provider { name: line(get("name"), 40)?, start, token: url(get("token"))?, app, scopes, params, port }))
}

fn base64url(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        out.extend((0..=chunk.len()).map(|i| ABC[(n >> (18 - 6 * i)) as usize & 63] as char));
    }
    out
}

pub fn challenge(verifier: &str) -> String {
    hash::digest(verifier.as_bytes()).map(|d| base64url(&d)).unwrap_or_default()
}

/// Para una dirección o un formulario.
pub fn encode(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn decode(text: &str) -> String {
    let mut out = Vec::new();
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        match b {
            b'+' => out.push(b' '),
            b'%' => {
                let hex: Vec<u8> = bytes.by_ref().take(2).collect();
                out.extend(std::str::from_utf8(&hex).ok().and_then(|h| u8::from_str_radix(h, 16).ok()));
            }
            b => out.push(b),
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn authorize_url(p: &Provider, app: &App, redirect: &str, state: &str, challenge: &str) -> String {
    let Start::Browser(base) = &p.start else { return String::new() };
    let scope = p.scopes.join(" ");
    let mut query = vec![("response_type", "code"), ("client_id", app.id.as_str()), ("redirect_uri", redirect), ("state", state), ("code_challenge", challenge), ("code_challenge_method", "S256")];
    if !scope.is_empty() {
        query.push(("scope", &scope));
    }
    query.extend(p.params.iter().map(|(k, v)| (k.as_str(), v.as_str())));
    let query: Vec<String> = query.iter().map(|(k, v)| format!("{}={}", encode(k), encode(v))).collect();
    format!("{base}{}{}", if base.contains('?') { '&' } else { '?' }, query.join("&"))
}

/// Lo que responde el proveedor, si es un objeto JSON y no un fallo suyo.
fn answer(reply: Option<(u16, String)>) -> Result<Value, Failed> {
    let (status, body) = reply.ok_or(Failed::Network)?;
    let value: Value = serde_json::from_str(&body).map_err(|_| Failed::Network)?;
    if status >= 500 || !value.is_object() {
        return Err(Failed::Network);
    }
    Ok(value)
}

fn number(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

fn tokens(value: &Value, now: u64) -> Result<Tokens, Failed> {
    let text = |key: &str| value[key].as_str().filter(|t| !t.is_empty()).map(String::from);
    let access = text("access_token").filter(|_| value["error"].is_null()).ok_or(Failed::Rejected)?;
    let expires_ms = number(&value["expires_in"]).map(|s| now.saturating_add(s.saturating_mul(1000)));
    Ok(Tokens { access, refresh: text("refresh_token"), expires_ms })
}

/// Un canje: los campos de la app van siempre; la clave, si la hay.
fn grant(post: &Post, p: &Provider, app: &App, fields: &[(&str, &str)]) -> Result<Value, Failed> {
    let mut form = fields.to_vec();
    form.push(("client_id", &app.id));
    if let Some(secret) = &app.secret {
        form.push(("client_secret", secret));
    }
    answer(post(&p.token, &form))
}

pub fn exchange(post: &Post, p: &Provider, app: &App, code: &str, verifier: &str, redirect: &str, now: u64) -> Result<Tokens, Failed> {
    let fields = [("grant_type", "authorization_code"), ("code", code), ("redirect_uri", redirect), ("code_verifier", verifier)];
    tokens(&grant(post, p, app, &fields)?, now)
}

pub fn refresh(post: &Post, p: &Provider, app: &App, token: &str, now: u64) -> Result<Tokens, Failed> {
    let value = grant(post, p, app, &[("grant_type", "refresh_token"), ("refresh_token", token)])?;
    // GitHub lo llama `bad_refresh_token`.
    if matches!(value["error"].as_str(), Some("invalid_grant" | "bad_refresh_token")) {
        return Err(Failed::Rejected);
    }
    let mut found = tokens(&value, now).map_err(|_| Failed::Refused)?;
    // Muchos no lo repiten: sigue valiendo el anterior.
    found.refresh.get_or_insert_with(|| token.into());
    Ok(found)
}

/// Lo que dice esa petición al puerto local; `None` si no es la vuelta de este inicio de sesión.
fn callback(line: &str, state: &str) -> Option<Result<String, Failed>> {
    let query = line.strip_prefix("GET /callback?")?.split(' ').next()?;
    let get = |name: &str| query.split('&').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == name).map(|(_, v)| decode(v));
    if get("state")? != state {
        return None;
    }
    Some(match get("code") {
        Some(code) if get("error").is_none() => Ok(code),
        _ => Err(Failed::Denied),
    })
}

fn respond(mut stream: TcpStream, status: &str, text: &str) {
    let body = format!("<!doctype html><meta charset=\"utf-8\"><title>Zasbar</title><p style=\"font:16px sans-serif\">{text}</p>");
    let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
}

/// La primera línea de la petición. Plazo y tamaño son para la conexión entera: quien escriba
/// a cuentagotas no atasca el puerto.
fn first_line(mut stream: &TcpStream, cancel: &AtomicBool) -> String {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
    let (started, mut data, mut chunk) = (Instant::now(), Vec::new(), [0u8; 1024]);
    // Hasta el final de las cabeceras: sin leerlas, cerrar cortaría la respuesta.
    while data.len() < 8 * 1024 && !data.windows(4).any(|w| w == b"\r\n\r\n") {
        if started.elapsed() > Duration::from_secs(2) || cancel.load(Ordering::SeqCst) {
            break;
        }
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => data.extend_from_slice(&chunk[..n]),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&data).lines().next().unwrap_or_default().to_string()
}

/// Abre el navegador y espera a que vuelva a `127.0.0.1`.
pub fn browser(p: &Provider, app: &App, post: &Post, open: &dyn Fn(&str), cancel: &AtomicBool, timeout: Duration) -> Result<Tokens, Failed> {
    let verifier = base64url(&hash::random::<32>().ok_or(Failed::Rejected)?);
    let state = base64url(&hash::random::<16>().ok_or(Failed::Rejected)?);
    let listener = TcpListener::bind(("127.0.0.1", p.port.unwrap_or(0))).map_err(|_| Failed::Port)?;
    let port = listener.local_addr().map_err(|_| Failed::Port)?.port();
    listener.set_nonblocking(true).map_err(|_| Failed::Port)?;
    let redirect = format!("http://127.0.0.1:{port}/callback");
    let started = Instant::now();
    if cancel.load(Ordering::SeqCst) {
        return Err(Failed::Cancelled);
    }
    open(&authorize_url(p, app, &redirect, &state, &challenge(&verifier)));
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(Failed::Cancelled);
        }
        if started.elapsed() > timeout {
            return Err(Failed::Timeout);
        }
        let Ok((stream, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        let line = first_line(&stream, cancel);
        match callback(&line, &state) {
            None => respond(stream, "404 Not Found", ""),
            Some(Err(failed)) => {
                respond(stream, "200 OK", tr("Sign-in was not completed. You can close this page."));
                return Err(failed);
            }
            Some(Ok(code)) => {
                respond(stream, "200 OK", tr("You can close this page and go back to Zasbar."));
                return exchange(post, p, app, &code, &verifier, &redirect, memory::now_ms());
            }
        }
    }
}

/// Enseña un código y pregunta hasta que el usuario lo escribe en la web del proveedor.
pub fn device(p: &Provider, app: &App, post: &Post, show: &dyn Fn(&str, &str), wait: &dyn Fn(Duration), cancel: &AtomicBool) -> Result<Tokens, Failed> {
    let Start::Device(url) = &p.start else { return Err(Failed::Rejected) };
    let scope = p.scopes.join(" ");
    let asked = answer(post(url, &[("client_id", &app.id), ("scope", &scope)]))?;
    let text = |key: &str| asked[key].as_str().map(String::from);
    let (Some(device), Some(user)) = (text("device_code"), text("user_code")) else { return Err(Failed::Rejected) };
    // Va al portapapeles: solo algo con forma de código.
    if user.is_empty() || user.len() > 32 || !user.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b' ') {
        return Err(Failed::Rejected);
    }
    // Google la llama `verification_url`.
    let page = text("verification_uri").or_else(|| text("verification_url")).filter(|u| fetch::split(u).is_some()).ok_or(Failed::Rejected)?;
    let mut interval = number(&asked["interval"]).unwrap_or(5).clamp(1, 60);
    let expires = number(&asked["expires_in"]).unwrap_or(900).min(1800);
    show(&user, &page);
    let mut waited = 0;
    while waited < expires {
        wait(Duration::from_secs(interval));
        waited += interval;
        if cancel.load(Ordering::SeqCst) {
            return Err(Failed::Cancelled);
        }
        let fields = [("grant_type", "urn:ietf:params:oauth:grant-type:device_code"), ("device_code", &device)];
        // Un corte de red no tira el código que el usuario está escribiendo.
        let Ok(value) = grant(post, p, app, &fields) else { continue };
        match value["error"].as_str() {
            None => return tokens(&value, memory::now_ms()),
            Some("authorization_pending") => {}
            Some("slow_down") => interval += 5,
            Some("access_denied") => return Err(Failed::Denied),
            Some("expired_token") => return Err(Failed::Timeout),
            Some(_) => return Err(Failed::Rejected),
        }
    }
    Err(Failed::Timeout)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{
        cell::{Cell, RefCell},
        sync::atomic::AtomicBool,
    };

    fn provider(extra: Value) -> Provider {
        let mut value = json!({"name": "Demo", "authorize": "https://a.com/auth", "token": "https://a.com/token", "clientId": "id", "scopes": ["read", "write"]});
        value.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        parse(&value).unwrap().unwrap()
    }

    fn app() -> App {
        App { id: "id".into(), secret: None }
    }

    #[test]
    fn solo_acepta_proveedores_bien_declarados() {
        assert_eq!(parse(&Value::Null), Some(None));
        assert!(matches!(provider(json!({})).start, Start::Browser(_)));
        let base = json!({"name": "Demo", "authorize": "https://a.com/auth", "token": "https://a.com/token", "scopes": []});
        assert!(parse(&base).unwrap().unwrap().app.is_none());
        let with = |key: &str, value: Value| {
            let mut p = base.clone();
            p[key] = value;
            p
        };
        let bad = [
            with("authorize", Value::Null),
            with("device", "https://a.com/device".into()),
            with("authorize", "http://a.com/auth".into()),
            with("token", "http://a.com/token".into()),
            with("token", Value::Null),
            with("name", "".into()),
            with("name", "a\nb".into()),
            with("scopes", json!(["a b"])),
            with("params", json!({"redirect_uri": "x"})),
            with("params", json!({"state": "x"})),
            with("port", 80.into()),
            with("authorize", "https://a.com/\",\"x".into()),
            with("scopes", json!(["a\u{a0}b"])),
            with("name", "a\u{2028}b".into()),
            json!([]),
        ];
        for (n, value) in bad.iter().enumerate() {
            assert_eq!(parse(value), None, "{n}");
        }
    }

    #[test]
    fn dice_con_quien_se_habla() {
        assert_eq!(provider(json!({})).hosts(), ["a.com"]);
        assert_eq!(provider(json!({"token": "https://b.com/t"})).hosts(), ["a.com", "b.com"]);
    }

    #[test]
    fn la_direccion_de_inicio() {
        assert_eq!(challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        let p = provider(json!({"params": {"prompt": "a&b c"}}));
        let url = authorize_url(&p, &app(), "http://127.0.0.1:5/callback", "st", "ch");
        for part in [
            "https://a.com/auth?response_type=code&client_id=id",
            "redirect_uri=http%3A%2F%2F127.0.0.1%3A5%2Fcallback",
            "scope=read%20write",
            "state=st",
            "code_challenge=ch&code_challenge_method=S256",
            "prompt=a%26b%20c",
        ] {
            assert!(url.contains(part), "{part} en {url}");
        }
    }

    #[test]
    fn canje_y_renovacion() {
        let p = provider(json!({}));
        let sent = RefCell::new(String::new());
        let answer = RefCell::new((200u16, r#"{"access_token":"a","refresh_token":"r","expires_in":100}"#.to_string()));
        let post = |_: &str, form: &[(&str, &str)]| {
            *sent.borrow_mut() = form.iter().map(|(k, v)| format!("{k}={v};")).collect();
            Some(answer.borrow().clone())
        };
        let tokens = exchange(&post, &p, &app(), "c", "v", "u", 1000).unwrap();
        assert_eq!(tokens, Tokens { access: "a".into(), refresh: Some("r".into()), expires_ms: Some(101_000) });
        assert!(sent.borrow().contains("grant_type=authorization_code;code=c;") && sent.borrow().contains("code_verifier=v;"));
        assert!(!sent.borrow().contains("client_secret"));
        let secret = App { id: "id".into(), secret: Some("s".into()) };
        *answer.borrow_mut() = (200, r#"{"access_token":"b"}"#.into());
        let next = refresh(&post, &p, &secret, "r", 0).unwrap();
        assert_eq!(next, Tokens { access: "b".into(), refresh: Some("r".into()), expires_ms: None });
        assert!(sent.borrow().contains("client_secret=s;"));
        for (status, body, failed) in [
            (400, r#"{"error":"invalid_grant"}"#, Failed::Rejected),
            (200, r#"{"error":"bad_refresh_token"}"#, Failed::Rejected),
            (500, "", Failed::Network),
            (200, "<html>", Failed::Network),
        ] {
            *answer.borrow_mut() = (status, body.into());
            assert_eq!(refresh(&post, &p, &app(), "r", 0), Err(failed), "{body}");
        }
        assert_eq!(refresh(&|_, _| None, &p, &app(), "r", 0), Err(Failed::Network));
        // Solo `invalid_grant` dice que la sesión ya no vale.
        for (status, body) in [(429, r#"{"error":"slow"}"#), (401, r#"{"error":"invalid_client"}"#), (200, "{}")] {
            *answer.borrow_mut() = (status, body.into());
            assert_eq!(refresh(&post, &p, &app(), "r", 0), Err(Failed::Refused), "{body}");
        }
    }

    /// Hace lo que el navegador: llama al puerto local con cada ruta.
    fn visit(url: &str, paths: Vec<String>) -> std::thread::JoinHandle<Vec<String>> {
        let part = |name: &str| url.split(['?', '&']).find_map(|p| p.strip_prefix(name)).unwrap().to_string();
        let port: u16 = part("redirect_uri=http%3A%2F%2F127.0.0.1%3A").split('%').next().unwrap().parse().unwrap();
        let state = part("state=");
        std::thread::spawn(move || {
            paths
                .iter()
                .map(|path| {
                    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
                    write!(stream, "GET {} HTTP/1.1\r\nHost: x\r\n\r\n", path.replace("STATE", &state)).unwrap();
                    let mut reply = String::new();
                    let _ = stream.read_to_string(&mut reply);
                    reply.lines().next().unwrap_or_default().to_string()
                })
                .collect()
        })
    }

    fn sign_in(paths: &[&str], post: &Post) -> (Result<Tokens, Failed>, Vec<String>) {
        let browsed = RefCell::new(None);
        let paths: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
        let open = |url: &str| *browsed.borrow_mut() = Some(visit(url, paths.clone()));
        let result = browser(&provider(json!({})), &app(), post, &open, &AtomicBool::new(false), Duration::from_secs(5));
        (result, browsed.into_inner().unwrap().join().unwrap())
    }

    #[test]
    fn el_navegador_vuelve_al_puerto_local() {
        let post = |_: &str, form: &[(&str, &str)]| {
            assert!(form.contains(&("code", "bueno")));
            Some((200, r#"{"access_token":"a"}"#.to_string()))
        };
        let (result, replies) = sign_in(&["/favicon.ico", "/callback?state=otro&code=malo", "/callback?state=STATE&code=bueno"], &post);
        assert_eq!(result.unwrap().access, "a");
        assert_eq!(replies.iter().filter(|r| r.contains("404")).count(), 2);
        let (denied, _) = sign_in(&["/callback?state=STATE&error=access_denied"], &|_, _| None);
        assert_eq!(denied, Err(Failed::Denied));
    }

    #[test]
    fn el_navegador_que_no_vuelve() {
        let p = provider(json!({}));
        let (stop, go) = (AtomicBool::new(true), AtomicBool::new(false));
        let none = |_: &str, _: &[(&str, &str)]| None;
        assert_eq!(browser(&p, &app(), &none, &|_| {}, &go, Duration::from_millis(200)), Err(Failed::Timeout));
        assert_eq!(browser(&p, &app(), &none, &|_| {}, &stop, Duration::from_secs(5)), Err(Failed::Cancelled));
        let taken = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let fixed = provider(json!({"port": taken.local_addr().unwrap().port()}));
        assert_eq!(browser(&fixed, &app(), &none, &|_| {}, &go, Duration::from_secs(5)), Err(Failed::Port));
    }

    #[test]
    fn un_cliente_lento_no_atasca_el_puerto() {
        let p = provider(json!({}));
        let open = |url: &str| {
            let port = url.split("127.0.0.1%3A").nth(1).unwrap().split('%').next().unwrap().parse::<u16>().unwrap();
            let mut slow = TcpStream::connect(("127.0.0.1", port)).unwrap();
            std::thread::spawn(move || {
                while slow.write_all(b"G").is_ok() {
                    std::thread::sleep(Duration::from_millis(200));
                }
            });
        };
        let started = std::time::Instant::now();
        let result = browser(&p, &app(), &|_, _| None, &open, &AtomicBool::new(false), Duration::from_secs(1));
        assert_eq!(result, Err(Failed::Timeout));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn un_codigo_que_no_es_un_codigo() {
        let p = provider(json!({"authorize": null, "device": "https://a.com/device"}));
        for code in ["curl x|sh", "A\nB", &"A".repeat(40)] {
            let body = serde_json::json!({"device_code": "d", "user_code": code, "verification_uri": "https://a.com/go"}).to_string();
            let post = |_: &str, _: &[(&str, &str)]| Some((200, body.clone()));
            let show = |_: &str, _: &str| panic!("no se enseña");
            assert_eq!(device(&p, &app(), &post, &show, &|_| {}, &AtomicBool::new(false)), Err(Failed::Rejected), "{code}");
        }
    }

    #[test]
    fn el_codigo_en_pantalla() {
        let p = provider(json!({"authorize": null, "device": "https://a.com/device"}));
        let answers = RefCell::new(vec![
            r#"{"device_code":"d","user_code":"AB-CD","verification_uri":"https://a.com/go","interval":5,"expires_in":900}"#,
            r#"{"error":"authorization_pending"}"#,
            r#"{"error":"slow_down"}"#,
            r#"{"access_token":"a"}"#,
        ]);
        let post = |_: &str, _: &[(&str, &str)]| Some((200, answers.borrow_mut().remove(0).to_string()));
        let (shown, waits) = (RefCell::new(String::new()), RefCell::new(Vec::new()));
        let show = |code: &str, url: &str| *shown.borrow_mut() = format!("{code} {url}");
        let wait = |d: Duration| waits.borrow_mut().push(d.as_secs());
        let go = AtomicBool::new(false);
        assert_eq!(device(&p, &app(), &post, &show, &wait, &go).unwrap().access, "a");
        assert_eq!((shown.borrow().as_str(), waits.borrow().clone()), ("AB-CD https://a.com/go", vec![5, 5, 10]));
        let calls = Cell::new(0);
        let expired = |_: &str, _: &[(&str, &str)]| {
            calls.set(calls.get() + 1);
            let body = if calls.get() == 1 { r#"{"device_code":"d","user_code":"A","verification_uri":"https://a.com/go"}"# } else { r#"{"error":"expired_token"}"# };
            Some((200, body.to_string()))
        };
        assert_eq!(device(&p, &app(), &expired, &|_, _| {}, &|_| {}, &go), Err(Failed::Timeout));
    }
}
