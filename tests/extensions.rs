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
    let source = "import { list, action } from \"zasbar\";\nlet n = 0;\nexport function c(q) { return list([{ title: q + \" canción \" + n, actions: [action(\"Sumar\", () => { n++; })] }]) }";
    fs::write(dir.join("index.js"), source).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_zasbar")).arg("--extension").arg(&dir).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut input = child.stdin.take().unwrap();
    writeln!(input, r#"{{"network":[],"preferences":{{}}}}"#).unwrap();
    writeln!(input, r#"{{"seq":1,"command":"c","query":"una"}}"#).unwrap();
    writeln!(input, r#"{{"seq":2,"command":"c","query":"más"}}"#).unwrap();
    let output = child.stdout.take().unwrap();
    let (sender, receiver) = std::sync::mpsc::channel();
    // Leer aparte: así la prueba no se queda esperando si el proceso no responde.
    thread::spawn(move || BufReader::new(output).lines().map_while(Result::ok).try_for_each(|line| sender.send(line)));
    let mut wait_for = |seq: &str| loop {
        match receiver.recv_timeout(Duration::from_secs(10)) {
            Ok(line) if line.contains(seq) => return line,
            Ok(_) => {}
            Err(_) => {
                child.kill().unwrap();
                panic!("sin respuesta {seq}");
            }
        }
    };
    let second = wait_for("\"seq\":2");
    assert!(second.contains("más canción 0"), "{second}");
    // Una acción sobre esa lista seguida de otra consulta: la acción no se pierde.
    writeln!(input, r#"{{"seq":3,"command":"c","query":"más","act":{{"list":2,"id":0}}}}"#).unwrap();
    writeln!(input, r#"{{"seq":4,"command":"c","query":"fin"}}"#).unwrap();
    let fourth = wait_for("\"seq\":4");
    assert!(fourth.contains("fin canción 1"), "{fourth}");
    drop(input);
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
