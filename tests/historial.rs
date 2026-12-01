//! Historial de Nivel de un Dispositivo: qué muestras se guardan, cómo se detectan las
//! cargas y qué se calcula con ellas (ritmo de descarga, tiempo restante, autonomía).

use juice::historial::{Autonomia, Carga, Historial, Muestra};

const MIN: u64 = 60;
const HORA: u64 = 60 * MIN;
/// Un momento cualquiera (segundos Unix).
const T0: u64 = 1_800_000_000;

#[test]
fn la_primera_lectura_se_anota() {
    let mut h = Historial::default();
    h.anotar(80, T0);
    assert_eq!(
        h.muestras,
        vec![Muestra {
            momento: T0,
            nivel: 80
        }]
    );
}

#[test]
fn el_mismo_nivel_no_se_vuelve_a_anotar_hasta_el_muestreo() {
    let mut h = Historial::default();
    h.anotar(80, T0);
    h.anotar(80, T0 + 2);
    h.anotar(80, T0 + 9 * MIN);
    h.anotar(80, T0 + 10 * MIN);
    assert_eq!(
        h.muestras,
        vec![
            Muestra {
                momento: T0,
                nivel: 80
            },
            Muestra {
                momento: T0 + 10 * MIN,
                nivel: 80
            },
        ]
    );
}

#[test]
fn un_cambio_de_nivel_se_anota_como_mucho_una_vez_por_minuto() {
    let mut h = Historial::default();
    h.anotar(80, T0);
    h.anotar(79, T0 + 20); // Muy pronto: se espera.
    h.anotar(80, T0 + 40); // Vuelve: nada que anotar.
    h.anotar(79, T0 + 70);
    assert_eq!(
        h.muestras,
        vec![
            Muestra {
                momento: T0,
                nivel: 80
            },
            Muestra {
                momento: T0 + 70,
                nivel: 79
            },
        ]
    );
}

#[test]
fn una_lectura_anterior_a_la_ultima_se_ignora() {
    let mut h = Historial::default();
    h.anotar(80, T0);
    h.anotar(70, T0 - HORA);
    assert_eq!(
        h.muestras,
        vec![Muestra {
            momento: T0,
            nivel: 80
        }]
    );
}

#[test]
fn tras_un_rato_desconectado_el_periodo_anterior_acaba_cuando_se_le_vio_por_ultima_vez() {
    let mut h = Historial::default();
    h.anotar(80, T0);
    h.anotar(80, T0 + 5 * MIN); // Visto, sin muestra nueva.
    h.anotar(95, T0 + 2 * HORA); // Vuelve tras un rato desconectado.
    assert_eq!(
        h.muestras,
        vec![
            Muestra {
                momento: T0,
                nivel: 80
            },
            Muestra {
                momento: T0 + 5 * MIN,
                nivel: 80
            },
            Muestra {
                momento: T0 + 2 * HORA,
                nivel: 95
            },
        ]
    );
}

/// Un historial con los Niveles dados, una lectura cada `paso` segundos desde `T0`.
fn con_niveles(paso: u64, niveles: &[u8]) -> Historial {
    let mut h = Historial::default();
    for (i, &nivel) in niveles.iter().enumerate() {
        h.anotar(nivel, T0 + i as u64 * paso);
    }
    h
}

#[test]
fn una_subida_poco_a_poco_con_el_cable_es_una_carga() {
    let h = con_niveles(5 * MIN, &[40, 45, 52, 60]);
    assert_eq!(
        h.ultima_carga(),
        Some(Carga {
            inicio: T0,
            fin: T0 + 15 * MIN,
            desde: 40,
            hasta: 60,
        })
    );
}

#[test]
fn volver_con_mucho_mas_nivel_tras_un_hueco_es_una_carga() {
    let mut h = Historial::default();
    h.anotar(58, T0);
    h.anotar(100, T0 + 7 * HORA);
    assert_eq!(
        h.ultima_carga(),
        Some(Carga {
            inicio: T0,
            fin: T0 + 7 * HORA,
            desde: 58,
            hasta: 100,
        })
    );
}

#[test]
fn un_baile_de_unos_puntos_no_es_una_carga() {
    let h = con_niveles(5 * MIN, &[64, 63, 66, 65, 62]);
    assert_eq!(h.ultima_carga(), None);
}

#[test]
fn la_carga_empieza_al_final_del_rato_en_el_mismo_nivel() {
    let h = con_niveles(10 * MIN, &[50, 50, 50, 70]);
    assert_eq!(
        h.ultima_carga(),
        Some(Carga {
            inicio: T0 + 20 * MIN,
            fin: T0 + 30 * MIN,
            desde: 50,
            hasta: 70,
        })
    );
}

#[test]
fn un_tropiezo_a_mitad_de_carga_no_la_parte_en_dos() {
    let h = con_niveles(5 * MIN, &[30, 45, 60, 59, 75, 90]);
    assert_eq!(h.cargas.len(), 1);
    assert_eq!(
        h.ultima_carga(),
        Some(Carga {
            inicio: T0,
            fin: T0 + 25 * MIN,
            desde: 30,
            hasta: 90,
        })
    );
}

#[test]
fn un_baile_justo_despues_de_cargar_no_alarga_la_carga() {
    let h = con_niveles(5 * MIN, &[40, 70, 100, 99, 100]);
    assert_eq!(h.ultima_carga().map(|c| c.fin), Some(T0 + 10 * MIN));
}

/// Anota una bajada lineal de `desde` a `hasta` entre `inicio` y `fin`, con una lectura
/// cada minuto (como el Lector, que lee cada 2 s).
fn bajada(h: &mut Historial, inicio: u64, fin: u64, desde: u8, hasta: u8) {
    let mut t = inicio;
    while t <= fin {
        let hecho = (t - inicio) as f64 / (fin - inicio) as f64;
        let nivel = f64::from(desde) - hecho * (f64::from(desde) - f64::from(hasta));
        h.anotar(nivel.round() as u8, t);
        t += MIN;
    }
}

fn casi(a: Option<f32>, b: f32) -> bool {
    a.is_some_and(|a| (a - b).abs() < 0.05)
}

#[test]
fn el_ritmo_es_lo_que_baja_el_nivel_por_hora_conectado() {
    let mut h = Historial::default();
    bajada(&mut h, T0, T0 + 4 * HORA, 80, 76);
    let ritmo = h.ritmo(T0 + 4 * HORA);
    assert!(casi(ritmo, 1.0), "{ritmo:?}");
}

#[test]
fn el_ritmo_no_cuenta_el_tiempo_desconectado() {
    let mut h = Historial::default();
    bajada(&mut h, T0, T0 + 2 * HORA, 80, 78);
    bajada(&mut h, T0 + 7 * HORA, T0 + 9 * HORA, 78, 76);
    let ritmo = h.ritmo(T0 + 9 * HORA);
    assert!(casi(ritmo, 1.0), "{ritmo:?}");
}

#[test]
fn el_ritmo_no_cuenta_las_cargas() {
    let mut h = Historial::default();
    bajada(&mut h, T0, T0 + 2 * HORA, 50, 48);
    h.anotar(100, T0 + 4 * HORA);
    bajada(&mut h, T0 + 4 * HORA, T0 + 6 * HORA, 100, 98);
    let ritmo = h.ritmo(T0 + 6 * HORA);
    assert!(casi(ritmo, 1.0), "{ritmo:?}");
}

#[test]
fn sin_una_hora_de_datos_aun_no_hay_ritmo() {
    let mut h = Historial::default();
    bajada(&mut h, T0, T0 + 30 * MIN, 80, 75);
    assert_eq!(h.ritmo(T0 + 30 * MIN), None);
}

#[test]
fn el_ritmo_mira_las_ultimas_24_h_si_bastan() {
    let mut h = Historial::default();
    bajada(&mut h, T0, T0 + 2 * HORA, 100, 80); // Hace días, gastaba mucho más.
    bajada(
        &mut h,
        T0 + 3 * 24 * HORA,
        T0 + 3 * 24 * HORA + 4 * HORA,
        80,
        76,
    );
    let ritmo = h.ritmo(T0 + 3 * 24 * HORA + 4 * HORA);
    assert!(casi(ritmo, 1.0), "{ritmo:?}");
}

const DIA: u64 = 24 * HORA;

/// Carga de 40 % a 100 % en una hora, empezando en `inicio`.
fn cargar(h: &mut Historial, inicio: u64, desde: u8) {
    h.anotar(desde, inicio);
    h.anotar(100, inicio + HORA);
}

#[test]
fn la_autonomia_es_lo_que_dura_una_carga_entera_entre_dos_cargas() {
    let mut h = Historial::default();
    cargar(&mut h, T0, 40);
    // Dos días después está al 50 % y se vuelve a cargar: la mitad en dos días.
    cargar(&mut h, T0 + HORA + 2 * DIA, 50);
    assert_eq!(
        h.autonomia(),
        Some(Autonomia {
            segundos: 4 * DIA,
            cargas: 1,
        })
    );
}

#[test]
fn la_autonomia_es_la_media_de_las_ultimas_cargas() {
    let mut h = Historial::default();
    cargar(&mut h, T0, 40);
    cargar(&mut h, T0 + HORA + 2 * DIA, 50); // 4 días
    cargar(&mut h, T0 + 2 * HORA + 5 * DIA, 25); // 3 días al 75 %: 4 días
    let segundo_ciclo = 3 * DIA * 100 / 75;
    assert_eq!(
        h.autonomia(),
        Some(Autonomia {
            segundos: (4 * DIA + segundo_ciclo) / 2,
            cargas: 2,
        })
    );
}

#[test]
fn una_carga_tras_gastar_poco_no_cuenta_para_la_autonomia() {
    let mut h = Historial::default();
    cargar(&mut h, T0, 40);
    cargar(&mut h, T0 + HORA + 6 * HORA, 85); // Solo ha gastado un 15 %.
    assert_eq!(h.autonomia(), None);
}

#[test]
fn sin_dos_cargas_aun_no_hay_autonomia() {
    let mut h = Historial::default();
    cargar(&mut h, T0, 40);
    assert_eq!(h.autonomia(), None);
}

#[test]
fn al_condensar_se_olvidan_las_muestras_de_hace_mas_de_7_dias() {
    let mut h = Historial::default();
    h.anotar(90, T0);
    h.anotar(80, T0 + 6 * DIA);
    h.anotar(70, T0 + 8 * DIA);
    h.condensar(T0 + 8 * DIA);
    assert_eq!(
        h.muestras,
        vec![
            Muestra {
                momento: T0 + 6 * DIA,
                nivel: 80
            },
            Muestra {
                momento: T0 + 8 * DIA,
                nivel: 70
            },
        ]
    );
}

#[test]
fn al_condensar_se_recuerdan_las_ultimas_cargas_aunque_sean_antiguas() {
    let mut h = Historial::default();
    for i in 0..15 {
        cargar(&mut h, T0 + i * 3 * DIA, 40);
    }
    h.condensar(T0 + 60 * DIA);
    assert!(h.muestras.is_empty());
    assert_eq!(h.cargas.len(), 12);
    assert_eq!(h.ultima_carga().map(|c| c.inicio), Some(T0 + 14 * 3 * DIA));
    assert!(h.autonomia().is_some());
}

#[test]
fn el_ritmo_no_cuenta_una_carga_lenta_con_el_cable() {
    let mut h = Historial::default();
    bajada(&mut h, T0, T0 + 40 * HORA, 80, 40); // 1 %/h
    // Con el cable sube de punto en punto, sin desconectarse.
    let inicio = T0 + 40 * HORA;
    for i in 1..=60u64 {
        h.anotar(40 + i as u8, inicio + i * 2 * MIN);
    }
    let ritmo = h.ritmo(inicio + 120 * MIN);
    assert!(casi(ritmo, 1.0), "{ritmo:?}");
}
