//! La sesión OAuth de cada extensión: iniciarla, renovarla y olvidarla.

use super::{
    manifest::Manifest,
    memory,
    oauth::{self, App, Start, Tokens},
    Extensions,
};
use crate::platform::{clipboard, http, shell};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

/// POST de un formulario; las pruebas ponen otro.
pub type Http = Arc<dyn Fn(&str, &[(&str, &str)]) -> Option<(u16, String)> + Send + Sync>;
/// Abre la web del proveedor y, si hay código, lo deja en el portapapeles.
pub type Browse = Arc<dyn Fn(&str, Option<&str>) + Send + Sync>;

const BROWSER_WAIT: Duration = Duration::from_secs(5 * 60);
/// Con menos que esto se renueva antes de usarlo.
const MARGIN_MS: u64 = 60_000;

#[derive(Clone, Debug, PartialEq)]
pub enum SignState {
    /// El manifiesto no trae aplicación y el usuario no ha puesto la suya.
    NeedsApp,
    SignedOut,
    /// Con código en pantalla: el código y la web donde escribirlo.
    SigningIn(Option<(String, String)>),
    Failed(oauth::Failed),
    Ready,
}

/// Un inicio de sesión en marcha, o el que falló.
pub struct Flow {
    pub state: SignState,
    cancel: Arc<AtomicBool>,
}

fn fail(flows: &mut HashMap<String, Flow>, id: &str, failed: oauth::Failed) {
    if let Some(flow) = flows.get_mut(id) {
        flow.state = SignState::Failed(failed);
    }
}

pub fn post(url: &str, form: &[(&str, &str)]) -> Option<(u16, String)> {
    let (host, path) = super::fetch::split(url)?;
    let body: Vec<String> = form.iter().map(|(k, v)| format!("{}={}", oauth::encode(k), oauth::encode(v))).collect();
    let headers = [("Content-Type".to_string(), "application/x-www-form-urlencoded".to_string()), ("Accept".to_string(), "application/json".to_string())];
    let reply = http::request("POST", &host, &path, &headers, body.join("&").as_bytes())?;
    Some((reply.status, String::from_utf8(reply.body).ok()?))
}

pub fn browse(url: &str, code: Option<&str>) {
    if let Some(code) = code {
        clipboard::write_text(code);
    }
    shell::open_uri(url);
}

fn stale(tokens: &Tokens) -> bool {
    tokens.expires_ms.is_some_and(|e| e <= memory::now_ms() + MARGIN_MS)
}

impl Extensions {
    fn signing(&self, id: &str) -> Option<Manifest> {
        self.installed(id)?.manifest.ok().filter(|m| m.oauth.is_some())
    }

    pub fn sign_state(&self, id: &str) -> SignState {
        let Some(manifest) = self.signing(id) else { return SignState::Ready };
        if let Some(flow) = self.flows.lock().unwrap().get(id) {
            return flow.state.clone();
        }
        if self.store().app(&manifest).is_none() {
            return SignState::NeedsApp;
        }
        match self.store().tokens(&manifest) {
            Some(tokens) if tokens.refresh.is_some() || !stale(&tokens) => SignState::Ready,
            _ => SignState::SignedOut,
        }
    }

    /// El token de acceso, si hay uno que sirva. Si ha caducado, empieza a renovarlo sin esperar.
    pub fn token(self: &Arc<Self>, id: &str) -> Option<String> {
        let manifest = self.signing(id)?;
        if self.sign_state(id) != SignState::Ready {
            return None;
        }
        let tokens = self.store().tokens(&manifest)?;
        if stale(&tokens) {
            self.sign_in(id);
            return None;
        }
        Some(tokens.access)
    }

    /// Si hay sesión y no toca renovarla.
    pub fn fresh(&self, id: &str) -> bool {
        self.sign_state(id) == SignState::Ready && self.signing(id).and_then(|m| self.store().tokens(&m)).is_some_and(|t| !stale(&t))
    }

    /// Si abrirla ahora solo necesita renovar la sesión.
    pub fn needs_renewal(&self, id: &str) -> bool {
        self.signing(id).and_then(|m| self.store().tokens(&m)).is_some_and(|t| t.refresh.is_some() && stale(&t))
    }

    /// Renueva la sesión caducada o empieza una; si ya hay una en marcha, no hace nada.
    pub fn sign_in(self: &Arc<Self>, id: &str) {
        let Some(manifest) = self.signing(id).filter(|m| self.store().enabled(m)) else { return };
        let (Some(provider), Some(app)) = (manifest.oauth.clone(), self.store().app(&manifest)) else { return };
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut flows = self.flows.lock().unwrap();
            if matches!(flows.get(id), Some(Flow { state: SignState::SigningIn(_), .. })) {
                return;
            }
            flows.insert(id.into(), Flow { state: SignState::SigningIn(None), cancel: cancel.clone() });
        }
        let (this, id) = (self.clone(), id.to_string());
        std::thread::spawn(move || {
            let refresh = this.store().tokens(&manifest).filter(stale).and_then(|t| t.refresh);
            if let Some(used) = refresh {
                let result = oauth::refresh(&*this.post, &provider, &app, &used, memory::now_ms());
                let mut flows = this.flows.lock().unwrap();
                // Se guarda aunque se haya cancelado: la de antes puede haber dejado de valer.
                match &result {
                    Ok(tokens) => this.store().renew_tokens(&manifest, &used, Some(tokens)),
                    Err(oauth::Failed::Rejected) => this.store().renew_tokens(&manifest, &used, None),
                    Err(_) => {}
                }
                if !cancel.load(Ordering::SeqCst) {
                    match result {
                        Ok(_) | Err(oauth::Failed::Rejected) => drop(flows.remove(&id)),
                        Err(failed) => fail(&mut flows, &id, failed),
                    }
                }
            } else {
                let result = this.full(&id, &provider, &app, &cancel);
                let mut flows = this.flows.lock().unwrap();
                // Cancelado, o sustituido por otro: lo que traiga no vale.
                if !cancel.load(Ordering::SeqCst) {
                    match result {
                        Ok(tokens) => {
                            this.store().set_tokens(&manifest, Some(&tokens));
                            flows.remove(&id);
                        }
                        Err(failed) => fail(&mut flows, &id, failed),
                    }
                }
            }
            this.notify();
        });
    }

    fn full(&self, id: &str, provider: &oauth::Provider, app: &App, cancel: &AtomicBool) -> Result<Tokens, oauth::Failed> {
        match provider.start {
            Start::Browser(_) => oauth::browser(provider, app, &*self.post, &|url| (self.browse)(url, None), cancel, BROWSER_WAIT),
            Start::Device(_) => {
                let show = |code: &str, url: &str| {
                    if let Some(flow) = self.flows.lock().unwrap().get_mut(id).filter(|_| !cancel.load(Ordering::SeqCst)) {
                        flow.state = SignState::SigningIn(Some((code.into(), url.into())));
                    }
                    (self.browse)(url, Some(code));
                    self.notify();
                };
                let wait = |time: Duration| {
                    let started = Instant::now();
                    while started.elapsed() < time && !cancel.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                };
                oauth::device(provider, app, &*self.post, &show, &wait, cancel)
            }
        }
    }

    pub fn cancel_sign_in(&self, id: &str) {
        if let Some(flow) = self.flows.lock().unwrap().remove(id) {
            flow.cancel.store(true, Ordering::SeqCst);
        }
    }

    pub fn sign_out(&self, id: &str) {
        self.cancel_sign_in(id);
        if let Some(manifest) = self.signing(id) {
            self.store().set_tokens(&manifest, None);
        }
    }

    pub fn set_own_app(&self, id: &str, app: Option<&App>) {
        self.cancel_sign_in(id);
        if let Some(manifest) = self.signing(id) {
            self.store().set_own_app(&manifest, app);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::extensions::store::Store;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn settle(extensions: &Arc<Extensions>) -> SignState {
        for _ in 0..500 {
            if !matches!(extensions.sign_state("demo"), SignState::SigningIn(_)) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        extensions.sign_state("demo")
    }

    #[test]
    fn inicia_renueva_y_olvida_la_sesion() {
        let base = std::env::temp_dir().join(format!("zasbar-signin-{}", std::process::id()));
        let root = base.join("extensions");
        for (id, client) in [("demo", r#""clientId":"id","#), ("sinapp", "")] {
            std::fs::create_dir_all(root.join(id)).unwrap();
            let json = format!(r#"{{"api":6,"title":"D","commands":[{{"name":"c","title":"C"}}],"oauth":{{"name":"N",{client}"device":"https://a.com/device","token":"https://a.com/token","scopes":[]}}}}"#);
            std::fs::write(root.join(id).join("zasbar.json"), json).unwrap();
        }
        // Lo que responde el canje o la renovación; vacío es «sigue pendiente» o sin red.
        let answer = Arc::new(Mutex::new(String::new()));
        let served = answer.clone();
        let post: Http = Arc::new(move |url, form| {
            if url.ends_with("/device") {
                return Some((200, r#"{"device_code":"d","user_code":"AB","verification_uri":"https://a.com/go","interval":1}"#.into()));
            }
            let body = served.lock().unwrap().clone();
            if body.is_empty() {
                return form.contains(&("grant_type", "urn:ietf:params:oauth:grant-type:device_code")).then(|| (200, r#"{"error":"authorization_pending"}"#.into()));
            }
            // Renovar tarda, como en una red lenta.
            std::thread::sleep(Duration::from_millis(300));
            Some((200, body))
        });
        let opened = Arc::new(AtomicUsize::new(0));
        let counted = opened.clone();
        let browse: Browse = Arc::new(move |url, code| {
            assert_eq!((url, code), ("https://a.com/go", Some("AB")));
            counted.fetch_add(1, Ordering::SeqCst);
        });
        let extensions = Extensions::connected(Some(root), Store::open(None), Arc::new(|_, _, _| false), post, browse);
        let manifest = extensions.installed("demo").unwrap().manifest.unwrap();
        extensions.store().enable(&manifest);
        extensions.store().enable(&extensions.installed("sinapp").unwrap().manifest.unwrap());
        assert_eq!(extensions.sign_state("sinapp"), SignState::NeedsApp);
        assert_eq!(extensions.sign_state("demo"), SignState::SignedOut);
        let waiting = extensions.open(">ext:demo:c").unwrap();
        assert!(waiting.search("")[0].title.contains("Enter to sign in to N"), "{}", waiting.search("")[0].title);

        extensions.sign_in("demo");
        extensions.sign_in("demo");
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(extensions.sign_state("demo"), SignState::SigningIn(Some(("AB".into(), "https://a.com/go".into()))));
        assert_eq!(opened.load(Ordering::SeqCst), 1);
        *answer.lock().unwrap() = r#"{"access_token":"a","refresh_token":"r"}"#.into();
        assert_eq!(settle(&extensions), SignState::Ready);
        assert_eq!(extensions.store().tokens(&manifest).unwrap().access, "a");

        // Desactivada a medias: lo que llegue después se descarta.
        extensions.sign_out("demo");
        answer.lock().unwrap().clear();
        extensions.sign_in("demo");
        extensions.disable("demo");
        *answer.lock().unwrap() = r#"{"access_token":"tarde"}"#.into();
        std::thread::sleep(Duration::from_millis(1500));
        extensions.store().enable(&manifest);
        assert_eq!(extensions.store().tokens(&manifest), None);

        // Caducado y sin red: se conserva. Rechazado: se olvida.
        let old = Tokens { access: "a".into(), refresh: Some("r".into()), expires_ms: Some(1) };
        extensions.store().set_tokens(&manifest, Some(&old));
        answer.lock().unwrap().clear();
        assert!(extensions.open(">ext:demo:c").is_some());
        assert_eq!(settle(&extensions), SignState::Failed(oauth::Failed::Network));
        assert_eq!(extensions.store().tokens(&manifest), Some(old));
        *answer.lock().unwrap() = r#"{"error":"invalid_grant"}"#.into();
        extensions.sign_in("demo");
        assert_eq!(settle(&extensions), SignState::SignedOut);
        assert_eq!(extensions.store().tokens(&manifest), None);

        // Renovar no frena a quien abre; al terminar se pasa solo a la extensión.
        let old = Tokens { access: "a".into(), refresh: Some("r".into()), expires_ms: Some(1) };
        extensions.store().set_tokens(&manifest, Some(&old));
        *answer.lock().unwrap() = r#"{"access_token":"b","expires_in":3600}"#.into();
        let started = std::time::Instant::now();
        let waiting = extensions.open(">ext:demo:c").unwrap();
        assert!(started.elapsed() < Duration::from_millis(200));
        assert!(waiting.search("")[0].title.contains("Renewing"), "{}", waiting.search("")[0].title);
        assert!(waiting.ready().is_none());
        assert_eq!(settle(&extensions), SignState::Ready);
        assert!(waiting.ready().is_some());
        std::fs::remove_dir_all(&base).unwrap();
    }
}
