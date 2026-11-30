//! Costura 1 — Núcleo: modelo de los menús de juice y navegación por ellos.

use juice::menu::{Accion, Elemento, IconoMenu, Menu, menu_general};

/// Textos de las opciones del menú, con "—" en cada separador.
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
fn el_menu_general_tiene_refrescar_y_salir() {
    let menu = menu_general();
    assert_eq!(textos(&menu), ["Refrescar ahora", "—", "Salir"]);
    assert_eq!(menu.cabecera, None);
}

#[test]
fn cada_opcion_del_menu_general_lleva_su_icono_y_su_accion() {
    let menu = menu_general();
    let opciones: Vec<_> = menu
        .elementos
        .iter()
        .filter_map(|e| match e {
            Elemento::Opcion(o) => Some((o.icono, o.accion.clone())),
            Elemento::Separador => None,
        })
        .collect();
    assert_eq!(
        opciones,
        [
            (IconoMenu::Refrescar, Some(Accion::Refrescar)),
            (IconoMenu::Salir, Some(Accion::Salir)),
        ]
    );
}

// ---------- Teclado ----------

use juice::menu::{Direccion, Opcion};

fn opcion(texto: &str, habilitada: bool) -> Elemento {
    Elemento::Opcion(Opcion {
        texto: texto.into(),
        icono: IconoMenu::Ninguno,
        accion: Some(Accion::Refrescar),
        marcada: false,
        habilitada,
        submenu: None,
    })
}

/// A · — · B (deshabilitada) · C
fn menu_con_hueco() -> Menu {
    Menu {
        cabecera: None,
        elementos: vec![
            opcion("A", true),
            Elemento::Separador,
            opcion("B", false),
            opcion("C", true),
        ],
    }
}

#[test]
fn la_flecha_abajo_sin_nada_resaltado_va_a_la_primera_opcion() {
    assert_eq!(menu_con_hueco().siguiente(None, Direccion::Abajo), Some(0));
}

#[test]
fn la_flecha_arriba_sin_nada_resaltado_va_a_la_ultima_opcion() {
    assert_eq!(menu_con_hueco().siguiente(None, Direccion::Arriba), Some(3));
}

#[test]
fn las_flechas_saltan_separadores_y_opciones_deshabilitadas() {
    let menu = menu_con_hueco();
    assert_eq!(menu.siguiente(Some(0), Direccion::Abajo), Some(3));
    assert_eq!(menu.siguiente(Some(3), Direccion::Arriba), Some(0));
}

#[test]
fn las_flechas_dan_la_vuelta_al_llegar_al_final() {
    let menu = menu_con_hueco();
    assert_eq!(menu.siguiente(Some(3), Direccion::Abajo), Some(0));
    assert_eq!(menu.siguiente(Some(0), Direccion::Arriba), Some(3));
}

#[test]
fn en_un_menu_sin_opciones_elegibles_no_se_resalta_nada() {
    let menu = Menu {
        cabecera: None,
        elementos: vec![opcion("B", false), Elemento::Separador],
    };
    assert_eq!(menu.siguiente(None, Direccion::Abajo), None);
}
