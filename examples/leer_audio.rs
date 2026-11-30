//! Diagnóstico del Audio: lista las Salidas activas, la actual y su Volumen, con el nombre
//! corto y el tipo que pintaría el Selector, y la predeterminada de cada rol de Windows.
//!
//! Uso:
//! - `cargo run --example leer_audio`: solo lee.
//! - `cargo run --example leer_audio -- --probar-cambio`: además hace predeterminada cada
//!   Salida por turno, comprueba que cambian los tres roles y vuelve a dejar la que estaba.
//! - `cargo run --example leer_audio -- --elegir <texto>`: hace predeterminada la primera
//!   Salida cuyo nombre contiene `texto`.

use juice::audio::Audio;
use juice::preferencias::Preferencias;
use juice::selector::{componer_selector, entradas, nombre_corto};
use windows::Win32::Foundation::HWND;
use windows::Win32::Media::Audio::{
    ERole, IMMDeviceEnumerator, MMDeviceEnumerator, eCommunications, eConsole, eMultimedia, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};

/// Los tres roles que cambia el desplegable, con su nombre para mostrar.
const ROLES: [(ERole, &str); 3] = [
    (eConsole, "consola"),
    (eMultimedia, "multimedia"),
    (eCommunications, "comunicaciones"),
];

/// Id de la Salida predeterminada de Windows para `rol`.
fn id_predeterminada(
    enumerador: &IMMDeviceEnumerator,
    rol: ERole,
) -> windows::core::Result<String> {
    unsafe {
        Ok(enumerador
            .GetDefaultAudioEndpoint(eRender, rol)?
            .GetId()?
            .to_string()
            .unwrap_or_default())
    }
}

/// Si la Salida `id` es la predeterminada en los tres roles.
fn predeterminada_en_todo(
    enumerador: &IMMDeviceEnumerator,
    id: &str,
) -> windows::core::Result<bool> {
    for (rol, _) in ROLES {
        if id_predeterminada(enumerador, rol)? != id {
            return Ok(false);
        }
    }
    Ok(true)
}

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
    let enumerador: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    for (rol, nombre) in ROLES {
        let id = id_predeterminada(&enumerador, rol)?;
        let salida = lista
            .iter()
            .find(|e| e.id == id)
            .map_or("?", |e| e.nombre.as_str());
        println!("{nombre:>15}: {salida}");
    }

    let argumentos: Vec<String> = std::env::args().skip(1).collect();
    if argumentos.iter().any(|a| a == "--probar-cambio") {
        println!();
        for e in &lista {
            let resultado = audio
                .cambiar_salida(&e.id)
                .and_then(|()| predeterminada_en_todo(&enumerador, &e.id));
            match resultado {
                Ok(true) => println!("OK    cambio a {}", e.nombre),
                Ok(false) => println!("FALLO cambio a {} (no cambian los tres roles)", e.nombre),
                Err(err) => println!("FALLO cambio a {}: {err}", e.nombre),
            }
        }
        if let Some(id) = &instantanea.actual {
            audio.cambiar_salida(id)?;
            let ok = predeterminada_en_todo(&enumerador, id)?;
            println!(
                "{} vuelta a la original",
                if ok { "OK   " } else { "FALLO" }
            );
        }
    }

    let texto_elegido = argumentos
        .iter()
        .position(|a| a == "--elegir")
        .and_then(|i| argumentos.get(i + 1));
    if let Some(texto) = texto_elegido {
        match lista.iter().find(|e| e.nombre.contains(texto.as_str())) {
            Some(e) => {
                audio.cambiar_salida(&e.id)?;
                println!("\nAhora: {}", e.nombre);
            }
            None => println!("\nNinguna Salida contiene «{texto}»"),
        }
    }
    Ok(())
}
