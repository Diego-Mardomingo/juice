//! Dibujo de la ficha de un Dispositivo (clic izquierdo, variante B "Completa").
//!
//! Instantáneas en `tests/referencias/`; para regenerarlas a propósito:
//! `JUICE_REGENERAR=1 cargo test --test dibujo_ficha` (y revisarlas contra el mockup).

mod comun;

use comun::comprobar_instantanea;
use juice::dibujo::{AspectoFicha, Pintor, Tema};
use juice::ficha::{ModeloFicha, Vista, componer_ficha};
use juice::historial::Historial;
use juice::nucleo::{DetalleBateria, Indicador, Lectura, TipoDispositivo, Tramo};

const MIN: u64 = 60;
const HORA: u64 = 60 * MIN;
const T0: u64 = 1_800_000_000;
const ID: &str = "vxe:373B:1085";

fn bajada(h: &mut Historial, inicio: u64, fin: u64, desde: u8, hasta: u8) {
    let mut t = inicio;
    while t <= fin {
        let hecho = (t - inicio) as f64 / (fin - inicio) as f64;
        let nivel = f64::from(desde) - hecho * (f64::from(desde) - f64::from(hasta));
        h.anotar(nivel.round() as u8, t);
        t += MIN;
    }
}

/// Ratón VXE con varios días de uso: descargas, ratos apagado y dos cargas.
fn raton(atenuado: bool) -> ModeloFicha {
    let mut h = Historial::default();
    bajada(&mut h, T0, T0 + 30 * HORA, 100, 70);
    bajada(&mut h, T0 + 40 * HORA, T0 + 90 * HORA, 70, 20);
    h.anotar(100, T0 + 100 * HORA);
    bajada(&mut h, T0 + 100 * HORA, T0 + 150 * HORA, 100, 50);
    h.anotar(100, T0 + 158 * HORA);
    bajada(&mut h, T0 + 158 * HORA, T0 + 166 * HORA, 100, 92);
    let ahora = T0 + 166 * HORA + if atenuado { 2 * HORA } else { 0 };
    let indicador = Indicador {
        id: ID.into(),
        nombre: "Ratón VXE".into(),
        tipo: TipoDispositivo::Raton,
        nivel: 92,
        tramo: Tramo::de(92),
        atenuado,
        hace: atenuado.then(|| "hace 2 h".into()),
        texto: String::new(),
    };
    let lectura = Lectura {
        id: ID.into(),
        nombre: "Ratón VXE".into(),
        tipo: TipoDispositivo::Raton,
        nivel: 92,
        conectado: true,
        dormido: false,
        bateria: Some(DetalleBateria {
            milivoltios: 3912,
            cargando: false,
        }),
    };
    componer_ficha(&indicador, (!atenuado).then_some(&lectura), Some(&h), ahora)
}

fn comprobar(nombre: &str, modelo: &ModeloFicha, vista: Vista, tema: Tema, escala: f32) {
    let pintor = Pintor::nuevo().unwrap();
    let aspecto = AspectoFicha {
        vista,
        ..Default::default()
    };
    let dibujo = pintor
        .dibujar_ficha_dispositivo(modelo, &aspecto, tema, escala)
        .unwrap();
    comprobar_instantanea(nombre, &dibujo.imagen);
}

#[test]
fn ficha_de_un_raton_conectado_en_los_dos_temas() {
    let modelo = raton(false);
    comprobar(
        "ficha-dispositivo-oscuro-100",
        &modelo,
        Vista::Dia,
        Tema::Oscuro,
        1.0,
    );
    comprobar(
        "ficha-dispositivo-claro-100",
        &modelo,
        Vista::Dia,
        Tema::Claro,
        1.0,
    );
    comprobar(
        "ficha-dispositivo-oscuro-150",
        &modelo,
        Vista::Dia,
        Tema::Oscuro,
        1.5,
    );
}

#[test]
fn ficha_con_la_grafica_de_7_dias() {
    let modelo = raton(false);
    comprobar(
        "ficha-dispositivo-semana-oscuro-100",
        &modelo,
        Vista::Semana,
        Tema::Oscuro,
        1.0,
    );
}

#[test]
fn ficha_de_un_fijado_desconectado() {
    let modelo = raton(true);
    comprobar(
        "ficha-dispositivo-desconectado-claro-100",
        &modelo,
        Vista::Dia,
        Tema::Claro,
        1.0,
    );
}

#[test]
fn las_pestanas_se_encuentran_donde_se_dibujan() {
    let pintor = Pintor::nuevo().unwrap();
    let dibujo = pintor
        .dibujar_ficha_dispositivo(&raton(false), &AspectoFicha::default(), Tema::Oscuro, 1.0)
        .unwrap();
    let [dia, semana] = dibujo.pestanas;
    assert_eq!(dibujo.pestana_en(dia.x + 2, dia.y + 2), Some(Vista::Dia));
    assert_eq!(
        dibujo.pestana_en(semana.x + semana.ancho - 2, semana.y + semana.alto - 2),
        Some(Vista::Semana)
    );
    assert_eq!(
        dibujo.pestana_en(dibujo.caja.x + 4, dibujo.caja.y + 4),
        None
    );
    assert!(dia.x + dia.ancho <= semana.x);
}
