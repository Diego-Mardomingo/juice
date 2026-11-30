//! Costura 4 — Códec JBL: los informes de característica del receptor, byte a byte.

use juice::jbl::codec::{InformeInvalido, enlace, nivel};

#[test]
fn el_informe_de_enlace_68_01_dice_que_los_cascos_estan_conectados() {
    assert_eq!(enlace(&[0x68, 0x01]), Ok(true));
}

#[test]
fn el_informe_de_enlace_68_00_dice_que_los_cascos_estan_desconectados() {
    assert_eq!(enlace(&[0x68, 0x00]), Ok(false));
}

#[test]
fn el_informe_de_bateria_49_46_es_un_nivel_del_70() {
    // Capturado en el equipo del usuario con los cascos encendidos.
    assert_eq!(nivel(&[0x49, 0x46]), Ok(70));
}

#[test]
fn un_informe_con_otro_id_que_el_pedido_no_vale() {
    // El firmware contesta con el informe anterior cuando no sabe contestar al pedido.
    assert_eq!(nivel(&[0x68, 0x01]), Err(InformeInvalido::IdInforme(0x68)));
    assert_eq!(enlace(&[0x49, 0x01]), Err(InformeInvalido::IdInforme(0x49)));
}

#[test]
fn un_nivel_por_encima_de_100_no_vale() {
    assert_eq!(nivel(&[0x49, 101]), Err(InformeInvalido::FueraDeRango(101)));
    assert_eq!(nivel(&[0x49, 100]), Ok(100));
}

#[test]
fn un_informe_truncado_no_vale() {
    assert_eq!(nivel(&[0x49]), Err(InformeInvalido::Corto(1)));
    assert_eq!(enlace(&[]), Err(InformeInvalido::Corto(0)));
}

#[test]
fn los_bytes_de_relleno_detras_del_valor_no_cuentan() {
    // La colección pide 64 bytes: detrás del valor llegan restos de otros informes.
    let mut informe = [0xAAu8; 64];
    informe[0] = 0x49;
    informe[1] = 0x46;
    assert_eq!(nivel(&informe), Ok(70));
}
