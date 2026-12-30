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
    let source = "import { list, detail, form, action, text } from \"zasbar\";\nlet n = 0;\nconst add = () => form({ fields: [text(\"t\", \"T\")], submit: () => {} });\nexport function c(q) { return list([{ title: q + \" canción \" + n, actions: [action(\"Sumar\", () => { n++; }), action(\"Ver\", () => detail({ markdown: \"m\", actions: [action(\"Nuevo\", add)] }))] }]) }";
    fs::write(dir.join("index.js"), source).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_zasbar")).arg("--extension").arg(&dir).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut input = child.stdin.take().unwrap();
    writeln!(input, r#"{{"network":[],"preferences":{{}},"language":"en","texts":{{}},"memory":{{}},"programs":{{}}}}"#).unwrap();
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
    // El número de la vista depende de si las dos primeras consultas se han juntado.
    let view: u32 = second.split("\"view\":{\"id\":").nth(1).and_then(|rest| rest.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()).expect("sin vista");
    writeln!(input, r#"{{"seq":3,"command":"c","query":"","op":{{"type":"act","view":{view},"id":0}}}}"#).unwrap();
    writeln!(input, r#"{{"seq":4,"command":"c","query":"fin"}}"#).unwrap();
    let fourth = wait_for("\"seq\":4");
    assert!(fourth.contains("fin canción 1"), "{fourth}");
    // Con esa lista (la vista 3): detalle, formulario y envío.
    let act = |input: &mut dyn Write, seq: u32, op: &str| writeln!(input, r#"{{"seq":{seq},"command":"c","query":"","op":{op}}}"#).unwrap();
    act(&mut input, 5, &format!(r#"{{"type":"act","view":{},"id":1}}"#, view + 1));
    let detail = wait_for("\"seq\":5");
    assert!(detail.contains("\"type\":\"detail\"") && detail.contains(&format!("\"id\":{}", view + 2)), "{detail}");
    act(&mut input, 6, &format!(r#"{{"type":"act","view":{},"id":0}}"#, view + 2));
    let form = wait_for("\"seq\":6");
    assert!(form.contains("\"type\":\"form\"") && form.contains("\"depth\":3"), "{form}");
    act(&mut input, 7, &format!(r#"{{"type":"submit","view":{},"values":{{"t":"añadido"}}}}"#, view + 3));
    let done = wait_for("\"seq\":7");
    assert!(done.contains("\"depth\":2") && done.contains("\"type\":\"detail\""), "{done}");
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
