//! Luz del MadMouse: los mensajes que envía su configurador web oficial.
//!
//! Se manda un "feature report" con identificador 6. Contenido:
//!   [6, secuencia, 1, suma, 255, modo, brillo<<4 | velocidad, dirección, R, G, B, 255…]
//! `suma` es 6 + todos los demás bytes, quedándose con los 8 bits bajos.
//! Aquí solo está la orden de luces. Ni botones, ni DPI, ni restablecer, ni firmware.

use crate::efectos::Color;
use serde::{Deserialize, Serialize};

#[cfg_attr(not(windows), allow(dead_code))]
pub const VID: u16 = 0x04F3;
#[cfg_attr(not(windows), allow(dead_code))]
pub const PID_CABLE: u16 = 0x026E;
#[cfg_attr(not(windows), allow(dead_code))]
pub const PID_RECEPTOR: u16 = 0x026F;
#[cfg_attr(not(windows), allow(dead_code))]
pub const INFORME: u8 = 6;

/// Un modo de luz del ratón y qué ajustes admite.
pub struct Modo {
    pub id: u8,
    pub nombre: &'static str,
    pub color: bool,
    pub brillo: bool,
    pub velocidad: bool,
    pub direccion: bool,
}

const fn modo(id: u8, nombre: &'static str, color: bool, brillo: bool, velocidad: bool, direccion: bool) -> Modo {
    Modo { id, nombre, color, brillo, velocidad, direccion }
}

pub const MODOS: [Modo; 8] = [
    modo(0, "Apagado", false, false, false, false),
    modo(1, "Fijo", true, true, false, false),
    modo(2, "Arcoíris en movimiento", false, true, true, true),
    modo(3, "Respiración", true, true, true, false),
    modo(4, "Neón", false, true, true, false),
    modo(5, "Marquesina", false, true, true, false),
    modo(6, "Arcoíris fijo", false, true, false, false),
    modo(7, "Ola", false, true, true, false),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LuzRaton {
    pub modo: u8,
    pub color: Color,
    /// 1 a 4
    pub brillo: u8,
    /// 1 a 3
    pub velocidad: u8,
    pub inverso: bool,
    /// Usa el color de la capa fija de más abajo del teclado.
    pub igual_que_teclado: bool,
}

impl Default for LuzRaton {
    fn default() -> Self {
        LuzRaton { modo: 1, color: [255, 0, 0], brillo: 4, velocidad: 2, inverso: false, igual_que_teclado: true }
    }
}

impl LuzRaton {
    pub fn datos_modo(&self) -> &'static Modo {
        MODOS.iter().find(|m| m.id == self.modo).unwrap_or(&MODOS[0])
    }

    /// El mensaje completo, con el identificador de informe en el primer byte.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn mensaje(&self, secuencia: u8) -> [u8; 32] {
        let m = self.datos_modo();
        let brillo = if m.brillo { self.brillo.clamp(1, 4) << 4 } else { 0 };
        let velocidad = if m.velocidad { self.velocidad.clamp(1, 3) } else { 0 };
        let [r, g, b] = self.color;
        let mut msg = [255u8; 32];
        msg[0] = INFORME;
        msg[1..4].copy_from_slice(&[6, secuencia, 1]);
        msg[4] = 0; // la suma, que se calcula al final
        msg[5..12].copy_from_slice(&[255, m.id, brillo | velocidad, self.inverso as u8, r, g, b]);
        msg[4] = msg[1..].iter().fold(6u8, |s, &v| s.wrapping_add(v));
        msg
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mensajes montados como lo hace la web del ratón, con su propia función de suma.
    #[test]
    fn coincide_con_la_web_oficial() {
        let casos: serde_json::Value = serde_json::from_str(include_str!("../pruebas/web.json")).unwrap();
        for c in casos.as_array().unwrap() {
            let n = |k: &str| c[k].as_u64().unwrap() as u8;
            let luz = LuzRaton {
                modo: n("modo"),
                color: [n("r"), n("g"), n("b")],
                brillo: n("brillo"),
                velocidad: n("velocidad"),
                inverso: n("dir") == 1,
                igual_que_teclado: false,
            };
            let web: Vec<u8> = c["bytes"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as u8).collect();
            let m = luz.mensaje(n("seq"));
            assert_eq!(m[0], 6);
            assert_eq!(&m[1..], &web[..], "caso {c}");
        }
    }
}
