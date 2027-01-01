#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg_attr(not(windows), allow(dead_code))]
mod admin;
mod bandeja;
mod efectos;
mod entorno;
mod entrada;
mod hid;
mod idioma;
mod katboard;
mod mando;
mod paginas;
mod patrones;
mod perfil;
mod raton;
#[cfg(not(windows))]
mod remoto;
mod salida;
#[cfg(not(windows))]
mod servicio;
mod teclado;
mod tema;

use efectos::{Capa, Color, Efecto, Mezcla};
use eframe::egui::{self, vec2, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind};
use patrones::Patron;
use hid::{Aviso, Dispositivo, Orden};
use idioma::t;
use katboard::{Envio, Fabrica, Metodo};
use paginas::{Apartado, Pagina};
use tema::*;
use perfil::Perfil;
use salida::{Dibujo, Estado, Motor, Salida};
use std::collections::BTreeSet;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{atomic::{AtomicBool, Ordering::Relaxed}, Arc};

struct App {
    motor: Arc<Motor>,
    salida: Salida,
    calibrado: Option<Calibrado>,
    prueba: Option<Prueba>,
    memoria: bool,
    buscador: Option<Buscador>,
    /// Esperando a que haga clic en el dibujo en la tecla que quiere buscar.
    elige_buscada: bool,
    /// Probando el refresco no documentado.
    rapida: bool,
    pagina: Pagina,
    apartado: Apartado,
    estado_raton: Option<mando::EstadoRaton>,
    /// Número del próximo mensaje al ratón.
    secuencia: u8,
    /// Botón del ratón que espera una tecla para su combinación.
    capturando: Option<usize>,
    macro_sel: usize,
    grabando: bool,
    /// Solo entonces llegan aquí las teclas; el resto del tiempo se descartan al momento.
    oyendo: Arc<AtomicBool>,
    ultimo_paso: Option<f64>,
    /// Pulsar y soltar de todas las teclas, para macros y combinaciones.
    crudas: Receiver<(u16, bool, f64)>,
    bandeja: Receiver<bandeja::Pedido>,
    /// Identificador de la ventana en el sistema, para el fondo de cristal.
    ventana: isize,
    /// Se abre sola al iniciar sesión.
    al_encender: bool,
    /// Si está instalado el servicio de Linux, y si guarda bien las teclas.
    acceso: hid::Acceso,
    /// La ventana está delante: solo entonces se miran las teclas en Linux.
    delante: Arc<AtomicBool>,
    /// Se abre con Windows como administrador, y esa copia no es igual que este programa.
    con_admin: bool,
    anticuada: bool,
    elevado: bool,
    /// Respuesta al permiso de administrador: qué se pidió y cómo fue.
    permiso: Option<Receiver<(bool, Result<(), String>)>>,
    /// Pedir confirmación antes de restablecer el ratón.
    seguro: bool,
    saliendo: bool,
    /// Ha arrancado escondida y todavía está colocada fuera de la pantalla.
    fuera: bool,
    /// La ventana no se ve: solo trabajan el envío al teclado y la escucha de teclas.
    escondida: bool,
    primer_dibujo: bool,
    /// Cuándo se tocó algo que falta por guardar.
    cambio: Option<f64>,
    visto: Perfil,
    fabrica: katboard::Fabrica,
    perfil: Perfil,
    guardado: Perfil,
    sel: usize,
    eligiendo: bool,
    /// Teclas recién pulsadas; solo le interesan al calibrado.
    nuevas: Receiver<usize>,
    ordenes: Sender<Orden>,
    avisos: Receiver<Aviso>,
    lista: Vec<Dispositivo>,
    raton: Option<&'static str>,
    enviando: bool,
    estado: String,
    ver_dispositivos: bool,
}

/// Calibrado a medias: qué led está encendido y lo que se lleva apuntado.
struct Calibrado {
    led: u8,
    leds: katboard::Leds,
    historia: Vec<(u8, Option<String>)>,
}

/// La prueba de luces guiada: averigua qué entiende este teclado.
struct Prueba {
    paso: usize,
    respuestas: Vec<String>,
    /// `None` mientras se escucha la tecla Fn.
    fn_oida: Option<Vec<String>>,
}

/// Busca el led de una tecla partiendo por la mitad los que quedan sin dueño.
struct Buscador {
    tecla: String,
    /// Los que aún pueden ser.
    quedan: Vec<u8>,
}

impl Buscador {
    /// La mitad que se enciende ahora, como mapa de bits.
    fn mitad(&self) -> &[u8] {
        &self.quedan[..self.quedan.len().div_ceil(2)]
    }
    fn contestar(&mut self, encendida: bool) {
        let n = self.mitad().len();
        if encendida {
            self.quedan.truncate(n);
        } else {
            self.quedan.drain(..n);
        }
    }
}

/// Apunta que esa tecla es esa luz. Si la tenía otra, se cambian: las dos estaban mal.
fn asignar(leds: &mut katboard::Leds, tecla: &str, led: u8) {
    let antes = leds.insert(tecla.into(), led);
    if let Some(otra) = leds.iter().find(|(k, &l)| l == led && *k != tecla).map(|(k, _)| k.clone()) {
        match antes {
            Some(l) => leds.insert(otra, l),
            None => leds.remove(&otra),
        };
    }
}

fn bits(leds: &[u8]) -> u128 {
    leds.iter().fold(0, |b, &l| b | 1 << l)
}

const PASOS: [(&str, &str); 3] = [
    ("Efecto de fábrica", "¿Se ha puesto todo el teclado en VERDE fijo?"),
    ("Directo (modo 22)", "¿Se ha puesto todo el teclado en AZUL?"),
    ("Personalizado (modo 24)", "¿Se ha puesto todo el teclado en MORADO?"),
];
const RESPUESTAS: [&str; 4] = ["Sí, todo", "Solo algunas teclas", "Cambia, pero no a ese color", "No cambia nada"];

fn c32(c: Color) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        tema::aplicar(&cc.egui_ctx);

        let (perfil, error) = Perfil::cargar();
        idioma::poner(perfil.idioma.as_deref());
        teclado::poner_forma(perfil.forma);
        let motor = Arc::new(Motor::new(perfil.capas.clone(), perfil.leds.clone(), entorno::Lector::arrancar()));
        {
            let mut e = motor.escena.lock().unwrap();
            e.suave = perfil.suave;
            e.al_cerrar = perfil.al_cerrar.clone().unwrap_or_default();
        }
        let (tx, nuevas) = std::sync::mpsc::channel();
        let (ctx, m) = (cc.egui_ctx.clone(), motor.clone());
        let (tx_cruda, crudas) = std::sync::mpsc::channel();
        let oyendo = Arc::new(AtomicBool::new(false));
        let oye = oyendo.clone();
        let bajadas = std::cell::RefCell::new(std::collections::HashSet::new());
        let al_pulsar = move |e: entrada::Evento| {
            // Al dejar una tecla apretada Windows la repite: solo interesa cuando cambia.
            let cambia = if e.pulsada { bajadas.borrow_mut().insert(e.scan) } else { bajadas.borrow_mut().remove(&e.scan) };
            let oye = oye.load(Relaxed);
            if cambia && oye {
                let _ = tx_cruda.send((e.scan, e.pulsada, m.ahora()));
            }
            if let Some(i) = m.tecla_fisica(e.scan, e.pulsada).filter(|_| oye) {
                let _ = tx.send(i);
                ctx.request_repaint();
            }
        };
        let delante = Arc::new(AtomicBool::new(false));
        #[cfg(windows)]
        entrada::escuchar(al_pulsar);
        // En Linux, las teclas de verdad solo las ve el servicio.
        #[cfg(not(windows))]
        entrada::en_la_ventana(al_pulsar, delante.clone());
        let (tx, pedidos) = std::sync::mpsc::channel();
        let ctx = cc.egui_ctx.clone();
        bandeja::poner(tx, move || ctx.request_repaint());
        let ventana = identificador(cc);
        bandeja::cristal(ventana, perfil.cristal);
        bandeja::vigilar(ventana);
        if bandeja::al_encender() {
            // Por si el programa ha cambiado de carpeta.
            let _ = bandeja::iniciar_al_encender(true);
        }
        #[cfg(not(windows))]
        if bandeja::en_el_menu() {
            let _ = bandeja::poner_en_el_menu(true);
        }
        let ctx = cc.egui_ctx.clone();
        let (salida, ordenes, avisos) = aparatos(motor.clone(), move || ctx.request_repaint());
        if perfil.directo {
            salida.mandar(salida::Orden::Pintar(perfil.envio, Dibujo::Efectos));
        }
        let _ = ordenes.send(Orden::Buscar);

        App {
            motor,
            salida,
            calibrado: None,
            prueba: None,
            memoria: false,
            buscador: None,
            elige_buscada: false,
            rapida: false,
            pagina: Pagina::Teclado,
            apartado: Apartado::Dpi,
            estado_raton: None,
            secuencia: 0,
            capturando: None,
            macro_sel: 0,
            grabando: false,
            oyendo,
            ultimo_paso: None,
            crudas,
            bandeja: pedidos,
            ventana,
            al_encender: bandeja::al_encender(),
            acceso: hid::Acceso::SinMirar,
            delante,
            con_admin: admin::activo(),
            anticuada: admin::anticuada(),
            elevado: admin::elevado(),
            permiso: None,
            seguro: false,
            saliendo: false,
            fuera: bandeja::arranca_oculta(),
            escondida: bandeja::arranca_oculta(),
            primer_dibujo: true,
            cambio: None,
            fabrica: perfil.al_cerrar.clone().unwrap_or_default(),
            sel: perfil.capas.len().saturating_sub(1),
            guardado: perfil.clone(),
            visto: perfil.clone(),
            perfil,
            eligiendo: false,
            nuevas,
            ordenes,
            avisos,
            lista: vec![],
            raton: None,
            enviando: false,
            estado: error.unwrap_or_default(),
            ver_dispositivos: false,
        }
    }

    fn ahora(&self) -> f64 {
        self.motor.ahora()
    }

    fn calibrar(&mut self) {
        self.eligiendo = false;
        self.calibrado = Some(Calibrado { led: 0, leds: Default::default(), historia: vec![] });
        self.pintar(Dibujo::Led(0));
    }

    fn pintar(&self, d: Dibujo) {
        self.salida.mandar(salida::Orden::Pintar(self.perfil.envio, d));
    }

    /// El efecto que se deja puesto cuando la app no pinta.
    fn al_parar(&self) -> Fabrica {
        self.perfil.al_cerrar.clone().unwrap_or_default()
    }

    /// Vuelve a lo normal después de calibrar o probar.
    fn reanudar(&self) {
        if self.perfil.directo {
            self.pintar(Dibujo::Efectos);
        } else {
            self.salida.mandar(salida::Orden::Fabrica(self.al_parar()));
        }
    }

    fn probar(&mut self, paso: usize) {
        self.eligiendo = false;
        self.calibrado = None;
        let p = self.prueba.get_or_insert(Prueba { paso, respuestas: vec![], fn_oida: None });
        p.paso = paso;
        match paso {
            0 => self.salida.mandar(salida::Orden::Fabrica(Fabrica { color: 1, ..Fabrica::default() })),
            1 => self.salida.mandar(salida::Orden::Pintar(Envio { metodo: Metodo::Directo, ..Envio::default() }, Dibujo::Todo([0, 0, 255]))),
            2 => self.salida.mandar(salida::Orden::Pintar(Envio::default(), Dibujo::Todo([255, 0, 255]))),
            _ => {
                let _ = self.ordenes.send(Orden::EscucharTeclado);
                // Se queda con el primer método que pinta algo.
                let pinta = |i: usize| p.respuestas.get(i).is_some_and(|r| r == RESPUESTAS[0] || r == RESPUESTAS[1]);
                let metodo = if pinta(1) { Some(Metodo::Directo) } else if pinta(2) { Some(Metodo::Personal) } else { None };
                for perfil in [&mut self.perfil, &mut self.guardado] {
                    perfil.envio = Envio { metodo: metodo.unwrap_or(Metodo::Personal), ..Envio::default() };
                    perfil.directo = metodo.is_some();
                }
                let _ = self.guardado.guardar();
                // Sin capas se vería todo apagado y parecería que no va.
                if self.perfil.capas.is_empty() {
                    self.perfil.capas = Perfil::default().capas;
                    self.sel = self.perfil.capas.len() - 1;
                }
                self.reanudar();
            }
        }
    }

    fn buscar_tecla(&mut self, tecla: &str) {
        self.eligiendo = false;
        self.elige_buscada = false;
        let b = Buscador { tecla: tecla.into(), quedan: (0..katboard::LEDS as u8).collect() };
        self.pintar(Dibujo::Grupo(bits(b.mitad())));
        self.buscador = Some(b);
    }

    fn pasos_buscador(&mut self, ui: &mut egui::Ui) {
        let Some(b) = self.buscador.as_mut() else { return };
        let nombre = self.motor.teclas.iter().find(|k| k.id == b.tecla).map_or(String::new(), |k| k.rotulo());
        let ultima = b.quedan.len() == 1;
        ui.label(RichText::new(tf!("¿Se enciende en tu teclado la tecla «{}»?", nombre)).color(ACENTO).size(18.0));
        ui.label(if ultima { t("Última comprobación.") } else { t("Es la marcada en amarillo en el dibujo. Fíjate solo en esa; da igual que se enciendan otras o ninguna.") });
        let mut respuesta = None;
        let mut cerrar = false;
        ui.horizontal(|ui| {
            if ui.button(t("Sí")).clicked() {
                respuesta = Some(true);
            }
            if ui.button(t("No")).clicked() {
                respuesta = Some(false);
            }
            cerrar = ui.button(t("Cancelar")).clicked();
            ui.label(RichText::new(tf!("Quedan {} candidatos", b.quedan.len())).color(TENUE));
        });
        if let Some(si) = respuesta {
            if ultima {
                if si {
                    let led = b.quedan[0];
                    for p in [&mut self.perfil, &mut self.guardado] {
                        asignar(&mut p.leds, &b.tecla, led);
                    }
                    let _ = self.guardado.guardar();
                    self.estado = tf!("Encontrada: «{}» es la luz {}.", nombre, led);
                } else {
                    self.estado = t("No la he encontrado. Prueba otra vez, contestando sin prisa.").into();
                }
                cerrar = true;
            } else {
                b.contestar(si);
                let d = Dibujo::Grupo(bits(b.mitad()));
                self.pintar(d);
            }
        }
        if cerrar {
            self.buscador = None;
            self.reanudar();
        }
    }

    fn probar_memoria(&mut self) {
        self.eligiendo = false;
        self.memoria = true;
        self.salida.mandar(salida::Orden::Foto(Envio::NORMAL));
    }

    fn pasos_memoria(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(t("El teclado debería estar mitad verde y mitad morado.")).color(ACENTO).size(18.0));
        ui.label(t("Desenchufa el cable del teclado, espera 5 segundos y vuelve a enchufarlo. ¿Cómo se enciende?"));
        let mut graba = None;
        let mut cerrar = false;
        ui.horizontal(|ui| {
            if ui.button(t("Verde y morado")).clicked() {
                graba = Some(true);
            }
            if ui.button(t("Apagado")).clicked() || ui.button(t("Con otro efecto")).clicked() {
                graba = Some(false);
            }
            cerrar = ui.button(t("Cancelar")).clicked();
        });
        if let Some(g) = graba {
            for p in [&mut self.perfil, &mut self.guardado] {
                p.graba = Some(g);
                p.directo &= !g;
            }
            let _ = self.guardado.guardar();
            self.estado = if g {
                t("Tu teclado graba lo que se le pinta. He parado el envío para no desgastarlo; avisa en la página del proyecto para buscar otra forma.").into()
            } else {
                t("Tu teclado no graba lo que se le pinta: puedes enviar efectos sin desgastarlo.").into()
            };
        }
        if graba.is_some() || cerrar {
            self.memoria = false;
            self.reanudar();
        }
    }

    fn pasos_prueba(&mut self, ui: &mut egui::Ui) {
        let Some(p) = self.prueba.as_ref() else { return };
        let paso = p.paso;
        let mut siguiente = None;
        let mut cerrar = false;
        if let Some((_, pregunta)) = PASOS.get(paso) {
            ui.label(RichText::new(tf!("Prueba {} de {}: {}", paso + 1, PASOS.len(), t(pregunta))).color(ACENTO).size(18.0));
            ui.label(t("Mira el teclado de verdad, no este dibujo. Espera un par de segundos antes de contestar."));
            ui.horizontal(|ui| {
                for r in RESPUESTAS {
                    if ui.button(t(r)).clicked() {
                        siguiente = Some(r);
                    }
                }
                cerrar = ui.button(t("Cancelar")).clicked();
            });
        } else if let Some(oido) = &p.fn_oida {
            let mut informe = tf!("NeoLuz {} · prueba de luces\n", env!("CARGO_PKG_VERSION"));
            for ((nombre, _), r) in PASOS.iter().zip(&p.respuestas) {
                informe += &format!("{}: {}\n", t(nombre), t(r));
            }
            informe += &format!("Fn: {}", if oido.is_empty() { t("no avisa").into() } else { oido.join(" | ") });
            let texto = if !self.perfil.directo {
                t("Ninguna de las dos formas de pintar ha funcionado. Copia el resultado y pégalo en una incidencia de GitHub.")
            } else if self.perfil.calibrado {
                t("¡Funciona! Ya se están enviando tus efectos.")
            } else {
                t("¡Funciona! Ya se están enviando tus efectos. Si salen en teclas cambiadas, calibra.")
            };
            ui.label(RichText::new(texto).color(ACENTO).size(18.0));
            ui.monospace(&informe);
            ui.horizontal(|ui| {
                if ui.add(boton_principal(t("Copiar resultado"))).clicked() {
                    ui.ctx().copy_text(informe);
                    self.estado = t("Resultado copiado al portapapeles.").into();
                }
                cerrar = ui.button(t("Cerrar")).clicked();
            });
        } else {
            ui.label(RichText::new(t("Por último, pulsa la tecla Fn varias veces…")).color(ACENTO).size(18.0));
            ui.label(t("Escucho 5 segundos por si el teclado avisa de ella."));
        }
        if let Estado::Error(e) = self.salida.estado() {
            ui.label(RichText::new(frase(&e)).color(ROJO));
        }
        if let Some(r) = siguiente {
            self.prueba.as_mut().unwrap().respuestas.push(r.into());
            self.probar(paso + 1);
        }
        if cerrar {
            self.prueba = None;
            self.reanudar();
        }
    }

    /// Apunta la tecla del led encendido (`None` = no se encendió ninguna) y pasa al siguiente.
    fn apuntar(&mut self, tecla: Option<usize>) {
        let Some(c) = self.calibrado.as_mut() else { return };
        let id = tecla.map(|i| self.motor.teclas[i].id.to_string());
        if let Some(id) = &id {
            if c.leds.contains_key(id) {
                self.estado = t("Esa tecla ya está apuntada. Pulsa «Atrás» si te has equivocado.").into();
                return;
            }
            c.leds.insert(id.clone(), c.led);
        }
        self.estado.clear();
        c.historia.push((c.led, id));
        c.led += 1;
        if c.led as usize == katboard::LEDS || c.leds.len() == self.motor.teclas.len() {
            let c = self.calibrado.take().unwrap();
            if c.leds.len() < perfil::MINIMO_CALIBRADO {
                self.estado = tf!("Solo has apuntado {} teclas, así que no guardo este calibrado.", c.leds.len());
                self.reanudar();
                return;
            }
            // Se guarda ya, sin arrastrar cambios de capas que aún no hayas querido guardar.
            for p in [&mut self.perfil, &mut self.guardado] {
                p.leds = c.leds.clone();
                p.calibrado = true;
                p.directo = true;
            }
            self.estado = match self.guardado.guardar() {
                Ok(_) => tf!("Calibrado guardado: {} teclas.", c.leds.len()),
                Err(e) => tf!("Calibrado hecho, pero no lo he podido guardar: {}.", e),
            };
            self.pintar(Dibujo::Efectos);
        } else {
            let led = c.led;
            self.pintar(Dibujo::Led(led));
        }
    }

    fn calibrado_atras(&mut self) {
        let Some(c) = self.calibrado.as_mut() else { return };
        if let Some((led, id)) = c.historia.pop() {
            if let Some(id) = id {
                c.leds.remove(&id);
            }
            c.led = led;
            self.pintar(Dibujo::Led(led));
        }
    }

    fn tecla_cruda(&mut self, scan: u16, pulsada: bool, t: f64) {
        let Some(hid) = mando::a_hid(scan) else { return };
        if let Some(b) = self.capturando.filter(|_| pulsada) {
            let i = self.perfil.raton_sel;
            if let mando::Accion::Combo { tecla, .. } = &mut self.perfil.ratones[i].botones[b] {
                *tecla = hid;
            }
            self.capturando = None;
        } else if self.grabando {
            if let Some(m) = self.perfil.macros.get_mut(self.macro_sel).filter(|m| m.pasos.len() < mando::PASOS_MAX) {
                let espera = self.ultimo_paso.map_or(0.0, |u| (t - u) * 1000.0).clamp(0.0, 4095.0) as u16;
                m.pasos.push(mando::Paso { tecla: hid, pulsar: pulsada, espera });
                self.ultimo_paso = Some(t);
            }
        }
    }

    /// Guarda solo, un segundo después del último cambio.
    fn autoguardar(&mut self) {
        let t = self.ahora();
        if self.perfil != self.visto {
            self.visto = self.perfil.clone();
            self.cambio = Some(t);
        }
        if self.cambio.is_some_and(|c| t - c > 1.0) {
            self.guardar();
        }
    }

    fn guardar(&mut self) {
        self.cambio = None;
        if self.perfil != self.guardado {
            match self.perfil.guardar() {
                Ok(_) => self.guardado = self.perfil.clone(),
                Err(e) => self.estado = tf!("No he podido guardar: {}.", e),
            }
        }
    }

    fn recibir(&mut self) {
        while let Ok(i) = self.nuevas.try_recv() {
            if matches!(self.salida.estado(), Estado::Calibrando(_)) {
                self.apuntar(Some(i));
            }
        }
        while let Ok((scan, pulsada, t)) = self.crudas.try_recv() {
            self.tecla_cruda(scan, pulsada, t);
        }
        while let Ok(a) = self.avisos.try_recv() {
            match a {
                Aviso::Dispositivos { lista, raton, estado, acceso } => {
                    self.lista = lista;
                    self.acceso = acceso;
                    self.raton = raton;
                    self.estado_raton = estado;
                }
                Aviso::Escuchado(o) => {
                    if let Some(p) = self.prueba.as_mut() {
                        p.fn_oida = Some(o);
                    }
                }
                Aviso::Raton(que, r) => {
                    self.enviando = false;
                    self.estado = match r {
                        Ok(()) => tf!("Listo: el ratón ha aceptado {}.", que),
                        Err(e) => tf!("No he podido enviar {} al ratón: {}", que, frase(&e)),
                    };
                    let _ = self.ordenes.send(Orden::Buscar);
                }
            }
        }
        // El volumen y la pantalla solo se leen si alguna capa los necesita.
        self.pedir_entorno(true);
        let mut e = self.motor.escena.lock().unwrap();
        e.capas.clone_from(&self.perfil.capas);
        e.leds.clone_from(&self.perfil.leds);
        e.suave = self.perfil.suave;
        e.al_cerrar = self.perfil.al_cerrar.clone().unwrap_or_default();
    }

    /// Pide permiso en un hilo aparte: mientras el sistema pregunta, la ventana no se congela.
    fn pedir_admin(&mut self, si: bool, ctx: &egui::Context) {
        self.guardar();
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send((si, admin::pedir(si)));
            ctx.request_repaint();
        });
        self.permiso = Some(rx);
        self.estado = t("El sistema te va a pedir permiso…").into();
    }

    fn respuesta_admin(&mut self) {
        let Some((si, r)) = self.permiso.as_ref().and_then(|p| p.try_recv().ok()) else { return };
        self.permiso = None;
        self.con_admin = admin::activo();
        self.anticuada = admin::anticuada();
        self.al_encender = bandeja::al_encender();
        if r.is_ok() && cfg!(not(windows)) {
            self.salida.mandar(salida::Orden::Conectar);
            let _ = self.ordenes.send(Orden::Buscar);
        }
        self.estado = match r {
            Ok(()) if cfg!(not(windows)) && si => t("Servicio instalado.").into(),
            Ok(()) if cfg!(not(windows)) => t("Servicio quitado.").into(),
            Ok(()) if si => t("Listo: se abrirá como administrador sin preguntar.").into(),
            Ok(()) => t("Quitado: ya no se abre al encender el PC. Esta ventana sigue hasta que la cierres.").into(),
            Err(e) => tf!("No he podido cambiarlo: {}.", e),
        };
    }

    fn pedir_entorno(&self, a_la_vista: bool) {
        let usa = |f: fn(&Efecto) -> bool| (a_la_vista || self.perfil.directo) && self.perfil.capas.iter().any(|c| c.activa && f(&c.efecto));
        self.motor.entorno.pedir(usa(|e| matches!(e, Efecto::Audio { .. })), usa(|e| matches!(e, Efecto::Pantalla { .. })));
    }

    /// Lo que se enviaría al ratón, con el color ya resuelto si va a juego con el teclado.
    fn luz_raton(&self) -> raton::LuzRaton {
        let mut l = self.perfil.raton.clone();
        if l.igual_que_teclado {
            let base = self.perfil.capas.iter().filter(|c| c.activa).find_map(|c| match c.efecto {
                Efecto::Fijo { color } => Some(color),
                _ => None,
            });
            l.color = base.unwrap_or(l.color);
        }
        l
    }

    fn panel_capas(&mut self, ui: &mut egui::Ui) {
        ui.heading(t("Capas"));
        ui.label(RichText::new(t("La de arriba tapa a las de abajo.")).color(TENUE).small());
        let mut mover: Option<(usize, usize)> = None;
        for i in (0..self.perfil.capas.len()).rev() {
            let n = self.perfil.capas.len();
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.perfil.capas[i].activa, "").on_hover_text(t("Encender o apagar la capa"));
                let nombre = self.perfil.capas[i].nombre.clone();
                let r = ui.add_sized([134.0, 30.0], egui::Button::selectable(self.sel == i, nombre).truncate());
                if r.clicked() {
                    self.sel = i;
                    self.eligiendo = false;
                }
                if boton_flecha(ui, i + 1 < n, vec2(0.0, -1.0)).on_hover_text(t("Subir")).clicked() {
                    mover = Some((i, i + 1));
                }
                if boton_flecha(ui, i > 0, vec2(0.0, 1.0)).on_hover_text(t("Bajar")).clicked() {
                    mover = Some((i, i - 1));
                }
            });
        }
        if let Some((a, b)) = mover {
            self.perfil.capas.swap(a, b);
            self.sel = b;
        }
        ui.add_space(4.0);
        ui.menu_button(t("+ Añadir capa"), |ui| {
            ui.set_min_width(170.0);
            let mut nueva = None;
            ui.menu_button(t("Básicos y de Synapse"), |ui| nueva = nueva.take().or(lista_efectos(ui, efectos_synapse())));
            ui.menu_button(t("Del Katboard Neo"), |ui| nueva = nueva.take().or(lista_efectos(ui, efectos_katboard())));
            if let Some((nombre, efecto)) = nueva {
                self.perfil.capas.push(Capa {
                    nombre: nombre.into(),
                    activa: true,
                    opacidad: 1.0,
                    mezcla: Mezcla::Normal,
                    teclas: None,
                    efecto,
                });
                self.sel = self.perfil.capas.len() - 1;
                self.eligiendo = false;
                ui.close();
            }
        });
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.add_space(6.0);
            if ui.button(t("Volver al perfil inicial")).on_hover_text(t("Rojo, WASD blanco, tecla pulsada y onda")).clicked() {
                // Lo que depende del teclado, como el calibrado, no se toca.
                self.perfil.capas = Perfil::default().capas;
                self.perfil.raton = Default::default();
                self.sel = self.perfil.capas.len() - 1;
                self.eligiendo = false;
            }
        });
    }

    fn panel_ajustes(&mut self, ui: &mut egui::Ui) {
        ui.heading(t("Ajustes de la capa"));
        let mut borrar = false;
        let sel = self.sel;
        if let Some(c) = self.perfil.capas.get_mut(sel) {
            ui.add(egui::TextEdit::singleline(&mut c.nombre).desired_width(200.0));
            ajustes_efecto(ui, &mut c.efecto);
            ui.separator();
            fila(ui, t("Opacidad"), |ui| ui.add(egui::Slider::new(&mut c.opacidad, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0} %", v * 100.0)).custom_parser(|s| s.trim_end_matches('%').trim().parse::<f64>().ok().map(|v| v / 100.0))));
            fila(ui, t("Mezcla"), |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut c.mezcla, Mezcla::Normal, t("Tapar"));
                    ui.selectable_value(&mut c.mezcla, Mezcla::Aclarar, t("Sumar luz"));
                })
                .response
            });
            fila(ui, t("Se aplica a"), |ui| {
                ui.horizontal(|ui| {
                    if ui.selectable_label(c.teclas.is_none(), t("Todo")).clicked() {
                        c.teclas = None;
                        self.eligiendo = false;
                    }
                    if ui.selectable_label(c.teclas.is_some(), t("Teclas elegidas")).clicked() {
                        c.teclas.get_or_insert_with(BTreeSet::new);
                        self.eligiendo = true;
                    }
                })
                .response
            });
            if c.teclas.is_some() {
                ui.checkbox(&mut self.eligiendo, t("Elegir teclas haciendo clic"));
                ui.menu_button(t("Selección rápida"), |ui| {
                    for (nombre, ids) in SELECCIONES {
                        if ui.button(t(nombre)).clicked() {
                            c.teclas = Some(ids.iter().map(|s| s.to_string()).collect());
                        }
                    }
                });
            }
            ui.separator();
            borrar = ui.button(t("Borrar capa")).clicked();
        } else {
            ui.label(RichText::new(t("Elige o añade una capa.")).color(TENUE));
        }
        if borrar {
            self.perfil.capas.remove(sel);
            self.sel = sel.saturating_sub(1);
            self.eligiendo = false;
        }
    }

    fn dibujar_teclado(&mut self, ui: &mut egui::Ui) {
        let mut colores = self.motor.colores();
        if self.buscador.is_some() {
            colores.fill([52, 55, 62]);
        }
        if let Some(c) = &self.calibrado {
            for (k, color) in self.motor.teclas.iter().zip(&mut colores) {
                *color = if c.leds.contains_key(k.id) { [60, 150, 80] } else { [52, 55, 62] };
            }
        }
        let u = ((ui.available_width() - 28.0) / teclado::ANCHO).clamp(20.0, 62.0);
        let (caja, _) = ui.allocate_exact_size(vec2(teclado::ANCHO * u + 28.0, teclado::ALTO * u + 28.0), Sense::hover());
        let p = ui.painter().clone();
        p.rect(caja, 20.0, blanco(16), Stroke::new(1.0, blanco(30)), StrokeKind::Inside);
        reflejo(&p, caja, 20.0);
        let origen = caja.min + vec2(14.0, 14.0);
        let elegidas = if self.eligiendo { self.perfil.capas.get(self.sel).and_then(|c| c.teclas.clone()) } else { None };
        let mut clic = None;
        for (i, k) in self.motor.teclas.iter().enumerate() {
            let hueco = u * 0.055;
            let r = Rect::from_min_size(origen + vec2(k.x * u, k.y * u), vec2(k.w * u, u)).shrink(hueco);
            let c = colores[i];
            paginas::tecla_cristal(&p, r, c32(c));
            let luz = 0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32;
            let tinta = if luz > 140.0 { Color32::from_rgb(20, 20, 24) } else { Color32::WHITE };
            let rotulo = k.rotulo();
            let tam = if rotulo.chars().count() > 1 { u * 0.23 } else { u * 0.34 };
            if k.id == "INTRO" && teclado::forma() == teclado::Forma::Iso {
                // La parte de arriba del Intro alto de las ISO.
                let arriba = Rect::from_min_max(origen + vec2(13.5 * u, u), origen + vec2(15.0 * u, 2.0 * u)).shrink(hueco);
                p.rect_filled(arriba, 6.0, c32(c));
                p.rect_filled(Rect::from_min_max(Pos2::new(r.left(), arriba.center().y), r.right_center()), 0.0, c32(c));
            }
            match k.id {
                "ARRIBA" => flecha(&p, r.center(), vec2(0.0, -1.0), u * 0.12, tinta),
                "ABAJO" => flecha(&p, r.center(), vec2(0.0, 1.0), u * 0.12, tinta),
                "IZQUIERDA" => flecha(&p, r.center(), vec2(-1.0, 0.0), u * 0.12, tinta),
                "DERECHA" => flecha(&p, r.center(), vec2(1.0, 0.0), u * 0.12, tinta),
                _ => {
                    p.text(r.center(), Align2::CENTER_CENTER, rotulo, FontId::proportional(tam), tinta);
                }
            }
            if elegidas.as_ref().is_some_and(|s| s.contains(k.id)) || self.buscador.as_ref().is_some_and(|b| b.tecla == k.id) {
                p.rect_stroke(r, 8.0, Stroke::new(3.0, ACENTO), StrokeKind::Inside);
            }
            let resp = ui.interact(r, ui.scope_id().with(k.id), Sense::click());
            if resp.contains_pointer() && ui.input(|i| i.pointer.primary_pressed()) {
                clic = Some(i);
            }
        }
        if let Some(i) = clic {
            if self.calibrado.is_some() {
                self.apuntar(Some(i));
            } else if self.elige_buscada {
                self.buscar_tecla(self.motor.teclas[i].id);
            } else if self.eligiendo {
                let id = self.motor.teclas[i].id.to_string();
                if let Some(s) = self.perfil.capas.get_mut(self.sel).and_then(|c| c.teclas.as_mut()) {
                    if !s.remove(&id) {
                        s.insert(id);
                    }
                }
            } else {
                self.motor.pulsar(i);
            }
        }
        if self.calibrado.is_some() {
            self.pasos_calibrado(ui);
            return;
        }
        if self.prueba.is_some() {
            self.pasos_prueba(ui);
            return;
        }
        if self.rapida {
            self.pasos_rapida(ui);
            return;
        }
        if self.buscador.is_some() {
            self.pasos_buscador(ui);
            return;
        }
        if self.elige_buscada {
            ui.label(RichText::new(t("Haz clic en el dibujo en la tecla que no se enciende.")).color(ACENTO).size(18.0));
            ui.label(t("Si sale mal o te equivocas, puedes repetirlo las veces que quieras."));
            if ui.button(t("Cancelar")).clicked() {
                self.elige_buscada = false;
            }
            return;
        }
        if self.memoria {
            self.pasos_memoria(ui);
            return;
        }
        let texto = if self.perfil.capas.is_empty() {
            t("No hay ninguna capa, así que todo está apagado. Añade una o pulsa «Volver al perfil inicial».")
        } else if self.eligiendo {
            t("Haz clic en las teclas para meterlas o sacarlas de la capa.")
        } else {
            t("Escribe con tu teclado o haz clic en una tecla para ver los efectos.")
        };
        ui.label(RichText::new(texto).color(TENUE));
        ui.add_space(8.0);
        self.barra_teclado(ui);
    }

    fn pasos_calibrado(&mut self, ui: &mut egui::Ui) {
        let (led, hechas) = self.calibrado.as_ref().map(|c| (c.led, c.leds.len())).unwrap_or_default();
        ui.label(RichText::new(t("¿Qué tecla se ha encendido en tu teclado?")).color(ACENTO).size(18.0));
        ui.label(t("Púlsala, o haz clic en ella aquí arriba (Fn solo así, porque no avisa al PC). Si no se ha encendido ninguna, usa el botón."));
        ui.horizontal(|ui| {
            if ui.button(t("No se enciende ninguna")).clicked() {
                self.apuntar(None);
            }
            if ui.add_enabled(led > 0, egui::Button::new(t("Atrás"))).clicked() {
                self.calibrado_atras();
            }
            if ui.button(t("Cancelar")).clicked() {
                self.calibrado = None;
                self.reanudar();
            }
            ui.label(RichText::new(tf!("Luz {} de {} · {} teclas apuntadas", led + 1, katboard::LEDS, hechas)).color(TENUE));
        });
        if let Estado::Error(e) = self.salida.estado() {
            ui.label(RichText::new(frase(&e)).color(ROJO));
        }
    }

    fn barra_teclado(&mut self, ui: &mut egui::Ui) {
        let estado = self.salida.estado();
        let (texto, color) = match &estado {
            Estado::Desconectado => (t("Sin conectar. Los efectos solo se ven aquí.").into(), TENUE),
            Estado::Listo => (t("Conectado: habla el protocolo que esperaba.").into(), VERDE),
            // En Linux el servicio no cuenta a cuántos va: variaría al escribir.
            Estado::EnDirecto if self.salida.medida().fps == 0.0 => (t("Enviando los efectos al teclado.").into(), VERDE),
            Estado::EnDirecto => (tf!("Enviando los efectos al teclado a {} fps.", self.salida.medida().fps.round()), VERDE),
            Estado::Probando => (t("Probando las luces.").into(), ACENTO),
            Estado::Calibrando(_) => (t("Calibrando.").into(), ACENTO),
            Estado::Error(e) => (frase(e), ROJO),
        };
        ui.horizontal_wrapped(|ui| {
            ui.heading(t("Teclado"));
            punto(ui, color);
            ui.label(RichText::new(texto).color(color));
        });
        ui.horizontal_wrapped(|ui| match estado {
            // Sin servicio no hay a qué conectarse: debajo sale el botón para instalarlo.
            Estado::Desconectado | Estado::Error(_) if matches!(self.acceso, hid::Acceso::FaltaServicio | hid::Acceso::Anticuado) => {}
            Estado::Desconectado | Estado::Error(_) => {
                if ui.add(boton_principal(t("Conectar teclado"))).on_hover_text(t("Primero le hace una consulta de solo lectura. Si no contesta como esperamos, no le envía nada más.")).clicked() {
                    self.salida.mandar(salida::Orden::Conectar);
                    let _ = self.ordenes.send(Orden::Buscar);
                }
            }
            _ => {
                let puede = self.perfil.graba != Some(true);
                if ui.add_enabled_ui(puede, |ui| interruptor(ui, &mut self.perfil.directo, t("Enviar los efectos al teclado"))).inner.changed() {
                    self.reanudar();
                }
                if self.perfil.graba.is_none() {
                    if ui.add(boton_principal(t("Prueba de memoria"))).on_hover_text(t("Comprueba que enviar efectos no desgasta el teclado.")).clicked() {
                        self.probar_memoria();
                    }
                }
            }
        });
        self.zona_servicio(ui, false);
    }

    /// El servicio de Linux: instalarlo si falta y, en Ajustes, comprobar que guarda las teclas.
    fn zona_servicio(&mut self, ui: &mut egui::Ui, todo: bool) {
        use hid::Acceso as A;
        let (texto, boton) = match self.acceso {
            A::SinMirar => (t("Enchufa el Katboard para comprobar quién puede leer sus teclas."), None),
            A::FaltaServicio => (t("Linux no deja que un programa normal use el teclado por USB. NeoLuz instala un servicio pequeño que es el único que puede hacerlo: lee las teclas, calcula los efectos y pinta las luces. No tiene internet ni acceso a tus archivos, y ni esta ventana ni tus otros programas reciben lo que escribes a través de él. Te pedirá tu contraseña."), Some(t("Instalar el servicio"))),
            A::Anticuado => (t("El servicio instalado no es el de esta versión de NeoLuz. Te pedirá tu contraseña."), Some(t("Actualizar el servicio"))),
            A::TeclasAbiertas => (t("Otros programas todavía pueden leer el Katboard. Desenchufa el teclado, vuelve a enchufarlo y pulsa «Comprobar otra vez». Si sigue igual, lo permite otra regla de tu sistema."), None),
            A::Bien => (t("Comprobado: tus programas no pueden leer el Katboard por USB. Solo puede el servicio de NeoLuz, que no tiene internet ni acceso a tus archivos."), None),
        };
        if !todo && matches!(self.acceso, A::Bien | A::SinMirar) || cfg!(windows) {
            return;
        }
        if self.acceso == A::TeclasAbiertas {
            ui.label(RichText::new(texto).color(ACENTO));
        } else {
            nota(ui, texto);
        }
        let libre = self.permiso.is_none();
        ui.horizontal(|ui| match boton {
            Some(b) => {
                if ui.add_enabled(libre, boton_principal(b)).clicked() {
                    self.pedir_admin(true, &ui.ctx().clone());
                }
            }
            None => {
                if ui.button(t("Comprobar otra vez")).clicked() {
                    let _ = self.ordenes.send(Orden::Buscar);
                }
                if todo && ui.add_enabled(libre, egui::Button::new(t("Quitar el servicio"))).clicked() {
                    self.pedir_admin(false, &ui.ctx().clone());
                }
            }
        });
    }

    /// Los 20 efectos que hace el propio teclado, sin la app.
    fn efectos_fabrica(&mut self, ui: &mut egui::Ui) {
        {
            ui.heading(t("Efectos de fábrica"));
            nota(ui, t("Los hace el teclado solo, aunque cierres NeoLuz."));
            let f = &mut self.fabrica;
            fila(ui, t("Efecto"), |ui| {
                egui::ComboBox::from_id_salt("modo_fabrica").selected_text(t(katboard::MODOS[f.modo.min(19) as usize])).width(230.0).height(420.0).show_ui(ui, |ui| {
                    for (i, n) in katboard::MODOS.iter().enumerate() {
                        ui.selectable_value(&mut f.modo, i as u8, t(n));
                    }
                }).response
            });
            fila(ui, t("Color"), |ui| {
                egui::ComboBox::from_id_salt("color_fabrica").selected_text(t(katboard::COLORES[f.color.min(7) as usize])).show_ui(ui, |ui| {
                    for (i, n) in katboard::COLORES.iter().enumerate() {
                        ui.selectable_value(&mut f.color, i as u8, t(n));
                    }
                }).response
            });
            fila(ui, t("Brillo"), |ui| ui.add(egui::Slider::new(&mut f.brillo, 1..=5)));
            fila(ui, t("Velocidad"), |ui| ui.add(egui::Slider::new(&mut f.velocidad, 1..=5)));
            fila(ui, t("Sentido"), |ui| ui.checkbox(&mut f.inverso, t("Al revés")));
            let listo = !matches!(self.salida.estado(), Estado::Desconectado | Estado::Error(_));
            if ui.horizontal(|ui| ui.add_enabled(listo, boton_principal(t("Ponerlo ahora")))).inner.clicked() {
                self.perfil.directo = false;
                self.salida.mandar(salida::Orden::Fabrica(self.fabrica.clone()));
            }
            let mut dejar = self.perfil.al_cerrar.is_some();
            interruptor(ui, &mut dejar, t("Dejarlo puesto al salir de NeoLuz"));
            nota(ui, t("Si no, al salir se queda en rojo fijo."));
            self.perfil.al_cerrar = dejar.then(|| self.fabrica.clone());
        }
    }

    fn zona_raton(&mut self, ui: &mut egui::Ui) {
        ui.heading(t("Luz del ratón"));
        let luz = self.luz_raton();
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(130.0, 210.0), Sense::hover());
            dibujar_raton(ui, r, &luz, self.ahora());
            ui.add_space(10.0);
            ui.vertical(|ui| {
                let l = &mut self.perfil.raton;
                fila(ui, t("Efecto"), |ui| {
                    egui::ComboBox::from_id_salt("modo_raton")
                        .selected_text(t(l.datos_modo().nombre))
                        .width(190.0)
                        .show_ui(ui, |ui| {
                            for m in &raton::MODOS {
                                ui.selectable_value(&mut l.modo, m.id, t(m.nombre));
                            }
                        })
                        .response
                });
                let m = l.datos_modo();
                if m.color {
                    fila(ui, t("Color"), |ui| {
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut l.igual_que_teclado, t("Igual que la base del teclado"));
                            if !l.igual_que_teclado {
                                ui.color_edit_button_srgb(&mut l.color);
                            }
                        })
                        .response
                    });
                }
                if m.brillo {
                    fila(ui, t("Brillo"), |ui| ui.add(egui::Slider::new(&mut l.brillo, 1..=4)));
                }
                if m.velocidad {
                    fila(ui, t("Velocidad"), |ui| ui.add(egui::Slider::new(&mut l.velocidad, 1..=3)));
                }
                if m.direccion {
                    fila(ui, t("Sentido"), |ui| ui.checkbox(&mut l.inverso, t("Al revés")));
                }
                ui.horizontal(|ui| {
                    let b = boton_principal(t("Aplicar al ratón"));
                    if ui.add_enabled(self.raton.is_some() && !self.enviando, b).clicked() {
                        self.enviando = true;
                        self.estado = t("Enviando la luz al ratón…").into();
                        let _ = self.ordenes.send(Orden::LuzRaton(luz.clone()));
                    }
                });
            });
        });
    }

    fn ventana_dispositivos(&mut self, ctx: &egui::Context) {
        let mut abierta = self.ver_dispositivos;
        egui::Window::new(t("Dispositivos USB")).open(&mut abierta).default_width(680.0).default_height(420.0).show(ctx, |ui| {
            ui.label(t("Solo se lee cómo se presenta cada dispositivo. No incluye números de serie."));
            if self.lista.iter().any(|d| d.es_via()) {
                ui.label(RichText::new(t("Hay un dispositivo compatible con VIA.")).color(ACENTO));
            }
            ui.horizontal(|ui| {
                if ui.button(t("Copiar diagnóstico")).clicked() {
                    let texto = self.lista.iter().map(Dispositivo::linea).collect::<Vec<_>>().join("\n");
                    ui.ctx().copy_text(format!("NeoLuz {}\n{texto}", env!("CARGO_PKG_VERSION")));
                    self.estado = t("Diagnóstico copiado al portapapeles.").into();
                }
                if ui.button(t("Actualizar")).clicked() {
                    let _ = self.ordenes.send(Orden::Buscar);
                }
            });
            ui.separator();
            egui::ScrollArea::both().show(ui, |ui| {
                if self.lista.is_empty() {
                    ui.label(RichText::new(t("No hay nada que mostrar.")).color(TENUE));
                }
                for d in &self.lista {
                    let s = d.linea();
                    ui.monospace(s.lines().next().unwrap_or(""));
                }
            });
        });
        self.ver_dispositivos = abierta;
    }
}

/// El número que da el sistema a la ventana, para pedirle el fondo de cristal.
fn identificador(cc: &eframe::CreationContext<'_>) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        Ok(RawWindowHandle::Xlib(h)) => h.window as isize,
        Ok(RawWindowHandle::Xcb(h)) => h.window.get() as isize,
        _ => 0,
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    /// Se llama también con la ventana escondida.
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        use egui::ViewportCommand as V;
        while let Ok(p) = self.bandeja.try_recv() {
            match p {
                bandeja::Pedido::Mostrar => {
                    self.escondida = false;
                    ctx.request_repaint();
                    if std::mem::take(&mut self.fuera) {
                        let hueco = ctx.input(|i| Some((i.viewport().monitor_size? - i.viewport().outer_rect?.size()) / 2.0));
                        let p = hueco.unwrap_or(vec2(80.0, 60.0)).max(vec2(0.0, 0.0));
                        ctx.send_viewport_cmd(V::OuterPosition(p.to_pos2()));
                    }
                    ctx.send_viewport_cmd(V::Visible(true));
                    ctx.send_viewport_cmd(V::Minimized(false));
                    ctx.send_viewport_cmd(V::Focus);
                }
                bandeja::Pedido::Alternar => {
                    if self.perfil.graba != Some(true) {
                        self.perfil.directo = !self.perfil.directo;
                        self.reanudar();
                        self.pedir_entorno(!self.escondida);
                        self.guardar();
                    }
                }
                bandeja::Pedido::Salir => {
                    self.saliendo = true;
                    ctx.send_viewport_cmd(V::Close);
                }
            }
        }
        if std::mem::take(&mut self.primer_dibujo) && self.escondida {
            ctx.send_viewport_cmd(V::Visible(false));
            self.pedir_entorno(false);
        }
        if ctx.input(|i| i.viewport().close_requested()) && self.perfil.segundo_plano && !self.saliendo {
            self.guardar();
            ctx.send_viewport_cmd(V::CancelClose);
            ctx.send_viewport_cmd(V::Visible(false));
            self.escondida = true;
            self.pedir_entorno(false);
            self.oyendo.store(false, Relaxed);
            self.delante.store(false, Relaxed);
            self.grabando = false;
            self.capturando = None;
            return;
        }
        // Al irse a otra ventana se deja de grabar: lo que escribas allí no es para la macro.
        let foco = ctx.input(|i| i.focused);
        self.delante.store(foco && !self.escondida, Relaxed);
        if !foco || self.pagina != Pagina::Raton || self.apartado != Apartado::Macros {
            self.grabando = false;
        }
        if !foco || self.pagina != Pagina::Raton || self.apartado != Apartado::Botones {
            self.capturando = None;
        }
        self.oyendo.store(foco && (self.grabando || self.capturando.is_some() || self.calibrado.is_some()), Relaxed);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        if self.escondida {
            // La biblioteca la seguiría dibujando sin que nadie la vea.
            return;
        }
        // Para probar la recuperación sin tener que romper el driver.
        #[cfg(debug_assertions)]
        if std::env::var_os("NEOLUZ_EN_BLANCO").is_some() && !admin::tiene(admin::RECUPERADA) {
            ui.painter().rect_filled(ui.ctx().viewport_rect(), 0.0, Color32::WHITE);
            return;
        }
        let ctx = ui.ctx().clone();
        self.recibir();
        self.respuesta_admin();
        self.autoguardar();

        let base = self.luz_raton().color;
        fondo(ui, [c32(base), c32(base)], self.perfil.cristal && self.ventana != 0);

        egui::Panel::top("arriba").show_separator_line(false).frame(egui::Frame::new().inner_margin(egui::Margin { left: 20, right: 20, top: 14, bottom: 8 })).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("NeoLuz").font(titulo(24.0)));
                ui.add_space(14.0);
                pestanas(ui, &mut self.pagina, &[(Pagina::Teclado, t("Teclado")), (Pagina::Raton, t("Ratón")), (Pagina::Ajustes, t("Ajustes"))]);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(&self.estado).color(TENUE)).truncate());
                });
            });
        });
        match self.pagina {
            Pagina::Teclado => self.pagina_teclado(ui),
            Pagina::Raton => self.pagina_raton(ui),
            Pagina::Ajustes => self.pagina_ajustes(ui),
        }
        self.ventana_dispositivos(&ctx);
        // Con otra ventana delante se dibuja menos; el teclado no lo nota porque va por su cuenta.
        let ms = match ctx.input(|i| (i.focused, i.viewport().minimized == Some(true))) {
            (_, true) => 1000,
            (true, _) => 16,
            _ => 100,
        };
        ctx.request_repaint_after(std::time::Duration::from_millis(ms));
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.guardar();
        bandeja::quitar();
        self.salida.cerrar(self.al_parar());
    }
}

impl App {
    fn pagina_teclado(&mut self, ui: &mut egui::Ui) {
        let margen = |left, right| egui::Frame::new().inner_margin(egui::Margin { left, right, top: 4, bottom: 12 });
        egui::Panel::left("capas").exact_size(304.0).show_separator_line(false).frame(margen(16, 8)).show(ui, |ui| {
            cristal(ui, |ui| {
                ui.set_min_size(ui.available_size());
                self.panel_capas(ui);
            })
        });
        egui::Panel::right("ajustes").exact_size(388.0).show_separator_line(false).frame(margen(8, 16)).show(ui, |ui| {
            cristal(ui, |ui| {
                ui.set_min_size(ui.available_size());
                self.panel_ajustes(ui);
            })
        });
        egui::CentralPanel::default().frame(margen(8, 8)).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| self.dibujar_teclado(ui));
        });
    }
}

/// Quién maneja el teclado y el ratón: este programa o, en Linux, su servicio.
fn aparatos(motor: Arc<Motor>, despertar: impl Fn() + Send + Sync + 'static) -> (Salida, Sender<Orden>, Receiver<Aviso>) {
    #[cfg(not(windows))]
    if !hid::simulado() {
        return remoto::arrancar(motor, despertar);
    }
    let (ordenes, avisos) = hid::arrancar(despertar);
    (Salida::arrancar(motor), ordenes, avisos)
}

/// Con mayúscula al principio y un solo punto al final.
fn frase(s: &str) -> String {
    let mut c = s.trim_end_matches(['.', ' ', '\n', '\r']).chars();
    c.next().map(|p| format!("{}{}.", p.to_uppercase(), c.as_str())).unwrap_or_default()
}

/// Triángulo dibujado a mano: la fuente incluida no trae flechas.
fn flecha(p: &egui::Painter, centro: Pos2, dir: egui::Vec2, tam: f32, color: Color32) {
    let lado = dir.rot90() * tam;
    let puntos = vec![centro + dir * tam, centro - dir * tam * 0.6 + lado, centro - dir * tam * 0.6 - lado];
    p.add(egui::Shape::convex_polygon(puntos, color, Stroke::NONE));
}

fn boton_flecha(ui: &mut egui::Ui, activo: bool, dir: egui::Vec2) -> egui::Response {
    let r = ui.add_enabled(activo, egui::Button::new("").min_size(vec2(30.0, 30.0)));
    let color = if activo { Color32::from_rgb(220, 222, 228) } else { Color32::from_rgb(85, 88, 95) };
    flecha(ui.painter(), r.rect.center(), dir, 5.0, color);
    r
}

fn fila(ui: &mut egui::Ui, nombre: &str, f: impl FnOnce(&mut egui::Ui) -> egui::Response) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(92.0, 30.0), Sense::hover());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, nombre, egui::TextStyle::Body.resolve(ui.style()), TENUE);
        f(ui);
    });
}

const SELECCIONES: &[(&str, &[&str])] = &[
    ("WASD", &["W", "A", "S", "D"]),
    ("Flechas", &["ARRIBA", "ABAJO", "IZQUIERDA", "DERECHA"]),
    ("Números", &["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"]),
    ("Juegos", &["ESC", "TAB", "Q", "W", "E", "R", "A", "S", "D", "F", "MAYUS_IZQ", "CTRL_IZQ", "ESPACIO"]),
    ("Ninguna", &[]),
];

type Nuevo = (&'static str, Efecto);

fn lista_efectos(ui: &mut egui::Ui, efectos: Vec<Nuevo>) -> Option<Nuevo> {
    let mut elegido = None;
    // Dos columnas: así caben los 20 del Katboard sin tener que desplazarse.
    let filas = efectos.len().div_ceil(2);
    ui.horizontal_top(|ui| {
        for columna in efectos.chunks(filas) {
            ui.vertical(|ui| {
                ui.set_width(225.0);
                for e in columna {
                    if ui.button(e.0).clicked() {
                        elegido = Some(e.clone());
                    }
                }
            });
        }
    });
    elegido
}

const BLANCO: Color = [255, 255, 255];

fn patron(patron: Patron) -> Efecto {
    Efecto::Patron { patron, color: BLANCO, arcoiris: !patron.reactivo(), velocidad: 1.0, invertido: false }
}

/// Mismos nombres que en Chroma Studio.
fn efectos_synapse() -> Vec<Nuevo> {
    vec![
        (t("Estático"), Efecto::Fijo { color: [255, 0, 0] }),
        (t("Reactivo"), Efecto::Reactivo { color: BLANCO, encendida: 0.5, difuminado: 0.8, aleatorio: false }),
        (t("Ondulación"), Efecto::Onda { color: BLANCO, velocidad: 18.0, grosor: 1.6, alcance: 14.0, aleatorio: false }),
        (t("Onda"), Efecto::Arcoiris { velocidad: 0.3, ancho: 16.0, angulo: 0.0 }),
        (t("Respiración"), Efecto::Respiracion { color: BLANCO, periodo: 3.0 }),
        (t("Rotación de espectro"), patron(Patron::Espectro)),
        (t("Luz estelar"), patron(Patron::Estrellas)),
        (t("Fuego"), patron(Patron::Fuego)),
        (t("Marea"), patron(Patron::Marea)),
        (t("Rueda"), patron(Patron::Rueda)),
        (t("Medidor de audio"), Efecto::Audio { color: BLANCO, degradado: true, ganancia: 1.5 }),
        (t("Conciencia del entorno"), Efecto::Pantalla { viveza: 1.5 }),
    ]
}

/// Los 20 que trae el teclado de serie, con sus nombres.
fn efectos_katboard() -> Vec<Nuevo> {
    vec![
        (t("Flujo de colores"), Efecto::Arcoiris { velocidad: 0.3, ancho: 16.0, angulo: 0.0 }),
        (t("Cielo estrellado"), patron(Patron::Estrellas)),
        (t("Onda de arriba abajo"), Efecto::Arcoiris { velocidad: 0.4, ancho: 7.0, angulo: 90.0 }),
        (t("Láser de una tecla"), patron(Patron::Laser)),
        (t("Ciclo de espectro"), patron(Patron::Espectro)),
        (t("Caleidoscopio"), patron(Patron::Caleidoscopio)),
        (t("Luz fija"), Efecto::Fijo { color: BLANCO }),
        (t("Respiración"), Efecto::Respiracion { color: BLANCO, periodo: 3.0 }),
        (t("Flujo cruzado"), patron(Patron::FlujoCruzado)),
        (t("Luz flotante"), patron(Patron::LuzFlotante)),
        (t("Pasos silenciosos sobre la nieve"), Efecto::Reactivo { color: BLANCO, encendida: 0.0, difuminado: 1.5, aleatorio: true }),
        (t("Ríos y montañas"), patron(Patron::RiosMontanas)),
        (t("Balanceo serpenteante"), patron(Patron::Serpiente)),
        (t("Tormenta de tornado"), patron(Patron::Tornado)),
        (t("Impacto de izquierda a derecha"), patron(Patron::Impacto)),
        (t("Lluvia sobre el patio"), patron(Patron::Lluvia)),
        (t("Molino giratorio"), patron(Patron::Molino)),
        (t("Onda sinusoidal"), patron(Patron::Sinusoidal)),
        (t("Caballos al galope"), patron(Patron::Caballos)),
        (t("Fuego cruzado"), patron(Patron::FuegoCruzado)),
    ]
}

fn ajustes_efecto(ui: &mut egui::Ui, e: &mut Efecto) {
    use egui::Slider;
    let color = |ui: &mut egui::Ui, c: &mut Color| fila(ui, t("Color"), |ui| ui.color_edit_button_srgb(c));
    // Color único o la alternativa del efecto (al azar, arcoíris…).
    let color_o = |ui: &mut egui::Ui, c: &mut Color, otra: &mut bool, nombre: &str| {
        fila(ui, t("Color"), |ui| {
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!*otra, |ui| ui.color_edit_button_srgb(c));
                ui.checkbox(otra, nombre);
            })
            .response
        })
    };
    match e {
        Efecto::Fijo { color: c } => color(ui, c),
        Efecto::Arcoiris { velocidad, ancho, angulo } => {
            fila(ui, t("Velocidad"), |ui| ui.add(Slider::new(velocidad, -2.0..=2.0)));
            fila(ui, t("Anchura"), |ui| ui.add(Slider::new(ancho, 2.0..=40.0).suffix(t(" teclas")).fixed_decimals(0)));
            fila(ui, t("Dirección"), |ui| ui.add(Slider::new(angulo, 0.0..=360.0).suffix("°").fixed_decimals(0)));
        }
        Efecto::Respiracion { color: c, periodo } => {
            color(ui, c);
            fila(ui, t("Duración"), |ui| ui.add(Slider::new(periodo, 0.5..=10.0).suffix(" s").fixed_decimals(1)));
        }
        Efecto::Reactivo { color: c, encendida, difuminado, aleatorio } => {
            color_o(ui, c, aleatorio, t("Aleatorio"));
            fila(ui, t("Encendida"), |ui| ui.add(Slider::new(encendida, 0.0..=5.0).suffix(" s").fixed_decimals(2)));
            fila(ui, t("Difuminado"), |ui| ui.add(Slider::new(difuminado, 0.05..=5.0).suffix(" s").fixed_decimals(2)));
        }
        Efecto::Onda { color: c, velocidad, grosor, alcance, aleatorio } => {
            color_o(ui, c, aleatorio, t("Aleatorio"));
            fila(ui, t("Velocidad"), |ui| ui.add(Slider::new(velocidad, 2.0..=60.0).fixed_decimals(0)));
            fila(ui, t("Grosor"), |ui| ui.add(Slider::new(grosor, 0.5..=6.0).fixed_decimals(1)));
            fila(ui, t("Alcance"), |ui| ui.add(Slider::new(alcance, 1.0..=20.0).suffix(t(" teclas")).fixed_decimals(0)));
        }
        Efecto::Patron { patron, color: c, arcoiris, velocidad, invertido } => {
            if !patron.color_propio() {
                color_o(ui, c, arcoiris, if patron.reactivo() { t("Aleatorio") } else { t("Arcoíris") });
            }
            fila(ui, t("Velocidad"), |ui| ui.add(Slider::new(velocidad, 0.1..=4.0).suffix("×").fixed_decimals(1)));
            if !patron.reactivo() && !matches!(patron, Patron::Espectro | Patron::Estrellas | Patron::Fuego) {
                fila(ui, t("Sentido"), |ui| ui.checkbox(invertido, t("Al revés")));
            }
        }
        Efecto::Audio { color: c, degradado, ganancia } => {
            color_o(ui, c, degradado, t("Verde a rojo"));
            fila(ui, t("Ganancia"), |ui| ui.add(Slider::new(ganancia, 0.2..=5.0).suffix("×").fixed_decimals(1)));
        }
        Efecto::Pantalla { viveza } => {
            fila(ui, t("Viveza"), |ui| ui.add(Slider::new(viveza, 0.0..=3.0).suffix("×").fixed_decimals(1)));
            if !entorno::hay_pantalla() {
                nota(ui, t("Este efecto copia los colores de la pantalla, y Wayland no deja que un programa la mire. En Linux solo funciona en sesiones X11."));
            }
        }
    }
}

/// Dibujo orientativo: los efectos animados reales los hace el propio ratón.
fn dibujar_raton(ui: &egui::Ui, r: Rect, l: &raton::LuzRaton, t: f64) {
    let p = ui.painter();
    let m = l.datos_modo();
    let vel = l.velocidad as f64 * 0.25 * if l.inverso { -1.0 } else { 1.0 };
    let brillo = if m.brillo { 0.25 + 0.75 * l.brillo as f32 / 4.0 } else { 0.0 };
    p.rect(r, r.width() * 0.46, blanco(18), Stroke::new(1.0, blanco(46)), StrokeKind::Inside);
    let n = 12;
    for i in 0..n {
        let f = i as f32 / n as f32;
        let gira = |v: f64| (t * v).rem_euclid(1.0) as f32;
        let (c, a) = match l.modo {
            0 => ([0, 0, 0], 0.0),
            1 => (l.color, 1.0),
            2 | 7 => (efectos::tono(f - gira(vel)), 1.0),
            3 => (l.color, 0.5 - 0.5 * (gira(vel.abs()) * std::f32::consts::TAU).cos()),
            4 => (efectos::tono(gira(vel * 0.5)), 1.0),
            5 => (efectos::tono(f), if (f - gira(vel)).rem_euclid(1.0) < 0.35 { 1.0 } else { 0.1 }),
            _ => (efectos::tono(f), 1.0),
        };
        let y = r.top() + 26.0 + f * (r.height() - 44.0);
        let ancho = r.width() - if !(2..n - 2).contains(&i) { 46.0 } else { 30.0 };
        let banda = Rect::from_center_size(Pos2::new(r.center().x, y), vec2(ancho, 8.0));
        p.rect_filled(banda, 4.0, c32(c).gamma_multiply(a * brillo));
    }
    p.line_segment([Pos2::new(r.center().x, r.top() + 6.0), Pos2::new(r.center().x, r.top() + 58.0)], Stroke::new(3.0, FONDO));
    p.rect_filled(Rect::from_center_size(Pos2::new(r.center().x, r.top() + 36.0), vec2(9.0, 22.0)), 4.0, Color32::from_rgb(90, 94, 102));
}

/// Las frases que no salen de un `t("…")` del código, sino de listas. Para la prueba de los idiomas.
#[cfg(test)]
fn frases_en_listas() -> Vec<&'static str> {
    let mut v: Vec<&str> = RESPUESTAS.to_vec();
    v.extend(["por cable", "por receptor"]);
    v.extend(PASOS.iter().flat_map(|p| [p.0, p.1]));
    v.extend(SELECCIONES.iter().map(|s| s.0));
    v.extend(katboard::MODOS.iter().chain(&katboard::COLORES).chain(&mando::BOTONES).chain(&mando::MODIFICADORES));
    v.extend(raton::MODOS.iter().map(|m| m.nombre));
    v.extend(mando::ACCIONES.iter().flat_map(|g| std::iter::once(g.0).chain(g.1.iter().map(|a| a.0))));
    // De una sola letra son iguales en todas partes, y las que cambian las dice el sistema.
    v.extend(mando::TECLAS.iter().map(|t| t.2).chain(teclado::teclas().iter().map(|k| k.texto)).filter(|n| n.chars().count() > 1));
    v
}

fn main() -> eframe::Result {
    #[cfg(not(windows))]
    if admin::tiene(servicio::SERVICIO) {
        std::process::exit(servicio::correr());
    }
    idioma::poner(None);
    if let Some(codigo) = admin::atender() {
        std::process::exit(codigo);
    }
    if bandeja::ya_abierta() {
        return Ok(());
    }
    let icono = egui::IconData { rgba: include_bytes!("../recursos/icono64.rgba").to_vec(), width: 64, height: 64 };
    // La biblioteca enseña la ventana sí o sí al dibujar por primera vez. Al arrancar sola
    // nace fuera de la pantalla y sin quitarte el foco, y `logic` la esconde en ese mismo dibujo.
    let mut ventana = egui::ViewportBuilder::default();
    if bandeja::arranca_oculta() {
        ventana = ventana.with_position([-20000.0, -20000.0]).with_active(false);
    }
    let opciones = eframe::NativeOptions {
        viewport: ventana
            .with_inner_size([1400.0, 780.0])
            .with_min_inner_size([1120.0, 640.0])
            .with_transparent(true)
            .with_app_id("neoluz")
            .with_icon(icono),
        ..Default::default()
    };
    eframe::run_native("NeoLuz", opciones, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_buscador_acierta_siempre_en_pocas_preguntas() {
        for real in 0..katboard::LEDS as u8 {
            let mut b = Buscador { tecla: "SUPR".into(), quedan: (0..katboard::LEDS as u8).collect() };
            let mut preguntas = 0;
            while b.quedan.len() > 1 {
                let si = bits(b.mitad()) >> real & 1 == 1;
                b.contestar(si);
                preguntas += 1;
            }
            assert_eq!(b.quedan, [real]);
            assert!(preguntas <= 7);
        }
    }

    #[test]
    fn asignar_nunca_deja_dos_teclas_con_la_misma_luz() {
        let mut l = katboard::leds_de_partida();
        let (a, b) = (l["Q"], l["W"]);
        asignar(&mut l, "Q", b);
        assert_eq!((l["Q"], l["W"]), (b, a));
        asignar(&mut l, "Q", b);
        assert_eq!((l["Q"], l["W"]), (b, a));
        l.remove("Q");
        asignar(&mut l, "Q", a);
        assert_eq!(l.get("W"), None);
    }
}
