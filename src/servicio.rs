//! El servicio de Linux: la única parte de NeoLuz que ve las teclas y toca los aparatos.
//!
//! Es este mismo programa abierto con `--servicio`, con un usuario propio, sin internet y sin
//! acceso a los archivos de nadie (`recursos/neoluz.service`). Systemd lo arranca cuando la
//! ventana se conecta y termina cuando la ventana se va.
//!
//! Regla de la casa: **por aquí no sale nada que dependa de las teclas**. Ni cuáles, ni cuántas,
//! ni cuándo. Lo que puede contestar es lo que hay en `Respuesta`, y nada más. Por eso tampoco
//! cuenta a cuántos fotogramas va mientras pinta efectos: variaría al escribir.
//!
//! Y al revés: no acepta mensajes ya hechos para el teclado, solo capas, y del ratón únicamente
//! los de ajustes conocidos. Un programa que se conectara no podría mandar otra cosa.

use crate::efectos::{Capa, Entorno};
use crate::entorno::Lector;
use crate::hid::{self, Aviso, Dispositivo};
use crate::katboard::{self, Fabrica, Leds};
use crate::mando::{self, EstadoRaton};
use crate::salida::{Dibujo, Estado, Medida, Motor, Orden, Salida};
use crate::{entrada, idioma, teclado};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::{atomic::AtomicBool, atomic::Ordering::Relaxed, Arc, Mutex};
use std::time::Duration;

pub const SERVICIO: &str = "--servicio";
/// Cambia cuando cambia algo de aquí: avisa de que hay que actualizar el servicio instalado.
pub const PROTOCOLO: u32 = 1;
/// Ninguna línea normal se acerca a esto.
const LINEA_MAXIMA: u64 = 1 << 20;

/// Lo que la ventana quiere ver pintado.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Escena {
    pub capas: Vec<Capa>,
    pub leds: Leds,
    pub suave: bool,
    /// Lo que se deja puesto si la ventana desaparece sin despedirse.
    pub al_cerrar: Fabrica,
}

/// De la ventana al servicio.
#[derive(Serialize, Deserialize)]
pub enum Peticion {
    Hola { protocolo: u32, forma: teclado::Forma, idioma: String },
    Escena(Escena),
    Pintar(Orden),
    /// El volumen y los colores de la pantalla, que el servicio no puede ver.
    Entorno(Entorno),
    Usb(hid::Orden),
}

/// Del servicio a la ventana. Nada de esto depende de las teclas.
#[derive(Serialize, Deserialize)]
pub enum Respuesta {
    Hola { protocolo: u32 },
    Estado(Estado),
    /// Solo durante las pruebas de luces, que no usan las teclas.
    Medida(Medida),
    Dispositivos { lista: Vec<Dispositivo>, por_cable: Option<bool>, estado: Option<EstadoRaton> },
    Raton(String, Result<(), String>),
    Escuchado,
}

/// Un mensaje por línea, en JSON.
pub fn escribir(mut c: &UnixStream, m: &impl Serialize) -> std::io::Result<()> {
    let mut linea = serde_json::to_vec(m)?;
    linea.push(b'\n');
    c.write_all(&linea)
}

/// `None` si se ha cortado o si lo que llega no se entiende.
pub fn leer<T: DeserializeOwned>(c: &mut BufReader<UnixStream>) -> Option<T> {
    let mut linea = vec![];
    c.by_ref().take(LINEA_MAXIMA).read_until(b'\n', &mut linea).ok()?;
    serde_json::from_slice(linea.strip_suffix(b"\n")?).ok()
}

/// El punto de encuentro lo crea systemd, que solo deja entrar a quien instaló el servicio.
fn puerta() -> Option<UnixListener> {
    let es = |v: &str, n: u32| std::env::var(v).is_ok_and(|x| x == n.to_string());
    (es("LISTEN_FDS", 1) && es("LISTEN_PID", std::process::id())).then(|| unsafe { UnixListener::from_raw_fd(3) })
}

pub fn correr() -> i32 {
    let Some(p) = puerta() else {
        eprintln!("El servicio de NeoLuz lo arranca systemd, no se abre a mano.");
        return 1;
    };
    // Si quien llamaba ya se ha ido, no se espera para siempre.
    let mut fd = libc::pollfd { fd: p.as_raw_fd(), events: libc::POLLIN, revents: 0 };
    if unsafe { libc::poll(&mut fd, 1, 10_000) } > 0 {
        if let Ok((c, _)) = p.accept() {
            atender(c);
        }
    }
    0
}

/// ¿Hace falta mirar las teclas para pintar esto?
fn reacciona(capas: &[Capa]) -> bool {
    capas.iter().any(|c| c.activa && c.efecto.memoria() > 0.0)
}

fn atender(c: UnixStream) {
    let Ok(copia) = c.try_clone() else { return };
    let mut lee = BufReader::new(copia);
    let _ = c.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = c.set_write_timeout(Some(Duration::from_secs(5)));
    let Some(Peticion::Hola { protocolo, forma, idioma }) = leer(&mut lee) else { return };
    if escribir(&c, &Respuesta::Hola { protocolo: PROTOCOLO }).is_err() || protocolo != PROTOCOLO {
        return;
    }
    let _ = c.set_read_timeout(None);
    idioma::poner(Some(&idioma));
    teclado::poner_forma(forma);

    let motor = Arc::new(Motor::new(vec![], katboard::leds_de_partida(), Lector::quieto()));
    let mut salida = Salida::arrancar(motor.clone());
    let (usb, avisos) = hid::arrancar(|| {});
    // Las teclas solo se abren mientras se está pintando un efecto que responde a ellas.
    let mirar = Arc::new(AtomicBool::new(false));
    let m = motor.clone();
    entrada::escuchar(move |e| { m.tecla_fisica(e.scan, e.pulsada); }, mirar.clone());

    let c = Arc::new(Mutex::new(c));
    {
        let c = c.clone();
        let (estado, medida) = salida.a_la_vista();
        std::thread::spawn(move || {
            let (mut dicho, mut medido) = (Estado::Desconectado, Medida::default());
            loop {
                if let Ok(a) = avisos.recv_timeout(Duration::from_millis(100)) {
                    if escribir(&c.lock().unwrap(), &contar(a)).is_err() {
                        return;
                    }
                }
                let ahora = estado.lock().unwrap().clone();
                if ahora != dicho {
                    if escribir(&c.lock().unwrap(), &Respuesta::Estado(ahora.clone())).is_err() {
                        return;
                    }
                    dicho = ahora;
                }
                let m = if dicho == Estado::Probando { *medida.lock().unwrap() } else { Medida::default() };
                if m != medido {
                    if escribir(&c.lock().unwrap(), &Respuesta::Medida(m)).is_err() {
                        return;
                    }
                    medido = m;
                }
            }
        });
    }

    let mut al_cerrar = Fabrica::default();
    let mut efectos = false;
    while let Some(p) = leer::<Peticion>(&mut lee) {
        match p {
            Peticion::Hola { .. } => break,
            Peticion::Escena(e) => {
                let mut s = motor.escena.lock().unwrap();
                (s.capas, s.leds, s.suave) = (e.capas, e.leds, e.suave);
                al_cerrar = e.al_cerrar;
            }
            Peticion::Pintar(Orden::Salir(f)) => {
                al_cerrar = f;
                break;
            }
            Peticion::Pintar(o) => {
                match o {
                    Orden::Pintar(_, d) => efectos = d == Dibujo::Efectos,
                    Orden::Foto(_) | Orden::Fabrica(_) => efectos = false,
                    _ => {}
                }
                salida.mandar(o);
            }
            Peticion::Entorno(e) => motor.entorno.poner(e),
            // Ese canal podría contar algo de las teclas: no se escucha.
            Peticion::Usb(hid::Orden::EscucharTeclado) => {
                let _ = escribir(&c.lock().unwrap(), &Respuesta::Escuchado);
            }
            Peticion::Usb(hid::Orden::Ajustes { mensajes, .. }) if !mensajes.iter().all(|m| mando::permitido(&m.0)) => break,
            Peticion::Usb(o) => {
                let _ = usb.send(o);
            }
        }
        mirar.store(efectos && reacciona(&motor.escena.lock().unwrap().capas), Relaxed);
    }
    mirar.store(false, Relaxed);
    salida.cerrar(al_cerrar);
}

fn contar(a: Aviso) -> Respuesta {
    match a {
        Aviso::Dispositivos { lista, raton, estado, .. } => Respuesta::Dispositivos { lista, por_cable: raton.map(|r| r == hid::POR_CABLE), estado },
        Aviso::Raton(que, r) => Respuesta::Raton(que, r),
        Aviso::Escuchado(_) => Respuesta::Escuchado,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{katboard::Envio, perfil::Perfil};

    /// Una ventana que solo saluda, manda su perfil y apunta todo lo que le contestan.
    fn hablar(peticiones: &[Peticion], ms: u64) -> Vec<serde_json::Value> {
        let (suyo, mio) = UnixStream::pair().unwrap();
        let hilo = std::thread::spawn(move || atender(suyo));
        for p in peticiones {
            escribir(&mio, p).unwrap();
        }
        let copia = mio.try_clone().unwrap();
        let oido = std::thread::spawn(move || {
            let mut r = BufReader::new(copia);
            std::iter::from_fn(|| leer::<serde_json::Value>(&mut r)).collect()
        });
        std::thread::sleep(Duration::from_millis(ms));
        let _ = mio.shutdown(std::net::Shutdown::Write);
        hilo.join().unwrap();
        drop(mio);
        oido.join().unwrap()
    }

    fn hola(protocolo: u32) -> Peticion {
        Peticion::Hola { protocolo, forma: teclado::Forma::Iso, idioma: "es".into() }
    }

    #[test]
    fn se_van_a_la_primera_si_no_hablan_la_misma_version() {
        let r = hablar(&[hola(PROTOCOLO + 1)], 100);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0]["Hola"]["protocolo"], PROTOCOLO);
    }

    #[test]
    fn no_deja_pasar_mensajes_raros_al_raton() {
        let p = Perfil::default();
        let buenos = [p.ratones[0].mensajes_dpi(0), p.ratones[0].mensajes_rendimiento(3), vec![(mando::restablecer(9), 0)]].concat();
        assert!(buenos.iter().all(|m| mando::permitido(&m.0)));
        let mut orden = buenos[0].0;
        orden[1] = 99;
        orden[4] = orden[4].wrapping_add(97); // la suma cuadra, pero la orden no existe
        assert!(!mando::permitido(&orden));
        let mut suma = buenos[0].0;
        suma[9] ^= 1;
        assert!(!mando::permitido(&suma));
    }

    /// La única forma de que se escape algo es añadir una respuesta: que no pase sin querer.
    #[test]
    fn solo_puede_contestar_esto() {
        let todo = [
            serde_json::to_string(&Respuesta::Hola { protocolo: 1 }).unwrap(),
            serde_json::to_string(&Respuesta::Estado(Estado::EnDirecto)).unwrap(),
            serde_json::to_string(&Respuesta::Medida(Medida::default())).unwrap(),
            serde_json::to_string(&Respuesta::Dispositivos { lista: vec![], por_cable: None, estado: None }).unwrap(),
            serde_json::to_string(&contar(Aviso::Escuchado(vec!["04 1E".into()]))).unwrap(),
        ];
        assert_eq!(todo, [
            r#"{"Hola":{"protocolo":1}}"#, r#"{"Estado":"EnDirecto"}"#, r#"{"Medida":{"fps":0.0,"ms":0.0}}"#,
            r#"{"Dispositivos":{"lista":[],"por_cable":null,"estado":null}}"#, r#""Escuchado""#,
        ]);
    }

    #[test]
    fn todo_lo_que_manda_la_ventana_llega_igual() {
        let p = Perfil::default();
        for o in [Orden::Pintar(Envio::NORMAL, Dibujo::Grupo(u128::MAX - 5)), Orden::Salir(Fabrica::default()), Orden::Conectar] {
            let t = serde_json::to_string(&Peticion::Pintar(o)).unwrap();
            assert_eq!(serde_json::to_string(&serde_json::from_str::<Peticion>(&t).unwrap()).unwrap(), t);
        }
        let e = Escena { capas: p.capas, leds: p.leds, suave: true, al_cerrar: Fabrica::default() };
        assert!(serde_json::from_slice::<Escena>(&serde_json::to_vec(&e).unwrap()).unwrap() == e);
    }

    #[test]
    fn las_teclas_solo_se_miran_si_un_efecto_responde_a_ellas() {
        let mut capas = Perfil::default().capas;
        assert!(reacciona(&capas));
        for c in &mut capas {
            c.activa &= !matches!(c.nombre.as_str(), "Onda expansiva" | "Tecla pulsada");
        }
        assert!(!reacciona(&capas));
    }
}
