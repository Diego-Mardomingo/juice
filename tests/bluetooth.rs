//! Bluetooth: cómo se reconocen los Dispositivos LE y su tipo.

use juice::bluetooth::{direccion_de_nodo_le, es_telefono, tipo_por_categoria};
use juice::nucleo::TipoDispositivo;

fn categorias(lista: &[&str]) -> Vec<String> {
    lista.iter().map(|c| c.to_string()).collect()
}

#[test]
fn la_direccion_sale_del_nodo_del_dispositivo_le() {
    assert_eq!(
        direccion_de_nodo_le(r"BTHLE\DEV_AABBCCDDEEFF\B&1A2B3C4&0&AABBCCDDEEFF"),
        Some(0xAABB_CCDD_EEFF)
    );
    // Los nodos de servicio y los de Classic no son nodos de Dispositivo LE.
    assert_eq!(
        direccion_de_nodo_le(
            r"BTHLEDEVICE\{0000180F-0000-1000-8000-00805F9B34FB}_DEV_VID&02045E_PID&0B20_REV&0523_AABBCCDDEEFF\C&1&0&0012"
        ),
        None
    );
    assert_eq!(
        direccion_de_nodo_le(r"BTHENUM\DEV_AABBCCDDEEFF\B&1&0&BLUETOOTHDEVICE_AABBCCDDEEFF"),
        None
    );
    assert_eq!(direccion_de_nodo_le(r"BTHLE\DEV_000000000000\B&1"), None);
    assert_eq!(direccion_de_nodo_le(r"BTHLE\DEV_XYZ\B&1"), None);
}

#[test]
fn el_mando_de_xbox_es_un_mando() {
    assert_eq!(
        tipo_por_categoria(&categorias(&["Input.Gaming.Gamepad"])),
        TipoDispositivo::Mando
    );
}

#[test]
fn las_categorias_de_windows_dan_el_tipo() {
    assert_eq!(
        tipo_por_categoria(&categorias(&["Input.Mouse"])),
        TipoDispositivo::Raton
    );
    assert_eq!(
        tipo_por_categoria(&categorias(&["Input.Keyboard"])),
        TipoDispositivo::Teclado
    );
    assert_eq!(
        tipo_por_categoria(&categorias(&["Communication.Headset.Bluetooth"])),
        TipoDispositivo::Cascos
    );
    assert_eq!(
        tipo_por_categoria(&categorias(&["Unknown"])),
        TipoDispositivo::Generico
    );
    assert_eq!(tipo_por_categoria(&[]), TipoDispositivo::Generico);
}

#[test]
fn un_telefono_no_es_un_periferico() {
    assert!(es_telefono(&categorias(&["Communication.Phone"])));
    assert!(!es_telefono(&categorias(&["Input.Gaming.Gamepad"])));
}
