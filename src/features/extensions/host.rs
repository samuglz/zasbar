//! El proceso de una extensión (`zasbar --extension <carpeta>`): carga QuickJS y solo esa
//! extensión, y responde por la salida estándar hasta que se le cierra la entrada.

use super::{
    engine::{Engine, Failure},
    fetch::Request,
    protocol::{decode_init, decode_query, encode_answer, Answer, Init, Op},
};
use crate::platform::{http, process};
use std::{
    fs,
    io::{self, BufRead, Write},
    path::Path,
    sync::mpsc,
    thread,
};

const MAX_SOURCE: u64 = 2 * 1024 * 1024;

pub fn run(dir: &Path) {
    // Si este proceso acaba o lo matan, no quedan programas sueltos.
    process::kill_children_on_exit();
    let (sender, lines) = mpsc::channel();
    thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    let Some(init) = lines.recv().ok().and_then(|line| decode_init(&line)) else { return };
    let mut engine = load(dir, init);
    while let Ok(line) = lines.recv() {
        let mut waiting: Vec<_> = std::iter::once(line).chain(lines.try_iter()).filter_map(|l| decode_query(&l)).collect();
        // De las búsquedas juntadas solo interesa la última; las acciones y los envíos se hacen todos.
        let last = waiting.pop();
        for query in waiting.into_iter().filter(|q| q.op != Op::Search).chain(last) {
            let result = match &mut engine {
                Ok(engine) => match &query.op {
                    Op::Search => engine.search(&query.command, &query.query),
                    Op::Act { view, id } => engine.act(*view, *id),
                    Op::Submit { view, values } => engine.submit(*view, values),
                },
                Err(failure) => Err(failure.clone()),
            };
            let memory = engine.as_mut().map(Engine::take_memory).unwrap_or_default();
            let mut output = io::stdout().lock();
            // Si Zasbar ya no escucha, las acciones pedidas se siguen haciendo.
            let _ = writeln!(output, "{}", encode_answer(&Answer { seq: query.seq, result, memory })).and_then(|_| output.flush());
        }
    }
}
fn load(dir: &Path, init: Init) -> Result<Engine, Failure> {
    let file = dir.join("index.js");
    let size = file.metadata().map_err(|_| Failure::Script("index.js is missing".into()))?.len();
    if size > MAX_SOURCE {
        return Err(Failure::Script("index.js is larger than 2 MB".into()));
    }
    let source = fs::read_to_string(file).map_err(|_| Failure::Script("index.js cannot be read".into()))?;
    let send = Box::new(|r: &Request, host: &str, path: &str| http::request(&r.method, host, path, &r.headers, r.body.as_bytes()));
    Engine::load(&source, init, send)
}
