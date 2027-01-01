//! Envío de los efectos al teclado, en su propio hilo para que siga con la ventana minimizada.

use crate::efectos::{self, Capa, Color, Pulsacion};
use crate::entorno::Lector;
use crate::katboard::{self, Envio, Fabrica, Leds, Mensaje, LEDS};
use crate::teclado::{self, Tecla};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Lo que comparten la ventana, la lectura de teclas y el envío.
pub struct Escena {
    pub capas: Vec<Capa>,
    pub leds: Leds,
    pub pulsaciones: Vec<Pulsacion>,
    bajadas: HashSet<u16>,
    /// Difuminar el movimiento en lo que se envía al teclado.
    pub suave: bool,
    /// El efecto de fábrica que se deja puesto al terminar.
    #[cfg_attr(windows, allow(dead_code))]
    pub al_cerrar: Fabrica,
}

pub struct Motor {
    inicio: Instant,
    pub teclas: Vec<Tecla>,
    pub escena: Mutex<Escena>,
    pub entorno: Lector,
}

impl Motor {
    pub fn new(capas: Vec<Capa>, leds: Leds, entorno: Lector) -> Self {
        Motor {
            inicio: Instant::now(),
            teclas: teclado::teclas(),
            escena: Mutex::new(Escena { capas, leds, pulsaciones: vec![], bajadas: HashSet::new(), suave: true, al_cerrar: Fabrica::default() }),
            entorno,
        }
    }

    pub fn ahora(&self) -> f64 {
        self.inicio.elapsed().as_secs_f64()
    }

    pub fn pulsar(&self, tecla: usize) {
        let t = self.ahora();
        let p = &mut self.escena.lock().unwrap().pulsaciones;
        // Si nadie está pintando no se limpian solas: que no se acumulen.
        if p.len() >= 200 {
            p.remove(0);
        }
        p.push(Pulsacion { tecla, t });
    }

    /// Devuelve la tecla si se acaba de pulsar (al dejarla apretada, Windows la repite sin parar).
    pub fn tecla_fisica(&self, scan: u16, pulsada: bool) -> Option<usize> {
        {
            let mut e = self.escena.lock().unwrap();
            if !pulsada {
                e.bajadas.remove(&scan);
                return None;
            }
            if !e.bajadas.insert(scan) {
                return None;
            }
        }
        let i = self.teclas.iter().position(|k| k.scan != 0 && k.scan == scan)?;
        self.pulsar(i);
        Some(i)
    }

    /// Los colores de las teclas en este instante.
    pub fn colores(&self) -> Vec<Color> {
        let ent = self.entorno.leer();
        let t = self.ahora();
        let mut e = self.escena.lock().unwrap();
        let memoria = e.capas.iter().map(|c| c.efecto.memoria()).fold(0.0, f32::max) as f64;
        e.pulsaciones.retain(|p| t - p.t <= memoria + 0.1);
        efectos::fotograma(&e.capas, &self.teclas, &e.pulsaciones, &ent, t)
    }

    /// Lo que se envía al teclado. Entre dos refrescos suyos pasan unos 58 ms: se manda la mezcla
    /// de lo que va a ocurrir en ese rato, y así una onda deja estela en vez de ir a saltos.
    fn colores_teclado(&self) -> Vec<Color> {
        const MUESTRAS: usize = 6;
        const REFRESCO: f64 = 0.058;
        let ahora = self.colores();
        let ent = self.entorno.leer();
        let t = self.ahora();
        let e = self.escena.lock().unwrap();
        if !e.suave {
            return ahora;
        }
        let mut suma = vec![[0u32; 3]; ahora.len()];
        for m in 0..MUESTRAS {
            let t = t + REFRESCO * m as f64 / MUESTRAS as f64;
            for (s, c) in suma.iter_mut().zip(efectos::fotograma(&e.capas, &self.teclas, &e.pulsaciones, &ent, t)) {
                for k in 0..3 {
                    s[k] += c[k] as u32;
                }
            }
        }
        suma.into_iter().map(|s| s.map(|v| ((v + MUESTRAS as u32 / 2) / MUESTRAS as u32) as u8)).collect()
    }

    fn patron(&self, d: Dibujo, n: usize) -> Vec<Color> {
        let total = self.teclas.len();
        self.teclas.iter().enumerate().map(|(i, k)| match d {
            Dibujo::Punto if i == n % total => [255; 3],
            Dibujo::Punto => [0, 0, 40],
            Dibujo::Mitades if k.centro().0 < teclado::ANCHO / 2.0 => [0, 255, 0],
            Dibujo::Mitades => [255, 0, 255],
            _ => [0; 3],
        }).collect()
    }

    fn leds(&self, colores: Vec<Color>) -> [Color; LEDS] {
        let e = self.escena.lock().unwrap();
        let mut leds = [[0; 3]; LEDS];
        for (k, c) in self.teclas.iter().zip(colores) {
            if let Some(l) = e.leds.get(k.id).and_then(|&l| leds.get_mut(l as usize)) {
                *l = c;
            }
        }
        leds
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Estado {
    Desconectado,
    /// Ha contestado a la consulta de lectura.
    Listo,
    EnDirecto,
    Calibrando(u8),
    Probando,
    Error(String),
}

/// Qué se está pintando en el teclado.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Dibujo {
    /// Las capas del perfil.
    Efectos,
    /// Un solo led en blanco, para calibrar.
    Led(u8),
    /// Los leds cuyo bit vale 1, en blanco. Para buscar a qué led corresponde una tecla.
    Grupo(u128),
    /// Todo de un color, para la prueba de luces.
    Todo(Color),
    /// Un punto blanco que avanza una tecla por fotograma enviado: los saltos que pega dicen
    /// cuántos fotogramas se salta el teclado.
    Punto,
    /// Mitad verde y mitad morado: nada que el teclado haga por su cuenta.
    Mitades,
}

#[derive(Serialize, Deserialize)]
pub enum Orden {
    Conectar,
    Pintar(Envio, Dibujo),
    /// Un único fotograma de `Mitades` y nada más, para la prueba de memoria.
    Foto(Envio),
    /// Deja de pintar y pone un efecto de los del teclado.
    Fabrica(Fabrica),
    Salir(Fabrica),
}

/// El cable: lo real en Windows, uno de mentira en las pruebas.
pub trait Cable {
    fn enviar(&mut self, m: &Mensaje) -> Result<(), String>;
    /// Espera un mensaje como mucho `ms` milisegundos.
    fn recibir(&mut self, ms: i32) -> Result<Option<Vec<u8>>, String>;
}

type Abrir = dyn Fn() -> Result<Box<dyn Cable>, String> + Send;

/// Abre el teclado y comprueba con una pregunta de solo lectura que habla este protocolo.
/// Mientras no conteste, no se le envía ninguna otra cosa.
fn conectar(abrir: &Abrir) -> Result<Box<dyn Cable>, String> {
    let mut c = abrir()?;
    let mut raro = None;
    for _ in 0..3 {
        c.enviar(&katboard::preguntar_estado())?;
        let fin = Instant::now() + Duration::from_millis(700);
        while Instant::now() < fin {
            match c.recibir(100)? {
                Some(r) if katboard::es_respuesta(&r) => return Ok(c),
                Some(r) => raro = Some(r),
                None => {}
            }
        }
    }
    Err(match raro {
        Some(r) => crate::tf!("el teclado contesta en otro idioma ({}). No le he enviado nada más",
            r.iter().take(16).map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
        ),
        None => crate::idioma::t("el teclado no ha contestado a la consulta. No le he enviado nada más").into(),
    })
}

/// Lo que de verdad se está consiguiendo, medido en marcha.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Medida {
    /// Fotogramas por segundo enviados.
    pub fps: f32,
    /// Lo que tarda el teclado en aceptar cada mensaje, en milisegundos.
    pub ms: f32,
}

fn suavizar(v: &mut f32, nuevo: f32) {
    *v = if *v == 0.0 { nuevo } else { *v * 0.9 + nuevo * 0.1 };
}

/// Espera una orden hasta `fin`. Se duerme a trozos cortos porque la espera de Windows en los
/// canales redondea a 15,6 ms y eso solo ya se comía fotogramas.
fn esperar(rx: &Receiver<Orden>, fin: Instant) -> Result<Orden, RecvTimeoutError> {
    loop {
        match rx.try_recv() {
            Ok(o) => return Ok(o),
            Err(TryRecvError::Disconnected) => return Err(RecvTimeoutError::Disconnected),
            Err(TryRecvError::Empty) => {}
        }
        let queda = fin.saturating_duration_since(Instant::now());
        if queda.is_zero() {
            return Err(RecvTimeoutError::Timeout);
        }
        std::thread::sleep(queda.min(Duration::from_millis(5)));
    }
}

fn bucle(motor: &Motor, rx: Receiver<Orden>, estado: &Mutex<Estado>, medida: &Mutex<Medida>, abrir: &Abrir) {
    let mut cable: Option<Box<dyn Cable>> = None;
    let mut pintando: Option<(Envio, Dibujo)> = None;
    // Modo en el que ya está puesto el teclado.
    let mut dentro = None;
    // Lo último que tiene cada trozo del teclado.
    let mut puesto: [Option<Mensaje>; 6] = [None; 6];
    let mut n = 0;
    let mut reintento = Instant::now();
    let mut ultimo = Instant::now();
    let mut repaso = Instant::now();
    let poner = |e: Estado| *estado.lock().unwrap() = e;
    loop {
        // En reposo se queda dormido hasta que llegue una orden.
        let orden = match pintando {
            Some((e, _)) => esperar(&rx, ultimo + Duration::from_secs_f32(1.0 / e.fps.max(1) as f32)),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        if pintando.is_some() {
            suavizar(&mut medida.lock().unwrap().fps, 1.0 / ultimo.elapsed().as_secs_f32().max(0.001));
            // Un parón así es que el PC se ha suspendido: el teclado puede haber vuelto a lo suyo.
            if ultimo.elapsed() > Duration::from_secs(5) {
                dentro = None;
            }
        }
        ultimo = Instant::now();
        let mut fabrica = None;
        let mut foto = false;
        let mut salir = false;
        match orden {
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) | Ok(Orden::Conectar) => {}
            Ok(Orden::Pintar(e, d)) => {
                if pintando.map(|p| p.0) != Some(e) {
                    *medida.lock().unwrap() = Medida::default();
                }
                pintando = Some((e, d));
                reintento = Instant::now();
            }
            Ok(Orden::Foto(e)) => {
                pintando = Some((e, Dibujo::Mitades));
                dentro = None;
                foto = true;
            }
            Ok(Orden::Fabrica(f)) => {
                pintando = None;
                fabrica = Some(f);
            }
            Ok(Orden::Salir(f)) => {
                // Si no se ha tocado el teclado, se queda como estaba.
                fabrica = pintando.take().map(|_| f);
                salir = true;
            }
        }

        // Si se desenchufa mientras se pinta, se vuelve a buscar cada 2 segundos.
        if cable.is_none() && !salir {
            if pintando.is_some() && Instant::now() < reintento {
                continue;
            }
            dentro = None;
            match conectar(abrir) {
                Ok(c) => cable = Some(c),
                Err(e) => {
                    poner(Estado::Error(e));
                    reintento = Instant::now() + Duration::from_secs(2);
                    continue;
                }
            }
        }

        if let Some(c) = cable.as_mut() {
            let r = (|| {
                if let Some(f) = &fabrica {
                    dentro = None;
                    c.enviar(&f.mensaje())?;
                    std::thread::sleep(Duration::from_millis(30));
                }
                if let Some((e, dibujo)) = pintando {
                    let Envio { metodo, pausa, solo_cambios, velocidad, .. } = e;
                    n += 1;
                    if dentro != Some((metodo, velocidad)) {
                        for (m, ms) in katboard::entrar(&e) {
                            c.enviar(&m)?;
                            std::thread::sleep(Duration::from_millis(ms));
                        }
                        dentro = Some((metodo, velocidad));
                        puesto = [None; 6];
                    }
                    let leds = match dibujo {
                        Dibujo::Efectos => motor.leds(motor.colores_teclado()),
                        Dibujo::Punto | Dibujo::Mitades => motor.leds(motor.patron(dibujo, n)),
                        Dibujo::Todo(color) => [color; LEDS],
                        Dibujo::Grupo(g) => std::array::from_fn(|i| if g >> i & 1 == 1 { [255; 3] } else { [0; 3] }),
                        Dibujo::Led(n) => {
                            let mut l = [[0; 3]; LEDS];
                            l[(n as usize).min(LEDS - 1)] = [255; 3];
                            l
                        }
                    };
                    // Con luces quietas no se enviaría nada y no se notaría que se ha desenchufado.
                    if repaso.elapsed() > Duration::from_secs(2) {
                        repaso = Instant::now();
                        puesto[0] = None;
                    }
                    for (m, antes) in katboard::fotograma(metodo, &leds).iter().zip(&mut puesto) {
                        if solo_cambios && antes.as_ref() == Some(m) {
                            continue;
                        }
                        let t = Instant::now();
                        c.enviar(m)?;
                        suavizar(&mut medida.lock().unwrap().ms, t.elapsed().as_secs_f32() * 1000.0);
                        *antes = Some(*m);
                        if pausa > 0 {
                            std::thread::sleep(Duration::from_millis(pausa as u64));
                        }
                    }
                }
                Ok::<(), String>(())
            })();
            match r {
                Ok(()) => poner(match pintando {
                    Some((_, Dibujo::Efectos)) => Estado::EnDirecto,
                    Some((_, Dibujo::Led(n))) => Estado::Calibrando(n),
                    Some(_) => Estado::Probando,
                    None => Estado::Listo,
                }),
                Err(e) => {
                    cable = None;
                    // Si se había desenchufado en reposo, el efecto de fábrica aún se puede poner.
                    if let Some(c) = fabrica.as_ref().and_then(|f| {
                        let mut c = conectar(abrir).ok()?;
                        c.enviar(&f.mensaje()).ok()?;
                        Some(c)
                    }) {
                        cable = Some(c);
                        poner(Estado::Listo);
                        continue;
                    }
                    poner(Estado::Error(crate::tf!("se ha cortado la conexión con el teclado ({})", e)));
                }
            }
        }
        if foto {
            pintando = None;
        }
        if salir {
            return;
        }
    }
}

pub struct Salida {
    tx: Sender<Orden>,
    estado: Arc<Mutex<Estado>>,
    medida: Arc<Mutex<Medida>>,
    hilo: Option<std::thread::JoinHandle<()>>,
}

impl Salida {
    pub fn arrancar(motor: Arc<Motor>) -> Self {
        Self::con_cable(motor, Box::new(crate::hid::abrir_teclado))
    }

    fn con_cable(motor: Arc<Motor>, abrir: Box<Abrir>) -> Self {
        Self::con(move |rx, e, m| bucle(&motor, rx, &e, &m, &*abrir))
    }

    /// Con otro que haga el trabajo: en Linux, la ventana se lo encarga al servicio.
    pub fn con(quien: impl FnOnce(Receiver<Orden>, Arc<Mutex<Estado>>, Arc<Mutex<Medida>>) + Send + 'static) -> Self {
        let (tx, rx) = channel();
        let estado = Arc::new(Mutex::new(Estado::Desconectado));
        let medida = Arc::new(Mutex::new(Medida::default()));
        let (e, m) = (estado.clone(), medida.clone());
        let hilo = std::thread::spawn(move || quien(rx, e, m));
        Salida { tx, estado, medida, hilo: Some(hilo) }
    }

    /// Para seguir el estado desde otro hilo.
    #[cfg(not(windows))]
    pub fn a_la_vista(&self) -> (Arc<Mutex<Estado>>, Arc<Mutex<Medida>>) {
        (self.estado.clone(), self.medida.clone())
    }

    pub fn mandar(&self, o: Orden) {
        let _ = self.tx.send(o);
    }

    pub fn estado(&self) -> Estado {
        self.estado.lock().unwrap().clone()
    }

    pub fn medida(&self) -> Medida {
        *self.medida.lock().unwrap()
    }

    /// Deja el teclado con ese efecto de fábrica y termina.
    pub fn cerrar(&mut self, f: Fabrica) {
        self.mandar(Orden::Salir(f));
        if let Some(h) = self.hilo.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::katboard::Metodo;
    use crate::perfil::Perfil;

    const PERSONAL: Envio = Envio { solo_cambios: false, ..Envio::NORMAL };

    struct Falso {
        visto: Arc<Mutex<Vec<Mensaje>>>,
        respuesta: Option<Vec<u8>>,
    }
    impl Cable for Falso {
        fn enviar(&mut self, m: &Mensaje) -> Result<(), String> {
            self.visto.lock().unwrap().push(*m);
            Ok(())
        }
        fn recibir(&mut self, ms: i32) -> Result<Option<Vec<u8>>, String> {
            if self.respuesta.is_none() {
                std::thread::sleep(Duration::from_millis(ms as u64));
            }
            Ok(self.respuesta.clone())
        }
    }

    fn montar(respuesta: Option<Vec<u8>>) -> (Salida, Arc<Mutex<Vec<Mensaje>>>) {
        let visto = Arc::new(Mutex::new(vec![]));
        let v = visto.clone();
        let motor = Arc::new(Motor::new(Perfil::default().capas, katboard::leds_de_partida(), Lector::arrancar()));
        let abrir = move || Ok(Box::new(Falso { visto: v.clone(), respuesta: respuesta.clone() }) as Box<dyn Cable>);
        (Salida::con_cable(motor, Box::new(abrir)), visto)
    }

    /// Con luces fijas se sigue tocando el teclado de vez en cuando, para notar si se desenchufa.
    /// Difuminar no puede cambiar lo que está quieto, y en movimiento reparte la luz.
    #[test]
    fn el_difuminado_respeta_lo_quieto() {
        let m = Motor::new(Perfil::default().capas, katboard::leds_de_partida(), Lector::arrancar());
        assert_eq!(m.colores_teclado(), m.colores());
        let onda = Perfil::default().capas.into_iter().filter(|c| c.nombre == "Onda expansiva").collect();
        let m = Motor::new(onda, katboard::leds_de_partida(), Lector::arrancar());
        m.pulsar(35);
        std::thread::sleep(Duration::from_millis(150));
        let vivas = |c: Vec<Color>| c.iter().filter(|c| c[0] > 12).count();
        let (suaves, secas) = (vivas(m.colores_teclado()), vivas(m.colores()));
        assert!(suaves > secas, "{suaves} {secas}");
    }

    #[test]
    fn con_luces_quietas_hay_repaso() {
        let (mut s, visto) = montar(Some(katboard::preguntar_estado().to_vec()));
        s.mandar(Orden::Pintar(Envio::NORMAL, Dibujo::Todo([9, 9, 9])));
        std::thread::sleep(Duration::from_millis(800));
        let antes = visto.lock().unwrap().len();
        std::thread::sleep(Duration::from_millis(4500));
        let nuevos = visto.lock().unwrap().len() - antes;
        assert!((1..=3).contains(&nuevos), "{nuevos}");
        s.cerrar(Fabrica::default());
    }

    #[test]
    fn si_no_contesta_solo_se_le_ha_preguntado() {
        for r in [None, Some(vec![1, 2, 3, 4, 5, 6])] {
            let (mut s, visto) = montar(r);
            s.mandar(Orden::Pintar(Envio { metodo: Metodo::Directo, ..PERSONAL }, Dibujo::Efectos));
            std::thread::sleep(Duration::from_millis(2600));
            assert!(matches!(s.estado(), Estado::Error(_)));
            s.cerrar(Fabrica::default());
            assert!(visto.lock().unwrap().iter().all(|m| *m == katboard::preguntar_estado()));
        }
    }

    #[test]
    fn el_directo_sigue_el_orden_documentado() {
        let (mut s, visto) = montar(Some(vec![0xAA, 0x55, 0xCC, 0x33, 0x0E, 0, 0, 0]));
        s.mandar(Orden::Pintar(Envio { metodo: Metodo::Directo, ..PERSONAL }, Dibujo::Efectos));
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(s.estado(), Estado::EnDirecto);
        s.cerrar(Fabrica::default());
        let v = visto.lock().unwrap();
        assert_eq!(v[..9].iter().map(|m| m[4]).collect::<Vec<_>>(), [0x0E, 0x07, 0x09, 0xF0, 0xF1, 0xF2, 0xF3, 0xF4, 0xF5]);
        // W (led 55) en blanco y R (led 53) en rojo.
        let led = |n: usize| &v[3 + n / 18][5 + n % 18 * 3..8 + n % 18 * 3];
        assert_eq!(led(55), [254, 254, 254]);
        assert_eq!(led(53), [254, 0, 0]);
        // Al cerrar, lo último es el efecto de fábrica.
        assert_eq!(*v.last().unwrap(), Fabrica::default().mensaje());
        // Y nunca ha salido una orden que no sea de luces o de lectura.
        assert!(v.iter().all(|m| matches!(m[4], 0x07 | 0x09 | 0x0E | 0xF0..=0xF5)));
    }

    #[test]
    fn el_modo_personalizado_entra_una_vez_y_nunca_graba() {
        let (mut s, visto) = montar(Some(vec![0xAA, 0x55, 0xCC, 0x33, 0x0E, 0, 0, 0]));
        s.mandar(Orden::Pintar(PERSONAL, Dibujo::Todo([255, 0, 255])));
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(s.estado(), Estado::Probando);
        s.mandar(Orden::Pintar(PERSONAL, Dibujo::Led(20)));
        std::thread::sleep(Duration::from_millis(200));
        s.cerrar(Fabrica::default());
        let v = visto.lock().unwrap();
        assert_eq!(v[..5].iter().map(|m| m[4]).collect::<Vec<_>>(), [0x0E, 0x07, 0x07, 0x0B, 0xF6]);
        assert_eq!(v.iter().filter(|m| m[4] == 0x0B).count(), 1);
        assert!(v.iter().all(|m| matches!(m[4], 0x07 | 0x0B | 0x0E | 0xF6..=0xFB)));
    }

    #[test]
    fn va_al_ritmo_pedido_y_en_reposo_solo_manda_lo_que_cambia() {
        let ok = Some(vec![0xAA, 0x55, 0xCC, 0x33, 0x0E, 0, 0, 0]);
        let (mut s, visto) = montar(ok.clone());
        s.mandar(Orden::Pintar(Envio { fps: 40, ..PERSONAL }, Dibujo::Punto));
        std::thread::sleep(Duration::from_millis(1200));
        let fps = s.medida().fps;
        assert!((34.0..42.0).contains(&fps), "{fps} fps");
        s.cerrar(Fabrica::default());
        assert!(visto.lock().unwrap().len() > 6 * 34);

        let (mut s, visto) = montar(ok);
        s.mandar(Orden::Pintar(Envio { solo_cambios: true, ..PERSONAL }, Dibujo::Todo([9, 9, 9])));
        std::thread::sleep(Duration::from_millis(1000));
        s.cerrar(Fabrica::default());
        // Pregunta, 3 para entrar, un fotograma y el efecto de cierre.
        assert_eq!(visto.lock().unwrap().len(), 1 + 3 + 6 + 1);
    }

    #[test]
    fn la_foto_manda_un_solo_fotograma_y_calla() {
        let (mut s, visto) = montar(Some(vec![0xAA, 0x55, 0xCC, 0x33, 0x0E, 0, 0, 0]));
        s.mandar(Orden::Foto(Envio::NORMAL));
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(visto.lock().unwrap().len(), 1 + 3 + 6);
        // Al cerrar tampoco se toca: estropearía la prueba.
        s.cerrar(Fabrica::default());
        assert_eq!(visto.lock().unwrap().len(), 1 + 3 + 6);
    }
}
