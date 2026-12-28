//! Lo que pasa fuera de la app: el volumen que suena y los colores de la pantalla.
//!
//! Solo se lee cuando una capa lo usa. Del sonido se toma el nivel, no el audio, y de la
//! pantalla una miniatura de 16 × 5 píxeles que se sobrescribe y nunca se guarda.

use crate::efectos::Entorno;
use std::sync::{
    atomic::{AtomicBool, Ordering::Relaxed},
    Arc, Mutex,
};

#[derive(Default)]
struct Compartido {
    audio: AtomicBool,
    pantalla: AtomicBool,
    datos: Mutex<Entorno>,
}

pub struct Lector(Arc<Compartido>);

impl Lector {
    pub fn arrancar() -> Self {
        let c = Arc::new(Compartido::default());
        #[cfg(windows)]
        {
            let (a, b) = (c.clone(), c.clone());
            std::thread::spawn(move || unsafe { windows_real::audio(&a) });
            std::thread::spawn(move || unsafe { windows_real::pantalla(&b) });
        }
        Lector(c)
    }
    pub fn pedir(&self, audio: bool, pantalla: bool) {
        self.0.audio.store(audio, Relaxed);
        self.0.pantalla.store(pantalla, Relaxed);
    }
    pub fn leer(&self) -> Entorno {
        self.0.datos.lock().map(|d| d.clone()).unwrap_or_default()
    }
}

#[cfg(windows)]
mod windows_real {
    use super::*;
    use std::{mem::size_of, ptr::null_mut, thread::sleep, time::Duration};
    use windows::Win32::{Media::Audio::Endpoints::*, Media::Audio::*, System::Com::*};
    use windows_sys::Win32::{Graphics::Gdi::*, UI::WindowsAndMessaging::*};

    unsafe fn medidor() -> windows::core::Result<IAudioMeterInformation> {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        e.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None)
    }

    pub unsafe fn audio(c: &Compartido) {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let mut m = None;
        let mut vueltas = 0u32;
        let mut nivel = 0.0f32;
        loop {
            if !c.audio.load(Relaxed) {
                m = None;
                sleep(Duration::from_millis(250));
                continue;
            }
            // Cada 3 segundos se vuelve a pedir, por si cambias de altavoces a cascos.
            if m.is_none() || vueltas % 180 == 0 {
                m = medidor().ok();
            }
            vueltas = vueltas.wrapping_add(1);
            let pico = m.as_ref().and_then(|m| m.GetPeakValue().ok()).unwrap_or(0.0);
            // Sube de golpe y baja poco a poco, como un vúmetro.
            nivel = pico.max(nivel * 0.9);
            if let Ok(mut d) = c.datos.lock() {
                d.volumen = nivel;
            }
            sleep(Duration::from_millis(16));
        }
    }

    pub unsafe fn pantalla(c: &Compartido) {
        const W: i32 = 16;
        const H: i32 = 5;
        loop {
            if !c.pantalla.load(Relaxed) {
                sleep(Duration::from_millis(250));
                continue;
            }
            let dc = GetDC(null_mut());
            let mem = CreateCompatibleDC(dc);
            let bmp = CreateCompatibleBitmap(dc, W, H);
            let antes = SelectObject(mem, bmp);
            SetStretchBltMode(mem, HALFTONE); // promedia, en vez de saltarse píxeles
            let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let mut ok = StretchBlt(mem, 0, 0, W, H, dc, 0, 0, sw, sh, SRCCOPY) != 0;
            SelectObject(mem, antes);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: W,
                biHeight: -H, // negativo = de arriba abajo
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            let mut px = [[0u8; 4]; (W * H) as usize];
            ok &= GetDIBits(mem, bmp, 0, H as u32, px.as_mut_ptr() as *mut _, &mut info, DIB_RGB_COLORS) != 0;
            DeleteObject(bmp);
            DeleteDC(mem);
            ReleaseDC(null_mut(), dc);
            if ok {
                if let Ok(mut d) = c.datos.lock() {
                    d.pantalla = px.iter().map(|p| [p[2], p[1], p[0]]).collect();
                }
            }
            sleep(Duration::from_millis(66));
        }
    }
}
