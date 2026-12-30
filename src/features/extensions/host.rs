//! El proceso de una extensión (`zasbar --extension <carpeta>`): carga QuickJS y solo esa
//! extensión, y responde por la salida estándar hasta que se le cierra la entrada.

use super::{
    engine::{Engine, Entry, Failure},
    fetch::Request,
    protocol::{decode_init, decode_query, encode_answer, Answer, Init, Query},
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
    // La última lista entregada: las acciones solo valen sobre ella.
    let mut listed = 0;
    while let Ok(line) = lines.recv() {
        let mut waiting: Vec<_> = std::iter::once(line).chain(lines.try_iter()).filter_map(|l| decode_query(&l)).collect();
        // De las búsquedas juntadas solo interesa la última; las acciones se hacen todas.
        let last = waiting.pop();
        for query in waiting.into_iter().filter(|q| q.act.is_some()).chain(last) {
            let result = match &mut engine {
                Ok(engine) => answer(engine, &query, listed),
                Err(failure) => Err(failure.clone()),
            };
            if result.is_ok() {
                listed = query.seq;
            }
            let mut output = io::stdout().lock();
            if writeln!(output, "{}", encode_answer(&Answer { seq: query.seq, result })).and_then(|_| output.flush()).is_err() {
                // Zasbar ya no escucha, pero las acciones pedidas se siguen haciendo.
                continue;
            }
        }
    }
}

/// Ejecuta la acción, si la hay, y devuelve la lista como queda.
fn answer(engine: &mut Engine, query: &Query, listed: u64) -> Result<Vec<Entry>, Failure> {
    if let Some((list, id)) = query.act {
        if list != listed {
            return Err(Failure::Script("That action is no longer available".into()));
        }
        engine.act(id)?;
    }
    engine.search(&query.command, &query.query)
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
