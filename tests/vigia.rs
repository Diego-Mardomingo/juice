//! Vigía: qué hacer con el Widget cuando cambia el entorno de la barra.
//!
//! Entradas: el entorno con el que se pintó el Widget por última vez, el que se mide
//! ahora y la barra de tareas en la que vive el Widget (si sigue vivo).

use juice::dibujo::Tema;
use juice::vigia::{Accion, Entorno, decidir};

const BARRA: usize = 0x1001;
const OTRA_BARRA: usize = 0x2002;

fn entorno() -> Entorno {
    Entorno {
        barra_tareas: BARRA,
        borde_bandeja: 2200,
        alto_barra: 60,
        dpi: 120,
        tema: Tema::Oscuro,
    }
}

#[test]
fn sin_barra_de_tareas_ni_widget_no_hay_nada_que_hacer() {
    assert_eq!(decidir(None, None, None), Accion::Nada);
}

#[test]
fn con_barra_de_tareas_y_sin_widget_se_crea() {
    assert_eq!(decidir(None, Some(&entorno()), None), Accion::Crear);
}

#[test]
fn si_nada_ha_cambiado_no_se_toca_el_widget() {
    let e = entorno();
    assert_eq!(decidir(Some(&e), Some(&e), Some(BARRA)), Accion::Nada);
}

#[test]
fn se_repinta_al_cambiar_el_tema_la_escala_la_resolucion_o_la_bandeja() {
    let pintado = entorno();
    let cambios = [
        Entorno {
            tema: Tema::Claro,
            ..pintado
        },
        // 125 % → 150 %: la barra crece con la escala.
        Entorno {
            dpi: 144,
            alto_barra: 72,
            ..pintado
        },
        // Resolución más estrecha: la bandeja se desplaza.
        Entorno {
            borde_bandeja: 1640,
            ..pintado
        },
        // Aparece un icono nuevo en la bandeja: crece hacia la izquierda.
        Entorno {
            borde_bandeja: 2170,
            ..pintado
        },
    ];
    for actual in cambios {
        assert_eq!(
            decidir(Some(&pintado), Some(&actual), Some(BARRA)),
            Accion::Repintar,
            "{actual:?}"
        );
    }
}

#[test]
fn si_no_se_puede_medir_la_barra_el_widget_se_deja_como_esta() {
    // Medidas transitorias (Explorer reorganizando la bandeja) o Explorer cerrado: no se
    // destruye nada. Si la barra ha muerto, Windows ya se ha llevado el Widget con ella.
    let e = entorno();
    assert_eq!(decidir(Some(&e), None, Some(BARRA)), Accion::Nada);
}

#[test]
fn si_explorer_se_reinicia_el_widget_vuelve_en_la_barra_nueva() {
    let pintado = entorno();
    let nueva = Entorno {
        barra_tareas: OTRA_BARRA,
        ..pintado
    };
    // El Widget sigue colgando de la barra vieja…
    assert_eq!(
        decidir(Some(&pintado), Some(&nueva), Some(BARRA)),
        Accion::Crear
    );
    // …o Windows ya lo ha destruido con ella.
    assert_eq!(decidir(Some(&pintado), Some(&nueva), None), Accion::Crear);
}

#[test]
fn un_widget_creado_que_no_se_pudo_pintar_se_repinta_sin_recrearlo() {
    // Explorer arrancando: la barra existe pero aún no tenía bandeja al crear el Widget.
    assert_eq!(
        decidir(None, Some(&entorno()), Some(BARRA)),
        Accion::Repintar
    );
}
