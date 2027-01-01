//! Acceso USB en un hilo aparte, para que la ventana nunca se congele.
//!
//! Regla de la casa: solo se escribe en el ratón y el teclado con VID/PID exactos. Al teclado,
//! solo órdenes de luces; al ratón, los mismos ajustes que su web. Del resto de dispositivos únicamente se lee cómo se presentan.

use crate::{idioma::t, mando, mando::EstadoRaton, raton::LuzRaton, salida::Cable};
use serde::{Deserialize, Serialize};
use std::sync::mpsc::{channel, Receiver, Sender};

pub const POR_CABLE: &str = "por cable";
pub const POR_RECEPTOR: &str = "por receptor";

/// Cómo está el servicio de Linux. En Windows no hace falta y siempre va `Bien`.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(windows, allow(dead_code))]
pub enum Acceso {
    /// No hay ningún Katboard enchufado o aún no se ha comprobado.
    SinMirar,
    Bien,
    FaltaServicio,
    Anticuado,
    /// Funciona, pero cualquier programa puede ver las teclas del Katboard.
    TeclasAbiertas,
}

#[derive(Serialize, Deserialize)]
pub enum Orden {
    Buscar,
    LuzRaton(LuzRaton),
    /// Mensajes ya montados y la pausa (ms) detrás de cada uno.
    Ajustes { que: String, mensajes: Vec<(mando::Mensaje, u64)> },
    /// Escucha unos segundos el canal de avisos del teclado, sin enviar nada.
    EscucharTeclado,
}

pub enum Aviso {
    Dispositivos { lista: Vec<Dispositivo>, raton: Option<&'static str>, estado: Option<EstadoRaton>, acceso: Acceso },
    /// Qué se envió y cómo fue.
    Raton(String, Result<(), String>),
    Escuchado(Vec<String>),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Dispositivo {
    pub vid: u16,
    pub pid: u16,
    pub interfaz: i32,
    pub pagina: u16,
    pub uso: u16,
    pub nombre: String,
    pub fabricante: String,
    /// Descriptor de informes en hexadecimal, solo en las colecciones propias del fabricante.
    pub descriptor: Option<String>,
}

impl Dispositivo {
    pub fn es_via(&self) -> bool {
        self.pagina == 0xFF60 && self.uso == 0x61
    }
    pub fn linea(&self) -> String {
        let mut s = format!(
            "{:04X}:{:04X} MI_{:02} UP:{:04X} U:{:04X} | {} | {}",
            self.vid, self.pid, self.interfaz, self.pagina, self.uso, self.nombre, self.fabricante
        );
        if self.es_via() {
            s += " | VIA";
        }
        if let Some(d) = &self.descriptor {
            s += &format!("\n    {d}");
        }
        s
    }
}

pub fn arrancar(despertar: impl Fn() + Send + 'static) -> (Sender<Orden>, Receiver<Aviso>) {
    let (tx, rx_orden) = channel();
    let (tx_aviso, rx) = channel();
    std::thread::spawn(move || {
        let mut sec = 1u8;
        while let Ok(o) = rx_orden.recv() {
            let aviso = match o {
                Orden::Buscar => real::buscar(),
                Orden::EscucharTeclado => Aviso::Escuchado(real::escuchar_teclado()),
                Orden::LuzRaton(l) => {
                    sec = sec.wrapping_add(1);
                    Aviso::Raton(t("la luz").into(), real::enviar_raton(&[(l.mensaje(sec), 0)]))
                }
                Orden::Ajustes { que, mensajes } => Aviso::Raton(que, real::enviar_raton(&mensajes)),
            };
            if tx_aviso.send(aviso).is_err() {
                return;
            }
            despertar();
        }
    });
    (tx, rx)
}

pub fn abrir_teclado() -> Result<Box<dyn Cable>, String> {
    real::abrir_teclado()
}

/// ¿Puede un programa cualquiera de este usuario usar el teclado o ver sus teclas? Con el servicio
/// instalado no debería. Se pregunta al sistema, no se da por hecho.
#[cfg(not(windows))]
pub fn comprobar_acceso() -> Acceso {
    use crate::{entrada, katboard::{PID, VID}};
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt, path::PathBuf};
    let mut suyos = entrada::suyos();
    if let Ok(api) = hidapi::HidApi::new() {
        suyos.extend(api.device_list().filter(|d| (d.vendor_id(), d.product_id()) == (VID, PID)).map(|d| PathBuf::from(OsStr::from_bytes(d.path().to_bytes()))));
    }
    match suyos.iter().any(|r| entrada::se_puede_leer(r)) {
        _ if suyos.is_empty() => Acceso::SinMirar,
        true => Acceso::TeclasAbiertas,
        false => Acceso::Bien,
    }
}

/// Teclado y ratón de mentira, para probar la ventana sin tenerlos: NEOLUZ_SIMULADO=1
#[cfg(not(windows))]
pub fn simulado() -> bool {
    std::env::var_os("NEOLUZ_SIMULADO").is_some()
}

#[cfg(not(windows))]
struct Simulado;
#[cfg(not(windows))]
impl Cable for Simulado {
    fn enviar(&mut self, _: &crate::katboard::Mensaje) -> Result<(), String> {
        Ok(())
    }
    fn recibir(&mut self, _: i32) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(crate::katboard::preguntar_estado().to_vec()))
    }
}

/// ¿Describe este aparato un informe de ajustes (feature) con ese número? En Linux cualquier
/// sección contesta cuando se le pregunta, aunque no lo tenga, y hay que mirarlo antes.
#[cfg(not(windows))]
fn tiene_ajuste(descriptor: &[u8], informe: u8) -> bool {
    let (mut i, mut actual) = (0, 0);
    while i < descriptor.len() {
        let b = descriptor[i];
        let n = match b { 0xFE => descriptor.get(i + 1).map_or(0, |&n| n as usize + 2), _ => [0, 1, 2, 4][b as usize & 3] };
        match b & 0xFC {
            0x84 => actual = descriptor.get(i + 1).copied().unwrap_or(0),
            0xB0 if actual == informe => return true,
            _ => {}
        }
        i += 1 + n;
    }
    false
}

mod real {
    use super::*;
    use crate::raton::{INFORME, PID_CABLE, PID_RECEPTOR, VID};
    use hidapi::{HidApi, HidDevice};
    use crate::katboard;
    use std::{thread::sleep, time::Duration};

    struct Teclado(HidDevice);

    impl Cable for Teclado {
        fn enviar(&mut self, m: &katboard::Mensaje) -> Result<(), String> {
            // Delante va el identificador de informe, que aquí es 0.
            let mut b = [0u8; 65];
            b[1..].copy_from_slice(m);
            self.0.write(&b).map(|_| ()).map_err(|e| e.to_string())
        }
        fn recibir(&mut self, ms: i32) -> Result<Option<Vec<u8>>, String> {
            let mut b = [0u8; 65];
            let n = self.0.read_timeout(&mut b, ms).map_err(|e| e.to_string())?;
            Ok((n > 0).then(|| b[..n].to_vec()))
        }
    }

    pub fn abrir_teclado() -> Result<Box<dyn Cable>, String> {
        #[cfg(not(windows))]
        if simulado() {
            return Ok(Box::new(Simulado));
        }
        let api = HidApi::new().map_err(|e| e.to_string())?;
        let info = api
            .device_list()
            .find(|d| (d.vendor_id(), d.product_id(), d.usage_page()) == (katboard::VID, katboard::PID, katboard::PAGINA))
            .ok_or(t("no encuentro el Katboard Neo. Comprueba que está enchufado"))?;
        let d = info.open_device(&api).map_err(|e| e.to_string())?;
        Ok(Box::new(Teclado(d)))
    }

    pub fn buscar() -> Aviso {
        #[cfg(not(windows))]
        if simulado() {
            return Aviso::Dispositivos { lista: vec![], raton: Some(POR_RECEPTOR), estado: Some(EstadoRaton { nivel: 2, bateria: 82, cargando: false }), acceso: Acceso::SinMirar };
        }
        let Ok(api) = HidApi::new() else {
            return Aviso::Dispositivos { lista: vec![], raton: None, estado: None, acceso: Acceso::Bien };
        };
        let mut lista: Vec<Dispositivo> = api
            .device_list()
            .map(|d| Dispositivo {
                vid: d.vendor_id(),
                pid: d.product_id(),
                interfaz: d.interface_number(),
                pagina: d.usage_page(),
                uso: d.usage(),
                nombre: d.product_string().unwrap_or("").to_string(),
                fabricante: d.manufacturer_string().unwrap_or("").to_string(),
                descriptor: (d.usage_page() >= 0xFF00).then(|| descriptor(&api, d)).flatten(),
            })
            .collect();
        lista.sort_by_key(|d| (d.vid, d.pid, d.interfaz, d.pagina, d.uso));
        let raton = abrir_raton(&api).ok();
        let estado = raton.as_ref().and_then(|(d, _)| estado_raton(&api, d));
        Aviso::Dispositivos { lista, raton: raton.map(|(_, como)| como), estado, acceso: Acceso::Bien }
    }

    /// Canal FF01 del teclado: avisos que da por su cuenta, quizá los de Fn. Solo lectura.
    pub fn escuchar_teclado() -> Vec<String> {
        #[cfg(not(windows))]
        if simulado() {
            sleep(Duration::from_secs(4));
            return vec![];
        }
        let mut oido = vec![];
        let Ok(api) = HidApi::new() else { return oido };
        let Some(d) = api
            .device_list()
            .find(|d| (d.vendor_id(), d.product_id(), d.usage_page()) == (katboard::VID, katboard::PID, 0xFF01))
            .and_then(|i| i.open_device(&api).ok())
        else {
            return vec![t("no se puede abrir el canal FF01").into()];
        };
        let fin = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < fin && oido.len() < 20 {
            let mut b = [0u8; 65];
            match d.read_timeout(&mut b, 100) {
                Ok(n) if n > 0 => oido.push(b[..n].iter().map(|v| format!("{v:02X}")).collect::<Vec<_>>().join(" ")),
                Ok(_) => {}
                Err(e) => {
                    oido.push(e.to_string());
                    break;
                }
            }
        }
        oido
    }

    fn descriptor(api: &HidApi, d: &hidapi::DeviceInfo) -> Option<String> {
        Some(bytes_descriptor(&d.open_device(api).ok()?)?.iter().map(|v| format!("{v:02X}")).collect())
    }

    fn bytes_descriptor(d: &HidDevice) -> Option<Vec<u8>> {
        let mut b = vec![0u8; 4096];
        let n = d.get_report_descriptor(&mut b).ok()?;
        b.truncate(n);
        Some(b)
    }

    /// Lee el informe 6. Es solo lectura y sirve para saber qué colección es la buena.
    fn leer_estado(d: &HidDevice) -> Result<u8, String> {
        let mut b = [0u8; 65];
        b[0] = INFORME;
        let n = d.get_feature_report(&mut b).map_err(|e| e.to_string())?;
        if n < 2 { Err(t("respuesta vacía").into()) } else { Ok(b[1]) }
    }

    fn abrir_raton(api: &HidApi) -> Result<(HidDevice, &'static str), String> {
        // El cable tiene preferencia sobre el receptor.
        for (pid, como) in [(PID_CABLE, POR_CABLE), (PID_RECEPTOR, POR_RECEPTOR)] {
            for info in api.device_list().filter(|d| d.vendor_id() == VID && d.product_id() == pid) {
                match info.open_device(api) {
                    Ok(d) => {
                        #[cfg(not(windows))]
                        if !tiene_ajuste(&bytes_descriptor(&d).unwrap_or_default(), INFORME) {
                            continue;
                        }
                        if leer_estado(&d).is_ok() {
                            return Ok((d, como));
                        }
                    }
                    Err(_) => continue,
                }
            }
        }
        Err(t("no encuentro el ratón. Conéctalo por cable o con su receptor (por Bluetooth no vale) y cierra su web si la tienes abierta").into())
    }

    /// Batería y nivel de DPI. Se le pide que avise y se escucha un momento; si no dice nada, da igual.
    fn estado_raton(api: &HidApi, d: &HidDevice) -> Option<EstadoRaton> {
        let pid = d.get_device_info().ok()?.product_id();
        // El aviso puede llegar por otra de las secciones del ratón.
        let oidos: Vec<HidDevice> = api
            .device_list()
            .filter(|i| i.vendor_id() == VID && i.product_id() == pid && i.usage_page() != 1)
            .filter_map(|i| i.open_device(api).ok())
            .collect();
        for o in &oidos {
            let _ = o.set_blocking_mode(false);
            let _ = o.read_timeout(&mut [0u8; 65], 0);
        }
        let mut b = [0u8; 65];
        b[0] = 5;
        let _ = d.get_feature_report(&mut b);
        let fin = std::time::Instant::now() + Duration::from_millis(500);
        while std::time::Instant::now() < fin {
            for o in &oidos {
                let mut b = [0u8; 65];
                if let Ok(n) = o.read_timeout(&mut b, 5) {
                    if let Some(e) = mando::leer_estado(&b[..n]) {
                        return Some(e);
                    }
                }
            }
            sleep(Duration::from_millis(5));
        }
        None
    }

    /// Mismo ritmo que la web oficial: esperar, enviar, esperar y preguntar si lo aceptó. Tres
    /// intentos por mensaje, y si uno no entra se para ahí.
    pub fn enviar_raton(mensajes: &[(mando::Mensaje, u64)]) -> Result<(), String> {
        #[cfg(not(windows))]
        if simulado() {
            sleep(Duration::from_millis(mensajes.len() as u64 * 60));
            return Ok(());
        }
        let api = HidApi::new().map_err(|e| e.to_string())?;
        let (d, _) = abrir_raton(&api)?;
        for (i, (msg, pausa)) in mensajes.iter().enumerate() {
            let mut r = Err(String::new());
            for intento in 0..3u64 {
                sleep(Duration::from_millis(100 + intento * 50));
                r = d.send_feature_report(msg).map_err(|e| e.to_string()).and_then(|_| {
                    sleep(Duration::from_millis(60));
                    match leer_estado(&d)? {
                        1 => Ok(()),
                        v => Err(crate::tf!("ha respondido {} en vez de 1", v)),
                    }
                });
                if r.is_ok() {
                    break;
                }
            }
            r.map_err(|e| if mensajes.len() > 1 { crate::tf!("{} (parte {} de {})", e, i + 1, mensajes.len()) } else { e })?;
            sleep(Duration::from_millis(*pausa));
        }
        Ok(())
    }
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn distingue_la_seccion_que_tiene_los_ajustes() {
        // Informe 6 con 31 bytes de ajustes, como el del ratón.
        let bueno = [0x06, 0x01, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x06, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, 0x1F, 0x09, 0x01, 0xB1, 0x02, 0xC0];
        assert!(tiene_ajuste(&bueno, 6));
        assert!(!tiene_ajuste(&bueno, 5));
        let mut entrada = bueno;
        entrada[20] = 0x81; // el mismo informe, pero de entrada
        assert!(!tiene_ajuste(&entrada, 6));
        assert!(!tiene_ajuste(&[], 6));
    }
}
