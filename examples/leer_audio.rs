//! Diagnóstico del Audio: lista las Salidas activas, la actual y su Volumen, con el nombre
//! corto y el tipo que pintaría el Selector, y la predeterminada de cada rol de Windows.
//!
//! `cargo run --example leer_audio`

use juice::audio::Audio;
use juice::preferencias::Preferencias;
use juice::selector::{componer_selector, entradas, nombre_corto};
use windows::Win32::Foundation::HWND;
use windows::Win32::Media::Audio::{
    IMMDeviceEnumerator, MMDeviceEnumerator, eCommunications, eConsole, eMultimedia, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};

fn main() -> windows::core::Result<()> {
    let mut audio = Audio::iniciar(HWND::default())?;
    let instantanea = audio.leer()?;
    let lista = entradas(&instantanea);
    for e in &lista {
        let marca = if e.actual { "✓" } else { " " };
        println!(
            "{marca} {:<50} → {:<14} {:?}",
            e.nombre,
            nombre_corto(&e.nombre),
            e.tipo
        );
    }
    match componer_selector(Some(&instantanea), &Preferencias::default()) {
        Some(s) => println!("\n{} · {}", s.titulo, s.texto_volumen),
        None => println!("\nSin Selector (no hay Salida actual)"),
    }

    // Predeterminada de cada rol (el desplegable cambia las tres a la vez).
    unsafe {
        let enumerador: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        for (rol, nombre) in [
            (eConsole, "consola"),
            (eMultimedia, "multimedia"),
            (eCommunications, "comunicaciones"),
        ] {
            let id = enumerador
                .GetDefaultAudioEndpoint(eRender, rol)?
                .GetId()?
                .to_string()
                .unwrap_or_default();
            let salida = lista
                .iter()
                .find(|e| e.id == id)
                .map_or("?", |e| e.nombre.as_str());
            println!("{nombre:>15}: {salida}");
        }
    }
    Ok(())
}
