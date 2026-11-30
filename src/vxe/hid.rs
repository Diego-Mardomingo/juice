//! Transporte HID del receptor VXE: localizar la colección que habla el protocolo, enviarle
//! informes de salida y leer sus informes de entrada con tiempo límite.
//!
//! Cada identificador abierto tiene su propia cola de informes de entrada, así que varios
//! lectores (el Lector y la escucha de avisos) no se pisan.

use std::time::Duration;

use windows::Win32::Devices::HumanInterfaceDevice::HidD_SetOutputReport;
use windows::Win32::Storage::FileSystem::ReadFile;

pub use crate::hid::Coleccion;
use crate::hid::{Manejador, Solapada, abrir_para_hablar};

/// Fragmento (en minúsculas) de la ruta de las colecciones de la interfaz MI_01 del receptor.
const RUTA_RECEPTOR: &str = "vid_373b&pid_1085&mi_01";

/// Las colecciones presentes de la interfaz MI_01 del receptor. Vacío si no está enchufado.
pub fn colecciones() -> Result<Vec<Coleccion>, String> {
    crate::hid::colecciones(RUTA_RECEPTOR)
}

/// Una colección abierta para enviar y recibir informes.
pub struct Receptor {
    manejador: Manejador,
    /// E/S solapada de [`Receptor::recibir`].
    solapada: Solapada,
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
        let manejador = abrir_para_hablar(&coleccion.ruta)
            .map_err(|e| format!("no se pudo abrir la colección: {e}"))?;
        Ok(Self {
            manejador,
            solapada: Solapada::nueva()?,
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
        // El búfer vive hasta el final de la función, más allá de `ejecutar`.
        let leidos = unsafe {
            self.solapada
                .ejecutar(&self.manejador, espera, |solapada| {
                    ReadFile(self.manejador.0, Some(&mut bufer), None, Some(solapada))
                })
                .map_err(|e| format!("la lectura falló: {e}"))?
        };
        let Some(leidos) = leidos else {
            return Ok(None);
        };
        bufer.truncate(leidos as usize);
        Ok(Some(bufer))
    }
}
