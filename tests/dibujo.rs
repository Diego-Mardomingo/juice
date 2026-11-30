//! Costura 3 — Dibujo a imagen.
//!
//! Dos tipos de prueba:
//! - Propiedades que salen de la ficha de diseño (colores, tamaño), independientes de la geometría.
//! - Instantáneas: se comparan con PNG de referencia versionados en `tests/referencias/`.
//!   Para regenerarlas a propósito: `JUICE_REGENERAR=1 cargo test --test dibujo`
//!   (y revisar visualmente las nuevas referencias contra la ficha de diseño).

use std::path::PathBuf;

use juice::dibujo::{Imagen, Pintor, Tema, codificar_png, decodificar_png};
use juice::nucleo::{Indicador, ModeloWidget, TipoDispositivo, Tramo};

const ALTO_BARRA_DIP: f32 = 48.0;

fn dibujar(modelo: &ModeloWidget, tema: Tema, escala: f32) -> Imagen {
    let pintor = Pintor::nuevo().expect("crear el Pintor");
    let alto = (ALTO_BARRA_DIP * escala).round() as u32;
    pintor
        .dibujar_widget(modelo, tema, escala, alto)
        .expect("dibujar")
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

#[test]
fn la_jarra_ocupa_el_alto_de_la_barra() {
    let img = dibujar(&ModeloWidget::Jarra, Tema::Oscuro, 1.5);
    assert_eq!(img.alto, 72);
    assert!(img.ancho > 0);
    assert_eq!(img.pixeles.len(), (img.ancho * img.alto * 4) as usize);
}

#[test]
fn la_jarra_lleva_zumo_de_naranja() {
    for tema in [Tema::Claro, Tema::Oscuro] {
        let img = dibujar(&ModeloWidget::Jarra, tema, 1.0);
        assert!(colores_opacos(&img).contains(&ZUMO), "sin zumo en {tema:?}");
    }
}

#[test]
fn el_contorno_de_la_jarra_sigue_el_tema_de_la_barra() {
    let oscuro = colores_opacos(&dibujar(&ModeloWidget::Jarra, Tema::Oscuro, 1.5));
    assert!(oscuro.contains(&TEXTO_OSCURO));
    assert!(!oscuro.contains(&TEXTO_CLARO));

    let claro = colores_opacos(&dibujar(&ModeloWidget::Jarra, Tema::Claro, 1.5));
    assert!(claro.contains(&TEXTO_CLARO));
    assert!(!claro.contains(&TEXTO_OSCURO));
}

#[test]
fn fuera_del_dibujo_el_widget_es_transparente() {
    // Sin marco ni fondo: las esquinas no tienen nada.
    let img = dibujar(&ModeloWidget::Jarra, Tema::Oscuro, 1.0);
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
        tipo,
        nivel,
        tramo,
    }
}

fn indicadores(lista: &[(TipoDispositivo, u8, Tramo)]) -> ModeloWidget {
    ModeloWidget::Indicadores(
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
        (90, Tramo::Esmeralda, (0x10, 0xB9, 0x81)),
        (70, Tramo::Lima, (0x84, 0xCC, 0x16)),
        (55, Tramo::Amarillo, (0xD4, 0xC1, 0x3A)),
        (40, Tramo::Ambar, (0xF5, 0x9E, 0x0B)),
        (25, Tramo::Naranja, (0xF9, 0x73, 0x16)),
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
    let img = dibujar(&ModeloWidget::Jarra, Tema::Claro, 1.25);
    let vuelta = decodificar_png(&codificar_png(&img).unwrap()).unwrap();
    assert_eq!(vuelta, img);
}

// ---------- Instantáneas ----------

fn comprobar_instantanea(nombre: &str, img: &Imagen) {
    let ruta: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "tests",
        "referencias",
        &format!("{nombre}.png"),
    ]
    .iter()
    .collect();
    if std::env::var_os("JUICE_REGENERAR").is_some() {
        std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
        std::fs::write(&ruta, codificar_png(img).unwrap()).unwrap();
        return;
    }
    let bytes = std::fs::read(&ruta)
        .unwrap_or_else(|_| panic!("falta {}; genérala con JUICE_REGENERAR=1", ruta.display()));
    let referencia = decodificar_png(&bytes).unwrap();
    assert_eq!(
        (img.ancho, img.alto),
        (referencia.ancho, referencia.alto),
        "{nombre}: tamaño distinto"
    );

    // Tolerancia pequeña: diferencias de antialiasing de hasta 8 niveles por canal,
    // y como mucho un 0,5 % de píxeles por encima de eso.
    let distintos = img
        .pixeles
        .as_chunks::<4>()
        .0
        .iter()
        .zip(referencia.pixeles.as_chunks::<4>().0)
        .filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| x.abs_diff(*y) > 8))
        .count();
    let total = (img.ancho * img.alto) as usize;
    assert!(
        distintos * 200 <= total,
        "{nombre}: {distintos} de {total} píxeles difieren de la referencia"
    );
}

#[test]
fn instantaneas_de_la_jarra() {
    for (tema, nombre_tema) in [(Tema::Claro, "claro"), (Tema::Oscuro, "oscuro")] {
        for (escala, nombre_escala) in [(1.0, "100"), (1.25, "125"), (1.5, "150")] {
            let img = dibujar(&ModeloWidget::Jarra, tema, escala);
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
