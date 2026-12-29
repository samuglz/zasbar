//! Peticiones HTTPS con WinHTTP, que ya viene con Windows.

use std::ffi::c_void;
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
    _session: Handle,
}

fn get(host: &str, path: &str, follow_redirects: bool) -> Option<Response> {
    unsafe {
        let session = Handle::new(WinHttpOpen(w!("Zasbar"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        let connection = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let request = Handle::new(WinHttpOpenRequest(connection.0, w!("GET"), &HSTRING::from(path), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        if !follow_redirects {
            let never = WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes();
            WinHttpSetOption(Some(request.0), WINHTTP_OPTION_REDIRECT_POLICY, Some(&never)).ok()?;
        }
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).ok()?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).ok()?;
        Some(Response { request, _connection: connection, _session: session })
    }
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
    let response = get(host, path, false)?;
    let mut buffer = [0u16; 1024];
    let mut size = std::mem::size_of_val(&buffer) as u32;
    unsafe {
        WinHttpQueryHeaders(response.request.0, WINHTTP_QUERY_LOCATION, PCWSTR::null(), Some(buffer.as_mut_ptr().cast()), &mut size, std::ptr::null_mut()).ok()?;
    }
    Some(String::from_utf16_lossy(&buffer[..size as usize / 2]))
}

/// El contenido entero, o nada si no llega completo.
pub fn download(host: &str, path: &str) -> Option<Vec<u8>> {
    const LIMIT: usize = 200 * 1024 * 1024;
    let response = get(host, path, true)?;
    if number(&response, WINHTTP_QUERY_STATUS_CODE)? != 200 {
        return None;
    }
    let expected = number(&response, WINHTTP_QUERY_CONTENT_LENGTH)? as usize;
    let (mut content, mut chunk) = (Vec::new(), vec![0u8; 64 * 1024]);
    loop {
        let mut read = 0;
        unsafe {
            WinHttpReadData(response.request.0, chunk.as_mut_ptr().cast(), chunk.len() as u32, &mut read).ok()?;
        }
        if read == 0 {
            break;
        }
        content.extend_from_slice(&chunk[..read as usize]);
        if content.len() > LIMIT {
            return None;
        }
    }
    (content.len() == expected).then_some(content)
}
