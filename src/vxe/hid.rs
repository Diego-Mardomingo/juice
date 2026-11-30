//! Transporte HID del receptor VXE: localizar la colección que habla el protocolo, enviarle
//! informes de salida y leer sus informes de entrada con tiempo límite.
//!
//! Cada colección de nivel superior de un dispositivo HID es, para Windows, un dispositivo
//! aparte con su propia ruta. Cada identificador abierto tiene su propia cola de informes de
//! entrada, así que varios lectores (el Lector y la escucha de avisos) no se pisan.

use std::time::Duration;

use windows::Win32::Devices::DeviceAndDriverInstallation::{
    DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, SP_DEVICE_INTERFACE_DATA,
    SP_DEVICE_INTERFACE_DETAIL_DATA_W, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces,
    SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
};
use windows::Win32::Devices::HumanInterfaceDevice::{
    HIDP_CAPS, HIDP_STATUS_SUCCESS, HidD_FreePreparsedData, HidD_GetHidGuid, HidD_GetPreparsedData,
    HidD_SetOutputReport, HidP_GetCaps, PHIDP_PREPARSED_DATA,
};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, ResetEvent, WaitForSingleObject};
use windows::core::PCWSTR;

/// Fragmento (en minúsculas) de la ruta de las colecciones de la interfaz MI_01 del receptor.
const RUTA_RECEPTOR: &str = "vid_373b&pid_1085&mi_01";

/// Una colección HID del receptor, tal como la describe Windows.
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

/// Las colecciones presentes de la interfaz MI_01 del receptor. Vacío si no está enchufado.
pub fn colecciones() -> Result<Vec<Coleccion>, String> {
    let mut lista = Vec::new();
    for ruta in rutas_hid()? {
        if !ruta.to_lowercase().contains(RUTA_RECEPTOR) {
            continue;
        }
        // Sin permisos de lectura ni escritura se puede preguntar por las capacidades
        // incluso de las colecciones que el sistema abre en exclusiva (ratón, teclado).
        let Ok(manejador) = abrir(&ruta, 0) else {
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

/// Una colección abierta para enviar y recibir informes.
pub struct Receptor {
    manejador: Manejador,
    /// Evento de la E/S solapada de [`Receptor::recibir`].
    evento: Manejador,
    largo_entrada: usize,
    largo_salida: usize,
}

impl Receptor {
    /// Abre la primera colección del receptor cuyo informe de salida mide `largo_salida`
    /// bytes. `Ok(None)` si el receptor no está enchufado.
    pub fn abrir(largo_salida: u16) -> Result<Option<Self>, String> {
        let Some(coleccion) = colecciones()?
            .into_iter()
            .find(|c| c.largo_salida == largo_salida)
        else {
            return Ok(None);
        };
        Self::abrir_coleccion(&coleccion).map(Some)
    }

    /// Abre una colección concreta.
    pub fn abrir_coleccion(coleccion: &Coleccion) -> Result<Self, String> {
        let manejador = abrir(&coleccion.ruta, GENERIC_READ.0 | GENERIC_WRITE.0)
            .map_err(|e| format!("no se pudo abrir la colección: {e}"))?;
        let evento = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }
            .map(Manejador)
            .map_err(|e| format!("no se pudo crear el evento: {e}"))?;
        Ok(Self {
            manejador,
            evento,
            largo_entrada: coleccion.largo_entrada.into(),
            largo_salida: coleccion.largo_salida.into(),
        })
    }

    /// Envía un informe de salida por transferencia de control (`HidD_SetOutputReport`).
    /// El primer byte es el ID de informe.
    pub fn enviar(&self, informe: &[u8]) -> Result<(), String> {
        if informe.len() != self.largo_salida {
            return Err(format!(
                "el informe mide {} bytes y la colección espera {}",
                informe.len(),
                self.largo_salida
            ));
        }
        let ok = unsafe {
            HidD_SetOutputReport(
                self.manejador.0,
                informe.as_ptr().cast(),
                informe.len() as u32,
            )
        };
        if ok {
            Ok(())
        } else {
            Err(format!(
                "HidD_SetOutputReport falló: {}",
                windows::core::Error::from_thread()
            ))
        }
    }

    /// Espera el siguiente informe de entrada. `Ok(None)` si no llega ninguno en `espera`
    /// (`None` = esperar sin límite).
    pub fn recibir(&self, espera: Option<Duration>) -> Result<Option<Vec<u8>>, String> {
        let mut bufer = vec![0u8; self.largo_entrada.max(1)];
        let mut solapada = OVERLAPPED {
            hEvent: self.evento.0,
            ..Default::default()
        };
        let mut leidos = 0u32;
        unsafe {
            let _ = ResetEvent(self.evento.0);
            if let Err(e) = ReadFile(
                self.manejador.0,
                Some(&mut bufer),
                None,
                Some(&mut solapada),
            ) && e.code() != ERROR_IO_PENDING.to_hresult()
            {
                return Err(format!("ReadFile falló: {e}"));
            }
            let milisegundos = espera.map_or(INFINITE, |d| {
                d.as_millis().min(u128::from(INFINITE - 1)) as u32
            });
            let espera = WaitForSingleObject(self.evento.0, milisegundos);
            if espera == WAIT_TIMEOUT {
                // Se cancela y se espera a que la cancelación termine: el búfer no puede
                // quedar en manos del sistema al salir de aquí.
                let _ = CancelIoEx(self.manejador.0, Some(&solapada));
                let _ = GetOverlappedResult(self.manejador.0, &solapada, &mut leidos, true);
                return Ok(None);
            }
            if espera != WAIT_OBJECT_0 {
                let _ = CancelIoEx(self.manejador.0, Some(&solapada));
                let _ = GetOverlappedResult(self.manejador.0, &solapada, &mut leidos, true);
                return Err(format!(
                    "la espera falló: {}",
                    windows::core::Error::from_thread()
                ));
            }
            GetOverlappedResult(self.manejador.0, &solapada, &mut leidos, false)
                .map_err(|e| format!("la lectura falló: {e}"))?;
        }
        bufer.truncate(leidos as usize);
        Ok(Some(bufer))
    }
}

/// Un `HANDLE` que se cierra al soltarlo.
struct Manejador(HANDLE);

impl Drop for Manejador {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

// El manejador solo se usa desde un hilo a la vez; moverlo entre hilos es seguro.
unsafe impl Send for Manejador {}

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
