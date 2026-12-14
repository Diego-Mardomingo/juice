//! Costura 3 — Dibujo a imagen.
//!
//! Dos tipos de prueba:
//! - Propiedades que salen de la ficha de diseño (colores, tamaño), independientes de la geometría.
//! - Instantáneas: se comparan con PNG de referencia versionados en `tests/referencias/`.
//!   Para regenerarlas a propósito: `JUICE_REGENERAR=1 cargo test --test dibujo`
//!   (y revisar visualmente las nuevas referencias contra la ficha de diseño).

mod comun;

use comun::comprobar_instantanea;
use juice::dibujo::{Dibujado, Imagen, Pintor, Tema, codificar_png, decodificar_png, zona_en};
use juice::nucleo::{Indicador, ModeloIndicadores, TipoDispositivo, Tramo};

const ALTO_BARRA_DIP: f32 = 48.0;

fn dibujar_con_zonas(modelo: &ModeloIndicadores, tema: Tema, escala: f32) -> Dibujado {
    let pintor = Pintor::nuevo().expect("crear el Pintor");
    let alto = (ALTO_BARRA_DIP * escala).round() as u32;
    pintor
        .dibujar_indicadores(modelo, tema, escala, alto, None)
        .expect("dibujar")
}

fn dibujar(modelo: &ModeloIndicadores, tema: Tema, escala: f32) -> Imagen {
    dibujar_con_zonas(modelo, tema, escala).imagen
}

/// Colores (r, g, b) de los píxeles totalmente opacos.
fn colores_opacos(img: &Imagen) -> Vec<(u8, u8, u8)> {
    img.pixeles
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] == 255)
        .map(|p| (p[2], p[1], p[0]))
        .collect()
}

const ZUMO: (u8, u8, u8) = (0xEF, 0x9F, 0x27);
const TEXTO_OSCURO: (u8, u8, u8) = (0xF5, 0xF5, 0xF5);
const TEXTO_CLARO: (u8, u8, u8) = (0x1A, 0x1A, 0x1A);
// Colores de la tabla de Tramos de DESIGN.md.
const ESMERALDA: (u8, u8, u8) = (0x10, 0xB9, 0x81);
const AMARILLO: (u8, u8, u8) = (0xD4, 0xC1, 0x3A);
const NARANJA: (u8, u8, u8) = (0xF9, 0x73, 0x16);

#[test]
fn la_jarra_ocupa_el_alto_de_la_barra() {
    let img = dibujar(&ModeloIndicadores::Jarra, Tema::Oscuro, 1.5);
    assert_eq!(img.alto, 72);
    assert!(img.ancho > 0);
    assert_eq!(img.pixeles.len(), (img.ancho * img.alto * 4) as usize);
}

#[test]
fn la_jarra_lleva_zumo_de_naranja() {
    for tema in [Tema::Claro, Tema::Oscuro] {
        let img = dibujar(&ModeloIndicadores::Jarra, tema, 1.0);
        assert!(colores_opacos(&img).contains(&ZUMO), "sin zumo en {tema:?}");
    }
}

#[test]
fn el_contorno_de_la_jarra_sigue_el_tema_de_la_barra() {
    let oscuro = colores_opacos(&dibujar(&ModeloIndicadores::Jarra, Tema::Oscuro, 1.5));
    assert!(oscuro.contains(&TEXTO_OSCURO));
    assert!(!oscuro.contains(&TEXTO_CLARO));

    let claro = colores_opacos(&dibujar(&ModeloIndicadores::Jarra, Tema::Claro, 1.5));
    assert!(claro.contains(&TEXTO_CLARO));
    assert!(!claro.contains(&TEXTO_OSCURO));
}

#[test]
fn fuera_del_dibujo_el_widget_es_transparente() {
    // Sin marco ni fondo: las esquinas no tienen nada.
    let img = dibujar(&ModeloIndicadores::Jarra, Tema::Oscuro, 1.0);
    let alfa = |x: u32, y: u32| img.pixeles[((y * img.ancho + x) * 4 + 3) as usize];
    let (u, v) = (img.ancho - 1, img.alto - 1);
    assert_eq!(
        [alfa(0, 0), alfa(u, 0), alfa(0, v), alfa(u, v)],
        [0, 0, 0, 0]
    );
}

fn indicador(tipo: TipoDispositivo, nivel: u8, tramo: Tramo) -> Indicador {
    Indicador {
        id: format!("prueba:{nivel}"),
        nombre: "Prueba".into(),
        tipo,
        nivel,
        tramo,
        atenuado: false,
        cargando: false,
        hace: None,
        texto: format!("Prueba · {nivel} %"),
    }
}

fn indicadores(lista: &[(TipoDispositivo, u8, Tramo)]) -> ModeloIndicadores {
    ModeloIndicadores::Indicadores(
        lista
            .iter()
            .map(|&(tipo, nivel, tramo)| indicador(tipo, nivel, tramo))
            .collect(),
    )
}

#[test]
fn la_pila_se_rellena_con_el_color_de_su_tramo() {
    // Colores de la tabla de Tramos de DESIGN.md.
    let casos = [
        (90, Tramo::Esmeralda, ESMERALDA),
        (70, Tramo::Lima, (0x84, 0xCC, 0x16)),
        (55, Tramo::Amarillo, AMARILLO),
        (40, Tramo::Ambar, (0xF5, 0x9E, 0x0B)),
        (25, Tramo::Naranja, NARANJA),
        (10, Tramo::Rojo, (0xEF, 0x44, 0x44)),
    ];
    for (nivel, tramo, color) in casos {
        let modelo = indicadores(&[(TipoDispositivo::Cascos, nivel, tramo)]);
        for tema in [Tema::Claro, Tema::Oscuro] {
            let img = dibujar(&modelo, tema, 1.0);
            assert!(
                colores_opacos(&img).contains(&color),
                "{tramo:?} sin su color en {tema:?}"
            );
        }
    }
}

#[test]
fn el_nivel_se_escribe_en_el_color_de_texto_de_la_barra() {
    let modelo = indicadores(&[(TipoDispositivo::Cascos, 100, Tramo::Esmeralda)]);
    let oscuro = colores_opacos(&dibujar(&modelo, Tema::Oscuro, 1.0));
    assert!(oscuro.contains(&TEXTO_OSCURO));
    assert!(!oscuro.contains(&TEXTO_CLARO));
    let claro = colores_opacos(&dibujar(&modelo, Tema::Claro, 1.0));
    assert!(claro.contains(&TEXTO_CLARO));
    assert!(!claro.contains(&TEXTO_OSCURO));
}

#[test]
fn un_nivel_de_tres_cifras_ocupa_mas_que_uno_de_una() {
    let cien = dibujar(
        &indicadores(&[(TipoDispositivo::Cascos, 100, Tramo::Esmeralda)]),
        Tema::Oscuro,
        1.0,
    );
    let cinco = dibujar(
        &indicadores(&[(TipoDispositivo::Cascos, 5, Tramo::Rojo)]),
        Tema::Oscuro,
        1.0,
    );
    assert!(
        cien.ancho > cinco.ancho,
        "100 %: {} px, 5 %: {} px",
        cien.ancho,
        cinco.ancho
    );
}

#[test]
fn cada_tipo_de_dispositivo_tiene_su_propio_icono() {
    let tipos = [
        TipoDispositivo::Cascos,
        TipoDispositivo::Raton,
        TipoDispositivo::Teclado,
        TipoDispositivo::Mando,
        TipoDispositivo::Generico,
    ];
    let imagenes: Vec<Imagen> = tipos
        .iter()
        .map(|&tipo| {
            dibujar(
                &indicadores(&[(tipo, 60, Tramo::Amarillo)]),
                Tema::Oscuro,
                1.0,
            )
        })
        .collect();
    for (i, a) in imagenes.iter().enumerate() {
        for (j, b) in imagenes.iter().enumerate().skip(i + 1) {
            assert!(
                a.pixeles != b.pixeles,
                "{:?} y {:?} se dibujan igual",
                tipos[i],
                tipos[j]
            );
        }
    }
}

#[test]
fn png_ida_y_vuelta_conserva_la_imagen() {
    let img = dibujar(&ModeloIndicadores::Jarra, Tema::Claro, 1.25);
    let vuelta = decodificar_png(&codificar_png(&img).unwrap()).unwrap();
    assert_eq!(vuelta, img);
}

// ---------- Zonas (sobre qué Indicador está el puntero) ----------

const ESCALAS: [f32; 5] = [1.0, 1.25, 1.5, 1.75, 2.0];

/// Columnas de la imagen con algún píxel opaco de este color.
fn columnas_con(img: &Imagen, color: (u8, u8, u8)) -> Vec<u32> {
    (0..img.ancho)
        .filter(|&x| {
            (0..img.alto).any(|y| {
                let p = &img.pixeles[((y * img.ancho + x) * 4) as usize..][..4];
                p[3] == 255 && (p[2], p[1], p[0]) == color
            })
        })
        .collect()
}

#[test]
fn la_jarra_es_una_sola_zona_que_ocupa_todo_el_widget() {
    for escala in ESCALAS {
        let d = dibujar_con_zonas(&ModeloIndicadores::Jarra, Tema::Oscuro, escala);
        assert_eq!(d.zonas.len(), 1, "escala {escala}");
        assert_eq!(d.zonas[0], 0..d.imagen.ancho, "escala {escala}");
    }
}

#[test]
fn hay_una_zona_por_indicador_y_juntas_cubren_el_widget_sin_huecos() {
    let modelo = indicadores(&[
        (TipoDispositivo::Raton, 100, Tramo::Esmeralda),
        (TipoDispositivo::Cascos, 7, Tramo::Rojo),
        (TipoDispositivo::Cascos, 55, Tramo::Amarillo),
    ]);
    for escala in ESCALAS {
        let d = dibujar_con_zonas(&modelo, Tema::Oscuro, escala);
        assert_eq!(d.zonas.len(), 3, "escala {escala}");
        assert_eq!(d.zonas[0].start, 0, "escala {escala}");
        assert_eq!(d.zonas[2].end, d.imagen.ancho, "escala {escala}");
        for par in d.zonas.windows(2) {
            assert_eq!(par[0].end, par[1].start, "escala {escala}: {:?}", d.zonas);
        }
    }
}

#[test]
fn el_puntero_sobre_la_pila_de_un_indicador_cae_en_su_zona() {
    // Cada Indicador con un Tramo distinto: su color dice dónde se ha pintado su Pila.
    let casos = [
        (TipoDispositivo::Raton, 100, Tramo::Esmeralda, ESMERALDA),
        (TipoDispositivo::Cascos, 30, Tramo::Naranja, NARANJA),
        (TipoDispositivo::Cascos, 55, Tramo::Amarillo, AMARILLO),
    ];
    let modelo = indicadores(&casos.map(|(tipo, nivel, tramo, _)| (tipo, nivel, tramo)));
    for escala in ESCALAS {
        let d = dibujar_con_zonas(&modelo, Tema::Claro, escala);
        for (i, &(_, _, tramo, color)) in casos.iter().enumerate() {
            let columnas = columnas_con(&d.imagen, color);
            assert!(!columnas.is_empty(), "{tramo:?} no se ha pintado");
            for x in columnas {
                assert_eq!(
                    zona_en(&d.zonas, x as i32),
                    Some(i),
                    "escala {escala}: x={x} del {tramo:?} fuera de su zona {:?}",
                    d.zonas
                );
            }
        }
    }
}

#[test]
fn fuera_del_widget_el_puntero_no_esta_sobre_ninguna_zona() {
    let d = dibujar_con_zonas(
        &indicadores(&[(TipoDispositivo::Cascos, 80, Tramo::Esmeralda)]),
        Tema::Oscuro,
        1.0,
    );
    assert_eq!(zona_en(&d.zonas, -1), None);
    assert_eq!(zona_en(&d.zonas, d.imagen.ancho as i32), None);
    assert_eq!(zona_en(&d.zonas, 0), Some(0));
}

// ---------- Instantáneas ----------

#[test]
fn instantaneas_de_la_jarra() {
    for (tema, nombre_tema) in [(Tema::Claro, "claro"), (Tema::Oscuro, "oscuro")] {
        for (escala, nombre_escala) in [(1.0, "100"), (1.25, "125"), (1.5, "150")] {
            let img = dibujar(&ModeloIndicadores::Jarra, tema, escala);
            comprobar_instantanea(&format!("jarra-{nombre_tema}-{nombre_escala}"), &img);
        }
    }
}

#[test]
fn instantaneas_de_los_indicadores() {
    // Un Indicador por Tramo y por tipo de icono, con los extremos 100 y 0.
    let modelo = indicadores(&[
        (TipoDispositivo::Cascos, 100, Tramo::Esmeralda),
        (TipoDispositivo::Raton, 72, Tramo::Lima),
        (TipoDispositivo::Teclado, 57, Tramo::Amarillo),
        (TipoDispositivo::Mando, 40, Tramo::Ambar),
        (TipoDispositivo::Generico, 25, Tramo::Naranja),
        (TipoDispositivo::Cascos, 0, Tramo::Rojo),
    ]);
    for (tema, nombre_tema) in [(Tema::Claro, "claro"), (Tema::Oscuro, "oscuro")] {
        for (escala, nombre_escala) in [(1.0, "100"), (1.25, "125"), (1.5, "150")] {
            let img = dibujar(&modelo, tema, escala);
            comprobar_instantanea(&format!("indicadores-{nombre_tema}-{nombre_escala}"), &img);
        }
    }
}

/// Un ratón que carga (al 72 %) y un mando al lado, con el brillo en `barrido`.
fn dibujar_cargando(tema: Tema, escala: f32, barrido: Option<f32>) -> Imagen {
    use juice::dibujo::{AspectoWidget, Carga};
    use juice::nucleo::ModeloWidget;
    let raton = Indicador {
        cargando: true,
        ..indicador(TipoDispositivo::Raton, 72, Tramo::Lima)
    };
    let mando = indicador(TipoDispositivo::Mando, 74, Tramo::Lima);
    let modelo = ModeloWidget {
        selector: None,
        indicadores: ModeloIndicadores::Indicadores(vec![raton, mando]),
        ..ModeloWidget::default()
    };
    let mut aspecto = AspectoWidget::en_reposo(&modelo, None);
    aspecto.indicadores[0].carga = Carga {
        opacidad: 1.0,
        barrido,
    };
    let pintor = Pintor::nuevo().expect("crear el Pintor");
    let alto = (ALTO_BARRA_DIP * escala).round() as u32;
    pintor
        .dibujar_widget_con(&modelo, &aspecto, tema, escala, alto)
        .expect("dibujar")
        .imagen
}

#[test]
fn un_dispositivo_que_carga_lleva_el_rayo_en_la_pila() {
    let normal = dibujar(
        &indicadores(&[(TipoDispositivo::Raton, 72, Tramo::Lima)]),
        Tema::Oscuro,
        1.0,
    );
    let raton = Indicador {
        cargando: true,
        ..indicador(TipoDispositivo::Raton, 72, Tramo::Lima)
    };
    let cargando = dibujar(
        &ModeloIndicadores::Indicadores(vec![raton]),
        Tema::Oscuro,
        1.0,
    );
    // Mismo sitio (el rayo va dentro de la Pila), distinto dibujo.
    assert_eq!((normal.ancho, normal.alto), (cargando.ancho, cargando.alto));
    assert_ne!(normal.pixeles, cargando.pixeles);
}

#[test]
fn el_brillo_se_mueve_por_el_relleno() {
    let entrando = dibujar_cargando(Tema::Oscuro, 1.0, Some(0.3));
    let saliendo = dibujar_cargando(Tema::Oscuro, 1.0, Some(0.6));
    let quieto = dibujar_cargando(Tema::Oscuro, 1.0, None);
    assert_ne!(entrando.pixeles, saliendo.pixeles);
    assert_ne!(entrando.pixeles, quieto.pixeles);
}

#[test]
fn instantaneas_de_un_dispositivo_cargando() {
    for (tema, nombre_tema) in [(Tema::Claro, "claro"), (Tema::Oscuro, "oscuro")] {
        for (escala, nombre_escala) in [(1.0, "100"), (1.5, "150")] {
            let img = dibujar_cargando(tema, escala, Some(0.45));
            comprobar_instantanea(&format!("cargando-{nombre_tema}-{nombre_escala}"), &img);
        }
    }
}
