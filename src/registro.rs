//! Registro de diagnóstico: archivo de texto pequeño en `%APPDATA%\juice\juice.log`, con
//! errores de lectura y eventos de la barra. Al superar [`TAMANO_MAXIMO`] se rota a
//! `juice.log.1` (solo se guarda una copia anterior). Nunca falla: si no se puede escribir,
//! se descarta la línea.

use std::fmt::Display;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

use windows::Win32::System::SystemInformation::GetLocalTime;

const TAMANO_MAXIMO: u64 = 256 * 1024;

/// Carpeta de datos de juice (`%APPDATA%\juice`).
pub fn carpeta_de_datos() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|appdata| PathBuf::from(appdata).join("juice"))
}

/// Añade una línea con fecha y hora local al registro.
pub fn registrar(mensaje: impl Display) {
    let Some(carpeta) = carpeta_de_datos() else {
        return;
    };
    let _ = fs::create_dir_all(&carpeta);
    let ruta = carpeta.join("juice.log");

    if fs::metadata(&ruta).is_ok_and(|m| m.len() > TAMANO_MAXIMO) {
        let _ = fs::rename(&ruta, carpeta.join("juice.log.1"));
    }

    let t = unsafe { GetLocalTime() };
    let linea = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {mensaje}\n",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    );
    if let Ok(mut archivo) = OpenOptions::new().create(true).append(true).open(&ruta) {
        let _ = archivo.write_all(linea.as_bytes());
    }
}
