use std::path::PathBuf;
use windows::core::w;
use windows::Win32::{
    Foundation::HWND,
    System::Com::*,
    UI::Shell::{
        Common::COMDLG_FILTERSPEC,
        FileOpenDialog, IFileOpenDialog, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS,
        SIGDN_FILESYSPATH,
    },
};

/// Diálogo de Windows para elegir carpeta. Bloquea: llamar desde un hilo propio.
pub fn pick_folder(owner: isize) -> Option<PathBuf> {
    pick(owner, true)
}

/// El de elegir un programa; igual, desde un hilo propio.
pub fn pick_program(owner: isize) -> Option<PathBuf> {
    // El filtro es una ayuda: se comprueba lo elegido.
    pick(owner, false).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")))
}

fn pick(owner: isize, folder: bool) -> Option<PathBuf> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
        let folder = (|| {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
            let options = dialog.GetOptions().ok()?;
            if folder {
                dialog.SetOptions(options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
            } else {
                dialog.SetOptions(options | FOS_FORCEFILESYSTEM).ok()?;
                dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("*.exe"), pszSpec: w!("*.exe") }]).ok()?;
            }
            dialog.Show(Some(HWND(owner as _))).ok()?;
            let raw = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let path = raw.to_string().ok();
            CoTaskMemFree(Some(raw.as_ptr().cast()));
            path.map(PathBuf::from)
        })();
        CoUninitialize();
        folder
    }
}
