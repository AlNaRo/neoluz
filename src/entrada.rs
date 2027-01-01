//! Pulsaciones globales: con Raw Input en Windows y con evdev en Linux.
//!
//! En los dos casos el sistema nos entrega una copia de las pulsaciones y no se modifican ni
//! se bloquean. En Linux solo escucha el servicio, y solo al Katboard Neo; la ventana únicamente
//! ve lo que escribes con ella delante, como cualquier programa. En Windows, a cualquier teclado.
//! Solo se guarda en memoria qué tecla y cuándo, el tiempo que dura el efecto.

/// Código de escaneo de una tecla que se acaba de pulsar o soltar.
#[derive(Clone, Copy, Debug)]
pub struct Evento {
    pub scan: u16,
    pub pulsada: bool,
}

#[cfg(windows)]
pub fn escuchar(aviso: impl Fn(Evento) + Send + 'static) {
    std::thread::spawn(move || unsafe { windows::bucle(aviso) });
}

#[cfg(not(windows))]
pub use linux::{en_la_ventana, escuchar, se_puede_leer, suyos};

#[cfg(not(windows))]
mod linux {
    use super::*;
    use crate::katboard::{PID, VID};
    use std::{collections::HashMap, ffi::CString, fs, fs::File, io::Read, mem::size_of, os::fd::AsRawFd, os::unix::ffi::OsStrExt, os::unix::fs::OpenOptionsExt};
    use std::{path::Path, path::PathBuf, time::Duration, time::Instant};
    use std::sync::{atomic::AtomicBool, atomic::Ordering::Relaxed, Arc};

    /// Los `/dev/input/event*` del Katboard. Para saber cuáles son no hace falta permiso.
    pub fn suyos() -> Vec<PathBuf> {
        let id = |n: &str, que: &str| u16::from_str_radix(fs::read_to_string(format!("/sys/class/input/{n}/device/id/{que}")).ok()?.trim(), 16).ok();
        let Ok(dir) = fs::read_dir("/sys/class/input") else { return vec![] };
        dir.flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.starts_with("event") && id(n, "vendor") == Some(VID) && id(n, "product") == Some(PID))
            .map(|n| PathBuf::from("/dev/input").join(n))
            .collect()
    }

    /// ¿Nos deja el sistema usar este archivo? Solo pregunta, no lo abre.
    pub fn se_puede_leer(ruta: &Path) -> bool {
        CString::new(ruta.as_os_str().as_bytes()).is_ok_and(|r| unsafe { libc::access(r.as_ptr(), libc::R_OK) } == 0)
    }

    /// Del código de Linux al de escaneo que usa el resto del programa, que es el de Windows.
    /// Las teclas de siempre tienen el mismo número; las que llegaron después, no.
    pub fn scan(codigo: u16) -> Option<u16> {
        Some(match codigo {
            1..=83 | 86..=88 => codigo,
            96 => 0xE01C,  // Intro del numérico
            97 => 0xE01D,  // Ctrl derecho
            98 => 0xE035,  // / del numérico
            99 => 0xE037,  // Impr Pant
            100 => 0xE038, // AltGr
            102 => 0xE047, // Inicio
            103 => 0xE048, // Arriba
            104 => 0xE049, // RePág
            105 => 0xE04B, // Izquierda
            106 => 0xE04D, // Derecha
            107 => 0xE04F, // Fin
            108 => 0xE050, // Abajo
            109 => 0xE051, // AvPág
            110 => 0xE052, // Insert
            111 => 0xE053, // Supr
            125 => 0xE05B, // Win izquierda
            126 => 0xE05C, // Win derecha
            127 => 0xE05D, // Menú
            _ => return None,
        })
    }

    /// Solo para el servicio. Mientras `mirar` no lo diga, las teclas ni se abren.
    pub fn escuchar(aviso: impl Fn(Evento) + Send + 'static, mirar: Arc<AtomicBool>) {
        std::thread::spawn(move || {
            let mut abiertos: HashMap<PathBuf, File> = HashMap::new();
            let mut mirado: Option<Instant> = None;
            loop {
                if !mirar.load(Relaxed) {
                    abiertos.clear();
                    mirado = None;
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                }
                // Cada 2 segundos, por si se ha enchufado el teclado o se acaba de dar permiso.
                if mirado.is_none_or(|m| m.elapsed() > Duration::from_secs(2)) {
                    mirado = Some(Instant::now());
                    for r in suyos() {
                        if !abiertos.contains_key(&r) {
                            if let Ok(f) = fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(&r) {
                                abiertos.insert(r, f);
                            }
                        }
                    }
                }
                let mut fds: Vec<_> = abiertos.values().map(|f| libc::pollfd { fd: f.as_raw_fd(), events: libc::POLLIN, revents: 0 }).collect();
                unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as _, 250) };
                // Los desenchufados dan error y se olvidan.
                abiertos.retain(|_, f| leer(f, &aviso));
            }
        });
    }

    /// Las teclas que se pulsan con la ventana de NeoLuz delante, y ninguna más: para verlas en el
    /// dibujo, grabar macros y elegir combinaciones. Se le pregunta al servidor gráfico.
    pub fn en_la_ventana(aviso: impl Fn(Evento) + Send + 'static, delante: Arc<AtomicBool>) {
        use x11rb::{protocol::xproto::ConnectionExt, rust_connection::RustConnection};
        std::thread::spawn(move || {
            let apretadas = |c: &RustConnection| Some(c.query_keymap().ok()?.reply().ok()?.keys);
            let mut con = None;
            // `None` al volver a la ventana: lo que ya estuviera apretado no cuenta.
            let mut antes: Option<[u8; 32]> = None;
            loop {
                let ahora = if delante.load(Relaxed) {
                    con = con.or_else(|| x11rb::connect(None).ok().map(|c| c.0));
                    con.as_ref().and_then(apretadas)
                } else {
                    None
                };
                // Al irse, se sueltan todas.
                if let Some(viejas) = antes {
                    for (codigo, pulsada) in cambios(&viejas, &ahora.unwrap_or_default()) {
                        if let Some(scan) = scan(codigo) {
                            aviso(Evento { scan, pulsada });
                        }
                    }
                }
                antes = ahora;
                std::thread::sleep(Duration::from_millis(if ahora.is_some() { 8 } else { 100 }));
            }
        });
    }

    /// Compara dos mapas de teclas apretadas. El número de tecla de X es el de Linux más 8.
    fn cambios(a: &[u8; 32], b: &[u8; 32]) -> Vec<(u16, bool)> {
        let bit = |m: &[u8; 32], k: u16| m[k as usize / 8] >> (k % 8) & 1 == 1;
        (8..256).filter(|&k| bit(a, k) != bit(b, k)).map(|k| (k - 8, bit(b, k))).collect()
    }

    fn leer(f: &mut File, aviso: &impl Fn(Evento)) -> bool {
        const N: usize = size_of::<libc::input_event>();
        let mut b = [0u8; N * 32];
        loop {
            match f.read(&mut b) {
                Ok(0) => return false,
                Ok(n) => b[..n].chunks_exact(N).filter_map(entender).for_each(aviso),
                Err(e) => return e.kind() == std::io::ErrorKind::WouldBlock,
            }
        }
    }

    /// Cada aviso acaba en tipo (1 = tecla), código y valor (0 = suelta, 1 = pulsa, 2 = repite).
    fn entender(b: &[u8]) -> Option<Evento> {
        let d = &b[b.len() - 8..];
        let (tipo, codigo) = (u16::from_ne_bytes([d[0], d[1]]), u16::from_ne_bytes([d[2], d[3]]));
        let valor = i32::from_ne_bytes([d[4], d[5], d[6], d[7]]);
        (tipo == 1 && valor != 2).then_some(Evento { scan: scan(codigo)?, pulsada: valor == 1 })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn todas_las_teclas_del_dibujo_se_pueden_recibir() {
            let llegan: Vec<u16> = (0..256).filter_map(scan).collect();
            for k in crate::teclado::teclas().iter().filter(|k| k.scan != 0) {
                assert_eq!(llegan.iter().filter(|&&s| s == k.scan).count(), 1, "{}", k.id);
            }
        }

        #[test]
        fn nota_lo_que_se_pulsa_y_se_suelta() {
            let (nada, mut h) = ([0; 32], [0; 32]);
            h[(35 + 8) / 8] = 1 << ((35 + 8) % 8);
            assert_eq!(cambios(&nada, &h), [(35, true)]);
            assert_eq!(cambios(&h, &nada), [(35, false)]);
            assert_eq!(cambios(&h, &h), []);
        }

        #[test]
        fn entiende_lo_que_manda_el_sistema() {
            let mut b = vec![0u8; size_of::<libc::input_event>()];
            let n = b.len();
            let mut con = |tipo: u16, codigo: u16, valor: i32| {
                b[n - 8..n - 6].copy_from_slice(&tipo.to_ne_bytes());
                b[n - 6..n - 4].copy_from_slice(&codigo.to_ne_bytes());
                b[n - 4..].copy_from_slice(&valor.to_ne_bytes());
                entender(&b).map(|e| (e.scan, e.pulsada))
            };
            assert_eq!(con(1, 30, 1), Some((0x1E, true)));
            assert_eq!(con(1, 111, 0), Some((0xE053, false)));
            assert_eq!(con(1, 30, 2), None); // repetición
            assert_eq!(con(4, 4, 30), None); // no es una tecla
        }
    }
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::{mem::size_of, ptr::null, ptr::null_mut};
    use windows_sys::Win32::{Foundation::*, System::LibraryLoader::GetModuleHandleW, UI::Input::*, UI::WindowsAndMessaging::*};

    unsafe fn registrar(hwnd: HWND) {
        let d = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd };
        RegisterRawInputDevices(&d, 1, size_of::<RAWINPUTDEVICE>() as u32);
    }

    pub unsafe fn bucle(aviso: impl Fn(Evento)) {
        let clase: Vec<u16> = "STATIC\0".encode_utf16().collect();
        // Ventana invisible que solo recibe mensajes.
        let hwnd = CreateWindowExW(0, clase.as_ptr(), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), GetModuleHandleW(null()), null());
        if hwnd.is_null() {
            return;
        }
        registrar(hwnd);
        // La biblioteca de ventanas también se apunta al teclado y solo puede haber un
        // destinatario por programa, así que nos volvemos a apuntar cada 2 segundos.
        SetTimer(hwnd, 1, 2000, None);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            match msg.message {
                WM_TIMER => registrar(hwnd),
                WM_INPUT => {
                    let mut ri: RAWINPUT = std::mem::zeroed();
                    let mut n = size_of::<RAWINPUT>() as u32;
                    let leidos = GetRawInputData(msg.lParam as HRAWINPUT, RID_INPUT, &mut ri as *mut _ as *mut _, &mut n, size_of::<RAWINPUTHEADER>() as u32);
                    if leidos != u32::MAX && leidos > 0 && ri.header.dwType == RIM_TYPEKEYBOARD {
                        let k = ri.data.keyboard;
                        let extendida = k.Flags & RI_KEY_E0 as u16 != 0;
                        let scan = (k.MakeCode & 0xFF) | if extendida { 0xE000 } else { 0 };
                        let pulsada = k.Flags & RI_KEY_BREAK as u16 == 0;
                        aviso(Evento { scan, pulsada });
                    }
                }
                _ => {}
            }
            DispatchMessageW(&msg);
        }
    }
}
