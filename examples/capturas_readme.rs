//! Genera las imágenes del README en `docs/img/` con el mismo Dibujo que la barra: el
//! Widget sobre una franja con el color de la barra, la ficha, el menú, el desplegable de
//! audio y la jarra, en tema claro y oscuro, y la jarra en grande. Los Dispositivos y Salidas son de ejemplo.
//!
//! `cargo run --example capturas_readme`

use std::path::Path;

use juice::dibujo::{Ficha, Imagen, Pintor, Resalte, Tema, codificar_png};
use juice::menu::menu_de_indicador;
use juice::nucleo::{Indicador, ModeloIndicadores, ModeloWidget, TipoDispositivo, Tramo};
use juice::preferencias::Preferencias;
use juice::selector::{InstantaneaAudio, SalidaAudio, TipoSalida, componer_selector, desplegable};

/// Escala de las imágenes: el doble, para que se vean nítidas en pantallas de alta densidad.
const ESCALA: f32 = 2.0;
/// Alto de la barra de Windows 11 (48 px a 100 %).
const ALTO_BARRA: f32 = 48.0;

/// Color de fondo aproximado de la barra de Windows 11 en cada tema.
fn color_barra(tema: Tema) -> [u8; 3] {
    match tema {
        Tema::Oscuro => [0x1C, 0x20, 0x26],
        Tema::Claro => [0xE6, 0xEC, 0xF2],
    }
}

fn indicador(
    id: &str,
    nombre: &str,
    tipo: TipoDispositivo,
    nivel: u8,
    hace: Option<&str>,
) -> Indicador {
    let texto = match hace {
        Some(h) => format!("{nombre} · desconectado · {nivel} % {h}"),
        None => format!("{nombre} · {nivel} %"),
    };
    Indicador {
        id: id.into(),
        nombre: nombre.into(),
        tipo,
        nivel,
        tramo: Tramo::de(nivel),
        atenuado: hace.is_some(),
        cargando: false,
        hace: hace.map(Into::into),
        texto,
    }
}

fn indicadores() -> Vec<Indicador> {
    vec![
        indicador("vxe:ejemplo", "Ratón VXE", TipoDispositivo::Raton, 92, None),
        indicador(
            "jbl:ejemplo",
            "JBL Quantum 360",
            TipoDispositivo::Cascos,
            58,
            None,
        ),
        indicador(
            "bt:ejemplo",
            "1MORE SonoFlow",
            TipoDispositivo::Cascos,
            30,
            Some("hace 2 h"),
        ),
    ]
}

fn audio(silenciado: bool) -> InstantaneaAudio {
    let salida = |id: &str, nombre: &str, tipo| SalidaAudio {
        id: id.into(),
        nombre: nombre.into(),
        tipo,
        aparato: None,
    };
    InstantaneaAudio {
        salidas: vec![
            salida(
                "{cascos}",
                "Auriculares (1MORE SonoFlow)",
                TipoSalida::Cascos,
            ),
            salida("{jbl}", "Altavoces (JBL Quantum 360)", TipoSalida::Cascos),
            salida(
                "{altavoces}",
                "Altavoces (Realtek(R) Audio)",
                TipoSalida::Altavoz,
            ),
            salida(
                "{monitor}",
                "Monitor (NVIDIA HD Audio)",
                TipoSalida::Monitor,
            ),
        ],
        actual: Some("{cascos}".into()),
        volumen: 64,
        silenciado,
    }
}

/// Compone `img` (BGRA premultiplicado) sobre un fondo opaco `fondo` (RGB), con un margen
/// horizontal de `margen` píxeles a cada lado.
fn sobre_fondo(img: &Imagen, fondo: [u8; 3], margen: u32) -> Imagen {
    let ancho = img.ancho + 2 * margen;
    let mut pixeles = Vec::with_capacity((ancho * img.alto * 4) as usize);
    for y in 0..img.alto {
        for x in 0..ancho {
            let dentro = x >= margen && x < margen + img.ancho;
            let p = if dentro {
                let i = ((y * img.ancho + x - margen) * 4) as usize;
                [
                    img.pixeles[i],
                    img.pixeles[i + 1],
                    img.pixeles[i + 2],
                    img.pixeles[i + 3],
                ]
            } else {
                [0, 0, 0, 0]
            };
            let resto = 255 - u32::from(p[3]);
            // Fondo en BGR.
            for (c, f) in [fondo[2], fondo[1], fondo[0]].into_iter().enumerate() {
                pixeles.push((u32::from(p[c]) + (u32::from(f) * resto + 127) / 255).min(255) as u8);
            }
            pixeles.push(255);
        }
    }
    Imagen {
        ancho,
        alto: img.alto,
        pixeles,
    }
}

fn guardar(carpeta: &Path, nombre: &str, img: &Imagen) {
    let ruta = carpeta.join(format!("{nombre}.png"));
    std::fs::write(&ruta, codificar_png(img).expect("codificar PNG")).expect("guardar PNG");
    println!("{} ({}×{})", ruta.display(), img.ancho, img.alto);
}

fn main() {
    let carpeta = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("docs")
        .join("img");
    std::fs::create_dir_all(&carpeta).expect("crear docs/img");
    let pintor = Pintor::nuevo().expect("crear el Pintor");
    let preferencias = Preferencias::default();
    let alto = (ALTO_BARRA * ESCALA).round() as u32;
    let lista = indicadores();

    // La jarra en grande, para la cabecera del README.
    let icono = pintor
        .dibujar_icono(256, Tema::Oscuro)
        .expect("dibujar el icono");
    guardar(&carpeta, "jarra-256", &icono);

    // Piezas del hero (`scripts/generar_hero.ps1`): el Widget a tamaño real y ampliado,
    // dibujado a cada escala para que la ampliación salga nítida. No se versionan.
    let carpeta_hero = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("hero");
    std::fs::create_dir_all(&carpeta_hero).expect("crear target/hero");
    let modelo = ModeloWidget {
        selector: componer_selector(Some(&audio(false)), &preferencias),
        indicadores: ModeloIndicadores::Indicadores(lista.clone()),
        ..ModeloWidget::default()
    };
    for (escala, nombre) in [(1.0, "widget-1x"), (2.5, "widget-zoom")] {
        let d = pintor
            .dibujar_widget(
                &modelo,
                Tema::Oscuro,
                escala,
                (ALTO_BARRA * escala).round() as u32,
                None,
            )
            .expect("dibujar el Widget del hero");
        guardar(
            &carpeta_hero,
            nombre,
            &sobre_fondo(&d.imagen, color_barra(Tema::Oscuro), 0),
        );
    }

    for (tema, sufijo) in [(Tema::Oscuro, "oscuro"), (Tema::Claro, "claro")] {
        let fondo = color_barra(tema);
        let margen = (16.0 * ESCALA) as u32;

        // El Widget entero en la barra, y con el audio silenciado.
        for (silenciado, nombre) in [(false, "barra"), (true, "barra-silenciado")] {
            let modelo = ModeloWidget {
                selector: componer_selector(Some(&audio(silenciado)), &preferencias),
                indicadores: ModeloIndicadores::Indicadores(lista.clone()),
                ..ModeloWidget::default()
            };
            let d = pintor
                .dibujar_widget(&modelo, tema, ESCALA, alto, None)
                .expect("dibujar el Widget");
            guardar(
                &carpeta,
                &format!("{nombre}-{sufijo}"),
                &sobre_fondo(&d.imagen, fondo, margen),
            );
        }

        // La jarra: sin Indicadores ni Selector.
        let jarra = ModeloWidget {
            selector: None,
            indicadores: ModeloIndicadores::Jarra,
            ..ModeloWidget::default()
        };
        let d = pintor
            .dibujar_widget(&jarra, tema, ESCALA, alto, None)
            .expect("dibujar la jarra");
        guardar(
            &carpeta,
            &format!("jarra-{sufijo}"),
            &sobre_fondo(&d.imagen, fondo, margen),
        );

        // Emergentes (con su sombra, sobre transparente).
        let ficha = pintor
            .dibujar_ficha(&Ficha::Indicador(&lista[2]), tema, ESCALA)
            .expect("dibujar la ficha");
        guardar(&carpeta, &format!("ficha-{sufijo}"), &ficha.imagen);

        let menu = menu_de_indicador(&lista[0], &preferencias, true);
        let menu = pintor
            .dibujar_menu(&menu, Some(0), tema, ESCALA)
            .expect("dibujar el menú");
        guardar(&carpeta, &format!("menu-{sufijo}"), &menu.imagen);

        let modelo = desplegable(&audio(false), &preferencias);
        let lista_salidas = pintor
            .dibujar_desplegable(&modelo, Some(Resalte::Fila(1)), tema, ESCALA)
            .expect("dibujar el desplegable");
        guardar(
            &carpeta,
            &format!("desplegable-{sufijo}"),
            &lista_salidas.imagen,
        );
    }
}
