//! Costura 1 — Núcleo: lecturas → modelo del Widget.

use juice::nucleo::{Indicador, Lectura, ModeloWidget, TipoDispositivo, Tramo, componer};

fn cascos(nombre: &str, nivel: u8, conectado: bool) -> Lectura {
    Lectura {
        id: format!("bt:{nombre}"),
        nombre: nombre.to_string(),
        tipo: TipoDispositivo::Cascos,
        nivel,
        conectado,
    }
}

#[test]
fn sin_lecturas_el_widget_muestra_la_jarra() {
    assert_eq!(componer(&[]), ModeloWidget::Jarra);
}

#[test]
fn un_dispositivo_conectado_aparece_como_indicador() {
    let modelo = componer(&[cascos("1MORE SonoFlow", 80, true)]);
    assert_eq!(
        modelo,
        ModeloWidget::Indicadores(vec![Indicador {
            id: "bt:1MORE SonoFlow".into(),
            tipo: TipoDispositivo::Cascos,
            nivel: 80,
            tramo: Tramo::Esmeralda,
            texto: "1MORE SonoFlow · 80 %".into(),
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
        let ModeloWidget::Indicadores(indicadores) = componer(&[cascos("A", nivel, true)]) else {
            panic!("sin Indicadores para {nivel}");
        };
        assert_eq!(indicadores[0].tramo, esperado, "Nivel {nivel}");
    }
}

fn ids(modelo: &ModeloWidget) -> Vec<&str> {
    match modelo {
        ModeloWidget::Jarra => vec![],
        ModeloWidget::Indicadores(indicadores) => {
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
    assert_eq!(modelo, ModeloWidget::Jarra);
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
    let ModeloWidget::Indicadores(indicadores) = componer(&[cascos("A", 255, true)]) else {
        panic!("sin Indicadores");
    };
    assert_eq!(
        (indicadores[0].nivel, indicadores[0].tramo),
        (100, Tramo::Esmeralda)
    );
}

#[test]
fn el_texto_emergente_de_un_indicador_es_nombre_y_nivel() {
    let modelo = componer(&[
        cascos("Pixel Buds", 5, true),
        cascos("1MORE SonoFlow", 100, true),
    ]);
    assert_eq!(
        modelo.textos_emergentes(),
        ["1MORE SonoFlow · 100 %", "Pixel Buds · 5 %"]
    );
}

#[test]
fn el_texto_emergente_de_la_jarra_explica_que_no_hay_dispositivos() {
    assert_eq!(
        componer(&[]).textos_emergentes(),
        ["Sin dispositivos conectados"]
    );
}

fn raton_vxe(nivel: u8, conectado: bool) -> Lectura {
    Lectura {
        id: "vxe:373B:1085".into(),
        nombre: "Ratón VXE".into(),
        tipo: TipoDispositivo::Raton,
        nivel,
        conectado,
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

#[test]
fn un_raton_bluetooth_se_ordena_por_nombre_con_los_demas_bluetooth() {
    let raton_bt = Lectura {
        id: "bt:raton".into(),
        nombre: "Mouse BT".into(),
        tipo: TipoDispositivo::Raton,
        nivel: 60,
        conectado: true,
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
