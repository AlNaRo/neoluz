//! El perfil: capas del teclado + luz del ratón. Se guarda en JSON.

use crate::efectos::{Capa, Efecto, Mezcla};
use crate::katboard::{leds_de_partida, Envio, Fabrica, Leds};
use crate::idioma::t;
use crate::mando::{Macro, PerfilRaton};
use crate::raton::LuzRaton;
use crate::teclado::Forma;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Perfil {
    /// Para adaptar perfiles guardados con versiones anteriores.
    #[serde(default)]
    pub version: u8,
    /// De abajo arriba: la última tapa a las anteriores.
    pub capas: Vec<Capa>,
    pub raton: LuzRaton,
    /// Qué led es cada tecla. Lo rellena el calibrado.
    #[serde(default = "leds_de_partida")]
    pub leds: Leds,
    #[serde(default)]
    pub calibrado: bool,
    /// La forma de enviar que mejor fue en las pruebas.
    #[serde(default)]
    pub envio: Envio,
    /// ¿El teclado graba en su memoria permanente lo que se le pinta? `None` = sin comprobar.
    #[serde(default)]
    pub graba: Option<bool>,
    /// Enviar los efectos al teclado nada más abrir la app.
    #[serde(default)]
    pub directo: bool,
    /// Efecto de fábrica que se deja puesto al parar. `None` = rojo fijo.
    #[serde(default)]
    pub al_cerrar: Option<Fabrica>,
    /// Ajustes del ratón (DPI, botones…), con nombre. Siempre hay al menos uno.
    #[serde(default = "un_raton")]
    pub ratones: Vec<PerfilRaton>,
    #[serde(default)]
    pub raton_sel: usize,
    #[serde(default)]
    pub macros: Vec<Macro>,
    /// Cerrar la ventana la esconde junto al reloj.
    #[serde(default = "si")]
    pub segundo_plano: bool,
    #[serde(default = "con_cristal")]
    pub cristal: bool,
    /// Mezclar en cada envío lo que pasa hasta el siguiente refresco, como el cine.
    #[serde(default = "si")]
    pub suave: bool,
    /// Código del idioma. `None` = el de Windows.
    #[serde(default)]
    pub idioma: Option<String>,
    #[serde(default)]
    pub forma: Forma,
}

fn un_raton() -> Vec<PerfilRaton> {
    vec![PerfilRaton::default()]
}
fn si() -> bool {
    true
}
/// En Linux depende del escritorio, así que se enciende a mano.
fn con_cristal() -> bool {
    cfg!(windows)
}

impl Default for Perfil {
    /// El perfil de partida: base roja, WASD blanco, tecla que se queda encendida y onda.
    fn default() -> Self {
        let blanco = [255, 255, 255];
        let capa = |nombre: &str, efecto| Capa {
            nombre: nombre.into(),
            activa: true,
            opacidad: 1.0,
            mezcla: Mezcla::Normal,
            teclas: None,
            efecto,
        };
        Perfil {
            version: 10,
            capas: vec![
                capa(t("Base roja"), Efecto::Fijo { color: [255, 0, 0] }),
                capa(t("Onda expansiva"), Efecto::Onda { color: blanco, velocidad: 18.0, grosor: 1.6, alcance: 14.0, aleatorio: false }),
                capa(t("Tecla pulsada"), Efecto::Reactivo { color: blanco, encendida: 0.5, difuminado: 0.8, aleatorio: false }),
                Capa {
                    teclas: Some(["W", "A", "S", "D"].map(String::from).into()),
                    ..capa("WASD", Efecto::Fijo { color: blanco })
                },
            ],
            raton: LuzRaton::default(),
            leds: leds_de_partida(),
            calibrado: false,
            envio: Envio::default(),
            graba: None,
            directo: false,
            al_cerrar: None,
            ratones: un_raton(),
            raton_sel: 0,
            macros: vec![],
            segundo_plano: true,
            cristal: con_cristal(),
            suave: true,
            idioma: None,
            forma: Forma::Iso,
        }
    }
}

/// Con menos teclas que estas, un calibrado no se da por bueno.
pub const MINIMO_CALIBRADO: usize = 40;

fn ruta() -> Option<PathBuf> {
    Some(ajustes()?.join("NeoLuz").join("perfil.json"))
}

/// Donde el sistema quiere que los programas guarden sus ajustes.
#[cfg(windows)]
fn ajustes() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}
#[cfg(not(windows))]
pub fn ajustes() -> Option<PathBuf> {
    carpeta("XDG_CONFIG_HOME", ".config")
}

/// Una carpeta personal de Linux: la que diga la variable o, si no, la de siempre.
#[cfg(not(windows))]
pub fn carpeta(variable: &str, normal: &str) -> Option<PathBuf> {
    std::env::var_os(variable).map(PathBuf::from).filter(|r| r.is_absolute()).or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(normal)))
}

impl Perfil {
    /// Carga el perfil guardado. Si existe pero no se entiende, avisa y no lo pisa.
    pub fn cargar() -> (Self, Option<String>) {
        let Some(r) = ruta() else { return (Self::default(), None) };
        let Ok(texto) = std::fs::read_to_string(&r) else { return (Self::default(), None) };
        match serde_json::from_str::<Perfil>(&texto) {
            Ok(mut p) => {
                // La 0.3 guardaba calibrados a medias, que dejaban el teclado casi a oscuras.
                if p.leds.len() < MINIMO_CALIBRADO {
                    p.leds = leds_de_partida();
                    p.calibrado = false;
                    p.directo = false;
                }
                if p.version < 9 {
                    // La 0.8.0 lo bajaba a 30 y los movimientos salían más irregulares.
                    if p.envio.fps == 30 {
                        p.envio.fps = Envio::NORMAL.fps;
                    }
                }
                if p.version < 10 {
                    // Tres luces que hasta la 0.9 venían mal o sin poner.
                    let buenas = leds_de_partida();
                    for (tecla, mala) in [("ESC", 16), ("SUPR", 32), ("MENOR", 255)] {
                        if p.leds.get(tecla).is_none_or(|&l| l == mala) {
                            p.leds.insert(tecla.into(), buenas[tecla]);
                        }
                    }
                    p.version = 10;
                }
                if p.ratones.is_empty() {
                    p.ratones = un_raton();
                }
                p.raton_sel = p.raton_sel.min(p.ratones.len() - 1);
                // Hasta la 0.6 se le pedía al teclado un refresco lento.
                if p.envio.velocidad < 4 {
                    p.envio = Envio::default();
                }
                (p, None)
            }
            Err(e) => {
                let copia = r.with_extension("roto.json");
                let _ = std::fs::rename(&r, &copia);
                (Self::default(), Some(crate::tf!("El perfil guardado no se podía leer ({}). Lo he apartado en {}", e, copia.display())))
            }
        }
    }

    pub fn guardar(&self) -> Result<PathBuf, String> {
        let r = ruta().ok_or(t("no encuentro la carpeta del usuario"))?;
        std::fs::create_dir_all(r.parent().unwrap()).map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&r, json).map_err(|e| e.to_string())?;
        Ok(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Un perfil guardado con la 0.1 tiene que seguir abriéndose igual.
    #[test]
    fn abre_perfiles_de_la_version_0_1() {
        let viejo = include_str!("../pruebas/perfil_0_1.json");
        assert_eq!(serde_json::from_str::<Perfil>(viejo).unwrap(), Perfil { version: 0, ..Perfil::default() });
    }

    #[test]
    fn el_json_va_y_vuelve() {
        let p = Perfil::default();
        assert_eq!(serde_json::from_str::<Perfil>(&serde_json::to_string(&p).unwrap()).unwrap(), p);
    }
}
