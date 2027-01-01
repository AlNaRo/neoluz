//! Los idiomas de la app.
//!
//! El español está escrito en el propio código y hace de clave: `t("Capas")` busca «Capas» en el
//! archivo del idioma elegido y, si no está, lo deja en español. Para añadir uno:
//!   1. copia `idiomas/en.json` con otro nombre y traduce la parte derecha de cada línea;
//!   2. añade su línea en `IDIOMAS`.
//! `cargo test` avisa si falta o sobra alguna frase, o si se ha perdido un `{}`.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::{atomic::{AtomicUsize, Ordering::Relaxed}, OnceLock};

/// (código, nombre en su propio idioma, traducciones)
pub const IDIOMAS: [(&str, &str, &str); 2] = [("es", "Español", "{}"), ("en", "English", include_str!("../idiomas/en.json"))];

static ELEGIDO: AtomicUsize = AtomicUsize::new(0);

fn tablas() -> &'static Vec<HashMap<String, String>> {
    static T: OnceLock<Vec<HashMap<String, String>>> = OnceLock::new();
    T.get_or_init(|| IDIOMAS.iter().map(|i| serde_json::from_str(i.2).unwrap_or_default()).collect())
}

/// La frase en el idioma elegido.
pub fn t(es: &str) -> &str {
    tablas()[ELEGIDO.load(Relaxed)].get(es).map_or(es, |s| s)
}

/// Código del idioma elegido.
pub fn actual() -> &'static str {
    IDIOMAS[ELEGIDO.load(Relaxed)].0
}

/// Pone cada dato en su `{}`, por orden.
pub fn rellenar(frase: &str, datos: &[&dyn Display]) -> String {
    let mut trozos = frase.split("{}");
    let mut s = trozos.next().unwrap_or("").to_string();
    for (i, trozo) in trozos.enumerate() {
        if let Some(d) = datos.get(i) {
            s += &d.to_string();
        }
        s += trozo;
    }
    s
}

/// Como `format!`, pero traducido: `tf!("Quedan {} candidatos", n)`.
#[macro_export]
macro_rules! tf {
    ($f:literal $(, $d:expr)* $(,)?) => { $crate::idioma::rellenar($crate::idioma::t($f), &[$(&$d as &dyn std::fmt::Display),*]) };
}

/// Cambia de idioma. `None` es el del sistema: español si está en español y, si no, inglés.
pub fn poner(codigo: Option<&str>) {
    let c = codigo.unwrap_or(if en_espanol() { "es" } else { "en" });
    ELEGIDO.store(IDIOMAS.iter().position(|i| i.0 == c).unwrap_or(1), Relaxed);
}

#[cfg(windows)]
fn en_espanol() -> bool {
    // Los 10 bits bajos son el idioma y el resto, el país.
    unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() & 0x3FF == 0x0A }
}
#[cfg(not(windows))]
fn en_espanol() -> bool {
    // La primera que esté puesta es la que manda.
    let idioma = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|v| std::env::var(v).ok().filter(|l| !l.is_empty()));
    idioma.is_some_and(|l| l.starts_with("es"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Todas las frases del programa: las que pasan por `t` y `tf!` en el código y las de las listas.
    fn frases() -> BTreeSet<String> {
        let mut v = BTreeSet::new();
        for f in std::fs::read_dir("src").unwrap() {
            let s = std::fs::read_to_string(f.unwrap().path()).unwrap();
            let s: String = s.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
            for abre in ["t(\"", "tf!(\""] {
                for (i, _) in s.match_indices(abre) {
                    if s[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '!' || c == '.') {
                        continue;
                    }
                    let resto = &s[i + abre.len()..];
                    let fin = resto.char_indices().find(|&(j, c)| c == '"' && !resto[..j].ends_with('\\')).unwrap().0;
                    v.insert(resto[..fin].replace("\\\"", "\"").replace("\\n", "\n"));
                }
            }
        }
        v.extend(crate::frases_en_listas().into_iter().map(String::from));
        v
    }

    #[test]
    fn no_falta_ni_sobra_ninguna_traduccion() {
        let frases = frases();
        assert!(frases.len() > 250, "{}", frases.len());
        for (codigo, _, json) in &IDIOMAS[1..] {
            let tabla: HashMap<String, String> = serde_json::from_str(json).unwrap();
            let faltan: Vec<_> = frases.iter().filter(|f| !tabla.contains_key(*f)).collect();
            let sobran: Vec<_> = tabla.keys().filter(|k| !frases.contains(*k)).collect();
            assert!(faltan.is_empty() && sobran.is_empty(), "{codigo}: faltan {faltan:#?}\nsobran {sobran:#?}");
            for (es, otro) in &tabla {
                assert_eq!(es.matches("{}").count(), otro.matches("{}").count(), "{codigo}: «{es}» pierde un dato");
                assert!(!otro.trim().is_empty(), "{codigo}: «{es}» está vacía");
            }
        }
    }

    #[test]
    fn rellena_por_orden() {
        assert_eq!(rellenar("{} de {} pasos", &[&3, &120]), "3 de 120 pasos");
    }
}
