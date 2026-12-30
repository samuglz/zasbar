//! El proceso de una extensión, visto desde Zasbar: se le pregunta y avisa cuando responde.

use super::{
    engine::{Failure, Reply, View},
    memory::Change,
    protocol::{decode_answer, encode_init, encode_query, Answer, Init, Op, Query, MAX_LINE},
};
use serde_json::{Map, Value};
use std::{
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{
        mpsc::{self, RecvTimeoutError},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

/// Sin novedades durante este rato, la consulta se envía.
const PAUSE: Duration = Duration::from_millis(250);
const LIMIT: Duration = Duration::from_secs(25);

/// Lo que hay que enseñar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    /// Las vistas abiertas; la última es la que se ve. Vacía mientras no llega la primera.
    pub stack: Vec<View>,
    /// Hay una petición sin contestar.
    pub busy: bool,
    pub error: Option<Failure>,
    /// Un envío cerró la única vista: ya no queda nada que enseñar.
    pub done: bool,
}

#[derive(Default)]
struct Shared {
    /// Número de la última petición.
    last: u64,
    /// Cuándo se envió la que aún no tiene respuesta.
    sent: Option<Instant>,
    now: Snapshot,
    /// El proceso ya no está: se queda con el error.
    dead: bool,
    /// Número de la acción o el envío que aún no ha contestado.
    acting: Option<u64>,
}

impl Shared {
    /// El número de la petición nueva; `None` si no hay que mandarla.
    fn begin(&mut self, op: &Op) -> Option<u64> {
        // Con una en marcha no se repite una acción ni un envío.
        if self.dead || (*op != Op::Search && self.now.busy) {
            return None;
        }
        self.last += 1;
        self.sent = None;
        self.now.busy = true;
        self.now.error = None;
        self.now.done = false;
        if *op == Op::Search {
            self.now.stack.clear();
        } else {
            self.acting = Some(self.last);
        }
        Some(self.last)
    }

    /// Quita la vista de arriba. La respuesta que se esperaba ya no interesa.
    fn back(&mut self) -> bool {
        if self.now.stack.len() < 2 {
            return false;
        }
        self.now.stack.pop();
        self.last += 1;
        self.sent = None;
        self.now.busy = false;
        self.now.error = None;
        true
    }

    /// Si la respuesta es de la última petición.
    fn apply(&mut self, answer: Answer) -> bool {
        if self.acting.is_some_and(|act| answer.seq >= act) {
            self.acting = None;
        }
        if answer.seq != self.last || self.dead {
            return false;
        }
        self.sent = None;
        self.now.busy = false;
        match answer.result {
            Ok(Reply { depth, view }) => {
                match view {
                    Some(view) => {
                        self.now.stack.truncate(depth.saturating_sub(1));
                        self.now.stack.push(view);
                    }
                    None => self.now.stack.truncate(depth),
                }
                // Solo un envío puede dejar la pila vacía: una consulta siempre trae su vista.
                self.now.done = depth == 0;
                self.now.error = None;
            }
            // Las vistas se quedan: un formulario no pierde lo escrito.
            Err(failure) => self.now.error = Some(failure),
        }
        true
    }

    fn die(&mut self, failure: Failure) -> bool {
        let first = !self.dead;
        if first {
            self.dead = true;
            self.now = Snapshot { error: Some(failure), ..Snapshot::default() };
        }
        first
    }
}
type Changed = Arc<dyn Fn() + Send + Sync>;
pub type Remember = Box<dyn Fn(&[Change]) + Send>;

pub struct Session {
    shared: Arc<Mutex<Shared>>,
    child: Arc<Mutex<Child>>,
    queries: mpsc::Sender<Query>,
}

impl Session {
    /// Arranca `exe --extension dir`. `changed` se llama cuando cambia `state`.
    pub fn start(exe: &Path, dir: &Path, init: Init, changed: Changed, remember: Remember) -> Option<Session> {
        let mut child = Command::new(exe).arg("--extension").arg(dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        let mut input = child.stdin.take()?;
        let output = child.stdout.take()?;
        writeln!(input, "{}", encode_init(&init)).ok()?;
        let shared = Arc::new(Mutex::new(Shared::default()));
        let child = Arc::new(Mutex::new(child));
        let (queries, received) = mpsc::channel();
        let (s, c, on) = (shared.clone(), child.clone(), changed.clone());
        thread::spawn(move || write(input, received, s, c, on));
        let s = shared.clone();
        thread::spawn(move || read(output, s, changed, remember));
        Some(Session { shared, child, queries })
    }

    pub fn ask(&self, command: &str, query: &str) {
        self.send(command, query, Op::Search);
    }

    /// Ejecuta la acción `id` de la vista `view`.
    pub fn act(&self, command: &str, view: u32, id: u32) {
        self.send(command, "", Op::Act { view, id });
    }

    pub fn submit(&self, command: &str, view: u32, values: Map<String, Value>) {
        self.send(command, "", Op::Submit { view, values });
    }

    pub fn back(&self) -> bool {
        self.shared.lock().unwrap().back()
    }

    pub fn snapshot(&self) -> Snapshot {
        self.shared.lock().unwrap().now.clone()
    }

    fn send(&self, command: &str, query: &str, op: Op) {
        let seq = self.shared.lock().unwrap().begin(&op);
        if let Some(seq) = seq {
            let _ = self.queries.send(Query { seq, command: command.into(), query: query.into(), op });
        }
    }
    /// Cierra el proceso. Con una acción a medias no se mata: se le cierra la entrada y acaba solo.
    pub fn stop(&self) {
        let acting = {
            let mut shared = self.shared.lock().unwrap();
            shared.dead = true;
            shared.acting.is_some()
        };
        if acting {
            return;
        }
        let mut child = self.child.lock().unwrap();
        let _ = child.kill();
        let _ = child.wait();
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Envía las consultas cuando se deja de escribir y mata el proceso si no contesta.
fn write(mut input: ChildStdin, queries: mpsc::Receiver<Query>, shared: Arc<Mutex<Shared>>, child: Arc<Mutex<Child>>, changed: Changed) {
    let mut waiting: Option<Query> = None;
    loop {
        let ready = match queries.recv_timeout(PAUSE) {
            // Una acción no espera: la ventana puede cerrarse enseguida.
            Ok(query) if query.op != Op::Search => {
                waiting = None;
                Some(query)
            }
            Ok(query) => {
                waiting = Some(query);
                None
            }
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                // Al salir se suelta la entrada y el proceso termina.
                if shared.lock().unwrap().dead {
                    return;
                }
                waiting.take()
            }
        };
        if let Some(query) = ready {
            shared.lock().unwrap().sent = Some(Instant::now());
            if writeln!(input, "{}", encode_query(&query)).and_then(|_| input.flush()).is_err() {
                let died = shared.lock().unwrap().die(stopped());
                if died {
                    changed();
                }
                return;
            }
        }
        let late = shared.lock().unwrap().sent.is_some_and(|sent| sent.elapsed() > LIMIT);
        if late {
            let died = shared.lock().unwrap().die(Failure::Timeout);
            let _ = child.lock().unwrap().kill();
            if died {
                changed();
            }
            return;
        }
    }
}

fn read(output: ChildStdout, shared: Arc<Mutex<Shared>>, changed: Changed, remember: Remember) {
    let mut reader = BufReader::new(output);
    let mut line = Vec::new();
    loop {
        line.clear();
        // Con tope: un proceso que no corta la línea no puede llenar la memoria.
        match (&mut reader).take(MAX_LINE as u64 + 1).read_until(b'\n', &mut line) {
            Ok(n) if n > 0 && line.ends_with(b"\n") => {}
            _ => break,
        }
        let Some(answer) = std::str::from_utf8(&line).ok().and_then(|l| decode_answer(l.trim_end())) else { break };
        // Antes que nada: vale aunque la respuesta llegue tarde o la ventana ya esté cerrada.
        remember(&answer.memory);
        let applied = shared.lock().unwrap().apply(answer);
        if applied {
            changed();
        }
    }
    let died = shared.lock().unwrap().die(stopped());
    if died {
        changed();
    }
}

fn stopped() -> Failure {
    Failure::Script("The extension stopped".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::extensions::engine::Body;

    #[test]
    fn un_envio_sin_nada_debajo_termina() {
        let mut shared = Shared::default();
        shared.begin(&Op::Search);
        let form = View { id: 1, title: String::new(), body: Body::Form { fields: Vec::new(), submit: String::new() } };
        shared.apply(Answer { seq: 1, result: Ok(Reply { depth: 1, view: Some(form) }), memory: vec![] });
        assert!(!shared.now.done);
        let seq = shared.begin(&Op::Submit { view: 1, values: Map::new() }).unwrap();
        shared.apply(Answer { seq, result: Ok(Reply { depth: 0, view: None }), memory: vec![] });
        assert!(shared.now.done && shared.now.stack.is_empty());
    }

    fn view(id: u32) -> View {
        View { id, title: String::new(), body: Body::List(Vec::new()) }
    }

    fn answer(seq: u64, depth: usize, top: Option<u32>) -> Answer {
        Answer { seq, result: Ok(Reply { depth, view: top.map(view) }), memory: vec![] }
    }

    fn ids(shared: &Shared) -> Vec<u32> {
        shared.now.stack.iter().map(|v| v.id).collect()
    }

    const ACT: Op = Op::Act { view: 1, id: 0 };

    #[test]
    fn solo_vale_la_ultima_respuesta() {
        let mut shared = Shared::default();
        shared.begin(&Op::Search);
        shared.begin(&Op::Search);
        assert!(!shared.apply(answer(1, 1, Some(9))));
        assert!(shared.apply(answer(2, 1, Some(1))) && !shared.now.busy);
        assert_eq!(ids(&shared), [1]);
    }

    #[test]
    fn respuesta_tras_volver_atras_se_ignora() {
        let mut shared = Shared::default();
        shared.begin(&Op::Search);
        shared.apply(answer(1, 1, Some(1)));
        shared.begin(&ACT);
        shared.apply(answer(2, 2, Some(2)));
        shared.begin(&ACT);
        assert!(shared.back() && !shared.back());
        assert!(!shared.apply(answer(3, 3, Some(3))));
        assert_eq!((ids(&shared), shared.acting), (vec![1], None));
    }

    #[test]
    fn un_error_conserva_la_pila_y_no_envia_dos_veces() {
        let mut shared = Shared::default();
        shared.begin(&Op::Search);
        shared.apply(answer(1, 1, Some(1)));
        let submit = Op::Submit { view: 1, values: Map::new() };
        assert_eq!(shared.begin(&submit), Some(2));
        assert_eq!(shared.begin(&submit), None);
        shared.apply(Answer { seq: 2, result: Err(Failure::Network), memory: vec![] });
        assert_eq!((ids(&shared), shared.now.error.clone(), shared.begin(&submit)), (vec![1], Some(Failure::Network), Some(3)));
        // Sin vista nueva: se queda con las de abajo.
        shared.apply(answer(3, 0, None));
        assert!(ids(&shared).is_empty());
    }
}
