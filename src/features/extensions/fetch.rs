//! El `fetch` de las extensiones: solo HTTPS y solo a los dominios que el usuario aprobó,
//! también en cada redirección.

use crate::platform::http::Reply;

const MAX_REDIRECTS: usize = 5;
const METHODS: [&str; 6] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD"];
/// Cabeceras que decidirían a quién se habla o quién es el usuario.
const FORBIDDEN: [&str; 5] = ["host", "cookie", "content-length", "transfer-encoding", "connection"];

#[derive(Clone, Debug)]
pub struct Request {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

#[derive(Debug)]
pub struct Response {
    pub status: u16,
    pub body: String,
}

#[derive(Debug, PartialEq)]
pub enum Refused {
    Url,
    /// Un dominio que no está aprobado.
    Host(String),
    Header,
    Method,
    Network,
    Redirects,
}

/// Envía una petición ya comprobada a ese dominio y ruta.
pub type Transport<'a> = dyn FnMut(&Request, &str, &str) -> Option<Reply> + 'a;

pub fn fetch(allowed: &[String], mut request: Request, send: &mut Transport) -> Result<Response, Refused> {
    if !METHODS.contains(&request.method.as_str()) {
        return Err(Refused::Method);
    }
    if !request.headers.iter().all(|(name, value)| valid_header(name, value)) {
        return Err(Refused::Header);
    }
    for hop in 0.. {
        let (host, path) = split(&request.url).ok_or(Refused::Url)?;
        if !allowed.contains(&host) {
            return Err(Refused::Host(host));
        }
        let reply = send(&request, &host, &path).ok_or(Refused::Network)?;
        let location = match (reply.status, reply.location) {
            (301 | 302 | 303 | 307 | 308, Some(location)) => location,
            _ => return Ok(Response { status: reply.status, body: String::from_utf8_lossy(&reply.body).into_owned() }),
        };
        if hop == MAX_REDIRECTS {
            break;
        }
        // `//otro.com` cambia de dominio aunque empiece por barra.
        request.url = if location.starts_with("//") {
            format!("https:{location}")
        } else if location.starts_with('/') {
            format!("https://{host}{location}")
        } else {
            location
        };
        if split(&request.url).is_some_and(|(next, _)| next != host) {
            request.headers.retain(|(name, _)| !name.eq_ignore_ascii_case("authorization"));
        }
        if matches!(reply.status, 301..=303) && request.method != "HEAD" {
            request.method = "GET".into();
            request.body.clear();
            request.headers.retain(|(name, _)| !name.eq_ignore_ascii_case("content-type"));
        }
    }
    Err(Refused::Redirects)
}

/// Dominio y ruta de una URL `https` sin usuario ni puerto.
pub(super) fn split(url: &str) -> Option<(String, String)> {
    // Las comillas cerrarían las de la línea de órdenes al abrirla en el navegador.
    if url.chars().any(|c| c <= ' ' || c == '"' || c.is_control()) {
        return None;
    }
    let scheme = url.get(..8)?;
    if !scheme.eq_ignore_ascii_case("https://") {
        return None;
    }
    let rest = url[8..].split('#').next()?;
    let (host, path) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
    let valid = !host.is_empty() && host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    let path = if path.starts_with('/') { path.into() } else { format!("/{path}") };
    valid.then(|| (host.to_ascii_lowercase(), path))
}

fn valid_header(name: &str, value: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    !name.is_empty()
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        && !FORBIDDEN.contains(&lower.as_str())
        && !lower.starts_with("proxy-")
        && !value.chars().any(|c| c.is_control() && c != '\t')
}
#[cfg(test)]
mod tests {
    use super::*;

    fn request(url: &str, headers: &[(&str, &str)]) -> Request {
        let headers = headers.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect();
        Request { method: "GET".into(), url: url.into(), headers, body: String::new() }
    }

    fn reply(status: u16, location: Option<&str>) -> Option<Reply> {
        Some(Reply { status, location: location.map(Into::into), body: b"ok".to_vec() })
    }

    /// Hace la petición con los dos dominios aprobados; devuelve también cada salto que salió.
    fn run(allowed: &[&str], req: Request, answer: impl Fn(&str) -> Option<Reply>) -> (Result<Response, Refused>, Vec<(String, Request)>) {
        let allowed: Vec<String> = allowed.iter().map(|s| s.to_string()).collect();
        let mut seen = Vec::new();
        let result = fetch(&allowed, req, &mut |r: &Request, host: &str, _: &str| {
            seen.push((host.to_string(), r.clone()));
            answer(host)
        });
        (result, seen)
    }

    const API: &[&str] = &["api.github.com"];

    #[test]
    fn solo_sale_lo_permitido() {
        let ok = |_: &str| reply(200, None);
        let (result, seen) = run(API, request("https://api.github.com/x?q=1", &[]), ok);
        assert_eq!(result.unwrap().body, "ok");
        assert_eq!(seen.len(), 1);

        let (result, seen) = run(API, request("https://example.com/", &[]), ok);
        assert!(matches!(result, Err(Refused::Host(h)) if h == "example.com") && seen.is_empty());
        for url in ["http://api.github.com/", "https://a@api.github.com/", "https://api.github.com:8443/", "file:///c:/x", "https://api.github.com/a b", "https://api.github.com\r\n/"] {
            let (result, seen) = run(API, request(url, &[]), ok);
            assert!(matches!(result, Err(Refused::Url)) && seen.is_empty(), "{url}");
        }
        for header in [("Host", "evil.com"), ("cookie", "a=1"), ("Proxy-Authorization", "x"), ("X-A", "1\r\nHost: evil.com"), ("X A", "1")] {
            let (result, seen) = run(API, request("https://api.github.com/", &[header]), ok);
            assert!(matches!(result, Err(Refused::Header)) && seen.is_empty(), "{header:?}");
        }
        let mut connect = request("https://api.github.com/", &[]);
        connect.method = "CONNECT".into();
        assert!(matches!(run(API, connect, ok).0, Err(Refused::Method)));
    }

    #[test]
    fn redireccion_fuera_de_la_lista_no_se_sigue() {
        let (result, seen) = run(API, request("https://api.github.com/", &[]), |_| reply(302, Some("https://evil.com/")));
        assert!(matches!(result, Err(Refused::Host(h)) if h == "evil.com"));
        assert_eq!(seen.len(), 1);
    }

    #[test]
    fn no_reenvia_authorization_a_otro_dominio() {
        let mut req = request("https://api.github.com/", &[("Authorization", "Bearer x"), ("Accept", "a")]);
        req.method = "POST".into();
        req.body = "cuerpo".into();
        let (result, seen) = run(&["api.github.com", "cdn.github.com"], req, |host| {
            if host == "api.github.com" { reply(302, Some("https://cdn.github.com/f")) } else { reply(200, None) }
        });
        assert!(result.is_ok());
        assert_eq!(seen[1].1.headers, [("Accept".to_string(), "a".to_string())]);
        // Un 302 pasa a GET sin cuerpo.
        assert!(seen[1].1.method == "GET" && seen[1].1.body.is_empty());
    }

    #[test]
    fn corta_las_redirecciones_en_bucle() {
        let (result, seen) = run(API, request("https://api.github.com/", &[]), |_| reply(307, Some("/otra vez".replace(' ', "-").as_str())));
        assert!(matches!(result, Err(Refused::Redirects)));
        assert_eq!(seen.len(), 6);
    }

    #[test]
    fn sin_red_da_error() {
        assert!(matches!(run(API, request("https://api.github.com/", &[]), |_| None).0, Err(Refused::Network)));
    }
}
