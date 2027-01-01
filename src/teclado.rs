//! El dibujo del teclado: 65 %, con 69 teclas en la forma europea (ISO), que es la del Katboard
//! Neo español, y 68 en la americana (ANSI), que nadie ha probado aún en un teclado real.
//!
//! El identificador de cada tecla es su nombre en el teclado español, se use el idioma que se
//! use, porque es lo que se guarda en los perfiles. Lo que se lee en el dibujo es `rotulo`.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Forma {
    /// Intro alto y una tecla entre Mayús y la Z.
    #[default]
    Iso,
    /// Intro bajo y ancho, y Mayús izquierdo largo.
    Ansi,
}

static ANSI: AtomicBool = AtomicBool::new(false);

pub fn poner_forma(f: Forma) {
    ANSI.store(f == Forma::Ansi, Relaxed);
}

pub fn forma() -> Forma {
    if ANSI.load(Relaxed) { Forma::Ansi } else { Forma::Iso }
}

/// Una tecla: identificador estable, texto, posición y tamaño en "unidades de tecla".
pub struct Tecla {
    pub id: &'static str,
    pub texto: &'static str,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    /// Código de escaneo de Windows (0xE0xx para las teclas extendidas). 0 = no se puede leer (Fn).
    pub scan: u16,
}

impl Tecla {
    pub fn centro(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + 0.5)
    }

    /// Lo que se lee en la tecla.
    pub fn rotulo(&self) -> String {
        rotulo(self.scan, self.texto)
    }
}

/// En las teclas que escriben, la letra que les da el sistema; en las demás, su nombre traducido.
pub fn rotulo(scan: u16, texto: &str) -> String {
    let escribe = matches!(scan, 0x02..=0x0D | 0x10..=0x1B | 0x1E..=0x29 | 0x2B..=0x35 | 0x56);
    escribe.then(|| letra(scan)).flatten().unwrap_or_else(|| if texto.is_empty() { String::new() } else { crate::idioma::t(texto).into() })
}

/// En Linux se la preguntamos al servidor gráfico, que también contesta en Wayland.
#[cfg(not(windows))]
fn letra(scan: u16) -> Option<String> {
    use std::{cell::RefCell, collections::HashMap, time::Duration, time::Instant};
    use x11rb::{connection::Connection, protocol::xproto::ConnectionExt, rust_connection::RustConnection};
    #[derive(Default)]
    struct Letras {
        con: Option<RustConnection>,
        /// Se vuelve a mirar cada 5 segundos, por si cambias de distribución.
        mirado: Option<Instant>,
        de: HashMap<u16, String>,
    }
    thread_local!(static LETRAS: RefCell<Letras> = RefCell::default());

    fn leer(con: &RustConnection) -> Option<HashMap<u16, String>> {
        let (min, max) = (con.setup().min_keycode, con.setup().max_keycode);
        let r = con.get_keyboard_mapping(min, max - min + 1).ok()?.reply().ok()?;
        let por_tecla = r.keysyms_per_keycode.max(1) as usize;
        // El número de tecla de X es el de Linux más 8.
        Some(r.keysyms.chunks(por_tecla).enumerate().filter_map(|(i, s)| Some(((i as u16 + min as u16).checked_sub(8)?, simbolo(s[0])?))).collect())
    }
    LETRAS.with_borrow_mut(|l| {
        if l.mirado.is_none_or(|m| m.elapsed() > Duration::from_secs(5)) {
            if l.mirado.is_none() {
                l.con = x11rb::connect(None).ok().map(|c| c.0);
            }
            l.mirado = Some(Instant::now());
            if let Some(m) = l.con.as_ref().and_then(leer) {
                l.de = m;
            }
        }
        l.de.get(&scan).cloned()
    })
}

/// Lo que se lee en una tecla de X11, en mayúscula. Los acentos muertos, como el acento suelto.
#[cfg(not(windows))]
fn simbolo(s: u32) -> Option<String> {
    let c = match s {
        0xFE50 => '`',
        0xFE51 => '´',
        0xFE52 => '^',
        0xFE53 => '~',
        0xFE57 => '¨',
        0xFE58 => '°',
        0xFE5A => 'ˇ',
        0xFE5B => '¸',
        _ => xkeysym::Keysym::new(s).key_char().filter(|c| !c.is_control() && !c.is_whitespace())?,
    };
    let mayuscula = c.to_uppercase().to_string();
    Some(if mayuscula.chars().count() == 1 { mayuscula } else { c.to_string() })
}

#[cfg(windows)]
fn letra(scan: u16) -> Option<String> {
    use std::{cell::RefCell, collections::HashMap};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    thread_local! {
        /// Se guarda hasta que cambie la distribución: el dibujo la pide en cada fotograma.
        static LETRAS: RefCell<(isize, HashMap<u16, Option<String>>)> = RefCell::new((0, HashMap::new()));
    }
    unsafe {
        let mapa = GetKeyboardLayout(0);
        LETRAS.with_borrow_mut(|(de, letras)| {
            if *de != mapa as isize {
                *de = mapa as isize;
                letras.clear();
            }
            letras
                .entry(scan)
                .or_insert_with(|| {
                    let vk = MapVirtualKeyExW(scan as u32, MAPVK_VSC_TO_VK_EX, mapa);
                    // El bit más alto avisa de que es un acento, que espera a la siguiente letra.
                    let c = char::from_u32(MapVirtualKeyExW(vk, MAPVK_VK_TO_CHAR, mapa) & 0xFFFF).filter(|c| !c.is_control())?;
                    let mayuscula = c.to_uppercase().to_string();
                    Some(if mayuscula.chars().count() == 1 { mayuscula } else { c.to_string() })
                })
                .clone()
        })
    }
}

type Fila = &'static [(&'static str, &'static str, f32, u16)];

// (id, texto, ancho, código de escaneo)
const FILAS: [Fila; 5] = [
    &[
        ("ESC", "Esc", 1.0, 0x01), ("1", "1", 1.0, 0x02), ("2", "2", 1.0, 0x03), ("3", "3", 1.0, 0x04),
        ("4", "4", 1.0, 0x05), ("5", "5", 1.0, 0x06), ("6", "6", 1.0, 0x07), ("7", "7", 1.0, 0x08),
        ("8", "8", 1.0, 0x09), ("9", "9", 1.0, 0x0A), ("0", "0", 1.0, 0x0B), ("APOSTROFO", "'", 1.0, 0x0C),
        ("EXCLAMACION", "¡", 1.0, 0x0D), ("BORRAR", "Retroceso", 2.0, 0x0E), ("INICIO", "Inicio", 1.0, 0xE047),
    ],
    &[
        ("TAB", "Tab", 1.5, 0x0F), ("Q", "Q", 1.0, 0x10), ("W", "W", 1.0, 0x11), ("E", "E", 1.0, 0x12),
        ("R", "R", 1.0, 0x13), ("T", "T", 1.0, 0x14), ("Y", "Y", 1.0, 0x15), ("U", "U", 1.0, 0x16),
        ("I", "I", 1.0, 0x17), ("O", "O", 1.0, 0x18), ("P", "P", 1.0, 0x19), ("GRAVE", "`", 1.0, 0x1A),
        ("MAS", "+", 1.0, 0x1B), ("SUPR", "Supr", 1.0, 0xE053),
    ],
    &[
        ("BLOQMAYUS", "Bloq", 1.75, 0x3A), ("A", "A", 1.0, 0x1E), ("S", "S", 1.0, 0x1F), ("D", "D", 1.0, 0x20),
        ("F", "F", 1.0, 0x21), ("G", "G", 1.0, 0x22), ("H", "H", 1.0, 0x23), ("J", "J", 1.0, 0x24),
        ("K", "K", 1.0, 0x25), ("L", "L", 1.0, 0x26), ("Ñ", "Ñ", 1.0, 0x27), ("ACENTO", "´", 1.0, 0x28),
        ("Ç", "Ç", 1.0, 0x2B), ("INTRO", "Intro", 1.25, 0x1C), ("REPAG", "RePág", 1.0, 0xE049),
    ],
    &[
        ("MAYUS_IZQ", "Mayús", 1.25, 0x2A), ("MENOR", "<", 1.0, 0x56), ("Z", "Z", 1.0, 0x2C), ("X", "X", 1.0, 0x2D),
        ("C", "C", 1.0, 0x2E), ("V", "V", 1.0, 0x2F), ("B", "B", 1.0, 0x30), ("N", "N", 1.0, 0x31),
        ("M", "M", 1.0, 0x32), ("COMA", ",", 1.0, 0x33), ("PUNTO", ".", 1.0, 0x34), ("GUION", "-", 1.0, 0x35),
        ("MAYUS_DER", "Mayús", 1.75, 0x36), ("ARRIBA", "", 1.0, 0xE048), ("AVPAG", "AvPág", 1.0, 0xE051),
    ],
    &[
        ("CTRL_IZQ", "Ctrl", 1.25, 0x1D), ("WIN", "Win", 1.25, 0xE05B), ("ALT", "Alt", 1.25, 0x38),
        ("ESPACIO", "", 6.25, 0x39), ("ALTGR", "AltGr", 1.0, 0xE038), ("FN", "Fn", 1.0, 0),
        ("CTRL_DER", "Ctrl", 1.0, 0xE01D), ("IZQUIERDA", "", 1.0, 0xE04B), ("ABAJO", "", 1.0, 0xE050),
        ("DERECHA", "", 1.0, 0xE04D),
    ],
];

pub const ANCHO: f32 = 16.0;
pub const ALTO: f32 = 5.0;

pub fn teclas() -> Vec<Tecla> {
    teclas_de(forma())
}

fn teclas_de(forma: Forma) -> Vec<Tecla> {
    let mut filas = FILAS.map(<[_]>::to_vec);
    if forma == Forma::Ansi {
        // La tecla de la Ç sube al lado del Intro, y Mayús ocupa el sitio de «<».
        let i = filas[2].iter().position(|k| k.0 == "Ç").unwrap();
        let mut barra = filas[2].remove(i);
        barra.2 = 1.5;
        let fin = filas[1].len() - 1;
        filas[1].insert(fin, barra);
        filas[2].iter_mut().find(|k| k.0 == "INTRO").unwrap().2 = 2.25;
        filas[3].retain(|k| k.0 != "MENOR");
        filas[3][0].2 = 2.25;
    }
    let mut v = Vec::with_capacity(69);
    for (fila, datos) in filas.iter().enumerate() {
        let mut x = 0.0;
        for (i, &(id, texto, w, scan)) in datos.iter().enumerate() {
            // En la fila de la Q, la última tecla deja sitio al Intro alto de las ISO.
            if fila == 1 && i == datos.len() - 1 {
                x = ANCHO - 1.0;
            }
            v.push(Tecla { id, texto, x, y: fila as f32, w, scan });
            x += w;
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn son_las_teclas_que_tocan_sin_repetidas_y_todas_las_filas_miden_igual() {
        for (forma, cuantas) in [(Forma::Iso, 69), (Forma::Ansi, 68)] {
        let t = teclas_de(forma);
        assert_eq!(t.len(), cuantas);
        assert_eq!(t.iter().map(|k| k.id).collect::<HashSet<_>>().len(), cuantas);
        let scans: Vec<_> = t.iter().filter(|k| k.scan != 0).map(|k| k.scan).collect();
        assert_eq!(scans.iter().collect::<HashSet<_>>().len(), scans.len());
        for f in 0..5 {
            let fin = t.iter().filter(|k| k.y == f as f32).map(|k| k.x + k.w).fold(0.0, f32::max);
            assert!((fin - ANCHO).abs() < 1e-4, "la fila {f} mide {fin}");
        }
        }
    }
}
