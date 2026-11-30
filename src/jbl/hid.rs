//! Transporte HID del receptor JBL: localizar la colección de los informes de
//! característica y leerlos.
//!
//! **Solo lectura.** La colección se abre sin permisos de lectura ni escritura (así no choca
//! con QuantumENGINE) y solo se piden informes de característica (lo que hace
//! `HidD_GetFeature`). Nunca se envía nada al receptor: algunos IDs (`0xF0`–`0xF6`, `0x9A`)
//! podrían ser el canal de firmware.

use std::time::Duration;

use windows::Win32::System::IO::DeviceIoControl;

use crate::hid::{Coleccion, Manejador, Solapada, abrir_para_consultar, colecciones};

/// Fragmento (en minúsculas) de la ruta de las colecciones del receptor.
pub const RUTA_RECEPTOR: &str = "vid_0ecb&pid_2115";

// Página de uso, uso y largo de característica de la colección que guarda el enlace y la
// batería. En el equipo del usuario es `MI_05&COL02`, pero se busca por estos valores.
const PAGINA_DE_USO: u16 = 0x0001;
const USO: u16 = 0x0000;
const LARGO_CARACTERISTICA: u16 = 64;

/// `IOCTL_HID_GET_FEATURE` (`hidclass.h`): lo que hace `HidD_GetFeature` por dentro, aquí
/// con E/S solapada para poder ponerle tiempo límite.
const IOCTL_HID_GET_FEATURE: u32 = 0x000B_0192;

/// Cuánto se espera un informe. El receptor contesta en milisegundos.
const ESPERA_INFORME: Duration = Duration::from_secs(1);

/// La colección del receptor que guarda el enlace y la batería. `None` si no está enchufado.
pub fn coleccion() -> Result<Option<Coleccion>, String> {
    Ok(colecciones(RUTA_RECEPTOR)?.into_iter().find(|c| {
        c.pagina_de_uso == PAGINA_DE_USO
            && c.uso == USO
            && c.largo_caracteristica == LARGO_CARACTERISTICA
    }))
}

/// La colección del receptor, abierta para leer sus informes de característica.
pub struct Receptor {
    manejador: Manejador,
    solapada: Solapada,
    largo_caracteristica: usize,
}

impl Receptor {
    /// Abre la colección del receptor. `Ok(None)` si no está enchufado.
    pub fn abrir() -> Result<Option<Self>, String> {
        let Some(coleccion) = coleccion()? else {
            return Ok(None);
        };
        Self::abrir_coleccion(&coleccion).map(Some)
    }

    /// Abre una colección concreta, sin permisos de lectura ni escritura.
    pub fn abrir_coleccion(coleccion: &Coleccion) -> Result<Self, String> {
        let manejador = abrir_para_consultar(&coleccion.ruta)
            .map_err(|e| format!("no se pudo abrir la colección: {e}"))?;
        Ok(Self {
            manejador,
            solapada: Solapada::nueva()?,
            largo_caracteristica: coleccion.largo_caracteristica.into(),
        })
    }

    /// Lee el informe de característica `id`, ID de informe incluido. Si el receptor no
    /// contesta en [`ESPERA_INFORME`], es un fallo.
    pub fn leer(&self, id: u8) -> Result<Vec<u8>, String> {
        let mut bufer = vec![0u8; self.largo_caracteristica.max(2)];
        bufer[0] = id;
        let largo = bufer.len() as u32;
        let puntero = bufer.as_mut_ptr().cast();
        // El búfer vive hasta el final de la función, más allá de `ejecutar`.
        let leido = unsafe {
            self.solapada
                .ejecutar(&self.manejador, Some(ESPERA_INFORME), |solapada| {
                    DeviceIoControl(
                        self.manejador.0,
                        IOCTL_HID_GET_FEATURE,
                        Some(puntero),
                        largo,
                        Some(puntero),
                        largo,
                        None,
                        Some(solapada),
                    )
                })
                .map_err(|e| format!("la lectura de {id:#04X} falló: {e}"))?
        };
        match leido {
            Some(_) => Ok(bufer),
            None => Err(format!("el receptor no contestó a {id:#04X}")),
        }
    }
}
