//! Costura 1 — Núcleo: Dispositivos Fijados (ticket 06).

use juice::menu::{Accion, Elemento, IconoMenu, Menu, menu_de_indicador};
use juice::nucleo::{
    Indicador, Lectura, ModeloIndicadores, TipoDispositivo, aplicar, componer, hace,
    recordar_lecturas,
};
use juice::preferencias::Preferencias;

/// Hora de referencia (segundos Unix) de las pruebas.
const AHORA: u64 = 1_800_000_000;

fn cascos(id: &str, nombre: &str, nivel: u8, conectado: bool) -> Lectura {
    Lectura {
        id: id.into(),
        nombre: nombre.into(),
        tipo: TipoDispositivo::Cascos,
        nivel,
        conectado,
        dormido: false,
        cargando: false,
        bateria: None,
    }
}

fn indicadores(modelo: &ModeloIndicadores) -> Vec<Indicador> {
    match modelo {
        ModeloIndicadores::Jarra => vec![],
        ModeloIndicadores::Indicadores(i) => i.clone(),
    }
}

fn ids(modelo: &ModeloIndicadores) -> Vec<String> {
    indicadores(modelo).into_iter().map(|i| i.id).collect()
}

/// Preferencias tras leer `lecturas` a la hora `momento` y fijar `id`.
fn fijando(lecturas: &[Lectura], id: &str, momento: u64) -> Preferencias {
    let mut preferencias = Preferencias::default();
    recordar_lecturas(&mut preferencias, lecturas, momento);
    assert!(aplicar(
        &mut preferencias,
        &Accion::Fijar(id.into()),
        lecturas
    ));
    preferencias
}

#[test]
fn un_fijado_desconectado_sigue_atenuado_con_su_ultimo_nivel() {
    let antes = [cascos("bt:1", "1MORE SonoFlow", 72, true)];
    let mut preferencias = fijando(&antes, "bt:1", AHORA - 600);
    let despues = [cascos("bt:1", "1MORE SonoFlow", 0, false)];
    recordar_lecturas(&mut preferencias, &despues, AHORA);

    let modelo = componer(&despues, &preferencias, AHORA);
    let i = &indicadores(&modelo)[0];
    assert!(i.atenuado);
    assert_eq!(i.nivel, 72);
    assert_eq!(i.hace.as_deref(), Some("hace 10 min"));
    assert_eq!(
        i.texto,
        "1MORE SonoFlow · desconectado · 72\u{202F}% hace 10 min"
    );
}

#[test]
fn un_fijado_que_ni_siquiera_aparece_en_las_lecturas_tambien_se_ve() {
    // El ratón VXE dormido no da ninguna lectura.
    let antes = [Lectura {
        id: "vxe:373B:1085".into(),
        nombre: "Ratón VXE".into(),
        tipo: TipoDispositivo::Raton,
        nivel: 55,
        conectado: true,
        dormido: false,
        cargando: false,
        bateria: None,
    }];
    let preferencias = fijando(&antes, "vxe:373B:1085", AHORA - 60);
    let modelo = componer(&[], &preferencias, AHORA);
    let i = &indicadores(&modelo)[0];
    assert_eq!(
        (i.id.as_str(), i.nivel, i.atenuado),
        ("vxe:373B:1085", 55, true)
    );
    assert_eq!(i.tipo, TipoDispositivo::Raton);
    assert_eq!(i.nombre, "Ratón VXE");
}

#[test]
fn al_reconectarse_un_fijado_vuelve_a_verse_normal() {
    let lecturas = [cascos("bt:1", "1MORE SonoFlow", 72, true)];
    let preferencias = fijando(&lecturas, "bt:1", AHORA);
    let i = &indicadores(&componer(&lecturas, &preferencias, AHORA))[0];
    assert!(!i.atenuado);
    assert_eq!(i.hace, None);
    assert_eq!(i.texto, "1MORE SonoFlow · 72\u{202F}%");
}

#[test]
fn un_desconectado_no_fijado_desaparece_aunque_se_recuerde_su_nivel() {
    let mut preferencias = Preferencias::default();
    recordar_lecturas(
        &mut preferencias,
        &[cascos("bt:1", "A", 50, true)],
        AHORA - 60,
    );
    let modelo = componer(&[cascos("bt:1", "A", 0, false)], &preferencias, AHORA);
    assert_eq!(modelo, ModeloIndicadores::Jarra);
}

#[test]
fn un_fijado_que_nunca_se_ha_leido_no_aparece() {
    let mut preferencias = Preferencias::default();
    // Se fija sin que haya ninguna lectura suya conectada.
    aplicar(&mut preferencias, &Accion::Fijar("bt:1".into()), &[]);
    assert_eq!(
        componer(&[], &preferencias, AHORA),
        ModeloIndicadores::Jarra
    );
}

#[test]
fn un_fijado_desconectado_conserva_su_sitio_en_el_orden() {
    let todos = [
        cascos("bt:a", "Auriculares", 50, true),
        cascos("bt:m", "Mifa", 80, true),
        cascos("bt:z", "Zeta", 30, true),
    ];
    let preferencias = fijando(&todos, "bt:m", AHORA);
    let sin_mifa = [todos[0].clone(), todos[2].clone()];
    assert_eq!(
        ids(&componer(&sin_mifa, &preferencias, AHORA)),
        ["bt:a", "bt:m", "bt:z"]
    );
}

#[test]
fn los_cascos_jbl_fijados_desconectados_siguen_entre_el_raton_vxe_y_los_bluetooth() {
    let raton = Lectura {
        id: "vxe:373B:1085".into(),
        nombre: "Ratón VXE".into(),
        tipo: TipoDispositivo::Raton,
        nivel: 40,
        conectado: true,
        dormido: false,
        cargando: false,
        bateria: None,
    };
    let jbl = cascos("jbl:0ECB:2115", "JBL Quantum 360", 70, true);
    let bt = cascos("bt:1", "1MORE", 80, true);
    let preferencias = fijando(&[raton.clone(), jbl, bt.clone()], "jbl:0ECB:2115", AHORA);
    let modelo = componer(&[bt, raton], &preferencias, AHORA + 600);
    assert_eq!(ids(&modelo), ["vxe:373B:1085", "jbl:0ECB:2115", "bt:1"]);
    let jbl = &indicadores(&modelo)[1];
    assert!(jbl.atenuado);
    assert_eq!(jbl.nivel, 70);
}

#[test]
fn un_fijado_desconectado_cuenta_como_indicador_y_no_hay_jarra() {
    let lecturas = [cascos("bt:1", "A", 50, true)];
    let preferencias = fijando(&lecturas, "bt:1", AHORA);
    assert_ne!(
        componer(&[], &preferencias, AHORA),
        ModeloIndicadores::Jarra
    );
}

#[test]
fn un_fijado_oculto_no_aparece() {
    let lecturas = [cascos("bt:1", "A", 50, true)];
    let mut preferencias = fijando(&lecturas, "bt:1", AHORA);
    aplicar(
        &mut preferencias,
        &Accion::Ocultar("bt:1".into()),
        &lecturas,
    );
    assert_eq!(
        componer(&[], &preferencias, AHORA),
        ModeloIndicadores::Jarra
    );
}

#[test]
fn dejar_de_fijar_vuelve_al_comportamiento_normal() {
    let lecturas = [cascos("bt:1", "A", 50, true)];
    let mut preferencias = fijando(&lecturas, "bt:1", AHORA);
    assert!(aplicar(
        &mut preferencias,
        &Accion::NoFijar("bt:1".into()),
        &lecturas
    ));
    assert_eq!(
        componer(&[], &preferencias, AHORA),
        ModeloIndicadores::Jarra
    );
}

#[test]
fn recordar_lecturas_guarda_nivel_y_momento_solo_de_los_conectados() {
    let mut preferencias = Preferencias::default();
    let cambio = recordar_lecturas(
        &mut preferencias,
        &[cascos("bt:1", "A", 50, true), cascos("bt:2", "B", 0, false)],
        AHORA,
    );
    assert!(cambio);
    let a = preferencias.dispositivos["bt:1"]
        .ultimo
        .expect("sin último Nivel");
    assert_eq!((a.nivel, a.momento), (50, AHORA));
    assert!(!preferencias.dispositivos.contains_key("bt:2"));
    // Leer lo mismo otra vez no cambia nada.
    assert!(!recordar_lecturas(
        &mut preferencias,
        &[cascos("bt:1", "A", 50, true)],
        AHORA
    ));
}

// ---------- Menú ----------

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
fn el_menu_de_indicador_ofrece_fijar_o_no_fijar() {
    let lecturas = [cascos("bt:1", "A", 50, true)];
    let mut preferencias = Preferencias::default();
    recordar_lecturas(&mut preferencias, &lecturas, AHORA);
    let i = &indicadores(&componer(&lecturas, &preferencias, AHORA))[0];
    let menu = menu_de_indicador(i, &preferencias, true);
    assert_eq!(textos(&menu)[..3], ["Fijar", "Ocultar", "—"]);
    let Elemento::Opcion(fijar) = &menu.elementos[0] else {
        panic!()
    };
    assert_eq!(fijar.icono, IconoMenu::Fijar);
    assert_eq!(fijar.accion, Some(Accion::Fijar("bt:1".into())));

    aplicar(&mut preferencias, &Accion::Fijar("bt:1".into()), &lecturas);
    let menu = menu_de_indicador(i, &preferencias, true);
    assert_eq!(textos(&menu)[..3], ["No fijar", "Ocultar", "—"]);
    let Elemento::Opcion(no_fijar) = &menu.elementos[0] else {
        panic!()
    };
    assert_eq!(no_fijar.accion, Some(Accion::NoFijar("bt:1".into())));
}

// ---------- "hace X" ----------

#[test]
fn hace_x_en_espanol_legible_con_sus_cortes() {
    let casos = [
        (0, "hace un momento"),
        (59, "hace un momento"),
        (60, "hace 1 min"),
        (3599, "hace 59 min"),
        (3600, "hace 1 h"),
        (86_399, "hace 23 h"),
        (86_400, "hace 1 día"),
        (2 * 86_400, "hace 2 días"),
        (45 * 86_400, "hace 45 días"),
    ];
    for (segundos, esperado) in casos {
        assert_eq!(hace(segundos), esperado, "{segundos} s");
    }
}
