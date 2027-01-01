//! Ajustes del MadMouse: DPI, rendimiento, botones y macros.
//!
//! Son los mismos mensajes que envía su configurador web oficial, comprobados contra los que
//! genera la propia web (`pruebas/raton.json`). El ratón los guarda dentro, así que se envían
//! una vez, al pulsar «Aplicar». No deja leer los que ya tiene puestos.

use crate::efectos::Color;
use crate::raton::INFORME;
use crate::{idioma::t, tf};
use serde::{Deserialize, Serialize};

/// Informe completo: identificador y 31 bytes.
pub type Mensaje = [u8; 32];

/// Monta un mensaje: orden, secuencia, los datos y el relleno. La suma va en el cuarto byte
/// y es 6 + todos los demás, quedándose con 8 bits.
fn mensaje(orden: u8, sec: u8, tercero: u8, datos: &[u8], relleno: u8) -> Mensaje {
    let mut m = [relleno; 32];
    m[..5].copy_from_slice(&[INFORME, orden, sec, tercero, 0]);
    m[5..5 + datos.len()].copy_from_slice(datos);
    m[4] = m[1..].iter().fold(6u8, |s, &v| s.wrapping_add(v));
    m
}

/// ¿Es uno de los mensajes que sabe montar este archivo? El servicio de Linux no envía otros.
#[cfg(not(windows))]
pub fn permitido(m: &Mensaje) -> bool {
    let suma = m.iter().enumerate().filter(|(i, _)| *i != 0 && *i != 4).fold(6u8, |s, (_, &v)| s.wrapping_add(v));
    m[0] == INFORME && m[4] == suma && matches!(m[1], 1..=5 | 7 | 8 | 15..=17)
}

pub const DPI_MIN: u16 = 200;
pub const DPI_MAX: u16 = 26_000;
pub const NIVELES_MAX: usize = 7;
/// (código, hercios)
pub const SONDEOS: [(u8, u16); 7] = [(8, 125), (4, 250), (2, 500), (1, 1000), (17, 2000), (18, 4000), (20, 8000)];
pub const BOTONES: [&str; 6] = ["Clic izquierdo", "Clic derecho", "Rueda (clic)", "Lateral de delante", "Lateral de detrás", "Botón de DPI"];
const CLIC_IZQUIERDO: [u8; 3] = [16, 1, 0];

/// Acciones sencillas, por grupos: (grupo, [(nombre, código)]).
pub const ACCIONES: &[(&str, &[(&str, [u8; 3])])] = &[
    ("Ratón", &[
        ("Clic izquierdo", CLIC_IZQUIERDO), ("Clic derecho", [16, 2, 0]), ("Clic central", [16, 4, 0]),
        ("Avanzar", [16, 16, 0]), ("Retroceder", [16, 8, 0]), ("Triple disparo", [48, 50, 3]),
    ]),
    ("DPI", &[
        ("Cambiar DPI", [64, 1, 0]), ("DPI +", [64, 2, 0]), ("DPI -", [64, 3, 0]),
        ("Fijar a 200 DPI", [80, 1, 0]), ("Fijar a 300 DPI", [80, 2, 0]), ("Fijar a 400 DPI", [80, 3, 0]),
        ("Fijar a 500 DPI", [80, 4, 0]), ("Fijar a 600 DPI", [80, 5, 0]), ("Fijar a 700 DPI", [80, 6, 0]),
        ("Fijar a 800 DPI", [80, 7, 0]), ("Fijar a 900 DPI", [80, 8, 0]), ("Fijar a 1000 DPI", [80, 9, 0]),
        ("Fijar a 1100 DPI", [80, 10, 0]), ("Fijar a 1200 DPI", [80, 11, 0]),
    ]),
    ("Edición", &[
        ("Copiar", [112, 1, 6]), ("Pegar", [112, 1, 25]), ("Cortar", [112, 1, 27]), ("Seleccionar todo", [112, 1, 4]),
        ("Nuevo", [112, 1, 17]), ("Guardar", [112, 1, 22]), ("Imprimir", [112, 1, 19]), ("Abrir el Explorador", [112, 8, 8]),
        ("Deshacer", [112, 1, 29]),
    ]),
    ("Multimedia", &[
        ("Reproductor", [128, 131, 1]), ("Anterior", [128, 182, 0]), ("Siguiente", [128, 181, 0]), ("Detener", [128, 183, 0]),
        ("Reproducir / pausar", [128, 205, 0]), ("Silenciar", [128, 226, 0]), ("Subir volumen", [128, 233, 0]),
        ("Bajar volumen", [128, 234, 0]), ("Correo", [128, 138, 1]), ("Calculadora", [128, 146, 1]),
    ]),
    ("Especial", &[("No hacer nada", [96, 0, 0]), ("Encender o apagar la luz", [96, 4, 0])]),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Repeticion {
    HastaSoltar,
    Veces(u8),
    HastaOtraTecla,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Accion {
    Simple([u8; 3]),
    /// Clics rápidos: milisegundos entre ellos (5 a 255) y cuántos (0 = mientras se mantiene).
    Disparo { intervalo: u8, cuantos: u8 },
    /// Modificadores (bits: Ctrl, Mayús, Alt, Win) y tecla en código HID.
    Combo { mods: u8, tecla: u8 },
    /// Nombre de una macro de la lista.
    Macro(String, Repeticion),
}

impl Accion {
    pub fn nombre(&self) -> String {
        match self {
            Accion::Simple(c) => ACCIONES.iter().flat_map(|g| g.1).find(|a| a.1 == *c).map_or("¿?", |a| t(a.0)).into(),
            Accion::Disparo { intervalo, cuantos: 0 } => tf!("Disparo cada {} ms", intervalo),
            Accion::Disparo { intervalo, cuantos } => tf!("{} disparos cada {} ms", cuantos, intervalo),
            Accion::Combo { mods, tecla } => {
                let mut s = String::new();
                for (i, m) in MODIFICADORES.iter().enumerate() {
                    if mods >> i & 1 == 1 {
                        s += t(m);
                        s += " + ";
                    }
                }
                s + &nombre_tecla(*tecla)
            }
            Accion::Macro(n, _) => format!("Macro: {n}"),
        }
    }

    fn codigo(&self, boton: u8) -> [u8; 3] {
        match self {
            Accion::Simple(c) => *c,
            Accion::Disparo { intervalo, cuantos } => [48, (*intervalo).max(5), *cuantos],
            Accion::Combo { mods, tecla } => [112, mods & 15, *tecla],
            Accion::Macro(_, r) => {
                let (modo, veces) = match r {
                    Repeticion::HastaSoltar => (1, 0),
                    Repeticion::Veces(n) => (2, (*n).max(1)),
                    Repeticion::HastaOtraTecla => (4, 0),
                };
                [144, modo << 4 | boton & 15, veces]
            }
        }
    }
}

pub const MODIFICADORES: [&str; 4] = ["Ctrl", "Mayús", "Alt", "Win"];

/// Un paso de una macro. `tecla` es HID; 240 a 244 son los botones del ratón.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Paso {
    pub tecla: u8,
    pub pulsar: bool,
    /// Milisegundos que se espera antes de este paso.
    pub espera: u16,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Macro {
    pub nombre: String,
    pub pasos: Vec<Paso>,
}

/// Con 15 mensajes de 25 bytes como mucho, y 3 bytes por paso.
pub const PASOS_MAX: usize = 120;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PerfilRaton {
    pub nombre: String,
    /// De 1 a 7 niveles.
    pub dpi: Vec<u16>,
    pub colores: Vec<Color>,
    pub nivel: usize,
    pub sondeo: u8,
    /// Milímetros a los que deja de leer al levantarlo: 1 o 2.
    pub lod: u8,
    /// Minutos hasta dormirse, de 1 a 15.
    pub reposo: u8,
    pub enderezar: bool,
    pub motion_sync: bool,
    pub ripple: bool,
    pub botones: [Accion; 6],
}

impl Default for PerfilRaton {
    /// Los valores con los que arranca la web del MadMouse.
    fn default() -> Self {
        let s = Accion::Simple;
        PerfilRaton {
            nombre: t("Principal").into(),
            dpi: vec![400, 800, 1600, 2400, 3200, 6400],
            colores: vec![[255, 0, 0], [182, 245, 0], [0, 254, 252], [233, 254, 0], [176, 38, 255], [255, 0, 255], [35, 35, 255]],
            nivel: 2,
            sondeo: 1,
            lod: 2,
            reposo: 1,
            enderezar: false,
            motion_sync: true,
            ripple: false,
            botones: [s([16, 1, 0]), s([16, 2, 0]), s([16, 4, 0]), s([16, 16, 0]), s([16, 8, 0]), s([64, 1, 0])],
        }
    }
}

/// Lleva la cuenta de la secuencia de los mensajes.
struct Cuenta(u8);
impl Cuenta {
    fn otra(&mut self) -> u8 {
        self.0 = self.0.wrapping_add(1);
        self.0
    }
}

impl PerfilRaton {
    /// Cada mensaje lleva detrás los milisegundos de pausa que deja la web.
    pub fn mensajes_dpi(&self, sec: u8) -> Vec<(Mensaje, u64)> {
        let mut c = Cuenta(sec);
        let n = self.dpi.len().clamp(1, NIVELES_MAX);
        let mut datos = vec![self.nivel.min(n - 1) as u8, ((1u16 << n) - 1) as u8];
        for i in 0..8 {
            let v = match self.dpi.get(i).filter(|_| i < n) {
                Some(d) => (d.clamp(&DPI_MIN, &DPI_MAX) / 50) - 1,
                None => 0xFFFF,
            };
            datos.extend(v.to_le_bytes());
        }
        // Un mensaje para cada eje. El MadMouse los usa siempre iguales.
        let x = mensaje(2, c.otra(), 2, &datos, 255);
        let y = mensaje(2, c.otra(), 18, &datos, 255);
        let mut colores = self.colores.clone();
        colores.resize(8, [0xEA, 0x5E, 0x56]);
        vec![(x, 200), (y, 0), (mensaje(3, c.otra(), 1, colores.as_flattened(), 255), 0)]
    }

    pub fn mensajes_rendimiento(&self, sec: u8) -> Vec<(Mensaje, u64)> {
        let mut c = Cuenta(sec);
        let sondeo = SONDEOS.iter().find(|s| s.0 == self.sondeo).map_or(1, |s| s.0);
        vec![
            (mensaje(4, c.otra(), 1, &[sondeo], 0), 50),
            (mensaje(5, c.otra(), 1, &[self.lod.clamp(1, 2)], 255), 0),
            // El segundo dato es despertar al moverlo, que la web deja siempre puesto.
            (mensaje(7, c.otra(), 1, &[self.reposo.clamp(1, 15), 1, 0], 255), 0),
            (mensaje(8, c.otra(), 1, &[self.enderezar as u8, self.motion_sync as u8, self.ripple as u8], 255), 0),
        ]
    }

    /// Botones y, detrás, las macros que usen. Error si te quedarías sin clic izquierdo.
    pub fn mensajes_botones(&self, macros: &[Macro], sec: u8) -> Result<Vec<(Mensaje, u64)>, String> {
        if !self.botones.contains(&Accion::Simple(CLIC_IZQUIERDO)) {
            return Err(t("algún botón tiene que ser el clic izquierdo, o no podrías volver a cambiarlo").into());
        }
        let mut c = Cuenta(sec);
        let mut datos = vec![];
        // El ratón espera el lateral de detrás antes que el de delante.
        for i in [0, 1, 2, 4, 3, 5] {
            datos.extend(self.botones[i].codigo(i as u8 + 1));
        }
        let mut v = vec![(mensaje(1, c.otra(), 1, &datos, 255), 0)];
        let mut usadas = vec![];
        for (i, a) in self.botones.iter().enumerate() {
            if let Accion::Macro(n, _) = a {
                let m = macros.iter().find(|m| m.nombre == *n).ok_or_else(|| tf!("falta la macro «{}»", n))?;
                if m.pasos.is_empty() {
                    return Err(tf!("la macro «{}» está vacía", n));
                }
                usadas.push((i as u8 + 1, m));
            }
        }
        if !usadas.is_empty() {
            v.push((mensaje(17, c.otra(), 1, &[255], 0), 100)); // borrar las macros anteriores
            for (boton, m) in usadas {
                v.extend(m.mensajes(boton, &mut c));
            }
        }
        Ok(v)
    }
}

/// Vuelve a los valores de fábrica, como el botón de la web.
pub fn restablecer(sec: u8) -> Mensaje {
    mensaje(15, sec.wrapping_add(1), 1, &[255], 0)
}

impl Macro {
    fn mensajes(&self, boton: u8, c: &mut Cuenta) -> Vec<(Mensaje, u64)> {
        let mut bytes = vec![];
        let pasos = &self.pasos[..self.pasos.len().min(PASOS_MAX)];
        for (i, p) in pasos.iter().enumerate() {
            // Cada paso lleva la espera que viene después, o sea, la del siguiente.
            let espera = pasos.get(i + 1).map_or(0, |s| s.espera.min(4095));
            let (clase, codigo) = match p.tecla {
                0..=144 => (0x30, p.tecla),
                145..=239 => (0x20, 1 << (p.tecla & 7)), // Ctrl, Mayús, Alt, Win
                _ => (0x10, 1 << (p.tecla & 7)),        // botones del ratón
            };
            let soltar = if p.pulsar { 0 } else { 0x80 };
            bytes.extend([soltar | clase | (espera >> 8) as u8, espera as u8, codigo]);
        }
        let total = bytes.len().div_ceil(25).max(1) as u8;
        (0..total)
            .map(|n| {
                let trozo = bytes.chunks(25).nth(n as usize).unwrap_or(&[]);
                let datos = [&[1 + trozo.len() as u8, boton], trozo].concat();
                (mensaje(16, c.otra(), n << 4 | total, &datos, 0), 120)
            })
            .collect()
    }
}

/// Lo que cuenta el ratón de sí mismo (informe 4, solo lectura).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EstadoRaton {
    pub nivel: u8,
    pub bateria: u8,
    pub cargando: bool,
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn leer_estado(b: &[u8]) -> Option<EstadoRaton> {
    // identificador, enlace, nivel de DPI, sondeo, batería, carga, luz, …
    (b.len() >= 7 && b[0] == 4 && b[4] <= 100).then(|| EstadoRaton { nivel: b[2], bateria: b[4], cargando: b[5] == 1 })
}

// ---------- Teclas: código de escaneo de Windows -> código HID ----------

/// (escaneo, HID, nombre). Con 0xE0xx las teclas extendidas.
pub const TECLAS: &[(u16, u8, &str)] = &[
    (0x01, 41, "Esc"), (0x02, 30, "1"), (0x03, 31, "2"), (0x04, 32, "3"), (0x05, 33, "4"), (0x06, 34, "5"), (0x07, 35, "6"),
    (0x08, 36, "7"), (0x09, 37, "8"), (0x0A, 38, "9"), (0x0B, 39, "0"), (0x0C, 45, "'"), (0x0D, 46, "¡"), (0x0E, 42, "Retroceso"),
    (0x0F, 43, "Tab"), (0x10, 20, "Q"), (0x11, 26, "W"), (0x12, 8, "E"), (0x13, 21, "R"), (0x14, 23, "T"), (0x15, 28, "Y"),
    (0x16, 24, "U"), (0x17, 12, "I"), (0x18, 18, "O"), (0x19, 19, "P"), (0x1A, 47, "`"), (0x1B, 48, "+"), (0x1C, 40, "Intro"),
    (0x1D, 224, "Ctrl"), (0x1E, 4, "A"), (0x1F, 22, "S"), (0x20, 7, "D"), (0x21, 9, "F"), (0x22, 10, "G"), (0x23, 11, "H"),
    (0x24, 13, "J"), (0x25, 14, "K"), (0x26, 15, "L"), (0x27, 51, "Ñ"), (0x28, 52, "´"), (0x29, 53, "º"), (0x2A, 225, "Mayús"),
    (0x2B, 49, "Ç"), (0x2C, 29, "Z"), (0x2D, 27, "X"), (0x2E, 6, "C"), (0x2F, 25, "V"), (0x30, 5, "B"), (0x31, 17, "N"),
    (0x32, 16, "M"), (0x33, 54, ","), (0x34, 55, "."), (0x35, 56, "-"), (0x36, 229, "Mayús dcha."), (0x38, 226, "Alt"),
    (0x39, 44, "Espacio"), (0x3A, 57, "Bloq Mayús"), (0x3B, 58, "F1"), (0x3C, 59, "F2"), (0x3D, 60, "F3"), (0x3E, 61, "F4"),
    (0x3F, 62, "F5"), (0x40, 63, "F6"), (0x41, 64, "F7"), (0x42, 65, "F8"), (0x43, 66, "F9"), (0x44, 67, "F10"),
    (0x57, 68, "F11"), (0x58, 69, "F12"), (0x56, 100, "<"), (0xE01D, 228, "Ctrl dcho."), (0xE038, 230, "AltGr"),
    (0xE05B, 227, "Win"), (0xE052, 73, "Insert"), (0xE047, 74, "Inicio"), (0xE049, 75, "RePág"), (0xE053, 76, "Supr"),
    (0xE04F, 77, "Fin"), (0xE051, 78, "AvPág"), (0xE04D, 79, "Derecha"), (0xE04B, 80, "Izquierda"), (0xE050, 81, "Abajo"),
    (0xE048, 82, "Arriba"), (0xE037, 70, "Impr Pant"),
    // Botones del ratón: no tienen escaneo, se añaden a mano.
    (0, 240, "Clic izquierdo"), (0, 241, "Clic derecho"), (0, 242, "Clic central"),
];

pub fn a_hid(scan: u16) -> Option<u8> {
    TECLAS.iter().find(|t| t.0 != 0 && t.0 == scan).map(|t| t.1)
}

pub fn nombre_tecla(hid: u8) -> String {
    match TECLAS.iter().find(|k| k.1 == hid) {
        Some(k) => crate::teclado::rotulo(k.0, k.2),
        None => t("(elige una tecla)").into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn web() -> serde_json::Value {
        serde_json::from_str(include_str!("../pruebas/raton.json")).unwrap()
    }
    fn igual(m: &Mensaje, v: &serde_json::Value) {
        let v: Vec<u8> = v.as_array().unwrap().iter().map(|b| b.as_u64().unwrap() as u8).collect();
        assert_eq!(m[0], 6);
        assert_eq!(&m[1..], &v[..]);
    }

    #[test]
    fn los_ajustes_coinciden_con_la_web() {
        let w = web();
        let mut p = PerfilRaton { dpi: vec![400, 800, 1600, 2400, 3200, 26000], lod: 1, reposo: 5, ..Default::default() };
        p.colores.truncate(6);
        let d = p.mensajes_dpi(4);
        igual(&d[0].0, &w["dpi_x"]);
        igual(&d[1].0, &w["dpi_y"]);
        igual(&d[2].0, &w["colores"]);
        let r = p.mensajes_rendimiento(7);
        igual(&r[0].0, &w["sondeo"]);
        igual(&r[1].0, &w["lod"]);
        igual(&r[2].0, &w["energia"]);
        igual(&r[3].0, &w["sensor"]);
        igual(&p.mensajes_botones(&[], 11).unwrap()[0].0, &w["botones"]);
        igual(&restablecer(29), &w["restablecer"]);
    }

    #[test]
    fn las_macros_coinciden_con_la_web() {
        let w = &web()["macro"];
        let pasos = w["eventos"].as_array().unwrap().iter().map(|e| {
            let n = |i: usize| e[i].as_u64().unwrap();
            Paso { tecla: n(0) as u8, pulsar: n(1) == 1, espera: n(2) as u16 }
        }).collect();
        let mut p = PerfilRaton::default();
        p.botones[3] = Accion::Macro("m".into(), Repeticion::Veces(2));
        let v = p.mensajes_botones(&[Macro { nombre: "m".into(), pasos }], 18).unwrap();
        // El lateral de delante va en quinto lugar del mensaje de botones.
        assert_eq!(v[0].0[5 + 12..5 + 15], [144, 0x24, 2]);
        let paquetes = w["paquetes"].as_array().unwrap();
        assert_eq!(v.len(), 1 + paquetes.len());
        for (m, esperado) in v[1..].iter().zip(paquetes) {
            igual(&m.0, esperado);
        }
    }

    #[test]
    fn no_deja_quedarse_sin_clic_izquierdo() {
        let mut p = PerfilRaton::default();
        p.botones[0] = Accion::Simple([96, 0, 0]);
        assert!(p.mensajes_botones(&[], 0).is_err());
        p.botones[4] = Accion::Simple(CLIC_IZQUIERDO);
        assert!(p.mensajes_botones(&[], 0).is_ok());
    }

    #[test]
    fn las_teclas_no_se_repiten() {
        let mut h: Vec<_> = TECLAS.iter().map(|t| t.1).collect();
        h.sort();
        h.dedup();
        assert_eq!(h.len(), TECLAS.len());
        for k in crate::teclado::teclas().iter().filter(|k| k.scan != 0) {
            assert!(a_hid(k.scan).is_some(), "{}", k.id);
        }
    }
}
