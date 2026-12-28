//! Animaciones con nombre: las que trae el Katboard Neo de serie y las de Synapse que faltaban.
//!
//! Están interpretadas a partir del nombre. Cada una devuelve (color arcoíris, intensidad)
//! para una tecla; si la capa usa un solo color, se queda con la intensidad y pone el suyo.
//! `t` ya viene multiplicado por la velocidad.

use crate::efectos::{tono, Color};
use crate::teclado::{ALTO, ANCHO};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Patron {
    Espectro,
    Estrellas,
    Fuego,
    Marea,
    Rueda,
    Caleidoscopio,
    FlujoCruzado,
    LuzFlotante,
    RiosMontanas,
    Serpiente,
    Tornado,
    Impacto,
    Lluvia,
    Molino,
    Sinusoidal,
    Caballos,
    Laser,
    FuegoCruzado,
}
use Patron::*;

#[cfg(test)]
pub const TODOS: [(Patron, &str); 18] = [
    (Espectro, "Ciclo de espectro"),
    (Estrellas, "Cielo estrellado"),
    (Fuego, "Fuego"),
    (Marea, "Marea"),
    (Rueda, "Rueda"),
    (Caleidoscopio, "Caleidoscopio"),
    (FlujoCruzado, "Flujo cruzado"),
    (LuzFlotante, "Luz flotante"),
    (RiosMontanas, "Ríos y montañas"),
    (Serpiente, "Balanceo serpenteante"),
    (Tornado, "Tormenta de tornado"),
    (Impacto, "Impacto de izquierda a derecha"),
    (Lluvia, "Lluvia sobre el patio"),
    (Molino, "Molino giratorio"),
    (Sinusoidal, "Onda sinusoidal"),
    (Caballos, "Caballos al galope"),
    (Laser, "Láser de una tecla"),
    (FuegoCruzado, "Fuego cruzado"),
];

/// Lo que tarda en apagarse un disparo a velocidad 1, en segundos.
pub const DURACION_DISPARO: f32 = 0.8;

impl Patron {
    /// Se dispara al pulsar una tecla, en vez de ir solo.
    pub fn reactivo(self) -> bool {
        matches!(self, Laser | FuegoCruzado)
    }
    /// Los colores forman parte del efecto y no se pueden cambiar por uno solo.
    pub fn color_propio(self) -> bool {
        matches!(self, Espectro | Fuego | Rueda)
    }
}

/// Número entre 0 y 1 que parece al azar pero siempre sale igual para los mismos datos.
pub fn azar(a: u32, b: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}

/// Parte decimal calculada en f64: con la app abierta días no pierde precisión.
fn frac(v: f64) -> f32 {
    v.rem_euclid(1.0) as f32
}

/// Vuelta número n y punto dentro de la vuelta (0..1).
fn vuelta(v: f64) -> (u32, f32) {
    (v.floor() as i64 as u32, frac(v))
}

/// Cresta suave entre 0 y 1 a partir de un ángulo.
fn cresta(angulo: f32) -> f32 {
    0.5 + 0.5 * angulo.cos()
}

/// Ruido suave: azar en una rejilla, con transición entre los puntos.
fn ruido(x: f32, y: f64) -> f32 {
    let (yn, fy) = vuelta(y);
    let (xn, fx) = (x.floor() as i32 as u32, x - x.floor());
    let s = |f: f32| f * f * (3.0 - 2.0 * f);
    let fila = |j: u32| {
        let (a, b) = (azar(xn, j), azar(xn.wrapping_add(1), j));
        a + (b - a) * s(fx)
    };
    let (a, b) = (fila(yn), fila(yn.wrapping_add(1)));
    a + (b - a) * s(fy)
}

/// Patrones que van solos.
pub fn animado(p: Patron, i: usize, x: f32, y: f32, t: f64) -> (Color, f32) {
    let (cx, cy) = (ANCHO / 2.0, ALTO / 2.0);
    // El teclado es muy apaisado: se estira en vertical para que los giros se vean redondos.
    let (dx, dy) = (x - cx, (y - cy) * 1.8);
    let radio = dx.hypot(dy);
    let angulo = dy.atan2(dx);
    let i = i as u32;
    let fila = y as u32;

    match p {
        Espectro => (tono(frac(t * 0.12)), 1.0),
        Estrellas => {
            let (n, f) = vuelta(t * 0.45 + azar(i, 7) as f64);
            let a = if azar(i, n) < 0.4 { (f * PI).sin().powi(2) } else { 0.0 };
            (tono(azar(n, i)), a)
        }
        Fuego => {
            // El ruido sube, y abajo siempre arde más que arriba.
            let calor = (ruido(x * 0.8, y as f64 * 0.7 + t * 3.5) * 0.9 + 0.35 * y / ALTO + 0.05).clamp(0.0, 1.0);
            let rampa = |desde: f32, hasta: f32| ((calor - desde) / (hasta - desde)).clamp(0.0, 1.0);
            ([(rampa(0.1, 0.5) * 255.0) as u8, (rampa(0.4, 1.0) * 200.0) as u8, (rampa(0.92, 1.1) * 90.0) as u8], 1.0)
        }
        Marea => {
            let orilla = cx + (cx + 1.0) * (frac(t * 0.2) * TAU).sin() + 0.8 * (y * 1.7 + frac(t * 0.5) * TAU).sin();
            (tono(0.5 + x / ANCHO * 0.2), ((orilla - x) / 2.5).clamp(0.0, 1.0))
        }
        Rueda => (tono(angulo / TAU - frac(t * 0.25)), 1.0),
        Caleidoscopio => {
            // Doblar por la mitad en los dos ejes crea la simetría.
            let (ax, ay) = (dx.abs(), dy.abs());
            let g = frac(t * 0.2) * TAU;
            let dibujo = (ax * 0.9 - g).cos() * (ay * 1.1 + g).cos() + (ax * 0.6 + ay * 0.8 - g).sin();
            (tono((ax + ay) / 12.0 - frac(t * 0.15)), 0.5 + 0.5 * dibujo.clamp(-1.0, 1.0))
        }
        FlujoCruzado => {
            let xx = if fila % 2 == 0 { x } else { ANCHO - x };
            let f = xx / 10.0 - frac(t * 0.45);
            (tono(f), cresta(f * TAU).powf(0.8))
        }
        LuzFlotante => {
            let mut mejor = (tono(0.0), 0.0);
            for k in 0..3u32 {
                let o = |v: f64, fase: f32| (frac(t * v) * TAU + fase).sin();
                let px = cx + 7.0 * o(0.071 + 0.017 * k as f64, k as f32 * 2.1);
                let py = cy + 1.9 * o(0.113 + 0.023 * k as f64, k as f32 * 1.3);
                let d2 = (x - px).powi(2) + (y - py).powi(2);
                let a = (-d2 / 3.5).exp();
                if a > mejor.1 {
                    mejor = (tono(k as f32 / 3.0 + frac(t * 0.05)), a);
                }
            }
            mejor
        }
        RiosMontanas => {
            let g = frac(t * 0.1) * TAU;
            let cima = 2.3 + 1.3 * (x * 0.55 - 2.0 * g).sin() + 0.7 * (x * 1.2 - 3.0 * g).sin();
            (tono(x / ANCHO * 0.6 - frac(t * 0.1)), (y - cima + 0.6).clamp(0.0, 1.0))
        }
        Serpiente => {
            const COLA: f32 = 16.0;
            let camino = fila as f32 * ANCHO + if fila % 2 == 0 { x } else { ANCHO - x };
            let largo = ANCHO * ALTO + COLA;
            let atras = frac(t * 24.0 / largo as f64) * largo - camino;
            let a = if (0.0..COLA).contains(&atras) { 1.0 - atras / COLA } else { 0.0 };
            (tono(camino / (ANCHO * ALTO)), a)
        }
        Tornado => {
            let a = cresta(2.0 * angulo + radio * 0.9 - frac(t * 0.8) * TAU).powi(2);
            (tono(radio / 9.0 - frac(t * 0.3)), a)
        }
        Impacto => {
            let f = frac(t * 0.6) * 2.0;
            let (pos, hacia) = if f < 1.0 { (f * ANCHO, 1.0) } else { ((2.0 - f) * ANCHO, -1.0) };
            let atras = (pos - x) * hacia;
            let a = if atras >= 0.0 { 1.0 - atras / 5.0 } else { 1.0 + atras };
            (tono(x / ANCHO), a.max(0.0))
        }
        Lluvia => {
            let col = x as u32;
            let (n, f) = vuelta(t * (0.55 + 0.45 * azar(col, 3)) as f64 + azar(col, 5) as f64);
            let atras = f * 8.0 - y;
            let a = if azar(col, n) < 0.75 && (0.0..2.4).contains(&atras) { 1.0 - atras / 2.4 } else { 0.0 };
            (tono(azar(n, col)), a)
        }
        Molino => (tono(angulo / TAU + frac(t * 0.1)), cresta(3.0 * angulo - frac(t * 0.6) * TAU).powi(3)),
        Sinusoidal => {
            let linea = cy + 1.9 * (x * 0.8 - frac(t * 0.5) * TAU).sin();
            (tono(x / ANCHO - frac(t * 0.2)), (1.0 - (y - linea).abs() / 1.2).max(0.0))
        }
        Caballos => {
            // Cada fila es un caballo con su propio paso.
            let hueco = 9.0 + 4.0 * azar(fila, 11);
            let paso = (9.0 + 5.0 * azar(fila, 13)) as f64;
            let atras = frac(t * paso / hueco as f64 + azar(fila, 17) as f64 - (x / hueco) as f64) * hueco;
            let trote = 0.75 + 0.25 * (frac(t * 3.0 + fila as f64 * 0.23) * TAU).sin();
            (tono(fila as f32 / ALTO + frac(t * 0.1)), (1.0 - atras / 5.0).max(0.0) * trote)
        }
        Laser | FuegoCruzado => (tono(0.0), 0.0),
    }
}

/// Patrones que salen de una tecla. `dt` = segundos desde que se pulsó.
pub fn disparo(p: Patron, (x, y): (f32, f32), (px, py): (f32, f32), dt: f32) -> f32 {
    let (dx, dy) = ((x - px).abs(), (y - py).abs());
    let misma_fila = dy < 0.5;
    let distancia = match p {
        Laser if misma_fila => dx,
        // El teclado va escalonado, así que la columna admite algo de margen.
        FuegoCruzado if misma_fila || dx < 0.7 => dx.max(dy * 2.0),
        _ => return 0.0,
    };
    const COLA: f32 = 5.0;
    let atras = dt / DURACION_DISPARO * (ANCHO + COLA) - distancia;
    if atras < 0.0 { 0.0 } else { (1.0 - atras / COLA).max(0.0) }
}
