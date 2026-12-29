//! El proceso de una extensión (`zasbar --extension <carpeta>`): carga QuickJS y solo esa
//! extensión, y responde por la salida estándar hasta que se le cierra la entrada.

use super::{
    engine::{Engine, Failure},
    fetch::Request,
    protocol::{decode_init, decode_query, encode_answer, Answer, Init},
};
use crate::platform::http;
use std::{
    fs,
    io::{self, BufRead, Write},
    path::Path,
    sync::mpsc,
    thread,
};

const MAX_SOURCE: u64 = 2 * 1024 * 1024;

pub fn run(dir: &Path) {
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
    while let Ok(mut line) = lines.recv() {
        // Si se han juntado varias, solo interesa la última.
        while let Ok(newer) = lines.try_recv() {
            line = newer;
        }
        let Some(query) = decode_query(&line) else { continue };
        let result = match &mut engine {
            Ok(engine) => engine.search(&query.command, &query.query),
            Err(failure) => Err(failure.clone()),
        };
        let mut output = io::stdout().lock();
        if writeln!(output, "{}", encode_answer(&Answer { seq: query.seq, result })).and_then(|_| output.flush()).is_err() {
            return;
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
    Engine::load(&source, init.network, init.preferences, send)
}
