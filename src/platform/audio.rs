//! Silencio del micrófono y de la salida predeterminados (Core Audio).

use windows::Win32::{
    Media::Audio::{
        eCapture, eCommunications, eConsole, eRender, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator,
    },
    System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED},
};

/// El dispositivo para todo y el de llamadas, que pueden ser distintos.
fn endpoints(microphone: bool) -> windows::core::Result<Vec<IAudioEndpointVolume>> {
    let flow = if microphone { eCapture } else { eRender };
    unsafe {
        // Si el hilo ya tiene COM, da igual cómo lo iniciaron.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let main = devices.GetDefaultAudioEndpoint(flow, eConsole)?;
        let mut all = vec![main.Activate(CLSCTX_ALL, None)?];
        if let Ok(calls) = devices.GetDefaultAudioEndpoint(flow, eCommunications) {
            all.push(calls.Activate(CLSCTX_ALL, None)?);
        }
        Ok(all)
    }
}

/// Pone el volumen de los altavoces, de 0 a 1; subirlo quita el silencio.
pub fn set_volume(level: f32) -> bool {
    let Ok(all) = endpoints(false) else { return false };
    all.iter().all(|device| unsafe {
        (level == 0.0 || device.SetMute(false, std::ptr::null()).is_ok())
            && device.SetMasterVolumeLevelScalar(level, std::ptr::null()).is_ok()
    })
}

/// Cambia el silencio y devuelve cómo ha quedado según Windows; `None` si no hay dispositivo.
pub fn toggle_mute(microphone: bool) -> Option<bool> {
    let all = endpoints(microphone).ok()?;
    let main = all.first()?;
    unsafe {
        let muted = !main.GetMute().ok()?.as_bool();
        for device in &all {
            device.SetMute(muted, std::ptr::null()).ok()?;
        }
        main.GetMute().ok().map(|m| m.as_bool())
    }
}
