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

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::nucleo::TipoDispositivo;
use crate::registro::{carpeta_de_datos, registrar};
use crate::selector::TipoSalida;

/// Nombre del archivo de preferencias dentro de la carpeta de datos.
const ARCHIVO: &str = "preferencias.toml";

/// Lo que juice recuerda entre reinicios.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferencias {
    /// Ya se hizo el primer arranque (el que activa el inicio con Windows): los siguientes
    /// no lo vuelven a activar aunque el usuario lo haya desactivado.
    pub primer_arranque_hecho: bool,
    /// El usuario ha quitado el Selector de audio del Widget (por defecto se ve).
    pub selector_oculto: bool,
    /// El Selector enseña solo el icono de la Salida, sin su nombre.
    pub nombre_salida_oculto: bool,
    /// Los Indicadores enseñan solo icono y Pila, sin el Nivel en número.
    pub porcentajes_ocultos: bool,
    /// Los Fijados desconectados no se pintan.
    pub fijados_desconectados_ocultos: bool,
    /// El Widget no se compacta solo cuando no cabe junto a las apps de la barra.
    pub ajuste_automatico_apagado: bool,
    /// Salidas de audio que el usuario no quiere ver en el desplegable, por su
    /// identificador de Windows.
    pub salidas_ocultas: BTreeMap<String, SalidaOculta>,
    /// Lo que se recuerda de cada Dispositivo, por su identidad estable.
    pub dispositivos: BTreeMap<String, Recuerdo>,
}

/// Lo que juice recuerda de un Dispositivo.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recuerdo {
    /// Último nombre leído (para listarlo aunque no esté a la vista).
    pub nombre: String,
    pub tipo: TipoDispositivo,
    /// El usuario no quiere verlo nunca en el Widget.
    pub oculto: bool,
    /// El usuario quiere seguir viéndolo (atenuado) cuando se desconecta.
    pub fijado: bool,
    /// Último Nivel leído con el Dispositivo Conectado.
    pub ultimo: Option<UltimoNivel>,
}

/// Lo que se recuerda de una Salida oculta, para listarla aunque no esté conectada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SalidaOculta {
    pub nombre: String,
    pub tipo: TipoSalida,
}

/// Un Nivel leído y cuándo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UltimoNivel {
    pub nivel: u8,
    /// Segundos Unix de la lectura.
    pub momento: u64,
}

impl Recuerdo {
    /// Si queda algo que recordar (si no, el Dispositivo se puede olvidar).
    pub fn vale_la_pena(&self) -> bool {
        self.oculto || self.fijado || self.ultimo.is_some()
    }
}

impl Preferencias {
    /// Si el Dispositivo `id` está Oculto.
    pub fn es_oculto(&self, id: &str) -> bool {
        self.dispositivos.get(id).is_some_and(|r| r.oculto)
    }

    /// Si el Dispositivo `id` está Fijado.
    pub fn es_fijado(&self, id: &str) -> bool {
        self.dispositivos.get(id).is_some_and(|r| r.fijado)
    }

    /// Los Dispositivos Ocultos (identidad y recuerdo), ordenados por nombre.
    pub fn ocultos(&self) -> Vec<(&str, &Recuerdo)> {
        let mut ocultos: Vec<_> = self
            .dispositivos
            .iter()
            .filter(|(_, r)| r.oculto)
            .map(|(id, r)| (id.as_str(), r))
            .collect();
        ocultos.sort_by_cached_key(|(id, r)| (r.nombre.to_lowercase(), id.to_string()));
        ocultos
    }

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
        escribir_atomico(ruta, &texto)
    }
}

/// Escribe `texto` en `ruta` de forma atómica (a un temporal en la misma carpeta y luego
/// renombrado encima), creando la carpeta si hace falta.
pub(crate) fn escribir_atomico(ruta: &Path, texto: &str) -> io::Result<()> {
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

/// Ruta del archivo de preferencias (`%APPDATA%\juice\preferencias.toml`).
pub fn ruta() -> Option<PathBuf> {
    carpeta_de_datos().map(|carpeta| carpeta.join(ARCHIVO))
}
