//! Reglas de AGENTS.md que se pueden comprobar leyendo el código.

use std::{fs, path::Path};

fn check(dir: &Path, errors: &mut Vec<String>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            check(&path, errors);
            continue;
        }
        let code = fs::read_to_string(&path).unwrap();
        let name = path.to_string_lossy().replace('\\', "/");
        let in_platform = name.contains("/src/platform/");
        let in_features = name.contains("/src/features/");

        if (in_platform || in_features) && code.contains("slint") {
            errors.push(format!("{name}: features/ y platform/ no usan Slint"));
        }
        if !in_platform && code.contains("unsafe") {
            errors.push(format!("{name}: unsafe solo en platform/"));
        }
        if !in_platform && code.contains("windows::Win32") {
            errors.push(format!("{name}: las llamadas a Windows van en platform/"));
        }
    }
}

#[test]
fn se_respetan_las_capas() {
    let mut errors = Vec::new();
    check(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut errors);
    assert!(errors.is_empty(), "\n{}", errors.join("\n"));
}
