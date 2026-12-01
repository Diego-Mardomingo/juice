//! Costura 2 — Códec VXE: peticiones y respuestas del receptor, byte a byte.

use juice::vxe::codec::{Bateria, Comando, InformeInvalido, Mensaje, interpretar, peticion};

#[test]
fn la_peticion_de_bateria_coincide_con_la_del_driver_linux() {
    let mut esperado = [0u8; 17];
    esperado[0] = 0x08;
    esperado[1] = 0x04;
    esperado[16] = 0x49;
    assert_eq!(peticion(Comando::Bateria), esperado);
}

#[test]
fn la_peticion_de_enlace_lleva_su_comando_y_checksum() {
    let mut esperado = [0u8; 17];
    esperado[0] = 0x08;
    esperado[1] = 0x03;
    esperado[16] = 0x4A;
    assert_eq!(peticion(Comando::Enlace), esperado);
}

/// Paquete de 17 bytes con los bytes dados al principio y el checksum dado al final.
fn paquete(inicio: &[u8], checksum: u8) -> Vec<u8> {
    let mut p = vec![0u8; 17];
    p[..inicio.len()].copy_from_slice(inicio);
    p[16] = checksum;
    p
}

#[test]
fn una_respuesta_de_enlace_con_el_byte_6_a_1_dice_que_el_raton_esta_conectado() {
    let respuesta = paquete(&[0x08, 0x03, 0, 0, 0, 0x01, 0x01], 0x48);
    assert_eq!(
        interpretar(&respuesta),
        Ok(Mensaje::Enlace { conectado: true })
    );
}

#[test]
fn una_respuesta_de_bateria_trae_nivel_carga_y_tension() {
    // Capturada en el equipo real: 55 %, sin cable, 0x0F35 = 3893 mV.
    let respuesta = paquete(&[0x08, 0x04, 0, 0, 0, 0x02, 0x37, 0x00, 0x0F, 0x35], 0xCC);
    assert_eq!(
        interpretar(&respuesta),
        Ok(Mensaje::Bateria(Bateria {
            nivel: 55,
            cargando: false,
            milivoltios: 3893,
        }))
    );
}

#[test]
fn una_respuesta_de_bateria_con_cable_dice_que_esta_cargando() {
    // 100 %, con cable, 0x1068 = 4200 mV.
    let respuesta = paquete(&[0x08, 0x04, 0, 0, 0, 0x02, 0x64, 0x01, 0x10, 0x68], 0x6A);
    assert_eq!(
        interpretar(&respuesta),
        Ok(Mensaje::Bateria(Bateria {
            nivel: 100,
            cargando: true,
            milivoltios: 4200,
        }))
    );
}

#[test]
fn una_respuesta_de_enlace_con_el_byte_6_a_0_dice_que_el_raton_no_esta() {
    // Así responde el receptor con el ratón apagado o dormido.
    let respuesta = paquete(&[0x08, 0x03, 0, 0, 0, 0x01, 0x00], 0x49);
    assert_eq!(
        interpretar(&respuesta),
        Ok(Mensaje::Enlace { conectado: false })
    );
}

#[test]
fn un_informe_con_checksum_incorrecto_se_rechaza() {
    let respuesta = paquete(&[0x08, 0x04, 0, 0, 0, 0x02, 0x37, 0x00, 0x0F, 0x35], 0xCD);
    assert_eq!(interpretar(&respuesta), Err(InformeInvalido::Checksum));
}

#[test]
fn un_informe_truncado_se_rechaza_sin_entrar_en_panico() {
    let completa = paquete(&[0x08, 0x04, 0, 0, 0, 0x02, 0x37, 0x00, 0x0F, 0x35], 0xCC);
    for largo in [0, 1, 7, 16] {
        assert_eq!(
            interpretar(&completa[..largo]),
            Err(InformeInvalido::Largo(largo)),
            "largo {largo}"
        );
    }
}

#[test]
fn un_informe_con_otro_id_se_rechaza() {
    // Mismo contenido que una respuesta de enlace válida, pero con ID 0x09.
    let informe = paquete(&[0x09, 0x03, 0, 0, 0, 0x01, 0x01], 0x47);
    assert_eq!(interpretar(&informe), Err(InformeInvalido::IdInforme(0x09)));
}

#[test]
fn la_respuesta_a_un_comando_que_juice_no_usa_se_identifica_como_otro() {
    // Respuesta al comando 0x01 (información del dispositivo).
    let informe = paquete(&[0x08, 0x01, 0, 0, 0, 0x08, 0x01], 0x43);
    assert_eq!(interpretar(&informe), Ok(Mensaje::Otro { comando: 0x01 }));
}

#[test]
fn un_aviso_de_alimentacion_08_0a_se_reconoce_aunque_su_ultimo_byte_no_sea_checksum() {
    // Forma del aviso según el driver Linux: byte 6 = 0x40, byte 16 = 0xF9 (marca fija).
    let aviso = paquete(&[0x08, 0x0A, 0, 0, 0, 0, 0x40], 0xF9);
    assert_eq!(interpretar(&aviso), Ok(Mensaje::Aviso));
}

#[test]
fn una_respuesta_con_valores_imposibles_se_rechaza() {
    // Nivel 200 %.
    let bateria = paquete(&[0x08, 0x04, 0, 0, 0, 0x02, 0xC8, 0x00, 0x0F, 0x35], 0x3B);
    assert_eq!(interpretar(&bateria), Err(InformeInvalido::FueraDeRango));
    // Indicador de carga 2.
    let carga = paquete(&[0x08, 0x04, 0, 0, 0, 0x02, 0x37, 0x02, 0x0F, 0x35], 0xCA);
    assert_eq!(interpretar(&carga), Err(InformeInvalido::FueraDeRango));
    // Estado de enlace 2.
    let enlace = paquete(&[0x08, 0x03, 0, 0, 0, 0x01, 0x02], 0x47);
    assert_eq!(interpretar(&enlace), Err(InformeInvalido::FueraDeRango));
}

// --- Ratón Dormido: la Memoria del origen VXE ---

use std::time::{Duration, Instant};

use juice::vxe::{Estado, Memoria, SIESTA_MAXIMA};

fn bateria(nivel: u8) -> Estado {
    Estado::Conectado(Bateria {
        nivel,
        cargando: false,
        milivoltios: 3900,
    })
}

#[test]
fn un_raton_conectado_aparece_con_su_nivel() {
    let mut memoria = Memoria::default();
    let lectura = memoria.leer(Ok(bateria(55)), Instant::now()).unwrap();
    assert_eq!(lectura.id, juice::vxe::ID);
    assert_eq!(lectura.nivel, 55);
    assert!(lectura.conectado);
}

#[test]
fn un_raton_que_se_duerme_sigue_conectado_con_su_ultimo_nivel() {
    let t0 = Instant::now();
    let mut memoria = Memoria::default();
    memoria.leer(Ok(bateria(55)), t0);
    let lectura = memoria
        .leer(Ok(Estado::RatonDesconectado), t0 + Duration::from_secs(60))
        .unwrap();
    assert_eq!(lectura.nivel, 55);
    assert!(lectura.conectado);
}

#[test]
fn un_fallo_al_preguntar_tambien_cuenta_como_dormido() {
    let t0 = Instant::now();
    let mut memoria = Memoria::default();
    memoria.leer(Ok(bateria(55)), t0);
    let lectura = memoria.leer(
        Err("sin respuesta a Enlace".into()),
        t0 + Duration::from_secs(5),
    );
    assert_eq!(lectura.map(|l| l.nivel), Some(55));
}

#[test]
fn un_raton_dormido_mas_de_la_siesta_maxima_cuenta_como_desconectado() {
    let t0 = Instant::now();
    let mut memoria = Memoria::default();
    memoria.leer(Ok(bateria(55)), t0);
    assert!(
        memoria
            .leer(
                Ok(Estado::RatonDesconectado),
                t0 + SIESTA_MAXIMA - Duration::from_secs(1)
            )
            .is_some()
    );
    assert!(
        memoria
            .leer(Ok(Estado::RatonDesconectado), t0 + SIESTA_MAXIMA)
            .is_none()
    );
}

#[test]
fn cada_lectura_conectada_renueva_la_siesta() {
    let t0 = Instant::now();
    let mut memoria = Memoria::default();
    memoria.leer(Ok(bateria(55)), t0);
    memoria.leer(Ok(bateria(54)), t0 + SIESTA_MAXIMA);
    let lectura = memoria.leer(
        Ok(Estado::RatonDesconectado),
        t0 + SIESTA_MAXIMA + Duration::from_secs(60),
    );
    assert_eq!(lectura.map(|l| l.nivel), Some(54));
}

#[test]
fn un_raton_nunca_leido_no_aparece_aunque_el_receptor_este() {
    let mut memoria = Memoria::default();
    assert!(
        memoria
            .leer(Ok(Estado::RatonDesconectado), Instant::now())
            .is_none()
    );
}

#[test]
fn sin_receptor_el_raton_desaparece_al_momento_y_se_olvida() {
    let t0 = Instant::now();
    let mut memoria = Memoria::default();
    memoria.leer(Ok(bateria(55)), t0);
    assert!(
        memoria
            .leer(Ok(Estado::SinReceptor), t0 + Duration::from_secs(5))
            .is_none()
    );
    // Al volver a enchufar el receptor con el ratón dormido, no resucita el Nivel viejo.
    assert!(
        memoria
            .leer(Ok(Estado::RatonDesconectado), t0 + Duration::from_secs(10))
            .is_none()
    );
}

#[test]
fn un_raton_despierto_trae_su_tension_y_si_tiene_el_cable() {
    let mut memoria = Memoria::default();
    let lectura = memoria
        .leer(
            Ok(Estado::Conectado(Bateria {
                nivel: 92,
                cargando: true,
                milivoltios: 4105,
            })),
            Instant::now(),
        )
        .unwrap();
    assert!(!lectura.dormido);
    assert_eq!(
        lectura.bateria,
        Some(juice::nucleo::DetalleBateria {
            milivoltios: 4105,
            cargando: true,
        })
    );
}

#[test]
fn un_raton_dormido_se_marca_dormido_y_guarda_lo_ultimo_que_se_leyo() {
    let t0 = Instant::now();
    let mut memoria = Memoria::default();
    memoria.leer(Ok(bateria(55)), t0);
    let lectura = memoria
        .leer(Ok(Estado::RatonDesconectado), t0 + Duration::from_secs(60))
        .unwrap();
    assert!(lectura.dormido);
    assert_eq!(lectura.bateria.map(|b| b.milivoltios), Some(3900));
}
