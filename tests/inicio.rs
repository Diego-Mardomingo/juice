//! Inicio con Windows: el primer arranque lo activa y luego manda el usuario.
//!
//! Los tests del registro usan su propio nombre de valor en la clave Run (nunca `juice`) y
//! lo borran al terminar.

use juice::inicio::{Inicio, al_arrancar};
use juice::preferencias::Preferencias;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_BINARY, RegSetKeyValueW};
use windows::core::{HSTRING, w};

/// Inicio con un nombre de valor propio del test; lo deja todo como estaba al soltarlo.
struct InicioDePrueba {
    inicio: Inicio,
    nombre: String,
}

impl InicioDePrueba {
    fn nuevo(test: &str) -> Self {
        let nombre = format!("juice-test-{test}-{}", std::process::id());
        let inicio = Inicio::con_nombre(&nombre);
        inicio.desactivar().unwrap();
        InicioDePrueba { inicio, nombre }
    }
}

impl Drop for InicioDePrueba {
    fn drop(&mut self) {
        let _ = self.inicio.desactivar();
    }
}

/// Lo que hace Windows cuando el usuario apaga el interruptor en Configuración ▸
/// Aplicaciones ▸ Inicio: anota el valor como apagado (03) sin tocar la clave Run.
fn apagar_en_configuracion(nombre: &str) {
    let apagado: [u8; 12] = [3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let escrito = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"),
            &HSTRING::from(nombre),
            REG_BINARY.0,
            Some(apagado.as_ptr().cast()),
            apagado.len() as u32,
        )
    };
    assert!(escrito.is_ok(), "{escrito:?}");
}

#[test]
fn activado_queda_activo_y_desactivado_deja_de_estarlo() {
    let prueba = InicioDePrueba::nuevo("alternar");
    let inicio = &prueba.inicio;
    assert!(!inicio.esta_activo());

    inicio.activar().unwrap();
    assert!(inicio.esta_activo());

    inicio.desactivar().unwrap();
    assert!(!inicio.esta_activo());
}

#[test]
fn activado_apunta_entre_comillas_al_exe_en_ejecucion() {
    let prueba = InicioDePrueba::nuevo("ruta");
    let inicio = &prueba.inicio;

    inicio.activar().unwrap();

    let exe = std::env::current_exe().unwrap();
    assert_eq!(
        inicio.comando_registrado(),
        Some(format!("\"{}\"", exe.display()))
    );
}

#[test]
fn apagado_en_la_configuracion_de_windows_no_esta_activo_y_activarlo_lo_enciende() {
    let prueba = InicioDePrueba::nuevo("apagado-en-configuracion");
    let inicio = &prueba.inicio;
    inicio.activar().unwrap();

    apagar_en_configuracion(&prueba.nombre);
    assert!(!inicio.esta_activo());

    inicio.activar().unwrap();
    assert!(inicio.esta_activo());
}

#[test]
fn desactivar_sin_estar_activo_no_es_un_error() {
    let prueba = InicioDePrueba::nuevo("desactivar-dos-veces");
    let inicio = &prueba.inicio;

    assert!(inicio.desactivar().is_ok());
    assert!(inicio.desactivar().is_ok());
    assert_eq!(inicio.comando_registrado(), None);
}

#[test]
fn el_primer_arranque_activa_el_inicio_y_queda_hecho() {
    let mut preferencias = Preferencias::default();

    assert!(al_arrancar(&mut preferencias));
    assert!(preferencias.primer_arranque_hecho);
}

#[test]
fn los_arranques_siguientes_no_lo_vuelven_a_activar() {
    let mut preferencias = Preferencias::default();
    al_arrancar(&mut preferencias);

    // Aunque el usuario lo haya desactivado entre medias, no se reactiva solo.
    assert!(!al_arrancar(&mut preferencias));
    assert!(!al_arrancar(&mut preferencias));
    assert!(preferencias.primer_arranque_hecho);
}
