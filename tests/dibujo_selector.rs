//! Costura 3 — Dibujo a imagen del Selector de audio: en la barra junto a los Indicadores,
//! su ficha y el desplegable «Salida de audio».
//!
//! Instantáneas en `tests/referencias/`; para regenerarlas a propósito:
//! `JUICE_REGENERAR=1 cargo test --test dibujo_selector` (y revisarlas contra la ficha de
//! diseño).

mod comun;

use comun::comprobar_instantanea;
use juice::dibujo::{Dibujado, Ficha, Imagen, Objetivo, Pintor, Resalte, Tema, zona_en};
use juice::nucleo::{Indicador, ModeloIndicadores, ModeloWidget, TipoDispositivo, Tramo};
use juice::preferencias::Preferencias;
use juice::selector::{
    InstantaneaAudio, ModeloSelector, SalidaAudio, TipoSalida, componer_selector, desplegable,
};

const TEMAS: [(Tema, &str); 2] = [(Tema::Claro, "claro"), (Tema::Oscuro, "oscuro")];
const ZUMO: (u8, u8, u8) = (0xEF, 0x9F, 0x27);
const ESMERALDA: (u8, u8, u8) = (0x10, 0xB9, 0x81);

fn pintor() -> Pintor {
    Pintor::nuevo().expect("crear el Pintor")
}

fn audio(volumen: u8, silenciado: bool) -> InstantaneaAudio {
    let salida = |id: &str, nombre: &str, tipo| SalidaAudio {
        id: id.into(),
        nombre: nombre.into(),
        tipo,
        aparato: None,
    };
    InstantaneaAudio {
        salidas: vec![
            salida(
                "{altavoces}",
                "Altavoces (Realtek(R) Audio)",
                TipoSalida::Altavoz,
            ),
            salida(
                "{monitor}",
                "MAG 273Q X24 (NVIDIA High Definition Audio)",
                TipoSalida::Monitor,
            ),
            salida(
                "{cascos}",
                "Auriculares (1MORE SonoFlow)",
                TipoSalida::Cascos,
            ),
            salida(
                "{jbl}",
                "Cascos (JBL Quantum360 Game)",
                TipoSalida::CascosMicro,
            ),
            salida(
                "{otra}",
                "Línea (Interfaz con un nombre larguísimo de verdad)",
                TipoSalida::Generico,
            ),
        ],
        actual: Some("{cascos}".into()),
        volumen,
        silenciado,
    }
}

fn selector(volumen: u8, silenciado: bool) -> ModeloSelector {
    componer_selector(Some(&audio(volumen, silenciado)), &Preferencias::default()).unwrap()
}

fn raton() -> Indicador {
    Indicador {
        id: "vxe:1".into(),
        nombre: "Ratón VXE".into(),
        tipo: TipoDispositivo::Raton,
        nivel: 90,
        tramo: Tramo::Esmeralda,
        atenuado: false,
        cargando: false,
        hace: None,
        texto: "Ratón VXE · 90 %".into(),
    }
}

fn con_indicador(selector: ModeloSelector) -> ModeloWidget {
    ModeloWidget {
        selector: Some(selector),
        indicadores: ModeloIndicadores::Indicadores(vec![raton()]),
        ..ModeloWidget::default()
    }
}

fn solo(selector: ModeloSelector) -> ModeloWidget {
    ModeloWidget {
        selector: Some(selector),
        indicadores: ModeloIndicadores::Jarra,
        ..ModeloWidget::default()
    }
}

fn dibujar(modelo: &ModeloWidget, tema: Tema, escala: f32) -> Dibujado {
    let alto = (48.0 * escala).round() as u32;
    pintor()
        .dibujar_widget(modelo, tema, escala, alto, None)
        .expect("dibujar")
}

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

// ---------- En la barra ----------

#[test]
fn la_linea_naranja_crece_con_el_volumen() {
    let ancho = |volumen| {
        columnas_con(
            &dibujar(&solo(selector(volumen, false)), Tema::Oscuro, 1.0).imagen,
            ZUMO,
        )
        .len()
    };
    let (quince, cincuenta, noventa) = (ancho(15), ancho(50), ancho(90));
    assert!(quince > 0, "sin línea al 15 %");
    assert!(
        quince < cincuenta && cincuenta < noventa,
        "{quince} {cincuenta} {noventa}"
    );
    // Al 50 %, más o menos la mitad que al 100 %.
    let cien = ancho(100);
    assert!(
        cincuenta.abs_diff(cien / 2) <= 1,
        "50 %: {cincuenta}, 100 %: {cien}"
    );
}

#[test]
fn silenciado_no_hay_naranja() {
    let d = dibujar(&solo(selector(80, true)), Tema::Oscuro, 1.0);
    assert!(columnas_con(&d.imagen, ZUMO).is_empty());
}

#[test]
fn el_selector_va_a_la_izquierda_de_los_indicadores_en_su_propia_zona() {
    for escala in [1.0, 1.25, 1.5, 2.0] {
        let d = dibujar(&con_indicador(selector(50, false)), Tema::Claro, escala);
        assert_eq!(d.zonas.len(), 2, "escala {escala}");
        assert_eq!(d.zonas[0].start, 0);
        assert_eq!(d.zonas[0].end, d.zonas[1].start);
        assert_eq!(d.zonas[1].end, d.imagen.ancho);
        for x in columnas_con(&d.imagen, ZUMO) {
            assert_eq!(
                zona_en(&d.zonas, x as i32),
                Some(0),
                "escala {escala}: x={x}"
            );
        }
        for x in columnas_con(&d.imagen, ESMERALDA) {
            assert_eq!(
                zona_en(&d.zonas, x as i32),
                Some(1),
                "escala {escala}: x={x}"
            );
        }
    }
}

#[test]
fn sin_indicadores_el_selector_va_solo_sin_jarra_ni_separacion() {
    let d = dibujar(&solo(selector(50, false)), Tema::Oscuro, 1.0);
    assert_eq!(d.zonas, vec![0..d.imagen.ancho]);
    let con = dibujar(&con_indicador(selector(50, false)), Tema::Oscuro, 1.0);
    assert!(con.imagen.ancho > d.imagen.ancho);
}

#[test]
fn el_selector_bajo_el_raton_tiene_un_fondo_suave() {
    let modelo = con_indicador(selector(50, false));
    let p = pintor();
    let con = p
        .dibujar_widget(&modelo, Tema::Oscuro, 1.0, 48, Some(0))
        .unwrap();
    let sin = p
        .dibujar_widget(&modelo, Tema::Oscuro, 1.0, 48, None)
        .unwrap();
    let alfa_fila_6 =
        |d: &Dibujado, x: u32| d.imagen.pixeles[((6 * d.imagen.ancho + x) * 4 + 3) as usize];
    let con_fondo = |d: &Dibujado| {
        d.zonas[0]
            .clone()
            .filter(|&x| alfa_fila_6(d, x) > 0)
            .count()
    };
    assert!(con_fondo(&con) > 40, "{}", con_fondo(&con));
    assert_eq!(con_fondo(&sin), 0);
    // El Indicador no se resalta.
    assert!(con.zonas[1].clone().all(|x| alfa_fila_6(&con, x) == 0));
}

#[test]
fn instantaneas_del_selector_en_la_barra() {
    for (tema, nombre_tema) in TEMAS {
        for (escala, nombre_escala) in [(1.0, "100"), (1.5, "150")] {
            for (volumen, silenciado, nombre) in [
                (15, false, "15"),
                (50, false, "50"),
                (90, false, "90"),
                (50, true, "silenciado"),
            ] {
                let img =
                    dibujar(&con_indicador(selector(volumen, silenciado)), tema, escala).imagen;
                comprobar_instantanea(
                    &format!("selector-{nombre}-{nombre_tema}-{nombre_escala}"),
                    &img,
                );
            }
            let img = dibujar(&solo(selector(50, false)), tema, escala).imagen;
            comprobar_instantanea(
                &format!("selector-solo-{nombre_tema}-{nombre_escala}"),
                &img,
            );
        }
    }
}

// ---------- Ficha ----------

#[test]
fn la_ficha_del_selector_lleva_la_linea_naranja_salvo_silenciado() {
    let p = pintor();
    let normal = selector(40, false);
    let ficha = p
        .dibujar_ficha(&Ficha::Selector(&normal), Tema::Oscuro, 1.0)
        .unwrap();
    assert!(!columnas_con(&ficha.imagen, ZUMO).is_empty());
    let mudo = selector(40, true);
    let ficha = p
        .dibujar_ficha(&Ficha::Selector(&mudo), Tema::Oscuro, 1.0)
        .unwrap();
    assert!(columnas_con(&ficha.imagen, ZUMO).is_empty());
}

#[test]
fn instantaneas_de_la_ficha_del_selector() {
    for (tema, nombre_tema) in TEMAS {
        for (escala, nombre_escala) in [(1.0, "100"), (1.5, "150")] {
            for (silenciado, nombre) in [
                (false, "ficha-selector"),
                (true, "ficha-selector-silenciado"),
            ] {
                let modelo = selector(40, silenciado);
                let img = pintor()
                    .dibujar_ficha(&Ficha::Selector(&modelo), tema, escala)
                    .unwrap()
                    .imagen;
                comprobar_instantanea(&format!("{nombre}-{nombre_tema}-{nombre_escala}"), &img);
            }
        }
    }
}

// ---------- Desplegable ----------

#[test]
fn el_desplegable_mide_300_de_ancho_con_filas_de_32() {
    let modelo = desplegable(&audio(40, false), &Preferencias::default());
    for escala in [1.0, 1.25, 1.5] {
        let d = pintor()
            .dibujar_desplegable(&modelo, None, Tema::Oscuro, escala)
            .unwrap();
        assert!(
            (d.caja.ancho as f32 - 300.0 * escala).abs() <= 1.0,
            "escala {escala}"
        );
        assert_eq!(d.filas.len(), modelo.entradas.len());
        for fila in &d.filas {
            assert!(((fila.end - fila.start) as f32 - 32.0 * escala).abs() <= 1.0);
        }
    }
}

#[test]
fn el_puntero_encuentra_el_silencio_el_deslizador_y_cada_salida() {
    let modelo = desplegable(&audio(40, false), &Preferencias::default());
    let d = pintor()
        .dibujar_desplegable(&modelo, None, Tema::Claro, 1.5)
        .unwrap();
    let s = d.silencio;
    assert_eq!(
        d.objetivo_en(s.x + s.ancho / 2, s.y + s.alto / 2),
        Some(Objetivo::Silencio)
    );
    let medio = (d.fila_volumen.start + d.fila_volumen.end) / 2;
    assert_eq!(
        d.objetivo_en(d.pista.start, medio),
        Some(Objetivo::Deslizador)
    );
    assert_eq!(
        d.objetivo_en(d.pista.end, medio),
        Some(Objetivo::Deslizador)
    );
    assert!(d.pista.start > s.x + s.ancho);
    let x = d.caja.x + d.caja.ancho / 2;
    for (i, fila) in d.filas.iter().enumerate() {
        assert_eq!(
            d.objetivo_en(x, (fila.start + fila.end) / 2),
            Some(Objetivo::Salida(i))
        );
    }
    // El título y la sombra no son pulsables.
    assert_eq!(d.objetivo_en(x, d.caja.y + 2), None);
    assert_eq!(d.objetivo_en(0, 0), None);
}

#[test]
fn el_mando_del_deslizador_esta_donde_marca_el_volumen() {
    let p = pintor();
    for volumen in [0, 25, 75, 100] {
        let modelo = desplegable(&audio(volumen, false), &Preferencias::default());
        let d = p
            .dibujar_desplegable(&modelo, None, Tema::Oscuro, 1.0)
            .unwrap();
        let columnas = columnas_con(&d.imagen, ZUMO);
        let derecha = *columnas.iter().max().unwrap() as i32;
        let esperado = d.pista.start + (d.pista.end - d.pista.start) * i32::from(volumen) / 100;
        // El borde derecho del mando en reposo (12 px), a 6 px del centro.
        assert!(
            (derecha - (esperado + 6)).abs() <= 2,
            "{volumen} %: borde {derecha}, centro esperado {esperado}"
        );
    }
}

#[test]
fn instantaneas_del_desplegable() {
    for (tema, nombre_tema) in TEMAS {
        for (escala, nombre_escala) in [(1.0, "100"), (1.5, "150")] {
            for (silenciado, nombre) in [(false, "desplegable"), (true, "desplegable-silenciado")] {
                let modelo = desplegable(&audio(40, silenciado), &Preferencias::default());
                let img = pintor()
                    .dibujar_desplegable(&modelo, Some(Resalte::Fila(0)), tema, escala)
                    .unwrap()
                    .imagen;
                comprobar_instantanea(&format!("{nombre}-{nombre_tema}-{nombre_escala}"), &img);
            }
        }
    }
}

#[test]
fn el_ojo_para_ocultar_esta_a_la_derecha_de_cada_salida_salvo_la_actual() {
    let modelo = desplegable(&audio(40, false), &Preferencias::default());
    let actual = modelo.entradas.iter().position(|e| e.actual).unwrap();
    let d = pintor()
        .dibujar_desplegable(&modelo, None, Tema::Oscuro, 1.25)
        .unwrap();
    let x_ojo = (d.ocultar.start + d.ocultar.end) / 2;
    let x_nombre = d.caja.x + d.caja.ancho / 2;
    assert!(d.ocultar.start > x_nombre, "el ojo va a la derecha");
    for (i, fila) in d.filas.iter().enumerate() {
        let y = (fila.start + fila.end) / 2;
        let esperado = if i == actual {
            Objetivo::Salida(i)
        } else {
            Objetivo::Ocultar(i)
        };
        assert_eq!(d.objetivo_en(x_ojo, y), Some(esperado), "fila {i}");
        assert_eq!(d.objetivo_en(x_nombre, y), Some(Objetivo::Salida(i)));
    }
}

#[test]
fn el_ojo_solo_se_ve_en_la_fila_bajo_el_raton() {
    let modelo = desplegable(&audio(40, false), &Preferencias::default());
    let p = pintor();
    let sin = p
        .dibujar_desplegable(&modelo, None, Tema::Oscuro, 1.0)
        .unwrap();
    let fila = p
        .dibujar_desplegable(&modelo, Some(Resalte::Fila(0)), Tema::Oscuro, 1.0)
        .unwrap();
    let ojo = p
        .dibujar_desplegable(&modelo, Some(Resalte::Ocultar(0)), Tema::Oscuro, 1.0)
        .unwrap();
    // Píxeles distintos dentro del hueco del ojo en la fila 0.
    let distintos = |a: &Imagen, b: &Imagen| {
        let f = &sin.filas[0];
        (f.start..f.end)
            .flat_map(|y| (sin.ocultar.clone()).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let i = ((y as u32 * a.ancho + x as u32) * 4) as usize;
                a.pixeles[i..i + 4] != b.pixeles[i..i + 4]
            })
            .count()
    };
    assert!(
        distintos(&sin.imagen, &fila.imagen) > 20,
        "sin ojo al pasar por la fila"
    );
    assert!(
        distintos(&fila.imagen, &ojo.imagen) > 20,
        "el ojo no se resalta"
    );
}

#[test]
fn instantaneas_del_ojo_para_ocultar() {
    let modelo = desplegable(&audio(40, false), &Preferencias::default());
    for (tema, nombre_tema) in TEMAS {
        for (escala, nombre_escala) in [(1.0, "100"), (1.5, "150")] {
            let img = pintor()
                .dibujar_desplegable(&modelo, Some(Resalte::Ocultar(2)), tema, escala)
                .unwrap()
                .imagen;
            comprobar_instantanea(
                &format!("desplegable-ocultar-{nombre_tema}-{nombre_escala}"),
                &img,
            );
        }
    }
}
