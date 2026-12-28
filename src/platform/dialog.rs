use std::path::PathBuf;
use windows::Win32::{
    Foundation::HWND,
    System::Com::*,
    UI::Shell::{
        FileOpenDialog, IFileOpenDialog, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS,
        SIGDN_FILESYSPATH,
    },
};

/// Diálogo de Windows para elegir carpeta. Bloquea: llamar desde un hilo propio.
pub fn pick_folder(owner: isize) -> Option<PathBuf> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
        let folder = (|| {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
            let options = dialog.GetOptions().ok()?;
            dialog.SetOptions(options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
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
