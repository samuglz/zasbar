use windows::{
    core::HSTRING,
    Win32::{
        Foundation::SIZE,
        Graphics::Gdi::*,
        UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY},
    },
};

/// Icono de un archivo o app (nombre del shell) como RGBA de `size` x `size`, sin premultiplicar
/// (así lo da el shell: tratado como premultiplicado, los bordes salen verdes o rosas). Se
/// pide al tamaño en que se pinta: Slint no suaviza al encoger una imagen y salen dentados.
/// Debe llamarse desde un hilo con COM inicializado (el de la interfaz lo está).
pub fn icon(name: &str, size: u32) -> Option<Vec<u8>> {
    let path = HSTRING::from(name);
    let side = size as i32;
    unsafe {
        let factory: IShellItemImageFactory = SHCreateItemFromParsingName(&path, None).ok()?;
        let bitmap = factory.GetImage(SIZE { cx: side, cy: side }, SIIGBF_ICONONLY).ok()?;

        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: side,
                biHeight: -side, // de arriba abajo
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; (size * size * 4) as usize];
        let dc = GetDC(None);
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            size,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, dc);
        let _ = DeleteObject(bitmap.into());

        if lines == 0 {
            return None;
        }
        pixels.chunks_exact_mut(4).for_each(|p| p.swap(0, 2)); // BGRA -> RGBA
        Some(pixels)
    }
}
