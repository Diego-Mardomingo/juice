//! Preferencias: lo que juice recuerda entre reinicios, en un archivo TOML legible
//! (`%APPDATA%\juice\preferencias.toml`).
//!
//! Nunca impiden arrancar: si el archivo falta o está corrupto se empieza de cero (y el
//! corrupto se anota en el registro). Se escriben de forma atómica: primero a un temporal
//! en la misma carpeta y luego se renombra sobre el archivo, así un corte a medias nunca
//! deja un archivo a trozos.
//!
//! Los campos que falten en el archivo (de una versión anterior) toman su valor por
//! defecto y los que sobren (de una versión posterior) se ignoran.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::registro::{carpeta_de_datos, registrar};

/// Nombre del archivo de preferencias dentro de la carpeta de datos.
const ARCHIVO: &str = "preferencias.toml";

/// Lo que juice recuerda entre reinicios.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferencias {
    /// Ya se hizo el primer arranque (el que activa el inicio con Windows): los siguientes
    /// no lo vuelven a activar aunque el usuario lo haya desactivado.
    pub primer_arranque_hecho: bool,
}

impl Preferencias {
    /// Lee las preferencias de `%APPDATA%\juice\preferencias.toml`.
    pub fn cargar() -> Preferencias {
        match ruta() {
            Some(ruta) => Preferencias::cargar_de(&ruta),
            None => Preferencias::default(),
        }
    }

    /// Guarda las preferencias en `%APPDATA%\juice\preferencias.toml`.
    pub fn guardar(&self) -> io::Result<()> {
        let ruta = ruta().ok_or_else(|| io::Error::other("no hay %APPDATA%"))?;
        self.guardar_en(&ruta)
    }

    /// Lee las preferencias de `ruta`. Si el archivo no existe, no se puede leer o está
    /// corrupto, devuelve las preferencias por defecto (los dos últimos casos se anotan en
    /// el registro).
    pub fn cargar_de(ruta: &Path) -> Preferencias {
        let texto = match fs::read_to_string(ruta) {
            Ok(texto) => texto,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Preferencias::default(),
            Err(e) => {
                registrar(format!(
                    "preferencias: no se pudo leer {}, se empieza de cero: {e}",
                    ruta.display()
                ));
                return Preferencias::default();
            }
        };
        toml::from_str(&texto).unwrap_or_else(|e| {
            registrar(format!(
                "preferencias: {} está corrupto, se empieza de cero: {}",
                ruta.display(),
                e.message()
            ));
            Preferencias::default()
        })
    }

    /// Guarda las preferencias en `ruta` de forma atómica, creando su carpeta si hace falta.
    pub fn guardar_en(&self, ruta: &Path) -> io::Result<()> {
        let texto = toml::to_string(self).map_err(io::Error::other)?;
        if let Some(carpeta) = ruta.parent() {
            fs::create_dir_all(carpeta)?;
        }
        let mut temporal = ruta.as_os_str().to_owned();
        temporal.push(".tmp");
        let temporal = PathBuf::from(temporal);

        let escrito = fs::File::create(&temporal).and_then(|mut archivo| {
            archivo.write_all(texto.as_bytes())?;
            archivo.sync_all()
        });
        // En Windows, `rename` sustituye el archivo de destino si ya existe.
        let resultado = escrito.and_then(|()| fs::rename(&temporal, ruta));
        if resultado.is_err() {
            let _ = fs::remove_file(&temporal);
        }
        resultado
    }
}

/// Ruta del archivo de preferencias (`%APPDATA%\juice\preferencias.toml`).
pub fn ruta() -> Option<PathBuf> {
    carpeta_de_datos().map(|carpeta| carpeta.join(ARCHIVO))
}
