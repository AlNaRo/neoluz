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
        #[cfg(not(windows))]
        {
            let (a, b) = (c.clone(), c.clone());
            std::thread::spawn(move || linux::audio(&a));
            std::thread::spawn(move || linux::pantalla(&b));
        }
        Lector(c)
    }
    /// Sin mirar nada: lo que pasa fuera se lo cuenta la ventana con `poner`.
    #[cfg(not(windows))]
    pub fn quieto() -> Self {
        Lector(Arc::default())
    }
    #[cfg(not(windows))]
    pub fn poner(&self, e: Entorno) {
        if let Ok(mut d) = self.0.datos.lock() {
            *d = e;
        }
    }
    /// ¿Hay alguna capa usando el sonido o la pantalla?
    #[cfg(not(windows))]
    pub fn activo(&self) -> bool {
        self.0.audio.load(Relaxed) || self.0.pantalla.load(Relaxed)
    }
    pub fn pedir(&self, audio: bool, pantalla: bool) {
        self.0.audio.store(audio, Relaxed);
        self.0.pantalla.store(pantalla, Relaxed);
    }
    pub fn leer(&self) -> Entorno {
        self.0.datos.lock().map(|d| d.clone()).unwrap_or_default()
    }
}

/// Wayland no deja a un programa mirar la pantalla por su cuenta.
pub fn hay_pantalla() -> bool {
    cfg!(windows) || std::env::var_os("WAYLAND_DISPLAY").is_none()
}

#[cfg(not(windows))]
mod linux {
    use super::*;
    use std::{io::Read, os::fd::AsRawFd, os::unix::process::CommandExt, process::Child, process::Command, process::Stdio, thread::sleep, time::Duration};
    use x11rb::{connection::Connection, protocol::xproto::*, rust_connection::RustConnection};

    /// Pide el sonido que sale por los altavoces a la herramienta de PulseAudio, que también
    /// traen los sistemas con PipeWire, o a la propia de PipeWire.
    fn grabador() -> Option<Child> {
        let intentar = |programa: &str, opciones: &[&str]| {
            let mut c = Command::new(programa);
            c.args(opciones).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
            // Si NeoLuz se cierra de golpe, que no se quede escuchando solo.
            unsafe {
                c.pre_exec(|| {
                    libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                    Ok(())
                });
            }
            c.spawn().ok()
        };
        intentar("parec", &["--device=@DEFAULT_MONITOR@", "--format=s16le", "--rate=8000", "--channels=1", "--latency-msec=20", "--raw", "--client-name=NeoLuz"])
            .or_else(|| intentar("pw-record", &["--properties={ stream.capture.sink=true }", "--format=s16", "--rate=8000", "--channels=1", "--latency=20ms", "-"]))
    }

    /// El pico de un trozo de sonido, de 0 a 1.
    pub fn pico(trozo: &[u8]) -> f32 {
        trozo.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs()).max().unwrap_or(0) as f32 / 32768.0
    }

    pub fn audio(c: &Compartido) {
        let mut proceso: Option<Child> = None;
        let mut nivel = 0.0f32;
        let mut callado = 0u32;
        loop {
            if !c.audio.load(Relaxed) {
                parar(&mut proceso);
                sleep(Duration::from_millis(250));
                continue;
            }
            if proceso.is_none() {
                callado = 0;
                proceso = grabador();
                if proceso.is_none() {
                    sleep(Duration::from_secs(3));
                    continue;
                }
            }
            let mut b = [0u8; 4096];
            let mut oido = 0.0;
            if let Some(s) = proceso.as_mut().and_then(|p| p.stdout.as_mut()) {
                // Sin nada sonando puede no llegar nada: se espera un momento y se sigue.
                let mut fd = libc::pollfd { fd: s.as_raw_fd(), events: libc::POLLIN, revents: 0 };
                if unsafe { libc::poll(&mut fd, 1, 50) } > 0 {
                    match s.read(&mut b) {
                        Ok(n) if n > 0 => oido = pico(&b[..n]),
                        // Se ha cerrado: se vuelve a abrir, sin prisa.
                        _ => {
                            parar(&mut proceso);
                            sleep(Duration::from_secs(1));
                        }
                    }
                }
            }
            // Mucho rato en silencio: quizá has pasado de los altavoces a los cascos.
            callado = if oido > 0.0 { 0 } else { callado + 1 };
            if callado > 200 {
                parar(&mut proceso);
            }
            // Sube de golpe y baja poco a poco, como un vúmetro.
            nivel = oido.max(nivel * 0.9);
            if let Ok(mut d) = c.datos.lock() {
                d.volumen = nivel;
            }
            sleep(Duration::from_millis(10));
        }
    }

    fn parar(p: &mut Option<Child>) {
        if let Some(mut p) = p.take() {
            let _ = p.kill();
            let _ = p.wait();
        }
    }

    const W: usize = 16;
    const H: usize = 5;

    /// Tres líneas de la pantalla por cada fila de la miniatura: se parece y cuesta muy poco.
    fn miniatura(con: &RustConnection, raiz: Window, ancho: u16, alto: u16) -> Option<Vec<[u8; 3]>> {
        const LINEAS: usize = 3;
        let mut v = Vec::with_capacity(W * H);
        for fila in 0..H {
            let mut suma = [[0u32; 4]; W];
            for l in 0..LINEAS {
                let y = (alto as usize * (fila * LINEAS + l) * 2 + alto as usize) / (H * LINEAS * 2);
                let i = con.get_image(ImageFormat::Z_PIXMAP, raiz, 0, y as i16, ancho, 1, !0).ok()?.reply().ok()?;
                if i.data.len() < ancho as usize * 4 {
                    return None; // pantallas que no son de 24 bits de color
                }
                for (x, p) in i.data.chunks_exact(4).take(ancho as usize).enumerate() {
                    let s = &mut suma[x * W / ancho as usize];
                    for (k, c) in [p[2], p[1], p[0]].into_iter().enumerate() {
                        s[k] += c as u32;
                    }
                    s[3] += 1;
                }
            }
            v.extend(suma.map(|s| [s[0], s[1], s[2]].map(|c| (c / s[3].max(1)) as u8)));
        }
        Some(v)
    }

    pub fn pantalla(c: &Compartido) {
        let mut con = None;
        loop {
            if !c.pantalla.load(Relaxed) || !hay_pantalla() {
                con = None;
                sleep(Duration::from_millis(250));
                continue;
            }
            if con.is_none() {
                con = x11rb::connect(None).ok();
            }
            let px = con.as_ref().and_then(|(con, n)| {
                let p = &con.setup().roots[*n];
                let g = con.get_geometry(p.root).ok()?.reply().ok()?;
                miniatura(con, p.root, g.width, g.height)
            });
            match px {
                Some(px) => {
                    if let Ok(mut d) = c.datos.lock() {
                        d.pantalla = px;
                    }
                    sleep(Duration::from_millis(66));
                }
                None => {
                    con = None;
                    sleep(Duration::from_secs(2));
                }
            }
        }
    }

    #[cfg(test)]
    #[test]
    fn mide_el_volumen() {
        assert_eq!(pico(&[]), 0.0);
        assert_eq!(pico(&[0, 0, 0, 0x80]), 1.0); // -32768 no debe desbordar
        assert_eq!(pico(&[0, 0x40, 0, 0]), 0.5);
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
