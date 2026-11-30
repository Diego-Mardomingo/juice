//! Lector: hilo trabajador que lee los Dispositivos sin bloquear el hilo de UI.
//!
//! Lee al arrancar, cada [`INTERVALO`] y cuando se le pide con [`Lector::refrescar`].
//! Tras cada lectura avisa a la ventana `destino` con [`WM_JUICE_LECTURAS`]; el hilo de
//! UI recoge entonces las lecturas con [`Lector::recoger`].

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use crate::bluetooth;
use crate::nucleo::Lectura;
use crate::registro::registrar;

/// Mensaje que recibe el destino cuando hay lecturas nuevas.
pub const WM_JUICE_LECTURAS: u32 = WM_APP + 2;

/// Cada cuánto se leen los Dispositivos aunque nadie lo pida.
const INTERVALO: Duration = Duration::from_secs(30);

pub struct Lector {
    /// Cada mensaje pide una lectura inmediata. Al soltar el `Lector` el hilo termina.
    refrescos: Sender<()>,
    lecturas: Receiver<Vec<Lectura>>,
}

impl Lector {
    /// Arranca el hilo trabajador. `None` si el sistema no deja crear el hilo.
    pub fn arrancar(destino: HWND) -> Option<Self> {
        let (refrescos, peticiones) = mpsc::channel();
        let (envio, lecturas) = mpsc::channel();
        // Un HWND no se puede mover entre hilos tal cual: se pasa como número.
        let destino = destino.0 as isize;
        let hilo = thread::Builder::new()
            .name("lector".into())
            .spawn(move || bucle(HWND(destino as *mut _), &peticiones, &envio));
        match hilo {
            Ok(_) => Some(Self {
                refrescos,
                lecturas,
            }),
            Err(e) => {
                registrar(format!("lector: no se pudo crear el hilo: {e}"));
                None
            }
        }
    }

    /// Pide una lectura inmediata.
    pub fn refrescar(&self) {
        let _ = self.refrescos.send(());
    }

    /// Las lecturas más recientes que haya pendientes, si hay alguna.
    pub fn recoger(&self) -> Option<Vec<Lectura>> {
        self.lecturas.try_iter().last()
    }
}

fn bucle(destino: HWND, peticiones: &Receiver<()>, envio: &Sender<Vec<Lectura>>) {
    let mut fallos_anteriores = Vec::new();
    loop {
        let ciclo = bluetooth::leer();
        // Un fallo que se repite en cada ciclo se registra solo la primera vez.
        for fallo in &ciclo.fallos {
            if !fallos_anteriores.contains(fallo) {
                registrar(fallo);
            }
        }
        fallos_anteriores = ciclo.fallos;

        if envio.send(ciclo.lecturas).is_err() {
            return;
        }
        unsafe {
            let _ = PostMessageW(Some(destino), WM_JUICE_LECTURAS, WPARAM(0), LPARAM(0));
        }

        match peticiones.recv_timeout(INTERVALO) {
            // Varias peticiones seguidas cuentan como una.
            Ok(()) => while peticiones.try_recv().is_ok() {},
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}
