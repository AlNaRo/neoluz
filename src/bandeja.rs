//! Vivir en segundo plano: icono junto al reloj, arranque al encender el PC, una sola copia
//! abierta a la vez y el fondo de cristal del sistema.

use std::sync::mpsc::Sender;

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Pedido {
    Mostrar,
    Alternar,
    Salir,
}

/// Con esta opción arranca sin enseñar la ventana.
pub const OCULTA: &str = "--segundo-plano";

pub fn arranca_oculta() -> bool {
    std::env::args().any(|a| a == OCULTA)
}

#[cfg(not(windows))]
pub use so::{en_el_menu, poner_en_el_menu};

#[cfg(not(windows))]
mod so {
    use super::*;
    use crate::{idioma::t, perfil};
    use ksni::{blocking::*, menu::StandardItem, Icon, MenuItem, ToolTip, Tray};
    use std::{fs, io, io::Read, io::Write, os::unix::net::UnixListener, os::unix::net::UnixStream, path::Path, path::PathBuf, sync::Mutex, time::Duration};
    use x11rb::{protocol::xproto::*, wrapper::ConnectionExt as _};

    /// Por aquí se hablan las copias de NeoLuz. La carpeta es privada de cada usuario.
    static PUERTA: Mutex<Option<UnixListener>> = Mutex::new(None);
    static ICONO: Mutex<Option<Handle<Icono>>> = Mutex::new(None);

    fn puerta() -> Option<PathBuf> {
        Some(PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join("neoluz.sock"))
    }

    /// Si ya hay una copia abierta, la trae al frente y devuelve `true`.
    pub fn ya_abierta() -> bool {
        let Some(r) = puerta() else { return false };
        if let Ok(mut otra) = UnixStream::connect(&r) {
            let relevar = crate::admin::tiene(crate::admin::RELEVAR);
            let _ = otra.write_all(if relevar { b"salir" } else if arranca_oculta() { b"nada" } else { b"mostrar" });
            if !relevar {
                return true;
            }
            // La otra no cuelga nunca: la conexión se corta cuando termina del todo.
            let _ = otra.shutdown(std::net::Shutdown::Write);
            let _ = otra.set_read_timeout(Some(Duration::from_secs(10)));
            if otra.read(&mut [0]).is_err_and(|e| e.kind() == io::ErrorKind::WouldBlock) {
                return true;
            }
        }
        // Si nadie contesta, es que quedó de un cierre a lo bruto.
        let _ = fs::remove_file(&r);
        *PUERTA.lock().unwrap() = UnixListener::bind(&r).ok();
        false
    }

    struct Icono(Box<dyn Fn(Pedido) + Send>);

    impl Tray for Icono {
        fn id(&self) -> String {
            "neoluz".into()
        }
        fn title(&self) -> String {
            "NeoLuz".into()
        }
        fn tool_tip(&self) -> ToolTip {
            ToolTip { title: "NeoLuz".into(), ..Default::default() }
        }
        fn icon_pixmap(&self) -> Vec<Icon> {
            let argb = include_bytes!("../recursos/icono32.rgba").chunks_exact(4).flat_map(|p| [p[3], p[0], p[1], p[2]]).collect();
            vec![Icon { width: 32, height: 32, data: argb }]
        }
        fn activate(&mut self, _: i32, _: i32) {
            (self.0)(Pedido::Mostrar);
        }
        fn menu(&self) -> Vec<MenuItem<Self>> {
            let opcion = |texto: &str, p: Pedido| StandardItem { label: texto.into(), activate: Box::new(move |i: &mut Self| (i.0)(p)), ..Default::default() }.into();
            vec![
                opcion(t("Abrir NeoLuz"), Pedido::Mostrar),
                opcion(t("Enviar o parar los efectos"), Pedido::Alternar),
                MenuItem::Separator,
                opcion(t("Salir"), Pedido::Salir),
            ]
        }
    }

    pub fn poner(tx: Sender<Pedido>, despertar: impl Fn() + Send + 'static) {
        let despertar = std::sync::Arc::new(Mutex::new(despertar));
        let mandar = {
            let (tx, despertar) = (tx.clone(), despertar.clone());
            move |p| {
                let _ = tx.send(p);
                (despertar.lock().unwrap())();
            }
        };
        if let Some(puerta) = PUERTA.lock().unwrap().take() {
            let mandar = mandar.clone();
            std::thread::spawn(move || {
                for c in puerta.incoming().flatten() {
                    let mut c = c;
                    let _ = c.set_read_timeout(Some(Duration::from_secs(2)));
                    let mut que = String::new();
                    let _ = (&mut c).take(16).read_to_string(&mut que);
                    match que.as_str() {
                        "mostrar" => mandar(Pedido::Mostrar),
                        "salir" => {
                            // Se deja abierta a propósito: así la otra sabe cuándo hemos terminado.
                            std::mem::forget(c);
                            mandar(Pedido::Salir);
                        }
                        _ => {}
                    }
                }
            });
        }
        // En un hilo aparte: al iniciar sesión el escritorio puede tardar en contestar.
        std::thread::spawn(move || {
            // La bandeja puede aparecer más tarde que nosotros.
            if let Ok(h) = Icono(Box::new(mandar)).assume_sni_available(true).spawn() {
                *ICONO.lock().unwrap() = Some(h);
            }
        });
    }

    pub fn quitar() {
        if let Some(h) = ICONO.lock().unwrap().take() {
            h.shutdown().wait();
        }
        if let Some(r) = puerta() {
            let _ = fs::remove_file(r);
        }
    }

    fn inicio() -> Option<PathBuf> {
        Some(perfil::ajustes()?.join("autostart/neoluz.desktop"))
    }

    fn datos() -> Option<PathBuf> {
        perfil::carpeta("XDG_DATA_HOME", ".local/share")
    }

    fn menu() -> Option<PathBuf> {
        Some(datos()?.join("applications/neoluz.desktop"))
    }

    /// Un acceso directo de escritorio. La ruta va entre comillas, con lo que pide el formato.
    pub fn acceso(exe: &str, opcion: &str) -> String {
        let mut ruta = String::new();
        for c in exe.chars() {
            match c {
                // Una barra para las comillas y otra porque el archivo también las interpreta.
                '"' | '`' | '$' => ruta.extend(['\\', '\\', c]),
                '\\' => ruta.push_str("\\\\\\\\"),
                '%' => ruta.push_str("%%"),
                c => ruta.push(c),
            }
        }
        format!(
            "[Desktop Entry]\nType=Application\nName=NeoLuz\nComment=Luces del MadKat Katboard Neo y el MadMouse Neo\nExec=\"{ruta}\"{opcion}\nIcon=neoluz\nCategories=Utility;\nTerminal=false\nStartupWMClass=neoluz\n"
        )
    }

    fn escribir(ruta: Option<PathBuf>, si: bool, opcion: &str) -> Result<(), String> {
        let ruta = ruta.ok_or(t("no encuentro tu carpeta personal"))?;
        let r = if si { guardar(&ruta, opcion) } else { fs::remove_file(&ruta) };
        match r {
            Err(e) if si || e.kind() != io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }

    fn guardar(ruta: &Path, opcion: &str) -> io::Result<()> {
        if let Some(d) = datos() {
            let icono = d.join("icons/hicolor/256x256/apps/neoluz.png");
            fs::create_dir_all(icono.parent().unwrap())?;
            fs::write(icono, include_bytes!("../recursos/icono.png"))?;
        }
        fs::create_dir_all(ruta.parent().unwrap())?;
        fs::write(ruta, acceso(&std::env::current_exe()?.to_string_lossy(), opcion))
    }

    pub fn al_encender() -> bool {
        inicio().is_some_and(|r| r.exists())
    }
    pub fn iniciar_al_encender(si: bool) -> Result<(), String> {
        escribir(inicio(), si, &format!(" {OCULTA}"))
    }
    pub fn en_el_menu() -> bool {
        menu().is_some_and(|r| r.exists())
    }
    pub fn poner_en_el_menu(si: bool) -> Result<(), String> {
        escribir(menu(), si, "")
    }

    /// Pide a KDE que difumine lo que hay detrás de la ventana. Los demás escritorios no lo hacen.
    pub fn cristal(ventana: isize, si: bool) {
        let pedir = || {
            let (con, _) = x11rb::connect(None).ok()?;
            let que = con.intern_atom(false, b"_KDE_NET_WM_BLUR_BEHIND_REGION").ok()?.reply().ok()?.atom;
            // Una lista de zonas vacía significa toda la ventana.
            if si {
                con.change_property32(PropMode::REPLACE, ventana as u32, que, AtomEnum::CARDINAL, &[]).ok()?.check().ok()
            } else {
                con.delete_property(ventana as u32, que).ok()?.check().ok()
            }
        };
        if ventana != 0 {
            pedir();
        }
    }
    pub fn vigilar(_: isize) {}

    #[cfg(test)]
    #[test]
    fn el_acceso_directo_aguanta_rutas_raras() {
        let linea = |exe| acceso(exe, " --x").lines().find(|l| l.starts_with("Exec")).unwrap().to_string();
        assert_eq!(linea("/home/a b/neoluz"), r#"Exec="/home/a b/neoluz" --x"#);
        assert_eq!(linea("/a$b%c"), r#"Exec="/a\\$b%%c" --x"#);
    }
}

#[cfg(windows)]
mod so {
    use super::*;
    use std::{cell::RefCell, mem::size_of, ptr::null, ptr::null_mut, sync::atomic::{AtomicIsize, Ordering::SeqCst}};
    use windows_sys::Win32::{
        Foundation::*, Graphics::Dwm::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW, System::Registry::*,
        System::Threading::*, UI::Shell::*, UI::WindowsAndMessaging::*,
    };

    const AVISO: u32 = WM_APP + 1;
    const ENSENAR: u32 = WM_APP + 2;
    /// Otra copia toma el relevo: hay que cerrarse.
    const CEDER: u32 = WM_APP + 3;
    const CLASE: &str = "NeoLuzBandeja";
    static VENTANA: AtomicIsize = AtomicIsize::new(0);

    thread_local! {
        static SALIDA: RefCell<Option<Box<dyn Fn(Pedido)>>> = const { RefCell::new(None) };
    }

    fn ancho(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    /// Si ya hay una copia abierta, la trae al frente y devuelve `true`.
    pub fn ya_abierta() -> bool {
        unsafe {
            // Con una copia de administrador abierta, una normal recibe «acceso denegado».
            let sola = || {
                let h = CreateMutexW(null(), 0, ancho("NeoLuz-una-sola-copia").as_ptr());
                let otra = h.is_null() || GetLastError() == ERROR_ALREADY_EXISTS;
                if otra && !h.is_null() {
                    CloseHandle(h);
                }
                !otra
            };
            if sola() {
                return false;
            }
            let mut v = FindWindowW(ancho(CLASE).as_ptr(), null());
            if !v.is_null() && relevar(v) && sola() {
                return false;
            }
            // La que se va puede haber perdido ya su icono y tardar un poco más en cerrarse.
            if crate::admin::tiene(crate::admin::RELEVAR) {
                for _ in 0..50 {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    if sola() {
                        return false;
                    }
                }
                v = FindWindowW(ancho(CLASE).as_ptr(), null());
            }
            if !v.is_null() && !arranca_oculta() {
                PostMessageW(v, ENSENAR, 0, 0);
            }
            true
        }
    }

    /// Cierra la copia abierta si esta tiene más permisos (o si se lo han pedido) y espera a que
    /// acabe. Si no, abrir NeoLuz como administrador solo enseñaría la normal que ya estaba.
    unsafe fn relevar(v: HWND) -> bool {
        let mut pid = 0;
        GetWindowThreadProcessId(v, &mut pid);
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, 0, pid);
        if p.is_null() {
            return false;
        }
        let toca = crate::admin::tiene(crate::admin::RELEVAR) || (crate::admin::elevado() && crate::admin::proceso_elevado(p) == Some(false));
        if toca {
            // Aunque el aviso no llegue, puede que se esté cerrando ya por su cuenta.
            PostMessageW(v, CEDER, 0, 0);
        }
        let fin = toca && WaitForSingleObject(p, 10_000) == WAIT_OBJECT_0;
        CloseHandle(p);
        fin
    }

    /// Icono de 32 × 32 a partir de los mismos píxeles que usa la ventana.
    unsafe fn icono() -> HICON {
        let px = include_bytes!("../recursos/icono32.rgba");
        let mut bgra = vec![0u8; px.len()];
        for (o, i) in bgra.chunks_exact_mut(4).zip(px.chunks_exact(4)) {
            o.copy_from_slice(&[i[2], i[1], i[0], i[3]]);
        }
        let color = CreateBitmap(32, 32, 1, 32, bgra.as_ptr() as _);
        let mascara = CreateBitmap(32, 32, 1, 1, [0u8; 128].as_ptr() as _);
        let info = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mascara, hbmColor: color };
        let h = CreateIconIndirect(&info);
        DeleteObject(color);
        DeleteObject(mascara);
        h
    }

    unsafe fn datos(v: HWND) -> NOTIFYICONDATAW {
        let mut d: NOTIFYICONDATAW = std::mem::zeroed();
        d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        d.hWnd = v;
        d.uID = 1;
        d
    }

    unsafe fn anadir(v: HWND) {
        let mut d = datos(v);
        d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        d.uCallbackMessage = AVISO;
        d.hIcon = icono();
        for (o, c) in d.szTip.iter_mut().zip(ancho("NeoLuz")) {
            *o = c;
        }
        Shell_NotifyIconW(NIM_ADD, &d);
    }

    fn mandar(p: Pedido) {
        SALIDA.with(|s| {
            if let Some(f) = s.borrow().as_ref() {
                f(p)
            }
        });
    }

    unsafe extern "system" fn atender(v: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match msg {
            ENSENAR => mandar(Pedido::Mostrar),
            CEDER => mandar(Pedido::Salir),
            // Que un cierre general no se lleve el icono: sin él no habría forma de volver.
            WM_CLOSE => {}
            AVISO => match l as u32 & 0xFFFF {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => mandar(Pedido::Mostrar),
                WM_RBUTTONUP => {
                    let m = CreatePopupMenu();
                    AppendMenuW(m, MF_STRING, 1, ancho(crate::idioma::t("Abrir NeoLuz")).as_ptr());
                    AppendMenuW(m, MF_STRING, 2, ancho(crate::idioma::t("Enviar o parar los efectos")).as_ptr());
                    AppendMenuW(m, MF_SEPARATOR, 0, null());
                    AppendMenuW(m, MF_STRING, 3, ancho(crate::idioma::t("Salir")).as_ptr());
                    let mut p = POINT { x: 0, y: 0 };
                    GetCursorPos(&mut p);
                    // Sin esto el menú no se cierra al hacer clic fuera.
                    SetForegroundWindow(v);
                    let r = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, v, null());
                    DestroyMenu(m);
                    match r {
                        1 => mandar(Pedido::Mostrar),
                        2 => mandar(Pedido::Alternar),
                        3 => mandar(Pedido::Salir),
                        _ => {}
                    }
                }
                _ => {}
            },
            // El Explorador se ha reiniciado: hay que volver a poner el icono.
            m if m != 0 && m == RegisterWindowMessageW(ancho("TaskbarCreated").as_ptr()) => anadir(v),
            _ => return DefWindowProcW(v, msg, w, l),
        }
        0
    }

    pub fn poner(tx: Sender<Pedido>, despertar: impl Fn() + Send + 'static) {
        std::thread::spawn(move || unsafe {
            SALIDA.with(|s| {
                *s.borrow_mut() = Some(Box::new(move |p| {
                    let _ = tx.send(p);
                    despertar();
                }))
            });
            let clase = ancho(CLASE);
            let inst = GetModuleHandleW(null());
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(atender);
            wc.hInstance = inst;
            wc.lpszClassName = clase.as_ptr();
            RegisterClassW(&wc);
            let v = CreateWindowExW(0, clase.as_ptr(), clase.as_ptr(), 0, 0, 0, 0, 0, null_mut(), null_mut(), inst, null());
            if v.is_null() {
                return;
            }
            VENTANA.store(v as isize, SeqCst);
            // Si va como administrador, Windows bloquea los mensajes de programas normales: se
            // dejan pasar los inofensivos (enseñar la ventana y los del icono), nunca `CEDER`.
            for m in [ENSENAR, AVISO, RegisterWindowMessageW(ancho("TaskbarCreated").as_ptr())] {
                ChangeWindowMessageFilterEx(v, m, MSGFLT_ALLOW, null_mut());
            }
            anadir(v);
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                DispatchMessageW(&msg);
            }
        });
    }

    /// Quita el icono al salir; si no, se queda un fantasma hasta pasar el ratón por encima.
    pub fn quitar() {
        let v = VENTANA.load(SeqCst);
        if v != 0 {
            unsafe { Shell_NotifyIconW(NIM_DELETE, &datos(v as HWND)) };
        }
    }

    const CLAVE: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

    pub fn al_encender() -> bool {
        let mut n = 0u32;
        unsafe { RegGetValueW(HKEY_CURRENT_USER, ancho(CLAVE).as_ptr(), ancho("NeoLuz").as_ptr(), RRF_RT_REG_SZ, null_mut(), null_mut(), &mut n) == 0 }
    }

    /// Se apunta en el inicio del usuario, no del sistema: no hace falta ser administrador.
    pub fn iniciar_al_encender(si: bool) -> Result<(), String> {
        let (clave, valor) = (ancho(CLAVE), ancho("NeoLuz"));
        let r = unsafe {
            if si {
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                let orden = ancho(&format!("\"{}\" {OCULTA}", exe.display()));
                RegSetKeyValueW(HKEY_CURRENT_USER, clave.as_ptr(), valor.as_ptr(), REG_SZ, orden.as_ptr() as _, orden.len() as u32 * 2)
            } else {
                RegDeleteKeyValueW(HKEY_CURRENT_USER, clave.as_ptr(), valor.as_ptr())
            }
        };
        if r == 0 || (!si && r == ERROR_FILE_NOT_FOUND) { Ok(()) } else { Err(crate::tf!("Windows ha dado el error {}", r)) }
    }

    /// Si la ventana está delante y se ve entera blanca, cosa que NeoLuz nunca es. El negro no
    /// cuenta: es lo que se lee cuando Windows no deja ver la pantalla.
    unsafe fn en_blanco(ventana: HWND) -> bool {
        // Para probar que se recupera sin tener que romper el driver.
        #[cfg(debug_assertions)]
        if std::env::var_os("NEOLUZ_EN_BLANCO").is_some() {
            return !crate::admin::tiene(crate::admin::RECUPERADA);
        }
        const N: i32 = 4;
        let mut r: RECT = std::mem::zeroed();
        let mut p = POINT { x: 0, y: 0 };
        if GetForegroundWindow() != ventana || IsWindowVisible(ventana) == 0 || IsIconic(ventana) != 0 || GetClientRect(ventana, &mut r) == 0 || r.right < 100 || r.bottom < 100 {
            return false;
        }
        ClientToScreen(ventana, &mut p);
        // Una miniatura de 4 × 4 de lo que de verdad hay en la pantalla.
        let pantalla = GetDC(null_mut());
        let memoria = CreateCompatibleDC(pantalla);
        let mapa = CreateCompatibleBitmap(pantalla, N, N);
        let antes = SelectObject(memoria, mapa as _);
        SetStretchBltMode(memoria, COLORONCOLOR);
        let copiado = StretchBlt(memoria, 0, 0, N, N, pantalla, p.x, p.y, r.right, r.bottom, SRCCOPY) != 0;
        let primero = GetPixel(memoria, 0, 0);
        let iguales = (0..N * N).all(|i| GetPixel(memoria, i % N, i / N) == primero);
        SelectObject(memoria, antes);
        DeleteObject(mapa as _);
        DeleteDC(memoria);
        ReleaseDC(null_mut(), pantalla);
        copiado && iguales && primero == 0xFF_FFFF
    }

    /// Cuando el driver de la gráfica se reinicia, la ventana se queda en blanco para siempre. Un
    /// hilo aparte lo mira y, si pasa, vuelve a abrir NeoLuz: así funciona aunque la ventana esté
    /// colgada.
    pub fn vigilar(ventana: isize) {
        use std::time::{Duration, Instant};
        let inicio = Instant::now();
        // Si ya viene de recuperarse y sigue mal, que no entre en bucle.
        let espera = Duration::from_secs(if crate::admin::tiene(crate::admin::RECUPERADA) { 60 } else { 5 });
        std::thread::spawn(move || {
            let mut seguidas = 0;
            loop {
                std::thread::sleep(Duration::from_millis(1500));
                seguidas = if unsafe { en_blanco(ventana as HWND) } { seguidas + 1 } else { 0 };
                if seguidas < 3 || inicio.elapsed() < espera {
                    continue;
                }
                let otra = std::env::current_exe().and_then(|e| std::process::Command::new(e).args([crate::admin::RELEVAR, crate::admin::RECUPERADA]).spawn());
                if otra.is_ok() {
                    quitar();
                    // Sin pasar por el cierre normal, que con el driver roto se podría colgar.
                    unsafe { TerminateProcess(GetCurrentProcess(), 0) };
                }
                seguidas = 0;
            }
        });
    }

    /// Fondo acrílico de Windows 11 y barra de título oscura. En Windows 10 no hace nada.
    pub fn cristal(ventana: isize, si: bool) {
        unsafe {
            let pon = |atributo: i32, valor: i32| {
                DwmSetWindowAttribute(ventana as HWND, atributo as _, &valor as *const i32 as _, 4);
            };
            pon(DWMWA_USE_IMMERSIVE_DARK_MODE as i32, 1);
            pon(DWMWA_SYSTEMBACKDROP_TYPE as i32, if si { DWMSBT_TRANSIENTWINDOW as i32 } else { DWMSBT_NONE as i32 });
        }
    }
}

pub use so::*;
