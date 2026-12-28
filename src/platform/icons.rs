use windows::{
    core::HSTRING,
    Win32::{
        Foundation::SIZE,
        Graphics::Gdi::*,
        UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY},
    },
};

pub const SIZE_PX: u32 = 48;

/// Icono de un archivo o app (nombre del shell) como RGBA premultiplicado de SIZE_PX x SIZE_PX.
/// Debe llamarse desde un hilo con COM inicializado (el de la interfaz lo está).
pub fn icon(name: &str) -> Option<Vec<u8>> {
    let path = HSTRING::from(name);
    let side = SIZE_PX as i32;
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
        let mut pixels = vec![0u8; (SIZE_PX * SIZE_PX * 4) as usize];
        let dc = GetDC(None);
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            SIZE_PX,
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
