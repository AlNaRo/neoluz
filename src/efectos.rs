//! Motor de efectos por capas.
//!
//! Cada fotograma se calcula desde cero: para cada tecla se recorren las capas de abajo
//! arriba y cada una puede pintar encima (con su transparencia) o no pintar nada.
//! No sabe nada de USB ni de ventanas: entra el tiempo y las pulsaciones, salen colores.

use crate::patrones::{self, Patron};
use crate::teclado::Tecla;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub type Color = [u8; 3];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Efecto {
    /// Color fijo.
    Fijo { color: Color },
    /// Arcoíris que se desplaza. `velocidad` en vueltas/s, `ancho` en teclas por vuelta, `angulo` en grados.
    Arcoiris { velocidad: f32, ancho: f32, angulo: f32 },
    /// Sube y baja de intensidad. `periodo` en segundos.
    Respiracion { color: Color, periodo: f32 },
    /// La tecla pulsada se queda encendida y luego se difumina. Tiempos en segundos.
    Reactivo {
        color: Color,
        encendida: f32,
        difuminado: f32,
        #[serde(default)]
        aleatorio: bool,
    },
    /// Onda expansiva desde la tecla. `velocidad` en teclas/s; `grosor` y `alcance` en teclas.
    Onda {
        color: Color,
        velocidad: f32,
        grosor: f32,
        alcance: f32,
        #[serde(default)]
        aleatorio: bool,
    },
    /// Animaciones con nombre propio (ver `patrones.rs`).
    Patron { patron: Patron, color: Color, arcoiris: bool, velocidad: f32, invertido: bool },
    /// Barra que sube con el volumen de lo que suena en el PC.
    Audio { color: Color, degradado: bool, ganancia: f32 },
    /// Los colores de la pantalla, repartidos por el teclado.
    Pantalla { viveza: f32 },
}

/// Lo que llega de fuera: volumen del sistema (0..1) y miniatura de la pantalla (16 × 5).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Entorno {
    pub volumen: f32,
    pub pantalla: Vec<Color>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mezcla {
    /// Tapa lo que hay debajo.
    Normal,
    /// Solo aclara: suma luz sin oscurecer nunca lo de debajo.
    Aclarar,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Capa {
    pub nombre: String,
    pub activa: bool,
    pub opacidad: f32,
    pub mezcla: Mezcla,
    /// `None` = todo el teclado. Si no, solo las teclas con esos identificadores.
    pub teclas: Option<BTreeSet<String>>,
    pub efecto: Efecto,
}

/// Una pulsación: índice de la tecla y momento en segundos.
#[derive(Clone, Copy, Debug)]
pub struct Pulsacion {
    pub tecla: usize,
    pub t: f64,
}

/// Convierte tono (0..1) en color puro.
pub fn tono(h: f32) -> Color {
    let h = h.rem_euclid(1.0) * 6.0;
    let c = |n: f32| {
        let k = (n + h).rem_euclid(6.0);
        ((1.0 - k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round() as u8
    };
    [c(5.0), c(3.0), c(1.0)]
}

fn mezclar(debajo: [f32; 3], c: Color, a: f32, m: Mezcla) -> [f32; 3] {
    let mut r = debajo;
    for i in 0..3 {
        let n = c[i] as f32;
        r[i] = match m {
            Mezcla::Normal => debajo[i] + (n - debajo[i]) * a,
            Mezcla::Aclarar => 255.0 - (255.0 - debajo[i]) * (255.0 - n * a) / 255.0,
        };
    }
    r
}

/// Color e intensidad (0..1) que aporta un efecto a una tecla en el instante `t`.
fn evaluar(e: &Efecto, i: usize, teclas: &[Tecla], pulsaciones: &[Pulsacion], ent: &Entorno, t: f64) -> (Color, f32) {
    let (x, y) = teclas[i].centro();
    match *e {
        Efecto::Fijo { color } => (color, 1.0),
        Efecto::Arcoiris { velocidad, ancho, angulo } => {
            let a = angulo.to_radians();
            let pos = (x * a.cos() + y * a.sin()) / ancho.max(0.1);
            // El módulo se hace en f64 para no perder precisión con la app abierta muchas horas.
            let fase = (t * velocidad as f64).rem_euclid(1.0) as f32;
            (tono(pos - fase), 1.0)
        }
        Efecto::Respiracion { color, periodo } => {
            let f = (t / periodo.max(0.1) as f64).rem_euclid(1.0) as f32;
            (color, 0.5 - 0.5 * (f * std::f32::consts::TAU).cos())
        }
        Efecto::Reactivo { color, encendida, difuminado, aleatorio } => mas_fuerte(
            pulsaciones.iter().filter(|p| p.tecla == i).map(|p| {
                let dt = (t - p.t) as f32;
                let a = if dt < 0.0 {
                    0.0
                } else if dt <= encendida {
                    1.0
                } else {
                    1.0 - ((dt - encendida) / difuminado.max(0.001)).min(1.0)
                };
                (if aleatorio { color_de(p) } else { color }, a)
            }),
            color,
        ),
        Efecto::Onda { color, velocidad, grosor, alcance, aleatorio } => mas_fuerte(
            pulsaciones.iter().filter(|p| t >= p.t).map(|p| {
                let radio = (t - p.t) as f32 * velocidad;
                let (px, py) = teclas[p.tecla].centro();
                let d = ((x - px).powi(2) + (y - py).powi(2)).sqrt();
                let frente = 1.0 - ((d - radio).abs() / grosor.max(0.1)).min(1.0);
                let apagado = 1.0 - (radio / alcance.max(0.1)).min(1.0);
                (if aleatorio { color_de(p) } else { color }, frente * apagado)
            }),
            color,
        ),
        Efecto::Patron { patron, color, arcoiris, velocidad, invertido } => {
            let ritmo = velocidad.max(0.05) as f64;
            let (c, a) = if patron.reactivo() {
                mas_fuerte(
                    pulsaciones.iter().filter(|p| t >= p.t).map(|p| {
                        let a = patrones::disparo(patron, (x, y), teclas[p.tecla].centro(), ((t - p.t) * ritmo) as f32);
                        (if arcoiris { color_de(p) } else { color }, a)
                    }),
                    color,
                )
            } else {
                let xx = if invertido { crate::teclado::ANCHO - x } else { x };
                let (propio, a) = patrones::animado(patron, i, xx, y, t * ritmo);
                (if arcoiris || patron.color_propio() { propio } else { color }, a)
            };
            (c, a.clamp(0.0, 1.0))
        }
        Efecto::Audio { color, degradado, ganancia } => {
            let nivel = (ent.volumen * ganancia).min(1.0) * crate::teclado::ANCHO;
            // De verde a rojo, como un vúmetro.
            let c = if degradado { tono(0.33 * (1.0 - x / crate::teclado::ANCHO)) } else { color };
            (c, (nivel - x + 0.5).clamp(0.0, 1.0))
        }
        Efecto::Pantalla { viveza } => {
            let n = y as usize * 16 + (x as usize).min(15);
            match ent.pantalla.get(n) {
                Some(&c) => {
                    let gris = (c[0] as f32 + c[1] as f32 + c[2] as f32) / 3.0;
                    (c.map(|v| (gris + (v as f32 - gris) * viveza).clamp(0.0, 255.0) as u8), 1.0)
                }
                None => ([0; 3], 0.0),
            }
        }
    }
}

/// De varias pulsaciones a la vez gana la que más ilumina la tecla.
fn mas_fuerte(it: impl Iterator<Item = (Color, f32)>, si_no: Color) -> (Color, f32) {
    it.fold((si_no, 0.0), |m, v| if v.1 > m.1 { v } else { m })
}

/// Un color al azar por pulsación, pero siempre el mismo mientras dura.
fn color_de(p: &Pulsacion) -> Color {
    tono(patrones::azar(p.tecla as u32, (p.t * 1000.0) as u32))
}

impl Efecto {
    /// Segundos durante los que una pulsación sigue influyendo en este efecto.
    pub fn memoria(&self) -> f32 {
        match *self {
            Efecto::Reactivo { encendida, difuminado, .. } => encendida + difuminado,
            Efecto::Onda { velocidad, alcance, .. } => alcance / velocidad.max(0.1),
            Efecto::Patron { patron, velocidad, .. } if patron.reactivo() => patrones::DURACION_DISPARO / velocidad.max(0.05),
            _ => 0.0,
        }
    }
}

/// Calcula el color final de todas las teclas. `capas` va de abajo arriba.
pub fn fotograma(capas: &[Capa], teclas: &[Tecla], pulsaciones: &[Pulsacion], ent: &Entorno, t: f64) -> Vec<Color> {
    (0..teclas.len())
        .map(|i| {
            let mut c = [0.0f32; 3];
            for capa in capas.iter().filter(|c| c.activa) {
                if capa.teclas.as_ref().is_some_and(|s| !s.contains(teclas[i].id)) {
                    continue;
                }
                let (color, a) = evaluar(&capa.efecto, i, teclas, pulsaciones, ent, t);
                c = mezclar(c, color, a * capa.opacidad, capa.mezcla);
            }
            c.map(|v| v.round().clamp(0.0, 255.0) as u8)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{perfil::Perfil, teclado::teclas};

    const ROJO: Color = [255, 0, 0];
    const BLANCO: Color = [255, 255, 255];

    #[test]
    fn el_perfil_inicial_hace_lo_que_tenia_en_synapse() {
        let ts = teclas();
        let i = |id: &str| ts.iter().position(|k| k.id == id).unwrap();
        let p = Perfil::default();

        // En reposo: WASD en blanco, todo lo demás en rojo.
        let f = fotograma(&p.capas, &ts, &[], &Entorno::default(), 0.0);
        for (n, k) in ts.iter().enumerate() {
            let esperado = if ["W", "A", "S", "D"].contains(&k.id) { BLANCO } else { ROJO };
            assert_eq!(f[n], esperado, "tecla {}", k.id);
        }

        // Al pulsar H se pone blanca, aguanta, se difumina y vuelve a rojo.
        let pul = [Pulsacion { tecla: i("H"), t: 10.0 }];
        let g = |t: f64| fotograma(&p.capas, &ts, &pul, &Entorno::default(), t);
        assert_eq!(g(10.0)[i("H")], BLANCO);
        assert_eq!(g(10.4)[i("H")], BLANCO);
        let medio = g(10.9)[i("H")];
        assert!(medio[1] > 0 && medio[1] < 255, "a medias debería ser rosado: {medio:?}");
        assert_eq!(g(15.0)[i("H")], ROJO);

        // La onda llega antes a la vecina que a una lejana, y ambas acaban en rojo.
        let pico = |id: &str| {
            (0..200)
                .map(|n| 10.0 + n as f64 * 0.01)
                .max_by_key(|&t| g(t)[i(id)][1])
                .unwrap()
        };
        assert!(pico("J") < pico("Ñ"));
        assert_eq!(g(15.0)[i("Ñ")], ROJO);
        // WASD no se inmuta.
        assert_eq!(g(10.2)[i("W")], BLANCO);
    }

    #[test]
    fn el_arcoiris_da_colores_puros() {
        assert_eq!(tono(0.0), [255, 0, 0]);
        assert_eq!(tono(1.0 / 3.0), [0, 255, 0]);
        assert_eq!(tono(2.0 / 3.0), [0, 0, 255]);
    }

    /// Ningún patrón debe quedarse muerto, ni congelado, ni dar valores raros con la app abierta días.
    #[test]
    fn todos_los_patrones_se_mueven() {
        let ts = teclas();
        for &(patron, nombre) in patrones::TODOS.iter() {
            for t0 in [0.0, 900_000.0] {
                let capa = |arcoiris| Capa {
                    nombre: String::new(), activa: true, opacidad: 1.0, mezcla: Mezcla::Normal, teclas: None,
                    efecto: Efecto::Patron { patron, color: BLANCO, arcoiris, velocidad: 1.0, invertido: false },
                };
                let pul = [Pulsacion { tecla: 35, t: t0 }];
                let serie: Vec<_> = (0..60).map(|n| fotograma(&[capa(true)], &ts, &pul, &Entorno::default(), t0 + n as f64 * 0.05)).collect();
                assert!(serie.iter().flatten().any(|c| c.iter().any(|&v| v > 120)), "{nombre}: apagado");
                assert!(serie.windows(2).filter(|w| w[0] != w[1]).count() > 8, "{nombre}: congelado");
                let encendidas = (0..ts.len()).filter(|&k| serie.iter().any(|f| f[k].iter().any(|&v| v > 40))).count();
                assert!(encendidas >= 12, "{nombre}: solo se encienden {encendidas} teclas");
            }
        }
    }

    #[test]
    fn el_medidor_de_audio_crece_con_el_volumen() {
        let ts = teclas();
        let capa = [Capa {
            nombre: String::new(), activa: true, opacidad: 1.0, mezcla: Mezcla::Normal, teclas: None,
            efecto: Efecto::Audio { color: BLANCO, degradado: false, ganancia: 1.0 },
        }];
        let n = |v| fotograma(&capa, &ts, &[], &Entorno { volumen: v, pantalla: vec![] }, 0.0).iter().filter(|c| c[0] > 0).count();
        assert_eq!(n(0.0), 0);
        assert!(n(0.3) < n(0.7) && n(0.7) < n(1.0) && n(1.0) == 69);
    }

    #[test]
    fn aclarar_nunca_oscurece() {
        assert_eq!(mezclar([200.0, 0.0, 0.0], [0, 0, 0], 1.0, Mezcla::Aclarar), [200.0, 0.0, 0.0]);
    }
}
