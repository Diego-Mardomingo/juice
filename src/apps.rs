//! Apps de la barra: hasta dónde llegan los botones de las apps en la barra de tareas,
//! para que el Widget sepa cuánto sitio libre le queda a su izquierda (el ajuste
//! automático).
//!
//! Windows no da ese dato por ninguna API: se lee con UI Automation, buscando los botones
//! de la lista de apps (`Taskbar.TaskListButtonAutomationPeer`) dentro de `Shell_TrayWnd`
//! y quedándose con el borde derecho del último. Cuesta unos 20 ms (preguntar a Explorer
//! de otro proceso), así que se hace en un hilo aparte y solo cuando algo puede haber
//! cambiado: al pedirlo (una ventana se abre o se cierra, la barra cambia) y, por si acaso,
//! cada [`INTERVALO`]. Cuando el borde cambia avisa al destino con [`WM_JUICE_APPS`].

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::MapWindowPoints;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, TreeScope_Descendants, UIA_ClassNamePropertyId,
};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_APP};
use windows::core::{BSTR, Result, w};

use crate::registro::registrar;

/// Mensaje que recibe el destino cuando cambia el borde derecho de las apps. `lparam`
/// lleva la x en píxeles de cliente de `Shell_TrayWnd` (como el borde de la bandeja), o
/// [`SIN_DATO`] si no se sabe.
pub const WM_JUICE_APPS: u32 = WM_APP + 13;

/// Valor de `lparam` de [`WM_JUICE_APPS`] cuando no se sabe dónde acaban las apps.
pub const SIN_DATO: i32 = i32::MIN;

/// Cada cuánto se mide aunque nadie lo pida (anclar una app no avisa de nada).
const INTERVALO: Duration = Duration::from_secs(5);

/// Tras un aviso se mide varias veces: el botón de una app nueva entra (y uno que se va
/// sale) con una animación, y la barra centrada se recoloca entera.
const MEDIDAS_TRAS_AVISO: [Duration; 3] = [
    Duration::from_millis(150),
    Duration::from_millis(600),
    Duration::from_millis(1500),
];

/// Clase de UI Automation de los botones de la lista de apps de la barra de Windows 11.
const CLASE_BOTON: &str = "Taskbar.TaskListButtonAutomationPeer";

/// Hueco que se deja entre la última app y el Widget (DIP).
pub const HUECO_TRAS_LAS_APPS: f32 = 8.0;

/// Ancho en píxeles que le queda al Widget entre la última app (que acaba en `fin_apps`)
/// y la bandeja (que empieza en `borde_bandeja`), dejando [`HUECO_TRAS_LAS_APPS`].
pub fn espacio_libre(borde_bandeja: i32, fin_apps: i32, escala: f32) -> i32 {
    let hueco = (HUECO_TRAS_LAS_APPS * escala).round() as i32;
    (borde_bandeja - fin_apps - hueco).max(0)
}

pub struct MedidorApps {
    /// Cada mensaje pide medir pronto. Al soltar el medidor el hilo termina.
    avisos: Sender<()>,
}

impl MedidorApps {
    /// Arranca el hilo. `None` si el sistema no deja crearlo.
    pub fn arrancar(destino: HWND) -> Option<Self> {
        let (avisos, recibidos) = mpsc::channel();
        let destino = destino.0 as isize;
        let hilo = thread::Builder::new()
            .name("apps".into())
            .spawn(move || bucle(HWND(destino as *mut _), &recibidos));
        match hilo {
            Ok(_) => Some(Self { avisos }),
            Err(e) => {
                registrar(format!("apps: no se pudo crear el hilo: {e}"));
                None
            }
        }
    }

    /// Algo ha podido mover los botones de las apps: se mide en breve.
    pub fn medir_pronto(&self) {
        let _ = self.avisos.send(());
    }
}

fn bucle(destino: HWND, avisos: &Receiver<()>) {
    let uia = unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .and_then(|()| {
                CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
            })
    };
    let uia = match uia {
        Ok(uia) => uia,
        Err(e) => {
            registrar(format!("apps: UI Automation no está disponible: {e}"));
            return;
        }
    };
    let mut ultimo: Option<Option<i32>> = None;
    let mut ultimo_fallo: Option<String> = None;
    let mut pendientes: Vec<Instant> = vec![Instant::now()];
    loop {
        let ahora = Instant::now();
        let siguiente = pendientes
            .iter()
            .copied()
            .min()
            .unwrap_or(ahora + INTERVALO);
        match avisos.recv_timeout(siguiente.saturating_duration_since(ahora)) {
            Ok(()) => {
                // Varios avisos seguidos se juntan en una sola tanda de medidas.
                while avisos.try_recv().is_ok() {}
                let ahora = Instant::now();
                pendientes = MEDIDAS_TRAS_AVISO.iter().map(|d| ahora + *d).collect();
                continue;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let ahora = Instant::now();
        pendientes.retain(|t| *t > ahora);
        let medida = match fin_de_las_apps(&uia) {
            Ok(fin) => {
                ultimo_fallo = None;
                fin
            }
            Err(e) => {
                let fallo = e.to_string();
                if ultimo_fallo.as_deref() != Some(fallo.as_str()) {
                    registrar(format!("apps: no se pudo medir la barra: {fallo}"));
                    ultimo_fallo = Some(fallo);
                }
                None
            }
        };
        if ultimo != Some(medida) {
            ultimo = Some(medida);
            let valor = medida.unwrap_or(SIN_DATO);
            let enviado = unsafe {
                PostMessageW(
                    Some(destino),
                    WM_JUICE_APPS,
                    WPARAM(0),
                    LPARAM(valor as isize),
                )
            };
            if enviado.is_err() {
                return;
            }
        }
    }
}

/// Borde derecho del último botón de app de la barra principal, en píxeles de cliente de
/// la barra; `None` si no hay ninguno o no está la barra.
pub fn fin_de_las_apps(uia: &IUIAutomation) -> Result<Option<i32>> {
    unsafe {
        let Ok(barra) = FindWindowW(w!("Shell_TrayWnd"), None) else {
            return Ok(None);
        };
        let raiz = uia.ElementFromHandle(barra)?;
        let condicion = uia.CreatePropertyCondition(
            UIA_ClassNamePropertyId,
            &VARIANT::from(BSTR::from(CLASE_BOTON)),
        )?;
        let botones = raiz.FindAll(TreeScope_Descendants, &condicion)?;
        let mut fin = None;
        for i in 0..botones.Length()? {
            let caja = botones.GetElement(i)?.CurrentBoundingRectangle()?;
            if caja.right > caja.left {
                fin = Some(fin.map_or(caja.right, |f: i32| f.max(caja.right)));
            }
        }
        Ok(fin.map(|x| {
            let mut punto = [POINT { x, y: 0 }];
            MapWindowPoints(None, Some(barra), &mut punto);
            punto[0].x
        }))
    }
}
