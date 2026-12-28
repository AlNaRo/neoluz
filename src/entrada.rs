//! Pulsaciones globales con Raw Input de Windows.
//!
//! No es un "hook": Windows nos entrega una copia de las pulsaciones y no se modifican ni
//! se bloquean. Solo se guarda en memoria qué tecla y cuándo, el tiempo que dura el efecto.

/// Código de escaneo de una tecla que se acaba de pulsar o soltar.
#[derive(Clone, Copy, Debug)]
pub struct Evento {
    pub scan: u16,
    pub pulsada: bool,
}

#[cfg(windows)]
pub fn escuchar(aviso: impl Fn(Evento) + Send + 'static) {
    std::thread::spawn(move || unsafe { windows::bucle(aviso) });
}

#[cfg(not(windows))]
pub fn escuchar(_aviso: impl Fn(Evento) + Send + 'static) {}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::{mem::size_of, ptr::null, ptr::null_mut};
    use windows_sys::Win32::{Foundation::*, System::LibraryLoader::GetModuleHandleW, UI::Input::*, UI::WindowsAndMessaging::*};

    unsafe fn registrar(hwnd: HWND) {
        let d = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd };
        RegisterRawInputDevices(&d, 1, size_of::<RAWINPUTDEVICE>() as u32);
    }

    pub unsafe fn bucle(aviso: impl Fn(Evento)) {
        let clase: Vec<u16> = "STATIC\0".encode_utf16().collect();
        // Ventana invisible que solo recibe mensajes.
        let hwnd = CreateWindowExW(0, clase.as_ptr(), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), GetModuleHandleW(null()), null());
        if hwnd.is_null() {
            return;
        }
        registrar(hwnd);
        // La biblioteca de ventanas también se apunta al teclado y solo puede haber un
        // destinatario por programa, así que nos volvemos a apuntar cada 2 segundos.
        SetTimer(hwnd, 1, 2000, None);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            match msg.message {
                WM_TIMER => registrar(hwnd),
                WM_INPUT => {
                    let mut ri: RAWINPUT = std::mem::zeroed();
                    let mut n = size_of::<RAWINPUT>() as u32;
                    let leidos = GetRawInputData(msg.lParam as HRAWINPUT, RID_INPUT, &mut ri as *mut _ as *mut _, &mut n, size_of::<RAWINPUTHEADER>() as u32);
                    if leidos != u32::MAX && leidos > 0 && ri.header.dwType == RIM_TYPEKEYBOARD {
                        let k = ri.data.keyboard;
                        let extendida = k.Flags & RI_KEY_E0 as u16 != 0;
                        let scan = (k.MakeCode & 0xFF) | if extendida { 0xE000 } else { 0 };
                        let pulsada = k.Flags & RI_KEY_BREAK as u16 == 0;
                        aviso(Evento { scan, pulsada });
                    }
                }
                _ => {}
            }
            DispatchMessageW(&msg);
        }
    }
}
