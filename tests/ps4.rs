//! Mando de PS4 (DualShock 4): los informes de entrada, byte a byte, y cómo se reconoce
//! por la ruta de su colección.

use juice::ps4::codec::{Bateria, Conexion, Informe, InformeInvalido, interpretar};
use juice::ps4::{id, por_ruta};

/// Informe completo por USB (`0x01`, 64 bytes) con este byte de estado 0.
fn usb(estado0: u8) -> Vec<u8> {
    let mut informe = vec![0u8; 64];
    informe[0] = 0x01;
    informe[30] = estado0;
    informe
}

/// Informe completo por Bluetooth (`0x11`), relleno como lo da Windows (547 bytes).
fn bluetooth(estado0: u8) -> Vec<u8> {
    let mut informe = vec![0u8; 547];
    informe[0] = 0x11;
    informe[1] = 0xC0;
    informe[32] = estado0;
    informe
}

fn bateria(nivel: u8, cargando: bool) -> Result<Informe, InformeInvalido> {
    Ok(Informe::Bateria(Bateria { nivel, cargando }))
}

#[test]
fn sin_cable_cada_decima_es_su_punto_medio() {
    assert_eq!(interpretar(&usb(0x00), Conexion::Usb), bateria(5, false));
    assert_eq!(
        interpretar(&bluetooth(0x07), Conexion::Bluetooth),
        bateria(75, false)
    );
    assert_eq!(
        interpretar(&bluetooth(0x0A), Conexion::Bluetooth),
        bateria(100, false)
    );
}

#[test]
fn con_el_cable_esta_cargando_hasta_que_se_llena_del_todo() {
    assert_eq!(interpretar(&usb(0x13), Conexion::Usb), bateria(35, true));
    assert_eq!(interpretar(&usb(0x1A), Conexion::Usb), bateria(100, true));
    assert_eq!(interpretar(&usb(0x1B), Conexion::Usb), bateria(100, false));
}

#[test]
fn por_bluetooth_el_informe_01_es_el_corto_sin_bateria() {
    // Windows lo rellena hasta el largo del mayor: no se distingue por el largo.
    let mut corto = vec![0u8; 547];
    corto[0] = 0x01;
    assert_eq!(interpretar(&corto, Conexion::Bluetooth), Ok(Informe::Corto));
}

#[test]
fn el_adaptador_sin_mando_lo_dice_en_el_segundo_byte_de_estado() {
    let mut informe = usb(0x05);
    informe[31] = 0x04;
    assert_eq!(
        interpretar(&informe, Conexion::Adaptador),
        Ok(Informe::SinMando)
    );
    // Con el cable, ese bit no significa nada.
    assert_eq!(interpretar(&informe, Conexion::Usb), bateria(55, false));
}

#[test]
fn los_informes_que_no_traen_bateria_no_valen() {
    assert_eq!(interpretar(&[], Conexion::Usb), Err(InformeInvalido::Vacio));
    assert_eq!(
        interpretar(&[0x05, 0, 0], Conexion::Usb),
        Err(InformeInvalido::IdInforme(0x05))
    );
    assert_eq!(
        interpretar(&[0x01; 20], Conexion::Usb),
        Err(InformeInvalido::Corto(20))
    );
    assert_eq!(
        interpretar(&usb(0x0E), Conexion::Usb),
        Err(InformeInvalido::FueraDeRango(0x0E))
    );
    // 11 (lleno del todo) solo existe con el cable.
    assert_eq!(
        interpretar(&usb(0x0B), Conexion::Usb),
        Err(InformeInvalido::FueraDeRango(0x0B))
    );
}

#[test]
fn la_ruta_dice_el_modelo_y_por_donde_llega() {
    assert_eq!(
        por_ruta(
            r"\?\hid#vid_054c&pid_09cc&mi_03#8&1a2b3c4d&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}"
        ),
        Some((0x09CC, Conexion::Usb))
    );
    assert_eq!(
        por_ruta(
            r"\?\hid#{00001124-0000-1000-8000-00805f9b34fb}_vid&0002054c_pid&05c4#9&2b3c4d5e&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}"
        ),
        Some((0x05C4, Conexion::Bluetooth))
    );
    assert_eq!(
        por_ruta(
            r"\?\hid#vid_054c&pid_0ba0&mi_03#8&1a2b3c4d&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}"
        ),
        Some((0x0BA0, Conexion::Adaptador))
    );
    // El mando de PS5 (aún) no.
    assert_eq!(por_ruta(r"\?\hid#vid_054c&pid_0ce6&mi_03#x"), None);
}

#[test]
fn la_identidad_es_la_misma_por_cable_y_por_bluetooth() {
    assert_eq!(id(0x09CC), "ps4:054C:09CC");
}
