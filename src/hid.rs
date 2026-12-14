//! Acceso HID compartido por los orígenes que hablan con el Dispositivo (VXE, JBL, mando de
//! PS4): enumerar sus colecciones, abrirlas, saber cómo son y leer sus informes.
//!
//! Cada colección de nivel superior de un dispositivo HID es, para Windows, un dispositivo
//! aparte con su propia ruta.

use std::time::Duration;

use windows::Win32::Devices::DeviceAndDriverInstallation::{
    DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, SP_DEVICE_INTERFACE_DATA,
    SP_DEVICE_INTERFACE_DETAIL_DATA_W, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces,
    SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
};
use windows::Win32::Devices::HumanInterfaceDevice::{
    HIDP_CAPS, HIDP_STATUS_SUCCESS, HidD_FreePreparsedData, HidD_GetHidGuid, HidD_GetPreparsedData,
    HidP_GetCaps, PHIDP_PREPARSED_DATA,
};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile,
};
use windows::Win32::System::IO::{CancelIoEx, DeviceIoControl, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, ResetEvent, WaitForSingleObject};
use windows::core::PCWSTR;

/// Una colección HID de un receptor, tal como la describe Windows.
#[derive(Debug, Clone)]
pub struct Coleccion {
    /// Ruta de la interfaz, para abrirla.
    pub ruta: String,
    pub pagina_de_uso: u16,
    pub uso: u16,
    /// Largos de informe en bytes, contando el ID de informe.
    pub largo_entrada: u16,
    pub largo_salida: u16,
    pub largo_caracteristica: u16,
}

/// Las colecciones presentes cuya ruta contiene `fragmento` (en minúsculas, p. ej.
/// `"vid_373b&pid_1085&mi_01"`). Vacío si el receptor no está enchufado.
pub fn colecciones(fragmento: &str) -> Result<Vec<Coleccion>, String> {
    let mut lista = Vec::new();
    for ruta in rutas_hid()? {
        if !ruta.to_lowercase().contains(fragmento) {
            continue;
        }
        // Así se puede preguntar por las capacidades incluso de las colecciones que el
        // sistema abre en exclusiva (ratón, teclado).
        let Ok(manejador) = abrir_para_consultar(&ruta) else {
            continue;
        };
        if let Some(caps) = capacidades(&manejador) {
            lista.push(Coleccion {
                ruta,
                pagina_de_uso: caps.UsagePage,
                uso: caps.Usage,
                largo_entrada: caps.InputReportByteLength,
                largo_salida: caps.OutputReportByteLength,
                largo_caracteristica: caps.FeatureReportByteLength,
            });
        }
    }
    Ok(lista)
}

/// Un `HANDLE` que se cierra al soltarlo.
pub(crate) struct Manejador(pub(crate) HANDLE);

impl Drop for Manejador {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

// El manejador solo se usa desde un hilo a la vez; moverlo entre hilos es seguro.
unsafe impl Send for Manejador {}

/// Abre una colección sin permisos de lectura ni escritura: basta para preguntar por sus
/// capacidades y leer sus informes de característica, y no choca con quien la tenga
/// abierta (el sistema, QuantumENGINE).
pub(crate) fn abrir_para_consultar(ruta: &str) -> windows::core::Result<Manejador> {
    abrir(ruta, 0)
}

/// Abre una colección para leer sus informes de entrada y enviarle informes de salida.
pub(crate) fn abrir_para_hablar(ruta: &str) -> windows::core::Result<Manejador> {
    abrir(ruta, GENERIC_READ.0 | GENERIC_WRITE.0)
}

/// Abre una ruta HID para E/S solapada (con tiempo límite, ver [`Solapada`]).
fn abrir(ruta: &str, acceso: u32) -> windows::core::Result<Manejador> {
    let ruta_ancha: Vec<u16> = ruta.encode_utf16().chain([0]).collect();
    unsafe {
        CreateFileW(
            PCWSTR(ruta_ancha.as_ptr()),
            acceso,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED,
            None,
        )
    }
    .map(Manejador)
}

/// E/S solapada con tiempo límite sobre una colección: así una petición que el receptor no
/// contesta no deja bloqueado el hilo que la hace.
pub(crate) struct Solapada {
    evento: Manejador,
}

impl Solapada {
    pub(crate) fn nueva() -> Result<Self, String> {
        unsafe { CreateEventW(None, true, false, PCWSTR::null()) }
            .map(|evento| Self {
                evento: Manejador(evento),
            })
            .map_err(|e| format!("no se pudo crear el evento: {e}"))
    }

    /// Lanza `operacion` (que recibe el `OVERLAPPED` que debe usar) sobre `manejador` y
    /// espera a que termine. Devuelve los bytes transferidos, o `Ok(None)` si no termina en
    /// `espera` (`None` = esperar sin límite): entonces se cancela.
    ///
    /// # Safety
    /// Los búferes que use `operacion` deben seguir vivos hasta que esto vuelva; al volver,
    /// el sistema ya no los toca.
    pub(crate) unsafe fn ejecutar(
        &self,
        manejador: &Manejador,
        espera: Option<Duration>,
        operacion: impl FnOnce(*mut OVERLAPPED) -> windows::core::Result<()>,
    ) -> Result<Option<u32>, String> {
        let mut solapada = OVERLAPPED {
            hEvent: self.evento.0,
            ..Default::default()
        };
        let mut transferidos = 0u32;
        unsafe {
            let _ = ResetEvent(self.evento.0);
            if let Err(e) = operacion(&mut solapada)
                && e.code() != ERROR_IO_PENDING.to_hresult()
            {
                return Err(e.to_string());
            }
            let milisegundos = espera.map_or(INFINITE, |d| {
                d.as_millis().min(u128::from(INFINITE - 1)) as u32
            });
            let resultado = WaitForSingleObject(self.evento.0, milisegundos);
            if resultado != WAIT_OBJECT_0 {
                // Se cancela y se espera a que la cancelación termine: los búferes no
                // pueden quedar en manos del sistema al salir de aquí.
                let _ = CancelIoEx(manejador.0, Some(&solapada));
                let _ = GetOverlappedResult(manejador.0, &solapada, &mut transferidos, true);
                return if resultado == WAIT_TIMEOUT {
                    Ok(None)
                } else {
                    Err(format!(
                        "la espera falló: {}",
                        windows::core::Error::from_thread()
                    ))
                };
            }
            GetOverlappedResult(manejador.0, &solapada, &mut transferidos, false)
                .map_err(|e| e.to_string())?;
        }
        Ok(Some(transferidos))
    }
}

/// `IOCTL_HID_GET_FEATURE` (`hidclass.h`): lo que hace `HidD_GetFeature` por dentro, aquí
/// con E/S solapada para poder ponerle tiempo límite.
const IOCTL_HID_GET_FEATURE: u32 = 0x000B_0192;

/// Pide el informe de característica `id` (de `largo` bytes como mucho, ID de informe
/// incluido) y lo devuelve entero. `Ok(None)` si no contesta en `espera`.
pub(crate) fn leer_caracteristica(
    manejador: &Manejador,
    solapada: &Solapada,
    id: u8,
    largo: usize,
    espera: Duration,
) -> Result<Option<Vec<u8>>, String> {
    let mut bufer = vec![0u8; largo.max(2)];
    bufer[0] = id;
    let largo = bufer.len() as u32;
    let puntero = bufer.as_mut_ptr().cast();
    // El búfer vive hasta el final de la función, más allá de `ejecutar`.
    let leido = unsafe {
        solapada.ejecutar(manejador, Some(espera), |solapada| {
            DeviceIoControl(
                manejador.0,
                IOCTL_HID_GET_FEATURE,
                Some(puntero),
                largo,
                Some(puntero),
                largo,
                None,
                Some(solapada),
            )
        })?
    };
    Ok(leido.map(|_| bufer))
}

/// Espera el siguiente informe de entrada (de `largo` bytes como mucho, ID de informe
/// incluido). `Ok(None)` si no llega ninguno en `espera` (`None` = esperar sin límite).
pub(crate) fn leer_entrada(
    manejador: &Manejador,
    solapada: &Solapada,
    largo: usize,
    espera: Option<Duration>,
) -> Result<Option<Vec<u8>>, String> {
    let mut bufer = vec![0u8; largo.max(1)];
    // El búfer vive hasta el final de la función, más allá de `ejecutar`.
    let leidos = unsafe {
        solapada.ejecutar(manejador, espera, |solapada| {
            ReadFile(manejador.0, Some(&mut bufer), None, Some(solapada))
        })?
    };
    Ok(leidos.map(|leidos| {
        bufer.truncate(leidos as usize);
        bufer
    }))
}

fn capacidades(manejador: &Manejador) -> Option<HIDP_CAPS> {
    unsafe {
        let mut datos = PHIDP_PREPARSED_DATA::default();
        if !HidD_GetPreparsedData(manejador.0, &mut datos) {
            return None;
        }
        let mut caps = HIDP_CAPS::default();
        let estado = HidP_GetCaps(datos, &mut caps);
        let _ = HidD_FreePreparsedData(datos);
        (estado == HIDP_STATUS_SUCCESS).then_some(caps)
    }
}

/// Rutas de todas las interfaces HID presentes.
fn rutas_hid() -> Result<Vec<String>, String> {
    let mut rutas = Vec::new();
    unsafe {
        let guid = HidD_GetHidGuid();
        let conjunto = SetupDiGetClassDevsW(
            Some(&guid),
            PCWSTR::null(),
            None,
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        )
        .map_err(|e| format!("SetupDiGetClassDevs falló: {e}"))?;
        for indice in 0.. {
            let mut interfaz = SP_DEVICE_INTERFACE_DATA {
                cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                ..Default::default()
            };
            if SetupDiEnumDeviceInterfaces(conjunto, None, &guid, indice, &mut interfaz).is_err() {
                break;
            }
            let mut largo = 0u32;
            let _ = SetupDiGetDeviceInterfaceDetailW(
                conjunto,
                &interfaz,
                None,
                0,
                Some(&mut largo),
                None,
            );
            if (largo as usize) < size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() {
                continue;
            }
            // Búfer de u64 para que el detalle quede bien alineado.
            let mut bufer = vec![0u64; (largo as usize).div_ceil(8)];
            let detalle = bufer
                .as_mut_ptr()
                .cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
            (*detalle).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(
                conjunto,
                &interfaz,
                Some(detalle),
                largo,
                None,
                None,
            )
            .is_err()
            {
                continue;
            }
            let inicio = std::ptr::addr_of!((*detalle).DevicePath).cast::<u16>();
            let maximo = (largo as usize - 4) / 2;
            let caracteres = std::slice::from_raw_parts(inicio, maximo);
            let fin = caracteres.iter().position(|&c| c == 0).unwrap_or(maximo);
            rutas.push(String::from_utf16_lossy(&caracteres[..fin]));
        }
        let _ = SetupDiDestroyDeviceInfoList(conjunto);
    }
    Ok(rutas)
}
