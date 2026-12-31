//! Peticiones HTTPS con WinHTTP, que ya viene con Windows.

use std::{fs::File, io::Write, path::Path};
use std::{
    ffi::c_void,
    sync::OnceLock,
    time::{Duration, Instant},
};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::Networking::WinHttp::*,
};

/// Se cierra solo al soltarlo.
struct Handle(*mut c_void);

impl Handle {
    fn new(raw: *mut c_void) -> Option<Self> {
        (!raw.is_null()).then_some(Self(raw))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

/// La petición respondida. Los campos se cierran en orden: petición, conexión y sesión.
struct Response {
    request: Handle,
    _connection: Handle,
    /// Vacía si es la compartida.
    _session: Option<Handle>,
}

/// Una sola para `request`: WinHTTP reutiliza dentro de ella las conexiones ya abiertas. No
/// guarda nada entre peticiones, porque cada una desactiva las cookies.
fn shared_session() -> Option<*mut c_void> {
    static SESSION: OnceLock<usize> = OnceLock::new();
    if let Some(&session) = SESSION.get() {
        return Some(session as *mut c_void);
    }
    let raw = unsafe { WinHttpOpen(w!("Zasbar"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0) };
    // No se cierra nunca: dura lo que el proceso. Si otro hilo llegó antes, sobra la nueva.
    let new = Handle::new(raw)?;
    let kept = *SESSION.get_or_init(|| new.0 as usize);
    if kept == new.0 as usize {
        std::mem::forget(new);
    }
    Some(kept as *mut c_void)
}

/// Sin seguir redirecciones: quien las siga decide a dónde.
fn get(host: &str, path: &str) -> Option<Response> {
    unsafe {
        let session = Handle::new(WinHttpOpen(w!("Zasbar"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        let connection = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let request = Handle::new(WinHttpOpenRequest(connection.0, w!("GET"), &HSTRING::from(path), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        let never = WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes();
        WinHttpSetOption(Some(request.0), WINHTTP_OPTION_REDIRECT_POLICY, Some(&never)).ok()?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).ok()?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).ok()?;
        Some(Response { request, _connection: connection, _session: Some(session) })
    }
}

/// Lee la respuesta a trozos. Devuelve cuánto ha llegado, o nada si falla, pasa de `limit` o
/// `sink` no quiere seguir.
fn drain(mut next: impl FnMut(&mut [u8]) -> Option<usize>, limit: u64, mut sink: impl FnMut(&[u8]) -> bool) -> Option<u64> {
    let (mut total, mut chunk) = (0u64, vec![0u8; 64 * 1024]);
    loop {
        let read = next(&mut chunk)?;
        if read == 0 {
            return Some(total);
        }
        total += read as u64;
        if total > limit || !sink(&chunk[..read]) {
            return None;
        }
    }
}

fn read_body(response: &Response, limit: u64, sink: impl FnMut(&[u8]) -> bool) -> Option<u64> {
    let next = |chunk: &mut [u8]| {
        let mut read = 0;
        unsafe { WinHttpReadData(response.request.0, chunk.as_mut_ptr().cast(), chunk.len() as u32, &mut read).ok()? };
        Some(read as usize)
    };
    drain(next, limit, sink)
}

fn number(response: &Response, what: u32) -> Option<u32> {
    let (mut value, mut size) = (0u32, 4u32);
    unsafe {
        WinHttpQueryHeaders(response.request.0, what | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some((&mut value as *mut u32).cast()), &mut size, std::ptr::null_mut()).ok()?;
    }
    Some(value)
}

/// A dónde redirige esa dirección, sin seguirla.
pub fn redirect(host: &str, path: &str) -> Option<String> {
    location(&get(host, path)?)
}

fn location(response: &Response) -> Option<String> {
    let mut buffer = [0u16; 2048];
    let mut size = std::mem::size_of_val(&buffer) as u32;
    unsafe {
        WinHttpQueryHeaders(response.request.0, WINHTTP_QUERY_LOCATION, PCWSTR::null(), Some(buffer.as_mut_ptr().cast()), &mut size, std::ptr::null_mut()).ok()?;
    }
    Some(String::from_utf16_lossy(&buffer[..size as usize / 2]))
}

/// El contenido entero, o nada si no llega completo.
pub fn download(host: &str, path: &str) -> Option<Vec<u8>> {
    const LIMIT: u64 = 200 * 1024 * 1024;
    let response = ok_within_github(host, path)?;
    let expected = number(&response, WINHTTP_QUERY_CONTENT_LENGTH)? as usize;
    let mut content = Vec::new();
    read_body(&response, LIMIT, |chunk| {
        content.extend_from_slice(chunk);
        true
    })?;
    (content.len() == expected).then_some(content)
}

/// La respuesta 200, siguiendo redirecciones solo dentro de GitHub.
fn ok_within_github(host: &str, path: &str) -> Option<Response> {
    let (mut host, mut path) = (host.to_string(), path.to_string());
    for _ in 0..4 {
        let response = get(&host, &path)?;
        let status = number(&response, WINHTTP_QUERY_STATUS_CODE)?;
        if !(300..400).contains(&status) {
            return (status == 200).then_some(response);
        }
        (host, path) = within_github(&location(&response)?)?;
    }
    None
}

/// Guarda en `target` un archivo de exactamente `size` bytes.
pub fn save(host: &str, path: &str, target: &Path, size: u64) -> bool {
    write_to(host, path, target, size).is_some()
}

fn write_to(host: &str, path: &str, target: &Path, size: u64) -> Option<()> {
    let response = ok_within_github(host, path)?;
    if u64::from(number(&response, WINHTTP_QUERY_CONTENT_LENGTH)?) != size {
        return None;
    }
    let mut file = File::create(target).ok()?;
    (read_body(&response, size, |chunk| file.write_all(chunk).is_ok())? == size).then_some(())
}

/// Host y ruta de una redirección, si sigue en GitHub y por `https`.
fn within_github(url: &str) -> Option<(String, String)> {
    let (host, path) = url.strip_prefix("https://")?.split_once('/')?;
    let ours = host == "github.com" || host.strip_suffix(".githubusercontent.com").is_some_and(|sub| sub.bytes().all(|b| b.is_ascii_alphanumeric() || b"-.".contains(&b)));
    ours.then(|| (host.into(), format!("/{path}")))
}

#[cfg(test)]
mod tests {
    use super::{drain, request, within_github};

    #[test]
    fn la_lectura_para_en_el_tope_en_un_fallo_o_si_no_se_quiere_seguir() {
        let source = |parts: Vec<Option<usize>>| {
            let mut parts = parts.into_iter();
            move |_: &mut [u8]| parts.next().unwrap_or(Some(0))
        };
        assert_eq!(drain(source(vec![Some(3), Some(2)]), 5, |_| true), Some(5));
        assert_eq!(drain(source(vec![Some(3), Some(3)]), 5, |_| true), None);
        assert_eq!(drain(source(vec![Some(3), None]), 5, |_| true), None);
        assert_eq!(drain(source(vec![Some(3)]), 5, |_| false), None);
    }

    #[test]
    #[ignore = "usa la red"]
    fn dos_peticiones_seguidas_comparten_sesion() {
        for _ in 0..2 {
            let reply = request("GET", "raw.githubusercontent.com", "/samuglz/zasbar-extensions/catalog/index.json", &[], &[]).unwrap();
            assert_eq!(reply.status, 200);
            assert!(!reply.body.is_empty());
        }
    }

    #[test]
    fn las_redirecciones_no_salen_de_github() {
        assert_eq!(within_github("https://release-assets.githubusercontent.com/a?b=1"), Some(("release-assets.githubusercontent.com".into(), "/a?b=1".into())));
        assert!(within_github("https://github.com/a").is_some());
        for url in ["http://github.com/a", "https://evil.com/a", "https://githubusercontent.com.evil.com/a", "https://evil.com\\.githubusercontent.com/a", "https://u@x.githubusercontent.com/a"] {
            assert_eq!(within_github(url), None, "{url}");
        }
    }
}

/// Lo que responde un servidor, sin haber seguido ninguna redirección.
pub struct Reply {
    pub status: u16,
    pub location: Option<String>,
    pub body: Vec<u8>,
}

/// Una petición para una extensión: sin redirecciones, sin cookies, sin iniciar sesión con la
/// cuenta de Windows, con 15 s de plazo y 5 MB como máximo.
pub fn request(method: &str, host: &str, path: &str, headers: &[(String, String)], body: &[u8]) -> Option<Reply> {
    const LIMIT: u64 = 5 * 1024 * 1024;
    const TIMEOUT_MS: i32 = 15_000;
    let started = Instant::now();
    let headers: Vec<u16> = headers.iter().map(|(n, v)| format!("{n}: {v}\r\n")).collect::<String>().encode_utf16().collect();
    unsafe {
        let session = shared_session()?;
        let connection = Handle::new(WinHttpConnect(session, &HSTRING::from(host), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let request = Handle::new(WinHttpOpenRequest(connection.0, &HSTRING::from(method), &HSTRING::from(path), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        WinHttpSetTimeouts(request.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS).ok()?;
        let disabled = (WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION).to_ne_bytes();
        WinHttpSetOption(Some(request.0), WINHTTP_OPTION_DISABLE_FEATURE, Some(&disabled)).ok()?;
        let never = WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH.to_ne_bytes();
        WinHttpSetOption(Some(request.0), WINHTTP_OPTION_AUTOLOGON_POLICY, Some(&never)).ok()?;
        let headers = (!headers.is_empty()).then_some(headers.as_slice());
        let data = (!body.is_empty()).then_some(body.as_ptr().cast::<c_void>());
        WinHttpSendRequest(request.0, headers, data, body.len() as u32, body.len() as u32, 0).ok()?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).ok()?;
        let response = Response { request, _connection: connection, _session: None };
        let status = number(&response, WINHTTP_QUERY_STATUS_CODE)? as u16;
        let location = location(&response);
        let mut content = Vec::new();
        read_body(&response, LIMIT, |chunk| {
            content.extend_from_slice(chunk);
            started.elapsed() <= Duration::from_millis(TIMEOUT_MS as u64)
        })?;
        Some(Reply { status, location, body: content })
    }
}
