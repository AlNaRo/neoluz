//! Protocolo del Katboard Neo (USB 1A2C:B820, chip de Shinetek).
//!
//! Es el que documentan los proyectos libres para el Ajazz AK820 Max Plus, que lleva un chip
//! de la misma familia y sus modos 1 a 20 siguen el mismo orden que los del Katboard:
//!   github.com/fried0onion/OpenAjazz-AK820MP · github.com/prasantsh/ak820-control
//!   github.com/AkashPanja/AJAZZ-AK820-keyboard-driver (pruebas con el teclado delante)
//!
//! Cada mensaje son 64 bytes: AA 55 CC 33, la orden, y los datos rellenados con ceros.
//! Aquí solo existen las órdenes de abajo. Las de reasignar teclas, macros, restablecer y
//! firmware no están escritas en ningún sitio del programa, así que no se pueden enviar.

use crate::efectos::Color;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[cfg_attr(not(windows), allow(dead_code))]
pub const VID: u16 = 0x1A2C;
#[cfg_attr(not(windows), allow(dead_code))]
pub const PID: u16 = 0xB820;
#[cfg_attr(not(windows), allow(dead_code))]
pub const PAGINA: u16 = 0xFF02;

pub const LEDS: usize = 108;
const CABECERA: [u8; 4] = [0xAA, 0x55, 0xCC, 0x33];
pub type Mensaje = [u8; 64];

#[derive(Clone, Copy)]
#[repr(u8)]
enum Orden {
    Luz = 0x07,
    EmpezarDirecto = 0x09,
    EmpezarPersonal = 0x0B,
    Estado = 0x0E,
}

fn mensaje(orden: u8, datos: &[u8]) -> Mensaje {
    let mut m = [0u8; 64];
    m[..4].copy_from_slice(&CABECERA);
    m[4] = orden;
    m[5..5 + datos.len()].copy_from_slice(datos);
    m
}

/// Pregunta de solo lectura. Si contesta con la misma cabecera, habla este protocolo.
pub fn preguntar_estado() -> Mensaje {
    mensaje(Orden::Estado as u8, &[])
}

pub fn es_respuesta(b: &[u8]) -> bool {
    b.len() > 4 && b[..4] == CABECERA
}

/// Las dos maneras de pintar tecla a tecla que tiene esta familia de chips.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Metodo {
    /// Modo 22, el de música: enseña los fotogramas según llegan.
    #[default]
    Directo,
    /// Modo 24, el personalizado. Sin la orden 09 delante, los colores se quedan en la memoria
    /// temporal, así que se pueden cambiar sin parar sin gastar la permanente.
    Personal,
    /// Modo 23, el de pantalla: como el directo, pero por si es el que trae este teclado.
    Pantalla,
    /// Entra como el personalizado y luego manda fotogramas de los del directo.
    Mixto,
    /// Igual, pero avisando antes de que empieza el directo.
    MixtoIniciado,
    /// Modo 21, el que viene justo detrás de los 20 de fábrica.
    Modo21,
}

/// Cómo se envían los fotogramas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Envio {
    pub metodo: Metodo,
    /// Milisegundos entre los 6 mensajes de un fotograma.
    #[serde(default)]
    pub pausa: u8,
    /// Mandar solo los trozos del teclado que han cambiado.
    #[serde(default)]
    pub solo_cambios: bool,
    /// Velocidad que se le dice al teclado al entrar. En el modo personalizado marca cada cuánto
    /// refresca las luces. Medido en vídeo: 0 → 290 ms, 2 → 175 ms, 3 → 117 ms, 4 → 58 ms (17 fps).
    #[serde(default = "velocidad_normal")]
    pub velocidad: u8,
    /// Fotogramas por segundo que se intentan enviar. El teclado refresca a su aire unas 17 veces
    /// por segundo y coge el último que tenga: con 60 cada salto avanza casi lo mismo (50 o 67 ms),
    /// con 30 unos son el doble que otros (33 o 67 ms) y se nota a tirones.
    #[serde(default = "fps_normales")]
    pub fps: u8,
}

fn velocidad_normal() -> u8 {
    4
}
fn fps_normales() -> u8 {
    60
}

impl Envio {
    pub const NORMAL: Envio = Envio { metodo: Metodo::Personal, pausa: 0, solo_cambios: true, velocidad: 4, fps: 60 };
}

impl Default for Envio {
    fn default() -> Self {
        // El personalizado es el que funcionó en el Katboard Neo real.
        Envio::NORMAL
    }
}

/// Mensajes para entrar en cada modo y la pausa (ms) que necesita cada uno detrás.
pub fn entrar(e: &Envio) -> Vec<(Mensaje, u64)> {
    let luz = |modo: u8| mensaje(Orden::Luz as u8, &[modo, 4, e.velocidad.min(5), 0, 7]);
    let directo = (mensaje(Orden::EmpezarDirecto as u8, &[]), 60);
    let personal = [(luz(10), 60), (luz(23), 20), (mensaje(Orden::EmpezarPersonal as u8, &[]), 20)];
    match e.metodo {
        Metodo::Modo21 => vec![(luz(20), 30), directo],
        Metodo::MixtoIniciado => [&personal[..], &[directo]].concat(),
        Metodo::Directo => vec![(luz(21), 30), directo],
        // Hay que venir de otro modo o el teclado no hace caso. El 11 arranca con todo apagado.
        Metodo::Pantalla => vec![(luz(22), 30), directo],
        Metodo::Personal | Metodo::Mixto => personal.to_vec(),
    }
}

/// Un fotograma: 108 leds × RGB repartidos en 6 mensajes (F0 a F5 o F6 a FB).
pub fn fotograma(m: Metodo, leds: &[Color; LEDS]) -> [Mensaje; 6] {
    let base = match m {
        Metodo::Personal => 0xF6,
        _ => 0xF0,
    };
    std::array::from_fn(|n| {
        let mut datos = [0u8; 54];
        for (i, c) in leds[n * 18..(n + 1) * 18].iter().enumerate() {
            // Los otros proyectos no pasan de 254; hacemos lo mismo.
            datos[i * 3..i * 3 + 3].copy_from_slice(&c.map(|v| v.min(254)));
        }
        mensaje(base + n as u8, &datos)
    })
}

/// Los 20 efectos de fábrica, en el orden en que los numera el teclado.
pub const MODOS: [&str; 20] = [
    "Flujo de colores", "Cielo estrellado", "Onda de arriba abajo", "Láser de una tecla", "Ciclo de espectro",
    "Caleidoscopio", "Luz fija", "Respiración", "Flujo cruzado", "Luz flotante",
    "Pasos silenciosos sobre la nieve", "Ríos y montañas", "Balanceo serpenteante", "Tormenta de tornado",
    "Impacto de izquierda a derecha", "Lluvia sobre el patio", "Molino giratorio", "Onda sinusoidal",
    "Caballos al galope", "Fuego cruzado",
];
pub const COLORES: [&str; 8] = ["Rojo", "Verde", "Azul", "Amarillo", "Magenta", "Cian", "Blanco", "Arcoíris"];

/// Un efecto de los que hace el propio teclado, sin la app.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fabrica {
    /// Posición en `MODOS`
    pub modo: u8,
    /// 1 a 5
    pub brillo: u8,
    pub velocidad: u8,
    pub inverso: bool,
    /// Posición en `COLORES`
    pub color: u8,
}

impl Default for Fabrica {
    fn default() -> Self {
        Fabrica { modo: 6, brillo: 5, velocidad: 3, inverso: false, color: 0 }
    }
}

impl Fabrica {
    pub fn mensaje(&self) -> Mensaje {
        mensaje(
            Orden::Luz as u8,
            &[self.modo.min(19), self.brillo.clamp(1, 5) - 1, self.velocidad.clamp(1, 5) - 1, self.inverso as u8, self.color.min(7)],
        )
    }
}

/// Qué led corresponde a cada tecla.
pub type Leds = BTreeMap<String, u8>;

/// La numeración del Katboard Neo, comprobada en uno real con distribución española. Casi toda
/// coincide con la del teclado hermano; Esc, Supr y «<» se buscaron una a una.
pub fn leds_de_partida() -> Leds {
    [
        ("ESC", 15), ("1", 17), ("2", 18), ("3", 19), ("4", 20), ("5", 21), ("6", 22), ("7", 23), ("8", 24), ("9", 25),
        ("0", 26), ("APOSTROFO", 27), ("EXCLAMACION", 28), ("BORRAR", 29), ("INICIO", 31),
        ("TAB", 57), ("Q", 56), ("W", 55), ("E", 54), ("R", 53), ("T", 52), ("Y", 51), ("U", 50), ("I", 49), ("O", 48),
        ("P", 47), ("GRAVE", 46), ("MAS", 45), ("SUPR", 43),
        ("BLOQMAYUS", 58), ("A", 59), ("S", 60), ("D", 61), ("F", 62), ("G", 63), ("H", 64), ("J", 65), ("K", 66),
        ("L", 67), ("Ñ", 68), ("ACENTO", 69), ("Ç", 44), ("INTRO", 70), ("REPAG", 41),
        ("MAYUS_IZQ", 90), ("MENOR", 104), ("Z", 89), ("X", 88), ("C", 87), ("V", 86), ("B", 85), ("N", 84), ("M", 83), ("COMA", 82),
        ("PUNTO", 81), ("GUION", 80), ("MAYUS_DER", 79), ("ARRIBA", 78), ("AVPAG", 42),
        ("CTRL_IZQ", 91), ("WIN", 92), ("ALT", 93), ("ESPACIO", 94), ("ALTGR", 95), ("FN", 97), ("CTRL_DER", 98),
        ("IZQUIERDA", 99), ("ABAJO", 100), ("DERECHA", 101),
    ]
    .map(|(k, v)| (k.to_string(), v))
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empieza(m: &Mensaje, esperado: &[u8]) {
        assert_eq!(&m[..esperado.len()], esperado);
        assert!(m[esperado.len()..].iter().all(|&b| b == 0));
    }

    #[test]
    fn los_mensajes_son_los_documentados() {
        // Ejemplo literal del README de OpenAjazz.
        let f = Fabrica { modo: 6, brillo: 5, velocidad: 4, inverso: false, color: 7 };
        empieza(&f.mensaje(), &[0xAA, 0x55, 0xCC, 0x33, 7, 6, 4, 3, 0, 7]);
        empieza(&preguntar_estado(), &[0xAA, 0x55, 0xCC, 0x33, 0x0E]);
        let d = entrar(&Envio { metodo: Metodo::Directo, ..Envio::NORMAL });
        empieza(&d[0].0, &[0xAA, 0x55, 0xCC, 0x33, 7, 21, 4, 4, 0, 7]);
        empieza(&d[1].0, &[0xAA, 0x55, 0xCC, 0x33, 9]);
        let p = entrar(&Envio::NORMAL);
        empieza(&p[0].0, &[0xAA, 0x55, 0xCC, 0x33, 7, 10, 4, 4, 0, 7]);
        empieza(&p[1].0, &[0xAA, 0x55, 0xCC, 0x33, 7, 23, 4, 4, 0, 7]);
        empieza(&p[2].0, &[0xAA, 0x55, 0xCC, 0x33, 0x0B]);
        // Nunca la 09 en el modo personalizado: es la que lo grabaría en la memoria permanente.
        assert!(p.iter().all(|(m, _)| m[4] != 0x09));
    }

    #[test]
    fn cada_led_cae_en_su_sitio() {
        let mut leds = [[0; 3]; LEDS];
        leds[0] = [1, 2, 3];
        leds[59] = [255, 0, 9];
        assert_eq!(fotograma(Metodo::Personal, &leds).map(|m| m[4]), [0xF6, 0xF7, 0xF8, 0xF9, 0xFA, 0xFB]);
        let f = fotograma(Metodo::Directo, &leds);
        assert_eq!(f.map(|m| m[4]), [0xF0, 0xF1, 0xF2, 0xF3, 0xF4, 0xF5]);
        assert_eq!(f[0][5..8], [1, 2, 3]);
        assert_eq!(f[3][5 + 15..5 + 18], [254, 0, 9]); // 59 = 3·18 + 5
    }

    #[test]
    fn los_leds_de_partida_no_se_repiten_y_son_teclas_reales() {
        let l = leds_de_partida();
        let teclas = crate::teclado::teclas();
        assert!(l.keys().all(|k| teclas.iter().any(|t| t.id == k)));
        let v: std::collections::HashSet<_> = l.values().collect();
        assert_eq!(v.len(), l.len());
        assert!(l.values().all(|&v| (v as usize) < LEDS));
    }
}
