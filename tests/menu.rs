//! Costura 1 — Núcleo: modelo de los menús de juice y navegación por ellos.

use juice::menu::{
    Accion, Elemento, IconoMenu, Menu, Opcion, menu_de_recogidos, menu_de_selector, menu_general,
};
use juice::nucleo::{Indicador, TipoDispositivo, Tramo, aplicar};
use juice::preferencias::Preferencias;

/// Textos de las opciones del menú, con "—" en cada separador.
fn textos(menu: &Menu) -> Vec<&str> {
    menu.elementos
        .iter()
        .map(|e| match e {
            Elemento::Opcion(o) => o.texto.as_str(),
            Elemento::Separador => "—",
            Elemento::Titulo(t) => t.as_str(),
        })
        .collect()
}

#[test]
fn el_menu_general_tiene_refrescar_ocultos_opciones_y_salir() {
    let menu = menu_general(&Preferencias::default(), true);
    assert_eq!(
        textos(&menu),
        ["Refrescar ahora", "Ocultos", "Opciones", "—", "Salir"]
    );
    assert_eq!(menu.cabecera, None);
}

/// El submenú de la opción con este texto.
fn submenu<'a>(menu: &'a Menu, texto: &str) -> &'a Menu {
    opcion_con_texto(menu, texto)
        .submenu
        .as_ref()
        .unwrap_or_else(|| panic!("{texto} no abre un submenú"))
}

#[test]
fn opciones_agrupa_lo_que_se_ve_en_la_barra_y_el_inicio_con_windows() {
    let menu = menu_general(&Preferencias::default(), true);
    assert_eq!(
        textos(submenu(&menu, "Opciones")),
        [
            "En la barra",
            "Salida de audio",
            "Nombre de la salida",
            "Porcentajes",
            "Fijados desconectados",
            "Ajuste automático",
            "—",
            "Iniciar con Windows",
            "—",
            &format!("Versión {}", env!("CARGO_PKG_VERSION")),
        ]
    );
}

#[test]
fn la_version_al_pie_de_opciones_no_se_puede_elegir() {
    let menu = menu_general(&Preferencias::default(), true);
    let opciones = submenu(&menu, "Opciones");
    let ultimo = opciones.elementos.len() - 1;
    assert!(
        matches!(&opciones.elementos[ultimo], Elemento::Titulo(t) if t.starts_with("Versión "))
    );
    assert_eq!(opciones.opcion_elegible(ultimo), None);
    // Las flechas la saltan: de "Iniciar con Windows" se da la vuelta a la primera opción.
    let iniciar = opciones
        .elementos
        .iter()
        .position(|e| matches!(e, Elemento::Opcion(o) if o.texto == "Iniciar con Windows"))
        .unwrap();
    assert_eq!(
        opciones.siguiente(Some(iniciar), juice::menu::Direccion::Abajo),
        Some(1)
    );
}

#[test]
fn opciones_siempre_se_puede_abrir_y_solo_lleva_la_flecha() {
    let menu = menu_general(&Preferencias::default(), true);
    let opciones = opcion_con_texto(&menu, "Opciones");
    assert!(opciones.habilitada);
    assert_eq!(opciones.icono, IconoMenu::Opciones);
    assert_eq!(opciones.accion, None);
    // Sin texto de vacío: no se ve el contador.
    assert_eq!(opciones.vacia, "");
}

/// La opción "Iniciar con Windows" del submenú Opciones.
fn iniciar_con_windows(menu: &Menu) -> &Opcion {
    opcion_con_texto(submenu(menu, "Opciones"), "Iniciar con Windows")
}

#[test]
fn el_interruptor_de_iniciar_con_windows_refleja_si_esta_activo() {
    let activo = menu_general(&Preferencias::default(), true);
    let inactivo = menu_general(&Preferencias::default(), false);
    assert_eq!(iniciar_con_windows(&activo).interruptor, Some(true));
    assert_eq!(iniciar_con_windows(&inactivo).interruptor, Some(false));
    assert!(!iniciar_con_windows(&activo).marcada);
}

#[test]
fn iniciar_con_windows_lleva_su_propio_icono() {
    assert_eq!(
        iniciar_con_windows(&menu_general(&Preferencias::default(), true)).icono,
        IconoMenu::Cohete
    );
}

#[test]
fn el_submenu_de_ocultos_dice_que_esta_vacio() {
    let menu = menu_general(&Preferencias::default(), false);
    assert_eq!(opcion_con_texto(&menu, "Ocultos").vacia, "Ninguno");
}

#[test]
fn cada_opcion_del_menu_general_lleva_su_icono_y_su_accion() {
    let menu = menu_general(&Preferencias::default(), false);
    let opciones: Vec<_> = menu
        .elementos
        .iter()
        .filter_map(|e| match e {
            Elemento::Opcion(o) => Some((o.icono, o.accion.clone())),
            Elemento::Separador | Elemento::Titulo(_) => None,
        })
        .collect();
    assert_eq!(
        opciones,
        [
            (IconoMenu::Refrescar, Some(Accion::Refrescar)),
            (IconoMenu::Ojo, None),
            (IconoMenu::Opciones, None),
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
fn los_interruptores_de_la_barra_estan_encendidos_por_defecto() {
    let menu = menu_general(&Preferencias::default(), false);
    let opciones = submenu(&menu, "Opciones");
    for (texto, icono, accion) in [
        (
            "Salida de audio",
            IconoMenu::Altavoz,
            Accion::AlternarSelector,
        ),
        (
            "Nombre de la salida",
            IconoMenu::Texto,
            Accion::AlternarNombreSalida,
        ),
        (
            "Porcentajes",
            IconoMenu::Porcentaje,
            Accion::AlternarPorcentajes,
        ),
        (
            "Fijados desconectados",
            IconoMenu::Fijar,
            Accion::AlternarFijadosDesconectados,
        ),
        (
            "Ajuste automático",
            IconoMenu::Ajuste,
            Accion::AlternarAjusteAutomatico,
        ),
    ] {
        let o = opcion_con_texto(opciones, texto);
        assert_eq!(o.interruptor, Some(true), "{texto}");
        assert_eq!(o.icono, icono, "{texto}");
        assert_eq!(o.accion, Some(accion), "{texto}");
    }
}

#[test]
fn los_interruptores_de_la_barra_reflejan_lo_que_el_usuario_ha_quitado() {
    let preferencias = Preferencias {
        selector_oculto: true,
        nombre_salida_oculto: true,
        porcentajes_ocultos: true,
        fijados_desconectados_ocultos: true,
        ajuste_automatico_apagado: true,
        ..Preferencias::default()
    };
    let menu = menu_general(&preferencias, false);
    let opciones = submenu(&menu, "Opciones");
    for texto in [
        "Salida de audio",
        "Nombre de la salida",
        "Porcentajes",
        "Fijados desconectados",
        "Ajuste automático",
    ] {
        assert_eq!(
            opcion_con_texto(opciones, texto).interruptor,
            Some(false),
            "{texto}"
        );
    }
}

#[test]
fn cada_interruptor_de_la_barra_cambia_su_preferencia_y_la_deja_como_estaba() {
    let leer = |p: &Preferencias| {
        [
            p.selector_oculto,
            p.nombre_salida_oculto,
            p.porcentajes_ocultos,
            p.fijados_desconectados_ocultos,
            p.ajuste_automatico_apagado,
        ]
    };
    let acciones = [
        Accion::AlternarSelector,
        Accion::AlternarNombreSalida,
        Accion::AlternarPorcentajes,
        Accion::AlternarFijadosDesconectados,
        Accion::AlternarAjusteAutomatico,
    ];
    for (i, accion) in acciones.iter().enumerate() {
        let mut preferencias = Preferencias::default();
        assert!(aplicar(&mut preferencias, accion, &[]));
        let mut esperado = [false; 5];
        esperado[i] = true;
        assert_eq!(leer(&preferencias), esperado, "{accion:?}");
        assert!(aplicar(&mut preferencias, accion, &[]));
        assert_eq!(leer(&preferencias), [false; 5], "{accion:?}");
    }
}

#[test]
fn el_menu_del_selector_permite_quitarlo_y_sigue_con_el_menu_general() {
    let menu = menu_de_selector(&Preferencias::default(), false);
    assert_eq!(
        textos(&menu),
        [
            "Ocultar la salida de audio",
            "—",
            "Refrescar ahora",
            "Ocultos",
            "Opciones",
            "—",
            "Salir"
        ]
    );
    let ocultar = opcion_con_texto(&menu, "Ocultar la salida de audio");
    assert_eq!(ocultar.icono, IconoMenu::Ocultar);
    assert_eq!(ocultar.accion, Some(Accion::AlternarSelector));
}

#[test]
fn el_menu_de_los_recogidos_los_lista_y_abre_su_ficha() {
    let indicador = |id: &str, nombre: &str, nivel: u8| Indicador {
        id: id.into(),
        nombre: nombre.into(),
        tipo: TipoDispositivo::Mando,
        nivel,
        tramo: Tramo::de(nivel),
        atenuado: false,
        cargando: false,
        hace: None,
        texto: String::new(),
    };
    let recogidos = [
        indicador("bt:1", "Xbox Wireless Controller", 74),
        indicador("ps4:054C:09CC", "Mando de PS4", 75),
    ];
    let menu = menu_de_recogidos(&recogidos, &Preferencias::default(), false);
    assert_eq!(
        &textos(&menu)[..4],
        [
            "No caben en la barra",
            "Xbox Wireless Controller · 74\u{202F}%",
            "Mando de PS4 · 75\u{202F}%",
            "—"
        ]
    );
    let mando = opcion_con_texto(&menu, "Mando de PS4 · 75\u{202F}%");
    assert_eq!(
        mando.accion,
        Some(Accion::AbrirFicha("ps4:054C:09CC".into()))
    );
    assert_eq!(mando.icono, IconoMenu::Dispositivo(TipoDispositivo::Mando));
    assert!(textos(&menu).ends_with(&["Opciones", "—", "Salir"]));
}

// ---------- Teclado ----------

use juice::menu::Direccion;

fn opcion(texto: &str, habilitada: bool) -> Elemento {
    Elemento::Opcion(Opcion {
        texto: texto.into(),
        icono: IconoMenu::Ninguno,
        accion: Some(Accion::Refrescar),
        marcada: false,
        interruptor: None,
        vacia: "",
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

// ---------- Salidas ocultas ----------

use juice::preferencias::SalidaOculta;
use juice::selector::TipoSalida;

#[test]
fn el_submenu_de_ocultos_lista_las_salidas_ocultas_por_nombre_y_las_vuelve_a_mostrar() {
    let mut p = Preferencias::default();
    let oculta = |nombre: &str, tipo| SalidaOculta {
        nombre: nombre.into(),
        tipo,
    };
    p.salidas_ocultas.insert(
        "{steam}".into(),
        oculta("Altavoces (Steam Streaming Speakers)", TipoSalida::Altavoz),
    );
    p.salidas_ocultas.insert(
        "{a}".into(),
        oculta(
            "Realtek Digital Output (Realtek USB Audio)",
            TipoSalida::Generico,
        ),
    );
    let menu = menu_general(&p, false);
    let o = opcion_con_texto(&menu, "Ocultos");
    assert!(o.habilitada);
    let sub = o.submenu.as_ref().expect("sin submenú");
    assert_eq!(
        textos(sub),
        [
            "Salidas de audio",
            "Altavoces (Steam Streaming Speakers)",
            "Realtek Digital Output (Realtek USB Audio)"
        ]
    );
    let primera = opcion_con_texto(sub, "Altavoces (Steam Streaming Speakers)");
    assert_eq!(
        primera.accion,
        Some(Accion::MostrarSalida("{steam}".into()))
    );
    assert_eq!(primera.icono, IconoMenu::Salida(TipoSalida::Altavoz));
}

#[test]
fn con_dispositivos_y_salidas_ocultos_van_en_dos_grupos_separados() {
    let mut p = Preferencias::default();
    p.salidas_ocultas.insert(
        "{monitor}".into(),
        SalidaOculta {
            nombre: "MSI MAG 273Q".into(),
            tipo: TipoSalida::Monitor,
        },
    );
    let recuerdo = p.dispositivos.entry("bt:1".into()).or_default();
    recuerdo.nombre = "Pixel Buds".into();
    recuerdo.tipo = TipoDispositivo::Cascos;
    recuerdo.oculto = true;
    let menu = menu_general(&p, false);
    assert_eq!(
        textos(submenu(&menu, "Ocultos")),
        [
            "Dispositivos",
            "Pixel Buds",
            "—",
            "Salidas de audio",
            "MSI MAG 273Q"
        ]
    );
}
