//! Costura 1 — Núcleo: lecturas → modelo del Widget.

use juice::nucleo::{Indicador, Lectura, ModeloIndicadores, TipoDispositivo, Tramo};
use juice::preferencias::Preferencias;

/// Compone sin preferencias (nada Oculto ni Fijado).
fn componer(lecturas: &[Lectura]) -> ModeloIndicadores {
    juice::nucleo::componer(lecturas, &Preferencias::default(), 0)
}

fn cascos(nombre: &str, nivel: u8, conectado: bool) -> Lectura {
    Lectura {
        id: format!("bt:{nombre}"),
        nombre: nombre.to_string(),
        tipo: TipoDispositivo::Cascos,
        nivel,
        conectado,
        dormido: false,
        cargando: false,
        bateria: None,
    }
}

#[test]
fn sin_lecturas_el_widget_muestra_la_jarra() {
    assert_eq!(componer(&[]), ModeloIndicadores::Jarra);
}

#[test]
fn un_dispositivo_conectado_aparece_como_indicador() {
    let modelo = componer(&[cascos("1MORE SonoFlow", 80, true)]);
    assert_eq!(
        modelo,
        ModeloIndicadores::Indicadores(vec![Indicador {
            id: "bt:1MORE SonoFlow".into(),
            nombre: "1MORE SonoFlow".into(),
            tipo: TipoDispositivo::Cascos,
            nivel: 80,
            tramo: Tramo::Esmeralda,
            atenuado: false,
            cargando: false,
            hace: None,
            texto: "1MORE SonoFlow · 80\u{202F}%".into(),
        }])
    );
}

#[test]
fn el_tramo_de_cada_indicador_sigue_la_tabla_de_la_ficha_de_diseno() {
    // Bordes de cada Tramo, de la tabla de DESIGN.md (80/65/50/35/20) y los extremos 0 y 100.
    let casos = [
        (100, Tramo::Esmeralda),
        (80, Tramo::Esmeralda),
        (79, Tramo::Lima),
        (65, Tramo::Lima),
        (64, Tramo::Amarillo),
        (50, Tramo::Amarillo),
        (49, Tramo::Ambar),
        (35, Tramo::Ambar),
        (34, Tramo::Naranja),
        (20, Tramo::Naranja),
        (19, Tramo::Rojo),
        (0, Tramo::Rojo),
    ];
    for (nivel, esperado) in casos {
        let ModeloIndicadores::Indicadores(indicadores) = componer(&[cascos("A", nivel, true)])
        else {
            panic!("sin Indicadores para {nivel}");
        };
        assert_eq!(indicadores[0].tramo, esperado, "Nivel {nivel}");
    }
}

fn ids(modelo: &ModeloIndicadores) -> Vec<&str> {
    match modelo {
        ModeloIndicadores::Jarra => vec![],
        ModeloIndicadores::Indicadores(indicadores) => {
            indicadores.iter().map(|i| i.id.as_str()).collect()
        }
    }
}

#[test]
fn un_dispositivo_desconectado_desaparece_del_widget() {
    let modelo = componer(&[cascos("Pixel Buds", 76, false), cascos("1MORE", 80, true)]);
    assert_eq!(ids(&modelo), ["bt:1MORE"]);
}

#[test]
fn si_todos_estan_desconectados_vuelve_la_jarra() {
    let modelo = componer(&[cascos("Pixel Buds", 76, false), cascos("1MORE", 80, false)]);
    assert_eq!(modelo, ModeloIndicadores::Jarra);
}

#[test]
fn los_indicadores_bluetooth_se_ordenan_por_nombre() {
    let esperado = ["bt:auriculares", "bt:Mifa", "bt:Pixel Buds"];
    let a = cascos("Pixel Buds", 76, true);
    let b = cascos("auriculares", 50, true);
    let c = cascos("Mifa", 80, true);
    // Da igual en qué orden lleguen las lecturas.
    assert_eq!(ids(&componer(&[a.clone(), b.clone(), c.clone()])), esperado);
    assert_eq!(ids(&componer(&[c, a, b])), esperado);
}

#[test]
fn un_nivel_por_encima_de_100_se_muestra_como_100() {
    let ModeloIndicadores::Indicadores(indicadores) = componer(&[cascos("A", 255, true)]) else {
        panic!("sin Indicadores");
    };
    assert_eq!(
        (indicadores[0].nivel, indicadores[0].tramo),
        (100, Tramo::Esmeralda)
    );
}

fn raton_vxe(nivel: u8, conectado: bool) -> Lectura {
    Lectura {
        id: "vxe:373B:1085".into(),
        nombre: "Ratón VXE".into(),
        tipo: TipoDispositivo::Raton,
        nivel,
        conectado,
        dormido: false,
        cargando: false,
        bateria: None,
    }
}

#[test]
fn el_raton_vxe_va_primero_por_la_izquierda() {
    let a = cascos("auriculares", 50, true);
    let z = cascos("Zeta", 80, true);
    let esperado = ["vxe:373B:1085", "bt:auriculares", "bt:Zeta"];
    // Da igual en qué orden lleguen las lecturas ni que su nombre vaya detrás alfabéticamente.
    assert_eq!(
        ids(&componer(&[a.clone(), raton_vxe(40, true), z.clone()])),
        esperado
    );
    assert_eq!(ids(&componer(&[z, a, raton_vxe(40, true)])), esperado);
}

fn jbl(nivel: u8) -> Lectura {
    Lectura {
        id: "jbl:0ECB:2115".into(),
        nombre: "JBL Quantum 360".into(),
        tipo: TipoDispositivo::Cascos,
        nivel,
        conectado: true,
        dormido: false,
        cargando: false,
        bateria: None,
    }
}

#[test]
fn los_cascos_jbl_van_despues_del_raton_vxe_y_antes_de_los_bluetooth() {
    // "1MORE" va antes que "JBL" por nombre, pero los Bluetooth siempre van detrás.
    let esperado = ["vxe:373B:1085", "jbl:0ECB:2115", "bt:1MORE", "bt:Zeta"];
    assert_eq!(
        ids(&componer(&[
            cascos("Zeta", 80, true),
            cascos("1MORE", 50, true),
            jbl(70),
            raton_vxe(40, true),
        ])),
        esperado
    );
    assert_eq!(
        ids(&componer(&[
            jbl(70),
            cascos("1MORE", 50, true),
            raton_vxe(40, true),
            cascos("Zeta", 80, true),
        ])),
        esperado
    );
}

#[test]
fn un_raton_bluetooth_se_ordena_por_nombre_con_los_demas_bluetooth() {
    let raton_bt = Lectura {
        id: "bt:raton".into(),
        nombre: "Mouse BT".into(),
        tipo: TipoDispositivo::Raton,
        nivel: 60,
        conectado: true,
        dormido: false,
        cargando: false,
        bateria: None,
    };
    let modelo = componer(&[
        cascos("Zeta", 80, true),
        raton_bt,
        cascos("auriculares", 50, true),
    ]);
    assert_eq!(ids(&modelo), ["bt:auriculares", "bt:raton", "bt:Zeta"]);
}

#[test]
fn el_raton_vxe_desconectado_no_aparece() {
    let modelo = componer(&[raton_vxe(40, false), cascos("1MORE", 80, true)]);
    assert_eq!(ids(&modelo), ["bt:1MORE"]);
}

#[test]
fn un_dispositivo_cargando_lo_lleva_a_su_indicador() {
    let raton = Lectura {
        cargando: true,
        ..cascos("Ratón VXE", 64, true)
    };
    let ModeloIndicadores::Indicadores(i) = componer(&[raton]) else {
        panic!("se esperaba un Indicador");
    };
    assert!(i[0].cargando);
    assert_eq!(i[0].texto, "Ratón VXE · 64\u{202F}% · cargando");
}
