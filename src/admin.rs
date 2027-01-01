//! Los permisos. En Linux, instalar el servicio que maneja el teclado y el ratón. En Windows, abrirse
//! como administrador sin que pregunte cada vez:
//!
//! Windows no enseña las teclas a un programa normal mientras hay uno de administrador delante.
//! Para que los efectos respondan también ahí, NeoLuz tiene que ir igual. Se hace con una tarea
//! programada de Windows, que solo pide permiso el día que se crea.
//!
//! La tarea abre una copia guardada en «Archivos de programa», donde solo escribe un
//! administrador. Si abriera el exe de Descargas, cualquier programa podría cambiarlo por otro
//! y colarse con todos los permisos.

/// Opciones con las que NeoLuz se llama a sí mismo ya con permisos.
pub const PONER: &str = "--poner-admin";
pub const QUITAR: &str = "--quitar-admin";
/// La copia recién abierta sustituye a la que haya.
pub const RELEVAR: &str = "--relevar";

/// Se ha vuelto a abrir sola porque la ventana se había quedado en blanco.
pub const RECUPERADA: &str = "--recuperada";

pub fn tiene(opcion: &str) -> bool {
    std::env::args().any(|a| a == opcion)
}

/// La tarea, en el formato que entiende `schtasks`. Sin límite de tiempo (de serie la mataría a
/// los tres días) y también con batería.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn tarea(sid: &str, exe: &str) -> String {
    let limpio = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let (sid, exe, oculta) = (limpio(sid), limpio(exe), crate::bandeja::OCULTA);
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>NeoLuz</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{sid}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{sid}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
    <Enabled>true</Enabled>
  </Settings>
  <Actions Context="Author"><Exec><Command>{exe}</Command><Arguments>{oculta}</Arguments></Exec></Actions>
</Task>
"#
    )
}

#[cfg(not(windows))]
mod so {
    use crate::idioma::t;
    use std::process::Command;

    pub fn elevado() -> bool {
        false
    }
    pub fn activo() -> bool {
        false
    }
    pub fn anticuada() -> bool {
        false
    }

    const REGLA: &str = include_str!("../recursos/70-neoluz.rules");
    const SERVICIO: &str = include_str!("../recursos/neoluz.service");
    const PUERTA: &str = include_str!("../recursos/neoluz.socket");

    /// Instala o quita el servicio de Linux. La contraseña la pide el sistema; NeoLuz no la ve.
    /// El programa viaja abierto, no por su ruta: nadie puede cambiarlo mientras escribes.
    pub fn pedir(si: bool) -> Result<(), String> {
        let mut orden = Command::new("pkexec");
        orden.args(["/bin/sh", "-c"]);
        if si {
            let yo = std::fs::File::open("/proc/self/exe").map_err(|e| e.to_string())?;
            orden.args([include_str!("../recursos/instalar.sh"), "sh", REGLA, SERVICIO, PUERTA]).stdin(yo);
        } else {
            orden.args([include_str!("../recursos/quitar.sh"), "sh"]);
        }
        match orden.status().map(|s| s.code()) {
            Ok(Some(0)) => Ok(()),
            Ok(Some(4)) => Err(t("este Linux no usa systemd, y el servicio lo necesita").into()),
            Ok(Some(126 | 127)) => Err(t("no se ha dado el permiso").into()),
            Ok(c) => Err(crate::tf!("Linux ha dado el error {}", c.unwrap_or(-1))),
            Err(_) => Err(t("falta «pkexec», el programa que pide la contraseña").into()),
        }
    }

    #[cfg(test)]
    #[test]
    fn la_regla_nombra_los_aparatos_y_no_los_abre_a_todos() {
        use crate::{katboard, raton};
        for n in [katboard::VID, katboard::PID, raton::VID, raton::PID_CABLE, raton::PID_RECEPTOR] {
            assert!(REGLA.contains(&format!("{n:04x}")), "{n:04x}");
        }
        for l in REGLA.lines().filter(|l| l.starts_with("SUBSYSTEM")) {
            assert!(l.contains("GROUP=\"neoluz\"") && !l.contains("uaccess"), "{l}");
        }
    }
    pub fn atender() -> Option<i32> {
        None
    }
}

#[cfg(windows)]
mod so {
    use super::*;
    use std::{fs, mem::size_of, os::windows::process::CommandExt, path::PathBuf, process::Command, ptr::null, ptr::null_mut};
    use windows_sys::Win32::{
        Foundation::*, Security::Authorization::ConvertSidToStringSidW, Security::*, Storage::FileSystem::*, System::SystemInformation::GetSystemDirectoryW,
        System::Threading::*, UI::Shell::*,
    };

    const SIN_CONSOLA: u32 = 0x0800_0000;

    unsafe fn texto(p: *const u16) -> String {
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    }

    fn ancho(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    /// Si ese proceso tiene permisos de administrador. `None` si no se puede saber.
    pub unsafe fn proceso_elevado(proceso: HANDLE) -> Option<bool> {
        let mut t = null_mut();
        if OpenProcessToken(proceso, TOKEN_QUERY, &mut t) == 0 {
            return None;
        }
        let mut e = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut n = 0;
        let ok = GetTokenInformation(t, TokenElevation, &mut e as *mut _ as _, size_of::<TOKEN_ELEVATION>() as u32, &mut n);
        CloseHandle(t);
        (ok != 0).then_some(e.TokenIsElevated != 0)
    }

    pub fn elevado() -> bool {
        unsafe { proceso_elevado(GetCurrentProcess()) == Some(true) }
    }

    /// Identificador del usuario que está usando el programa.
    fn sid() -> Option<String> {
        unsafe {
            let mut t = null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t) == 0 {
                return None;
            }
            let mut b = [0u64; 32];
            let mut n = 0;
            let ok = GetTokenInformation(t, TokenUser, b.as_mut_ptr() as _, size_of_val(&b) as u32, &mut n);
            CloseHandle(t);
            let mut p = null_mut();
            if ok == 0 || ConvertSidToStringSidW((*(b.as_ptr() as *const TOKEN_USER)).User.Sid, &mut p) == 0 {
                return None;
            }
            let s = texto(p);
            LocalFree(p as _);
            Some(s)
        }
    }

    /// Se le pregunta a Windows y no a las variables de entorno, que las puede cambiar cualquiera.
    fn carpeta() -> Option<PathBuf> {
        unsafe {
            let mut p = null_mut();
            let r = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, 0, null_mut(), &mut p);
            (r == 0 && !p.is_null()).then(|| PathBuf::from(texto(p)).join("NeoLuz"))
        }
    }

    fn copia() -> Option<PathBuf> {
        Some(carpeta()?.join("neoluz.exe"))
    }

    fn marca() -> Option<PathBuf> {
        Some(carpeta()?.join("tarea.xml"))
    }

    pub fn activo() -> bool {
        marca().is_some_and(|m| m.exists())
    }

    /// Hay una copia puesta, pero no es igual que este programa.
    pub fn anticuada() -> bool {
        let (Some(c), Ok(yo)) = (copia(), std::env::current_exe()) else { return false };
        activo() && fs::read(c).ok() != fs::read(yo).ok()
    }

    fn schtasks(args: &[&std::ffi::OsStr]) -> bool {
        let mut b = [0u16; 260];
        let n = unsafe { GetSystemDirectoryW(b.as_mut_ptr(), 260) } as usize;
        let exe = PathBuf::from(String::from_utf16_lossy(&b[..n.min(260)])).join("schtasks.exe");
        Command::new(exe).args(args).creation_flags(SIN_CONSOLA).status().is_ok_and(|s| s.success())
    }

    fn poner() -> Result<(), i32> {
        let (dir, copia, marca) = (carpeta().ok_or(2)?, copia().ok_or(2)?, marca().ok_or(2)?);
        let yo = std::env::current_exe().map_err(|_| 2)?;
        fs::create_dir_all(&dir).map_err(|_| 2)?;
        let vieja = dir.join("neoluz.vieja.exe");
        let _ = fs::remove_file(&vieja);
        if fs::read(&copia).ok() != fs::read(&yo).ok() {
            // Un programa abierto no se puede pisar, pero sí cambiar de nombre.
            let _ = fs::rename(&copia, &vieja);
            if fs::copy(&yo, &copia).is_err() {
                let _ = fs::rename(&vieja, &copia);
                return Err(2);
            }
        }
        let xml = tarea(&sid().ok_or(3)?, &copia.display().to_string());
        let mut b = vec![0xFF, 0xFE];
        b.extend(xml.encode_utf16().flat_map(u16::to_le_bytes));
        fs::write(&marca, b).map_err(|_| 2)?;
        if !schtasks(&["/Create".as_ref(), "/TN".as_ref(), "NeoLuz".as_ref(), "/XML".as_ref(), marca.as_os_str(), "/F".as_ref()]) {
            let _ = fs::remove_file(&marca);
            return Err(3);
        }
        // Con la tarea sobra el inicio normal: se abriría dos veces.
        let _ = crate::bandeja::iniciar_al_encender(false);
        Command::new(&copia).arg(RELEVAR).spawn().map(|_| ()).map_err(|_| 4)
    }

    fn quitar() -> Result<(), i32> {
        if !schtasks(&["/Delete".as_ref(), "/TN".as_ref(), "NeoLuz".as_ref(), "/F".as_ref()]) {
            return Err(3);
        }
        fs::remove_file(marca().ok_or(2)?).map_err(|_| 2)?;
        for f in [copia(), carpeta().map(|c| c.join("neoluz.vieja.exe"))].into_iter().flatten() {
            if fs::remove_file(&f).is_err() && f.exists() {
                // Está en uso: se aparta con otro nombre y Windows la borra al reiniciar. Así, si se
                // vuelve a activar antes, no se lleva por delante la copia nueva.
                let aparte = f.with_extension(format!("{}.borrar", std::process::id()));
                let f = if fs::rename(&f, &aparte).is_ok() { aparte } else { f };
                unsafe { MoveFileExW(ancho(&f.display().to_string()).as_ptr(), null(), MOVEFILE_DELAY_UNTIL_REBOOT) };
            }
        }
        Ok(())
    }

    /// Lo que hace la copia con permisos: su encargo y salir.
    pub fn atender() -> Option<i32> {
        let r = if tiene(PONER) { poner() } else if tiene(QUITAR) { quitar() } else { return None };
        Some(r.err().unwrap_or(0))
    }

    /// Se abre a sí mismo con permisos (aquí es donde Windows pregunta) y espera a que acabe.
    pub fn pedir(si: bool) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let (verbo, exe, args) = (ancho("runas"), ancho(&exe.display().to_string()), ancho(if si { PONER } else { QUITAR }));
        unsafe {
            let mut i: SHELLEXECUTEINFOW = std::mem::zeroed();
            i.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
            i.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
            i.lpVerb = verbo.as_ptr();
            i.lpFile = exe.as_ptr();
            i.lpParameters = args.as_ptr();
            if ShellExecuteExW(&mut i) == 0 {
                return Err(if GetLastError() == ERROR_CANCELLED { crate::idioma::t("has dicho que no al permiso").into() } else { { let e = GetLastError(); crate::tf!("Windows ha dado el error {}", e) } });
            }
            let mut codigo = 1;
            WaitForSingleObject(i.hProcess, 60_000);
            GetExitCodeProcess(i.hProcess, &mut codigo);
            CloseHandle(i.hProcess);
            match codigo {
                0 => Ok(()),
                2 => Err(crate::idioma::t("no he podido escribir en Archivos de programa").into()),
                3 => Err(crate::idioma::t("Windows no ha aceptado la tarea programada").into()),
                4 => Err(crate::idioma::t("está puesto, pero la copia nueva no se ha abierto").into()),
                c => Err(crate::tf!("ha salido con el código {}", c)),
            }
        }
    }
}

pub use so::*;

#[cfg(test)]
mod tests {
    #[test]
    fn la_tarea_escapa_y_no_caduca() {
        let t = super::tarea("S-1-5-21-1", r"C:\A & B\neoluz.exe");
        assert!(t.contains(r"<Command>C:\A &amp; B\neoluz.exe</Command><Arguments>--segundo-plano</Arguments>"));
        assert!(t.contains("PT0S") && t.contains("HighestAvailable") && t.matches("S-1-5-21-1").count() == 2);
    }
}
