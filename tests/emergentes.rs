//! Costura 3 — Dibujo a imagen de la ficha, el menú y el Indicador resaltado
//! (variante A "Ficha" de la ficha de diseño).
//!
//! Instantáneas en `tests/referencias/`; para regenerarlas a propósito:
//! `JUICE_REGENERAR=1 cargo test --test emergentes` (y revisarlas contra la ficha de diseño).

mod comun;

use comun::comprobar_instantanea;
use juice::dibujo::{Ficha, Imagen, Pintor, Tema};
use juice::menu::{Accion, Cabecera, Elemento, IconoMenu, Menu, Opcion, menu_general};
use juice::nucleo::{Indicador, ModeloIndicadores, TipoDispositivo, Tramo};
use juice::preferencias::Preferencias;

const TEMAS: [(Tema, &str); 2] = [(Tema::Claro, "claro"), (Tema::Oscuro, "oscuro")];
const ESCALAS: [(f32, &str); 3] = [(1.0, "100"), (1.25, "125"), (1.5, "150")];

fn pintor() -> Pintor {
    Pintor::nuevo().expect("crear el Pintor")
}

fn sonoflow() -> Indicador {
    Indicador {
        id: "bt:prueba".into(),
        nombre: "1MORE SonoFlow".into(),
        tipo: TipoDispositivo::Cascos,
        nivel: 80,
        tramo: Tramo::Esmeralda,
        atenuado: false,
        cargando: false,
        hace: None,
        texto: "1MORE SonoFlow · 80 %".into(),
    }
}

/// Píxel (r, g, b, a) sin premultiplicar.
fn pixel(img: &Imagen, x: i32, y: i32) -> (u8, u8, u8, u8) {
    let i = ((y as u32 * img.ancho + x as u32) * 4) as usize;
    let p = &img.pixeles[i..i + 4];
    let a = p[3] as u32;
    let c = |v: u8| {
        (v as u32 * 255 + a / 2)
            .checked_div(a)
            .map_or(0, |v| v.min(255) as u8)
    };
    (c(p[2]), c(p[1]), c(p[0]), p[3])
}

fn colores_opacos(img: &Imagen) -> Vec<(u8, u8, u8)> {
    img.pixeles
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] == 255)
        .map(|p| (p[2], p[1], p[0]))
        .collect()
}

/// Colores de la superficie común de DESIGN.md.
fn superficie(tema: Tema) -> (u8, u8, u8) {
    match tema {
        Tema::Oscuro => (0x2B, 0x2B, 0x2B),
        Tema::Claro => (0xFF, 0xFF, 0xFF),
    }
}

// ---------- Ficha ----------

#[test]
fn la_ficha_se_pinta_sobre_la_superficie_del_tema_con_la_pila_de_su_tramo() {
    let indicador = sonoflow();
    for (tema, _) in TEMAS {
        let ficha = pintor()
            .dibujar_ficha(&Ficha::Indicador(&indicador), tema, 1.0)
            .unwrap();
        let c = ficha.caja;
        let centro = pixel(&ficha.imagen, c.x + c.ancho / 2, c.y + 2);
        let s = superficie(tema);
        assert_eq!(
            (centro.0, centro.1, centro.2, centro.3),
            (s.0, s.1, s.2, 255),
            "{tema:?}"
        );
        assert!(
            colores_opacos(&ficha.imagen).contains(&(0x10, 0xB9, 0x81)),
            "sin la Pila esmeralda en {tema:?}"
        );
    }
}

#[test]
fn la_ficha_deja_sitio_a_su_sombra_que_cae_hacia_abajo() {
    let indicador = sonoflow();
    let ficha = pintor()
        .dibujar_ficha(&Ficha::Indicador(&indicador), Tema::Oscuro, 1.0)
        .unwrap();
    let (img, c) = (&ficha.imagen, ficha.caja);
    assert!(c.x > 0 && c.y > 0);
    let abajo = img.alto as i32 - (c.y + c.alto);
    assert!(
        abajo > c.y,
        "más margen abajo ({abajo}) que arriba ({})",
        c.y
    );
    // Bajo la ficha hay sombra negra semitransparente; en las esquinas, nada.
    let sombra = pixel(img, c.x + c.ancho / 2, c.y + c.alto + 4);
    assert!(
        sombra.3 > 0 && sombra.3 < 255,
        "alfa de la sombra {}",
        sombra.3
    );
    assert_eq!((sombra.0, sombra.1, sombra.2), (0, 0, 0));
    assert_eq!(pixel(img, 0, 0).3, 0);
}

#[test]
fn la_ficha_de_un_nombre_largo_es_mas_ancha() {
    let corto = sonoflow();
    let mut largo = sonoflow();
    largo.nombre = "Auriculares inalámbricos con nombre largo".into();
    let p = pintor();
    let a = p
        .dibujar_ficha(&Ficha::Indicador(&corto), Tema::Oscuro, 1.0)
        .unwrap();
    let b = p
        .dibujar_ficha(&Ficha::Indicador(&largo), Tema::Oscuro, 1.0)
        .unwrap();
    assert!(b.caja.ancho > a.caja.ancho);
}

#[test]
fn instantaneas_de_la_ficha() {
    let indicador = sonoflow();
    for (tema, nombre_tema) in TEMAS {
        for (escala, nombre_escala) in ESCALAS {
            let p = pintor();
            let img = p
                .dibujar_ficha(&Ficha::Indicador(&indicador), tema, escala)
                .unwrap()
                .imagen;
            comprobar_instantanea(&format!("ficha-{nombre_tema}-{nombre_escala}"), &img);
            let img = p.dibujar_ficha(&Ficha::Jarra, tema, escala).unwrap().imagen;
            comprobar_instantanea(&format!("ficha-jarra-{nombre_tema}-{nombre_escala}"), &img);
        }
    }
}

// ---------- Menú ----------

/// Menú de Indicador completo, como el del mockup: cabecera, dos opciones, el menú
/// general con submenú (con uno y vacío) e interruptor.
fn menu_completo() -> Menu {
    let opcion = |texto: &str, icono, accion: Option<Accion>| Opcion {
        texto: texto.into(),
        icono,
        accion,
        marcada: false,
        interruptor: None,
        vacia: "",
        habilitada: true,
        submenu: None,
    };
    let submenu = Menu {
        cabecera: None,
        elementos: vec![Elemento::Opcion(opcion(
            "Pixel Buds A-Series",
            IconoMenu::Dispositivo(TipoDispositivo::Cascos),
            Some(Accion::Refrescar),
        ))],
    };
    Menu {
        cabecera: Some(Cabecera {
            tipo: TipoDispositivo::Cascos,
            nombre: "1MORE SonoFlow".into(),
            nivel: 80,
            tramo: Tramo::Esmeralda,
            atenuado: false,
        }),
        elementos: vec![
            Elemento::Opcion(opcion("Fijar", IconoMenu::Fijar, Some(Accion::Refrescar))),
            Elemento::Opcion(opcion(
                "Ocultar",
                IconoMenu::Ocultar,
                Some(Accion::Refrescar),
            )),
            Elemento::Separador,
            Elemento::Opcion(opcion(
                "Refrescar ahora",
                IconoMenu::Refrescar,
                Some(Accion::Refrescar),
            )),
            Elemento::Opcion(Opcion {
                submenu: Some(submenu),
                ..opcion("Dispositivos ocultos", IconoMenu::Ojo, None)
            }),
            Elemento::Opcion(Opcion {
                vacia: "Ninguna",
                habilitada: false,
                submenu: Some(Menu {
                    cabecera: None,
                    elementos: Vec::new(),
                }),
                ..opcion("Salidas ocultas", IconoMenu::Ojo, None)
            }),
            Elemento::Opcion(Opcion {
                interruptor: Some(true),
                ..opcion(
                    "Iniciar con Windows",
                    IconoMenu::Cohete,
                    Some(Accion::Refrescar),
                )
            }),
            Elemento::Opcion(Opcion {
                habilitada: false,
                ..opcion("Deshabilitada", IconoMenu::Ninguno, Some(Accion::Refrescar))
            }),
            Elemento::Separador,
            Elemento::Opcion(opcion("Salir", IconoMenu::Salir, Some(Accion::Salir))),
        ],
    }
}

#[test]
fn cada_opcion_del_menu_mide_32_de_alto_y_el_puntero_la_encuentra() {
    let menu = menu_completo();
    for (escala, _) in ESCALAS {
        let d = pintor()
            .dibujar_menu(&menu, None, Tema::Oscuro, escala)
            .unwrap();
        let x = d.caja.x + d.caja.ancho / 2;
        for (i, elemento) in menu.elementos.iter().enumerate() {
            match (elemento, &d.filas[i]) {
                (Elemento::Opcion(_), Some(fila)) => {
                    let alto = fila.end - fila.start;
                    assert!(
                        (alto as f32 - 32.0 * escala).abs() <= 1.0,
                        "escala {escala}: fila {i} de {alto} px"
                    );
                    assert_eq!(d.opcion_en(x, (fila.start + fila.end) / 2), Some(i));
                }
                (Elemento::Separador, None) => {}
                (_, fila) => panic!("escala {escala}: elemento {i} con fila {fila:?}"),
            }
        }
        // Fuera de la superficie, o sobre la cabecera, no hay opción.
        assert_eq!(d.opcion_en(x, d.caja.y + 2), None);
        assert_eq!(d.opcion_en(0, 0), None);
    }
}

#[test]
fn la_opcion_resaltada_tiene_el_fondo_de_hover_del_tema() {
    let menu = menu_general(&Preferencias::default(), false);
    // Hover de DESIGN.md sobre la superficie: blanco al 7 % sobre #2B2B2B, negro al 5 %
    // sobre blanco.
    for (tema, esperado) in [(Tema::Oscuro, 0x3B), (Tema::Claro, 0xF2)] {
        let d = pintor().dibujar_menu(&menu, Some(0), tema, 1.0).unwrap();
        let fila = d.filas[0].clone().unwrap();
        let p = pixel(&d.imagen, d.caja.x + 8, (fila.start + fila.end) / 2);
        for canal in [p.0, p.1, p.2] {
            assert!(canal.abs_diff(esperado) <= 1, "{tema:?}: {p:?}");
        }
        let sin = pintor().dibujar_menu(&menu, None, tema, 1.0).unwrap();
        let q = pixel(&sin.imagen, d.caja.x + 8, (fila.start + fila.end) / 2);
        let s = superficie(tema);
        assert_eq!((q.0, q.1, q.2), s, "{tema:?} sin resaltar");
    }
}

#[test]
fn instantaneas_del_menu() {
    let menu = menu_completo();
    for (tema, nombre_tema) in TEMAS {
        for (escala, nombre_escala) in ESCALAS {
            let img = pintor()
                .dibujar_menu(&menu, Some(0), tema, escala)
                .unwrap()
                .imagen;
            comprobar_instantanea(&format!("menu-{nombre_tema}-{nombre_escala}"), &img);
        }
    }
}

// ---------- Indicador resaltado en la barra ----------

#[test]
fn el_indicador_bajo_el_raton_tiene_un_fondo_suave() {
    let mut otro = sonoflow();
    otro.nivel = 30;
    otro.tramo = Tramo::Naranja;
    let modelo = ModeloIndicadores::Indicadores(vec![sonoflow(), otro]);
    let p = pintor();
    for (tema, alfa) in [(Tema::Oscuro, 0.08), (Tema::Claro, 0.06)] {
        let d = p
            .dibujar_indicadores(&modelo, tema, 1.0, 48, Some(1))
            .unwrap();
        // Cuántas columnas de cada zona tienen el fondo suave en la fila 6 (por encima de
        // los iconos y por debajo del borde del resalte).
        let con_fondo = |zona: usize| {
            d.zonas[zona]
                .clone()
                .filter(|&x| {
                    let a = pixel(&d.imagen, x as i32, 6).3;
                    a.abs_diff((alfa * 255.0_f32).round() as u8) <= 1
                })
                .count()
        };
        assert_eq!(con_fondo(0), 0, "{tema:?}");
        assert!(con_fondo(1) > 40, "{tema:?}: {}", con_fondo(1));

        let sin = p.dibujar_indicadores(&modelo, tema, 1.0, 48, None).unwrap();
        assert!(sin.imagen.pixeles != d.imagen.pixeles);
    }
}

#[test]
fn instantaneas_del_indicador_resaltado() {
    let modelo = ModeloIndicadores::Indicadores(vec![sonoflow()]);
    for (tema, nombre_tema) in TEMAS {
        for (escala, nombre_escala) in ESCALAS {
            let alto = (48.0 * escala).round() as u32;
            let img = pintor()
                .dibujar_indicadores(&modelo, tema, escala, alto, Some(0))
                .unwrap()
                .imagen;
            comprobar_instantanea(&format!("resaltado-{nombre_tema}-{nombre_escala}"), &img);
        }
    }
}

#[test]
fn la_sombra_se_apaga_antes_del_borde_de_la_imagen() {
    // Si se cortara, sobre un fondo claro se vería un rectángulo gris alrededor del menú.
    for (escala, _) in ESCALAS {
        let img = pintor()
            .dibujar_menu(
                &menu_general(&Preferencias::default(), false),
                None,
                Tema::Oscuro,
                escala,
            )
            .unwrap()
            .imagen;
        let (u, v) = (img.ancho as i32 - 1, img.alto as i32 - 1);
        let mut borde = Vec::new();
        for x in 0..=u {
            borde.push(pixel(&img, x, 0).3);
            borde.push(pixel(&img, x, v).3);
        }
        for y in 0..=v {
            borde.push(pixel(&img, 0, y).3);
            borde.push(pixel(&img, u, y).3);
        }
        assert!(
            borde.iter().all(|&a| a <= 1),
            "escala {escala}: alfa máximo en el borde {:?}",
            borde.iter().max()
        );
    }
}

// ---------- Fijado desconectado (atenuado) ----------

fn sonoflow_atenuado() -> Indicador {
    Indicador {
        nivel: 72,
        tramo: Tramo::Lima,
        atenuado: true,
        cargando: false,
        hace: Some("hace 10 min".into()),
        texto: "1MORE SonoFlow · desconectado · 72 % hace 10 min".into(),
        ..sonoflow()
    }
}

const LIMA: (u8, u8, u8) = (0x84, 0xCC, 0x16);

#[test]
fn un_indicador_atenuado_se_ve_al_40_por_ciento_con_la_pila_en_gris() {
    let modelo = ModeloIndicadores::Indicadores(vec![sonoflow_atenuado()]);
    for (tema, _) in TEMAS {
        let d = pintor()
            .dibujar_indicadores(&modelo, tema, 1.0, 48, None)
            .unwrap();
        let alfa_maximo = d
            .imagen
            .pixeles
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[3])
            .max();
        assert!(
            alfa_maximo.is_some_and(|a| (95..=110).contains(&a)),
            "{tema:?}: alfa máximo {alfa_maximo:?}"
        );
        // Ningún píxel con el tono del Tramo (ni atenuado).
        let con_lima = (0..d.imagen.alto as i32)
            .flat_map(|y| (0..d.imagen.ancho as i32).map(move |x| (x, y)))
            .map(|(x, y)| pixel(&d.imagen, x, y))
            .filter(|p| p.3 > 0)
            .any(|p| (p.0, p.1, p.2) == LIMA);
        assert!(!con_lima, "{tema:?}: la Pila sigue con el color del Tramo");
    }
}

#[test]
fn la_ficha_de_un_atenuado_lleva_la_pila_en_gris() {
    let indicador = sonoflow_atenuado();
    let ficha = pintor()
        .dibujar_ficha(&Ficha::Indicador(&indicador), Tema::Oscuro, 1.0)
        .unwrap();
    assert!(!colores_opacos(&ficha.imagen).contains(&LIMA));
    let normal = Indicador {
        atenuado: false,
        cargando: false,
        hace: None,
        ..indicador.clone()
    };
    let ficha_normal = pintor()
        .dibujar_ficha(&Ficha::Indicador(&normal), Tema::Oscuro, 1.0)
        .unwrap();
    assert!(colores_opacos(&ficha_normal.imagen).contains(&LIMA));
    // Lleva además "desconectado" y "hace 10 min": es más ancha.
    assert!(ficha.caja.ancho > ficha_normal.caja.ancho);
}

#[test]
fn instantaneas_del_fijado_atenuado() {
    let mut raton = sonoflow();
    raton.tipo = TipoDispositivo::Raton;
    let modelo = ModeloIndicadores::Indicadores(vec![raton, sonoflow_atenuado()]);
    let atenuado = sonoflow_atenuado();
    for (tema, nombre_tema) in TEMAS {
        for (escala, nombre_escala) in ESCALAS {
            let alto = (48.0 * escala).round() as u32;
            let p = pintor();
            let img = p
                .dibujar_indicadores(&modelo, tema, escala, alto, None)
                .unwrap()
                .imagen;
            comprobar_instantanea(&format!("atenuado-{nombre_tema}-{nombre_escala}"), &img);
            let img = p
                .dibujar_ficha(&Ficha::Indicador(&atenuado), tema, escala)
                .unwrap()
                .imagen;
            comprobar_instantanea(
                &format!("ficha-atenuado-{nombre_tema}-{nombre_escala}"),
                &img,
            );
        }
    }
}

// ---------- Submenús Opciones y Ocultos ----------

/// El submenú de la opción `texto` del menú general.
fn submenu_general(preferencias: &Preferencias, texto: &str) -> Menu {
    menu_general(preferencias, true)
        .elementos
        .into_iter()
        .find_map(|e| match e {
            Elemento::Opcion(o) if o.texto == texto => o.submenu,
            _ => None,
        })
        .unwrap_or_else(|| panic!("sin el submenú {texto}"))
}

/// Preferencias con un Dispositivo y una Salida ocultos y el nombre de la Salida quitado.
fn con_ocultos() -> Preferencias {
    let mut p = Preferencias {
        nombre_salida_oculto: true,
        ..Preferencias::default()
    };
    let recuerdo = p.dispositivos.entry("bt:1".into()).or_default();
    recuerdo.nombre = "Pixel Buds A-Series".into();
    recuerdo.tipo = juice::nucleo::TipoDispositivo::Cascos;
    recuerdo.oculto = true;
    p.salidas_ocultas.insert(
        "{monitor}".into(),
        juice::preferencias::SalidaOculta {
            nombre: "MSI MAG 273Q".into(),
            tipo: juice::selector::TipoSalida::Monitor,
        },
    );
    p
}

#[test]
fn los_titulos_de_grupo_no_son_filas_elegibles() {
    let menu = submenu_general(&con_ocultos(), "Ocultos");
    let d = pintor()
        .dibujar_menu(&menu, None, Tema::Oscuro, 1.0)
        .unwrap();
    for (i, e) in menu.elementos.iter().enumerate() {
        assert_eq!(
            d.filas[i].is_some(),
            matches!(e, Elemento::Opcion(_)),
            "elemento {i}"
        );
    }
    assert_eq!(menu.siguiente(None, juice::menu::Direccion::Abajo), Some(1));
}

#[test]
fn instantaneas_de_los_submenus() {
    let preferencias = con_ocultos();
    for (texto, nombre) in [("Opciones", "opciones"), ("Ocultos", "ocultos")] {
        let mut menu = submenu_general(&preferencias, texto);
        // Versión fija: la instantánea no cambia con cada versión de juice.
        for e in &mut menu.elementos {
            if let Elemento::Titulo(t) = e
                && *t == juice::menu::texto_version()
            {
                *t = "Versión 1.0.0".into();
            }
        }
        for (tema, nombre_tema) in TEMAS {
            let img = pintor()
                .dibujar_menu(&menu, None, tema, 1.5)
                .unwrap()
                .imagen;
            comprobar_instantanea(&format!("submenu-{nombre}-{nombre_tema}-150"), &img);
        }
    }
    let menu = menu_general(&preferencias, true);
    let img = pintor()
        .dibujar_menu(&menu, None, Tema::Oscuro, 1.5)
        .unwrap()
        .imagen;
    comprobar_instantanea("menu-general-oscuro-150", &img);
}
