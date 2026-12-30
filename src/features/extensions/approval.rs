//! Lo que se le dice al usuario antes de activar una extensión: es una protección, así que
//! su texto y su orden tienen prueba.

use super::manifest::Manifest;
use crate::features::i18n::tr;

/// El mensaje del diálogo. `forgets`: si activarla borra lo guardado.
pub fn message(m: &Manifest, forgets: bool) -> String {
    // Los programas delante: una lista larga de dominios no los esconde.
    let mut message = format!("{}{}", programs_notice(m), domains(m));
    if forgets {
        message = format!("{message}\n\n{}", tr("It asks for something new: its saved settings and session will be erased."));
    }
    // Al final: la lista de permisos puede ser larga y no debe esconder lo demás.
    if m.oauth.is_some() {
        message = format!("{message}\n\n{}", sign_in_notice(m).trim_end());
    }
    message
}

/// Qué cuenta usará y con qué permisos.
fn sign_in_notice(m: &Manifest) -> String {
    let Some(p) = &m.oauth else { return String::new() };
    let scopes: String = p.scopes.iter().map(|s| format!("\n{s}")).collect();
    format!("{} ({}){scopes}\n\n", tr("It will sign in to {}").replace("{}", &p.name), p.hosts().join(", "))
}

/// Qué se va a bajar y lo que significa.
fn programs_notice(m: &Manifest) -> String {
    if m.programs.is_empty() {
        return String::new();
    }
    let list: String = m.programs.iter().map(|p| format!("\n{} · {} · {} MB\n{}", p.name, p.file, p.size.div_ceil(1024 * 1024), p.url)).collect();
    format!("{}{list}\n\n{}\n\n", tr("It will download and run:"), tr("Programs run with your permissions: the domain limit does not apply to them."))
}

pub fn domains(m: &Manifest) -> String {
    if m.network.is_empty() && !m.programs.is_empty() {
        // Lo que haga el programa no lo limita nadie: se dice solo del código.
        tr("Its code will not connect to the internet.").into()
    } else if m.network.is_empty() {
        tr("It will not connect to the internet.").into()
    } else {
        tr("It will be able to connect to {}").replace("{}", &m.network.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::extensions::manifest;

    #[test]
    fn dice_todo_lo_que_podra_hacer_y_en_orden() {
        let hash = "a".repeat(64);
        let json = format!(r#"{{"api":6,"title":"D","network":["red.com"],"commands":[{{"name":"c","title":"C"}}],"programs":[{{"name":"prog","url":"https://github.com/o/r/releases/download/v1/a.exe","sha256":"{hash}","size":8,"file":"a.exe"}}],"oauth":{{"name":"Cuenta","authorize":"https://entrar.com/a","token":"https://token.com/t","scopes":["permiso.leer"]}}}}"#);
        let text = message(&manifest::parse("demo", &json).unwrap(), true);
        let at = |part: &str| text.find(part).unwrap_or_else(|| panic!("falta {part} en {text}"));
        let order = ["releases/download/v1/a.exe", "permissions", "red.com", "erased", "Cuenta", "entrar.com, token.com", "permiso.leer"].map(at);
        assert!(order.is_sorted(), "{text}");
        let plain = manifest::parse("demo", r#"{"api":6,"title":"D","commands":[{"name":"c","title":"C"}]}"#).unwrap();
        assert_eq!(message(&plain, false), "It will not connect to the internet.");
    }
}
