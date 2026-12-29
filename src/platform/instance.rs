//! Un solo Zasbar abierto por carpeta de datos: dos se pisarían lo guardado.

use windows::{
    core::HSTRING,
    Win32::{
        Foundation::{GetLastError, ERROR_ALREADY_EXISTS},
        System::Threading::CreateMutexW,
    },
};

/// Falso si ya hay otro con ese nombre. La marca dura lo que el proceso: no se cierra.
pub fn only_one(name: &str) -> bool {
    // Los nombres de estas marcas no admiten barras invertidas.
    let name = HSTRING::from(name.replace('\\', "/"));
    unsafe { CreateMutexW(None, false, &name).is_ok() && GetLastError() != ERROR_ALREADY_EXISTS }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_segundo_no_entra() {
        let name = format!(r"zasbar-test\{}", std::process::id());
        assert!(only_one(&name));
        assert!(!only_one(&name));
    }
}
