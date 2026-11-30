//! Instalador de juice (`juice-setup.exe`): lleva `juice.exe` pegado al final (ver
//! `examples/empaquetar.rs`) y lo instala para el usuario actual, sin ventanas ni
//! permisos de administrador. Si juice ya estaba instalado, lo actualiza y conserva sus
//! preferencias. Al terminar, lanza juice; solo enseña algo si falla.

#![windows_subsystem = "windows"]

use std::path::PathBuf;
use std::time::Duration;

use juice::instalacion::{Instalacion, cerrar_juice_en_marcha, extraer};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
use windows::core::{HSTRING, w};

fn main() {
    match instalar() {
        Ok(exe) => {
            if let Err(e) = std::process::Command::new(&exe).spawn() {
                avisar(&format!(
                    "juice se ha instalado, pero no se ha podido abrir: {e}"
                ));
            }
        }
        Err(e) => avisar(&format!("No se ha podido instalar juice: {e}")),
    }
}

fn instalar() -> Result<PathBuf, String> {
    let propio = std::env::current_exe()
        .and_then(std::fs::read)
        .map_err(|e| format!("no se puede leer el instalador ({e})"))?;
    let programa = extraer(&propio).ok_or("el instalador está incompleto")?;
    let instalacion = Instalacion::de_juice().ok_or("faltan las carpetas del usuario")?;
    cerrar_juice_en_marcha(Duration::from_secs(5));
    instalacion.instalar(programa).map_err(|e| e.to_string())?;
    Ok(instalacion.exe())
}

fn avisar(texto: &str) {
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(texto),
            w!("juice"),
            MB_OK | MB_ICONERROR,
        );
    }
}
