//! El lado de la ventana en Linux: hace de teclado y de ratón hablando con el servicio.
//!
//! Para el resto del programa es como si los aparatos estuvieran aquí: las mismas órdenes y los
//! mismos avisos que en Windows.

use crate::efectos::Entorno;
use crate::hid::{self, Acceso, Aviso};
use crate::salida::{Estado, Medida, Motor, Orden, Salida};
use crate::servicio::{escribir, leer, Escena, Peticion, Respuesta, PROTOCOLO};
use crate::{idioma, idioma::t, teclado};
use std::io::BufReader;
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{atomic::AtomicBool, atomic::Ordering::Relaxed, Arc, Mutex};
use std::time::{Duration, Instant};

/// La crea `recursos/neoluz.socket`.
const PUERTA: &str = "/run/neoluz.sock";

type Despertar = Arc<dyn Fn() + Send + Sync>;

pub fn arrancar(motor: Arc<Motor>, despertar: impl Fn() + Send + Sync + 'static) -> (Salida, Sender<hid::Orden>, Receiver<Aviso>) {
    let (usb, rx_usb) = channel();
    let (tx_avisos, avisos) = channel();
    let salida = Salida::con(move |rx, estado, medida| {
        Ventana { motor, estado, medida, avisos: tx_avisos, despertar: Arc::new(despertar), con: None, pintando: None, intento: None }.bucle(rx, rx_usb)
    });
    (salida, usb, avisos)
}

struct Conexion {
    c: UnixStream,
    viva: Arc<AtomicBool>,
    /// Lo último que se le ha mandado, para no repetirlo.
    escena: Option<Escena>,
    entorno: Entorno,
}

struct Ventana {
    motor: Arc<Motor>,
    estado: Arc<Mutex<Estado>>,
    medida: Arc<Mutex<Medida>>,
    avisos: Sender<Aviso>,
    despertar: Despertar,
    con: Option<Conexion>,
    /// Lo que se estaba pintando, para seguir si se reinicia el servicio.
    pintando: Option<Orden>,
    intento: Option<Instant>,
}

impl Ventana {
    fn bucle(mut self, rx: Receiver<Orden>, usb: Receiver<hid::Orden>) {
        loop {
            // El sonido y la pantalla cambian todo el rato; lo demás, solo cuando tocas algo.
            let espera = if self.motor.entorno.activo() { 33 } else { 100 };
            let orden = match rx.recv_timeout(Duration::from_millis(espera)) {
                Ok(o) => Some(o),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            if let Some(Orden::Salir(f)) = orden {
                return self.despedirse(Orden::Salir(f));
            }
            if self.con.as_ref().is_some_and(|c| !c.viva.load(Relaxed)) {
                self.con = None;
                self.decir(Estado::Error(t("se ha cortado la conexión con el servicio de NeoLuz").into()));
            }
            let pedidos: Vec<_> = usb.try_iter().collect();
            if self.con.is_none() {
                // Si lo pides tú, al momento. Si no, cada 3 segundos y solo si estaba pintando.
                let pide = orden.is_some() || !pedidos.is_empty();
                let toca = self.pintando.is_some() && self.intento.is_none_or(|i| i.elapsed() > Duration::from_secs(3));
                if pide || toca {
                    self.conectar(orden.is_some() || self.pintando.is_some());
                }
            }
            match &orden {
                Some(Orden::Pintar(e, d)) => self.pintando = Some(Orden::Pintar(*e, *d)),
                Some(Orden::Fabrica(_) | Orden::Foto(_)) => self.pintando = None,
                _ => {}
            }
            self.sincronizar();
            if let Some(o) = orden {
                self.mandar(&Peticion::Pintar(o));
            }
            for p in pedidos {
                match (&self.con, p) {
                    (Some(_), p) => self.mandar(&Peticion::Usb(p)),
                    (None, hid::Orden::Ajustes { que, .. }) => self.avisar(Aviso::Raton(que, Err(self.motivo()))),
                    (None, hid::Orden::LuzRaton(_)) => self.avisar(Aviso::Raton(t("la luz").into(), Err(self.motivo()))),
                    (None, hid::Orden::EscucharTeclado) => self.avisar(Aviso::Escuchado(vec![])),
                    (None, hid::Orden::Buscar) => {}
                }
            }
        }
    }

    fn avisar(&self, a: Aviso) {
        let _ = self.avisos.send(a);
        (self.despertar)();
    }

    fn decir(&self, e: Estado) {
        *self.estado.lock().unwrap() = e;
        (self.despertar)();
    }

    fn motivo(&self) -> String {
        t("falta el servicio de NeoLuz. Pulsa «Instalar el servicio»").into()
    }

    fn mandar(&mut self, p: &Peticion) {
        if self.con.as_ref().is_some_and(|c| escribir(&c.c, p).is_err()) {
            self.con = None;
        }
    }

    /// Las capas y lo que pasa fuera, si han cambiado.
    fn sincronizar(&mut self) {
        let Some(c) = self.con.as_mut() else { return };
        let nueva = {
            let e = self.motor.escena.lock().unwrap();
            let igual = c.escena.as_ref().is_some_and(|v| v.capas == e.capas && v.leds == e.leds && v.suave == e.suave && v.al_cerrar == e.al_cerrar);
            (!igual).then(|| Escena { capas: e.capas.clone(), leds: e.leds.clone(), suave: e.suave, al_cerrar: e.al_cerrar.clone() })
        };
        let mut bien = true;
        if let Some(e) = nueva {
            bien &= escribir(&c.c, &Peticion::Escena(e.clone())).is_ok();
            c.escena = Some(e);
        }
        let ent = self.motor.entorno.leer();
        if ent != c.entorno {
            bien &= escribir(&c.c, &Peticion::Entorno(ent.clone())).is_ok();
            c.entorno = ent;
        }
        if !bien {
            self.con = None;
        }
    }

    /// Con `importa`, el fallo se enseña en el estado del teclado.
    fn conectar(&mut self, importa: bool) {
        self.intento = Some(Instant::now());
        match saludar() {
            Ok((c, lee)) => {
                let viva = Arc::new(AtomicBool::new(true));
                self.escuchar(lee, viva.clone());
                self.con = Some(Conexion { c, viva, escena: None, entorno: Entorno::default() });
                self.decir(Estado::Desconectado);
                self.sincronizar();
                if let Some(Orden::Pintar(e, d)) = self.pintando {
                    self.mandar(&Peticion::Pintar(Orden::Pintar(e, d)));
                }
                // Si se ha reiniciado el servicio, la ventana no lo sabe: que vuelva a mirar.
                self.mandar(&Peticion::Usb(hid::Orden::Buscar));
            }
            Err((acceso, e)) => {
                self.avisar(Aviso::Dispositivos { lista: vec![], raton: None, estado: None, acceso });
                if importa {
                    self.decir(Estado::Error(e));
                }
            }
        }
    }

    fn escuchar(&self, mut lee: BufReader<UnixStream>, viva: Arc<AtomicBool>) {
        let (estado, medida, avisos, despertar) = (self.estado.clone(), self.medida.clone(), self.avisos.clone(), self.despertar.clone());
        std::thread::spawn(move || {
            while let Some(r) = leer::<Respuesta>(&mut lee) {
                match r {
                    Respuesta::Hola { .. } => {}
                    Respuesta::Estado(e) => *estado.lock().unwrap() = e,
                    Respuesta::Medida(m) => *medida.lock().unwrap() = m,
                    Respuesta::Dispositivos { lista, por_cable, estado } => {
                        let raton = por_cable.map(|c| if c { hid::POR_CABLE } else { hid::POR_RECEPTOR });
                        let _ = avisos.send(Aviso::Dispositivos { lista, raton, estado, acceso: hid::comprobar_acceso() });
                    }
                    Respuesta::Raton(que, r) => drop(avisos.send(Aviso::Raton(que, r))),
                    Respuesta::Escuchado => drop(avisos.send(Aviso::Escuchado(vec![]))),
                }
                despertar();
            }
            viva.store(false, Relaxed);
            despertar();
        });
    }

    /// Espera a que el servicio haya dejado el teclado como toca.
    fn despedirse(mut self, o: Orden) {
        self.mandar(&Peticion::Pintar(o));
        if let Some(c) = &self.con {
            let fin = Instant::now() + Duration::from_secs(3);
            while c.viva.load(Relaxed) && Instant::now() < fin {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

fn saludar() -> Result<(UnixStream, BufReader<UnixStream>), (Acceso, String)> {
    let c = UnixStream::connect(PUERTA).map_err(|_| (Acceso::FaltaServicio, t("falta el servicio de NeoLuz. Pulsa «Instalar el servicio»").to_string()))?;
    let mudo = || (Acceso::Anticuado, t("el servicio de NeoLuz no contesta. Pulsa «Actualizar el servicio»").to_string());
    let _ = c.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = c.set_write_timeout(Some(Duration::from_secs(5)));
    let mut lee = BufReader::new(c.try_clone().map_err(|_| mudo())?);
    escribir(&c, &Peticion::Hola { protocolo: PROTOCOLO, forma: teclado::forma(), idioma: idioma::actual().into() }).map_err(|_| mudo())?;
    match leer(&mut lee) {
        Some(Respuesta::Hola { protocolo: PROTOCOLO }) => {
            let _ = c.set_read_timeout(None);
            Ok((c, lee))
        }
        Some(_) => Err((Acceso::Anticuado, t("el servicio de NeoLuz es de otra versión. Pulsa «Actualizar el servicio»").into())),
        None => Err(mudo()),
    }
}

