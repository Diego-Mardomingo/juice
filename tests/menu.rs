//! Costura 1 — Núcleo: modelo de los menús de juice y navegación por ellos.

use juice::menu::{Accion, Elemento, IconoMenu, Menu, Opcion, menu_general};
use juice::nucleo::aplicar;
use juice::preferencias::Preferencias;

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
fn el_menu_general_tiene_refrescar_ocultos_salida_de_audio_iniciar_con_windows_y_salir() {
    let menu = menu_general(&Preferencias::default(), true);
    assert_eq!(
        textos(&menu),
        [
            "Refrescar ahora",
            "Dispositivos ocultos",
            "Salida de audio",
            "Iniciar con Windows",
            "—",
            "Salir"
        ]
    );
    assert_eq!(menu.cabecera, None);
}

/// La opción "Iniciar con Windows" del menú general.
fn iniciar_con_windows(menu: &Menu) -> &Opcion {
    menu.elementos
        .iter()
        .find_map(|e| match e {
            Elemento::Opcion(o) if o.texto == "Iniciar con Windows" => Some(o),
            _ => None,
        })
        .expect("sin la opción Iniciar con Windows")
}

#[test]
fn la_marca_de_iniciar_con_windows_refleja_si_esta_activo() {
    assert!(iniciar_con_windows(&menu_general(&Preferencias::default(), true)).marcada);
    assert!(!iniciar_con_windows(&menu_general(&Preferencias::default(), false)).marcada);
}

#[test]
fn iniciar_con_windows_no_lleva_icono_solo_la_marca() {
    assert_eq!(
        iniciar_con_windows(&menu_general(&Preferencias::default(), true)).icono,
        IconoMenu::Ninguno
    );
}

#[test]
fn cada_opcion_del_menu_general_lleva_su_icono_y_su_accion() {
    let menu = menu_general(&Preferencias::default(), false);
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
            (IconoMenu::Ojo, None),
            (IconoMenu::Ninguno, Some(Accion::AlternarSelector)),
            (IconoMenu::Ninguno, Some(Accion::AlternarInicio)),
            (IconoMenu::Salir, Some(Accion::Salir)),
        ]
    );
}

/// La opción del menú con este texto.
fn opcion_con_texto<'a>(menu: &'a Menu, texto: &str) -> &'a Opcion {
    menu.elementos
        .iter()
        .find_map(|e| match e {
            Elemento::Opcion(o) if o.texto == texto => Some(o),
            _ => None,
        })
        .unwrap_or_else(|| panic!("sin la opción {texto}"))
}

#[test]
fn salida_de_audio_esta_marcada_mientras_se_ve_el_selector() {
    let por_defecto = menu_general(&Preferencias::default(), false);
    assert!(opcion_con_texto(&por_defecto, "Salida de audio").marcada);
    let oculto = Preferencias {
        selector_oculto: true,
        ..Preferencias::default()
    };
    let menu = menu_general(&oculto, false);
    assert!(!opcion_con_texto(&menu, "Salida de audio").marcada);
}

#[test]
fn alternar_el_selector_lo_quita_y_lo_vuelve_a_poner() {
    let mut preferencias = Preferencias::default();
    assert!(aplicar(&mut preferencias, &Accion::AlternarSelector, &[]));
    assert!(preferencias.selector_oculto);
    assert!(aplicar(&mut preferencias, &Accion::AlternarSelector, &[]));
    assert!(!preferencias.selector_oculto);
}

// ---------- Teclado ----------

use juice::menu::Direccion;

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
