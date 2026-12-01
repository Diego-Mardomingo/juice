//! Costura 1 — Núcleo: Dispositivos Ocultos (ticket 05).

use juice::menu::{Accion, Elemento, IconoMenu, Menu, Opcion, menu_de_indicador, menu_general};
use juice::nucleo::{Lectura, ModeloIndicadores, TipoDispositivo, aplicar, componer};
use juice::preferencias::Preferencias;

fn cascos(id: &str, nombre: &str, conectado: bool) -> Lectura {
    Lectura {
        id: id.into(),
        nombre: nombre.into(),
        tipo: TipoDispositivo::Cascos,
        nivel: 80,
        conectado,
        dormido: false,
        bateria: None,
    }
}

fn ids(modelo: &ModeloIndicadores) -> Vec<&str> {
    match modelo {
        ModeloIndicadores::Jarra => vec![],
        ModeloIndicadores::Indicadores(i) => i.iter().map(|i| i.id.as_str()).collect(),
    }
}

fn ocultando(lecturas: &[Lectura], id: &str) -> Preferencias {
    let mut preferencias = Preferencias::default();
    assert!(aplicar(
        &mut preferencias,
        &Accion::Ocultar(id.into()),
        lecturas
    ));
    preferencias
}

#[test]
fn un_dispositivo_oculto_no_aparece_aunque_este_conectado() {
    let lecturas = [
        cascos("bt:1", "1MORE SonoFlow", true),
        cascos("bt:2", "Pixel Buds", true),
    ];
    let preferencias = ocultando(&lecturas, "bt:1");
    assert_eq!(ids(&componer(&lecturas, &preferencias, 0)), ["bt:2"]);
}

#[test]
fn si_solo_quedan_ocultos_vuelve_la_jarra() {
    let lecturas = [cascos("bt:1", "1MORE SonoFlow", true)];
    let preferencias = ocultando(&lecturas, "bt:1");
    assert_eq!(
        componer(&lecturas, &preferencias, 0),
        ModeloIndicadores::Jarra
    );
}

#[test]
fn mostrar_un_oculto_lo_devuelve_al_widget() {
    let lecturas = [cascos("bt:1", "1MORE SonoFlow", true)];
    let mut preferencias = ocultando(&lecturas, "bt:1");
    assert!(aplicar(
        &mut preferencias,
        &Accion::Mostrar("bt:1".into()),
        &lecturas
    ));
    assert_eq!(ids(&componer(&lecturas, &preferencias, 0)), ["bt:1"]);
}

#[test]
fn el_oculto_se_reconoce_por_su_identidad_aunque_cambie_de_nombre() {
    let mut lecturas = vec![cascos("bt:1", "1MORE SonoFlow", true)];
    let preferencias = ocultando(&lecturas, "bt:1");
    lecturas[0].nombre = "Cascos renombrados".into();
    assert_eq!(
        componer(&lecturas, &preferencias, 0),
        ModeloIndicadores::Jarra
    );
}

#[test]
fn refrescar_salir_o_iniciar_con_windows_no_cambian_las_preferencias() {
    let mut preferencias = Preferencias::default();
    for accion in [Accion::Refrescar, Accion::Salir, Accion::AlternarInicio] {
        assert!(!aplicar(&mut preferencias, &accion, &[]));
    }
    assert_eq!(preferencias, Preferencias::default());
}

// ---------- Menús ----------

/// Las opciones (no separadores) de un menú, por texto.
fn opcion<'a>(menu: &'a Menu, texto: &str) -> &'a Opcion {
    menu.elementos
        .iter()
        .find_map(|e| match e {
            Elemento::Opcion(o) if o.texto == texto => Some(o),
            _ => None,
        })
        .unwrap_or_else(|| panic!("sin la opción {texto}"))
}

fn textos(menu: &Menu) -> Vec<&str> {
    menu.elementos
        .iter()
        .map(|e| match e {
            Elemento::Opcion(o) => o.texto.as_str(),
            Elemento::Separador => "—",
        })
        .collect()
}

#[test]
fn sin_ocultos_el_submenu_de_dispositivos_ocultos_esta_deshabilitado() {
    let menu = menu_general(&Preferencias::default(), true);
    let ocultos = opcion(&menu, "Dispositivos ocultos");
    assert!(!ocultos.habilitada);
    assert_eq!(ocultos.icono, IconoMenu::Ojo);
}

#[test]
fn el_submenu_lista_los_ocultos_por_nombre_y_pulsar_uno_lo_muestra() {
    let lecturas = [
        cascos("bt:1", "Pixel Buds", false),
        cascos("bt:2", "mando", true),
    ];
    let mut preferencias = ocultando(&lecturas, "bt:1");
    aplicar(
        &mut preferencias,
        &Accion::Ocultar("bt:2".into()),
        &lecturas,
    );

    let menu = menu_general(&preferencias, true);
    let ocultos = opcion(&menu, "Dispositivos ocultos");
    assert!(ocultos.habilitada);
    assert_eq!(ocultos.accion, None);
    let submenu = ocultos.submenu.as_ref().expect("sin submenú");
    assert_eq!(textos(submenu), ["mando", "Pixel Buds"]);
    assert_eq!(
        opcion(submenu, "Pixel Buds").accion,
        Some(Accion::Mostrar("bt:1".into()))
    );
    assert_eq!(
        opcion(submenu, "Pixel Buds").icono,
        IconoMenu::Dispositivo(TipoDispositivo::Cascos)
    );
}

#[test]
fn el_menu_general_sigue_el_orden_de_la_ficha_de_diseno() {
    let menu = menu_general(&Preferencias::default(), true);
    assert_eq!(
        textos(&menu),
        [
            "Refrescar ahora",
            "Dispositivos ocultos",
            "Salidas ocultas",
            "Salida de audio",
            "Iniciar con Windows",
            "—",
            "Salir"
        ]
    );
}

#[test]
fn el_menu_de_un_indicador_tiene_sus_opciones_y_sigue_con_el_menu_general() {
    let lecturas = [cascos("bt:1", "1MORE SonoFlow", true)];
    let preferencias = Preferencias::default();
    let ModeloIndicadores::Indicadores(indicadores) = componer(&lecturas, &preferencias, 0) else {
        panic!("sin Indicadores");
    };
    let menu = menu_de_indicador(&indicadores[0], &preferencias, false);
    let cabecera = menu.cabecera.as_ref().expect("sin cabecera");
    assert_eq!(cabecera.nombre, "1MORE SonoFlow");
    assert_eq!(cabecera.nivel, 80);
    assert_eq!(
        textos(&menu),
        [
            "Fijar",
            "Ocultar",
            "—",
            "Refrescar ahora",
            "Dispositivos ocultos",
            "Salidas ocultas",
            "Salida de audio",
            "Iniciar con Windows",
            "—",
            "Salir"
        ]
    );
    let ocultar = opcion(&menu, "Ocultar");
    assert_eq!(ocultar.icono, IconoMenu::Ocultar);
    assert_eq!(ocultar.accion, Some(Accion::Ocultar("bt:1".into())));
}
