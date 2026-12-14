//! Lector: hilo trabajador que lee los Dispositivos sin bloquear el hilo de UI.
//!
//! Junta en cada ciclo las lecturas de Bluetooth, del ratón VXE, de los cascos JBL y de los
//! mandos de PS4. Lee al
//! arrancar, cada [`INTERVALO`], cuando se le pide con [`Lector::refrescar`] y cuando el
//! ratón VXE avisa de un cambio. Tras cada lectura avisa a la ventana `destino` con [`WM_JUICE_LECTURAS`]; el hilo de
//! UI recoge entonces las lecturas con [`Lector::recoger`].

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use crate::bluetooth;
use crate::jbl;
use crate::nucleo::Lectura;
use crate::ps4;
use crate::registro::registrar;
use crate::vxe;

/// Mensaje que recibe el destino cuando hay lecturas nuevas.
pub const WM_JUICE_LECTURAS: u32 = WM_APP + 2;

/// Cada cuánto se leen todos los Dispositivos aunque nadie lo pida. Corto para que conectar
/// o desconectar algo se vea casi al momento, y más corto que lo que tarda el ratón VXE en
/// dormirse (6–10 s): cada vez que se usa, se lee despierto al menos una vez. Una lectura
/// cuesta unos 30 ms en este hilo, casi todo esperando a los Dispositivos.
const INTERVALO: Duration = Duration::from_secs(2);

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
            Ok(_) => {
                // Los avisos del ratón VXE piden una lectura inmediata. La escucha termina
                // cuando el hilo trabajador ya no está para atenderla.
                let avisos = refrescos.clone();
                if let Err(e) = vxe::escuchar_avisos(move || avisos.send(()).is_ok()) {
                    registrar(format!(
                        "lector: no se pudo crear el hilo de avisos VXE: {e}"
                    ));
                }
                Some(Self {
                    refrescos,
                    lecturas,
                })
            }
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
    let mut memoria_vxe = vxe::Memoria::default();
    loop {
        let bluetooth::Ciclo {
            mut lecturas,
            mut fallos,
        } = bluetooth::leer();
        let consulta = vxe::consultar();
        if let Err(fallo) = &consulta {
            fallos.push(format!("vxe: {fallo}"));
        }
        lecturas.extend(memoria_vxe.leer(consulta, Instant::now()));
        // Un fallo de los JBL cuenta como desconectados en este ciclo.
        match jbl::consultar() {
            Ok(jbl::Estado::Conectados(nivel)) => lecturas.push(jbl::lectura(nivel)),
            Ok(jbl::Estado::SinReceptor | jbl::Estado::Desconectados) => {}
            Err(fallo) => fallos.push(format!("jbl: {fallo}")),
        }
        lecturas.extend(ps4::leer(&mut fallos));
        // Un fallo que se repite en cada ciclo se registra solo la primera vez.
        for fallo in &fallos {
            if !fallos_anteriores.contains(fallo) {
                registrar(fallo);
            }
        }
        fallos_anteriores = fallos;

        if envio.send(lecturas).is_err() {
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
