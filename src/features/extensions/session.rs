//! El proceso de una extensión, visto desde Zasbar: se le pregunta y avisa cuando responde.

use super::{
    engine::{Entry, Failure},
    protocol::{decode_answer, encode_init, encode_query, Answer, Init, Query, MAX_LINE},
};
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

#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Loading,
    /// La respuesta a la consulta con ese número.
    Ready(u64, Vec<Entry>),
    Failed(Failure),
}

#[derive(Default)]
struct Shared {
    /// Número de la última consulta pedida.
    last: u64,
    /// Cuándo se envió la que aún no tiene respuesta.
    sent: Option<Instant>,
    state: State,
    /// El proceso ya no está: se queda con el error.
    dead: bool,
    /// Número de la acción que aún no ha contestado.
    acting: Option<u64>,
}

impl Shared {
    /// Si la respuesta es de la última consulta.
    fn apply(&mut self, answer: Answer) -> bool {
        if self.acting.is_some_and(|act| answer.seq >= act) {
            self.acting = None;
        }
        if answer.seq != self.last || self.dead {
            return false;
        }
        self.sent = None;
        self.state = answer.result.map_or_else(State::Failed, |entries| State::Ready(answer.seq, entries));
        true
    }

    fn die(&mut self, failure: Failure) -> bool {
        let first = !self.dead;
        if first {
            self.dead = true;
            self.state = State::Failed(failure);
        }
        first
    }
}

type Changed = Arc<dyn Fn() + Send + Sync>;

pub struct Session {
    shared: Arc<Mutex<Shared>>,
    child: Arc<Mutex<Child>>,
    queries: mpsc::Sender<Query>,
}

impl Session {
    /// Arranca `exe --extension dir`. `changed` se llama cuando cambia `state`.
    pub fn start(exe: &Path, dir: &Path, init: Init, changed: Changed) -> Option<Session> {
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
        thread::spawn(move || read(output, s, changed));
        Some(Session { shared, child, queries })
    }

    pub fn ask(&self, command: &str, query: &str) {
        self.send(command, query, None);
    }

    /// Ejecuta una acción de la lista `list` y vuelve a pedir la lista.
    pub fn act(&self, command: &str, query: &str, list: u64, id: u32) {
        self.send(command, query, Some((list, id)));
    }

    fn send(&self, command: &str, query: &str, act: Option<(u64, u32)>) {
        let seq = {
            let mut shared = self.shared.lock().unwrap();
            shared.last += 1;
            if !shared.dead {
                shared.state = State::Loading;
                shared.sent = None;
                if act.is_some() {
                    shared.acting = Some(shared.last);
                }
            }
            shared.last
        };
        let _ = self.queries.send(Query { seq, command: command.into(), query: query.into(), act });
    }

    pub fn state(&self) -> State {
        self.shared.lock().unwrap().state.clone()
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
            Ok(query) if query.act.is_some() => {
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

fn read(output: ChildStdout, shared: Arc<Mutex<Shared>>, changed: Changed) {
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

    #[test]
    fn solo_vale_la_ultima_respuesta() {
        let mut shared = Shared { last: 2, ..Shared::default() };
        let answer = |seq| Answer { seq, result: Ok(Vec::new()) };
        assert!(!shared.apply(answer(1)));
        assert_eq!(shared.state, State::Loading);
        assert!(shared.apply(answer(2)));
        assert_eq!(shared.state, State::Ready(2, Vec::new()));
        // Una acción pendiente lo sigue estando hasta que llega su respuesta o una posterior.
        shared = Shared { last: 4, acting: Some(3), ..Shared::default() };
        shared.apply(answer(2));
        assert_eq!(shared.acting, Some(3));
        shared.apply(answer(3));
        assert_eq!(shared.acting, None);
    }
}
