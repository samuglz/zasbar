//! El proceso de una extensión, visto desde fuera: se arranca `zasbar --extension` y se le habla.

use std::{
    fs,
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[test]
fn el_proceso_responde_a_la_ultima_consulta_y_se_cierra() {
    let dir = std::env::temp_dir().join(format!("zasbar-host-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("index.js"), "import { list } from \"zasbar\";\nexport function c(q) { return list([{ title: q + \" canción\" }]) }").unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_zasbar")).arg("--extension").arg(&dir).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut input = child.stdin.take().unwrap();
    writeln!(input, r#"{{"network":[],"preferences":{{}}}}"#).unwrap();
    writeln!(input, r#"{{"seq":1,"command":"c","query":"una"}}"#).unwrap();
    writeln!(input, r#"{{"seq":2,"command":"c","query":"más"}}"#).unwrap();
    drop(input);
    let output = child.stdout.take().unwrap();
    let (sender, receiver) = std::sync::mpsc::channel();
    // Leer aparte: así la prueba no se queda esperando si el proceso no cierra.
    thread::spawn(move || sender.send(BufReader::new(output).lines().map_while(Result::ok).collect::<Vec<String>>()));
    let answers = receiver.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|_| {
        child.kill().unwrap();
        panic!("el proceso no termina")
    });
    let last = answers.last().expect("sin respuesta");
    assert!(last.contains("\"seq\":2") && last.contains("más canción"), "{last}");
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success());
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(5), "sigue en marcha");
        thread::sleep(Duration::from_millis(50));
    }
    fs::remove_dir_all(&dir).unwrap();
}
