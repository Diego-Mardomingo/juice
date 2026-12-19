//! Dibujo de las ventanas emergentes de juice (variante A "Ficha" de la ficha de diseño):
//! la ficha que aparece al pasar el ratón y los menús. Superficie común: fondo del tema,
//! borde de 1 px, radio 8 y sombra suave que cae hacia abajo.
//!
//! Cada imagen lleva alrededor el hueco que ocupa la sombra; [`Emergente::caja`] dice dónde
//! queda la superficie dentro de ella, para colocarla en pantalla.

use std::ops::Range;

use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_F;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW,
    D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_DRAW_TEXT_OPTIONS_NONE,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE, ID2D1PathGeometry,
    ID2D1RenderTarget, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
};
use windows::core::{Error, Result};
use windows_numerics::Matrix3x2;

use super::{
    Carga, Imagen, Pintor, Tema, Texto, UNIDADES_ICONO, UNIDADES_PILA, ancho_icono, color_relleno,
    punto, redondeado, rgba, transformacion, transformacion_actual,
};
use crate::menu::{Elemento, IconoMenu, Menu};
use crate::nucleo::{Indicador, TipoDispositivo};
use crate::selector::ModeloSelector;

/// Qué enseña la ficha.
#[derive(Debug, Clone, Copy)]
pub enum Ficha<'a> {
    /// Nombre e icono del Dispositivo arriba; Pila grande y Nivel abajo.
    Indicador(&'a Indicador),
    /// "Sin dispositivos conectados", sobre la jarra.
    Jarra,
    /// "Salida de audio · <nombre>" y el Volumen, sobre el Selector.
    Selector(&'a ModeloSelector),
    /// "No caben en la barra" y una fila por Dispositivo recogido en la píldora «+N».
    Recogidos(&'a [Indicador]),
}

/// Rectángulo en píxeles dentro de una imagen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caja {
    pub x: i32,
    pub y: i32,
    pub ancho: i32,
    pub alto: i32,
}

/// Una ventana emergente dibujada: la imagen (con el hueco de la sombra) y dónde está la
/// superficie dentro de ella.
#[derive(Debug, Clone)]
pub struct Emergente {
    pub imagen: Imagen,
    pub caja: Caja,
}

/// Un menú dibujado, con dónde cae cada opción.
#[derive(Debug, Clone)]
pub struct MenuDibujado {
    pub imagen: Imagen,
    pub caja: Caja,
    /// Filas (px, de arriba abajo en la imagen) de cada elemento del menú: `filas[i]` es
    /// la del elemento `i` si es una opción, `None` si es un separador.
    pub filas: Vec<Option<Range<i32>>>,
}

impl MenuDibujado {
    /// Opción (índice en `Menu::elementos`) bajo el punto (x, y) de la imagen, o `None` si
    /// el punto cae fuera de la superficie, en la cabecera o en un separador.
    pub fn opcion_en(&self, x: i32, y: i32) -> Option<usize> {
        let c = self.caja;
        if x < c.x || x >= c.x + c.ancho {
            return None;
        }
        self.filas
            .iter()
            .position(|fila| fila.as_ref().is_some_and(|f| f.contains(&y)))
    }
}

// ---------- Medidas (DIP) y colores de DESIGN.md ----------

const RADIO_SUPERFICIE: f32 = 8.0;
/// Sombra en dos capas (E5): una cercana y nítida (`0 2px 6px`) y otra lejana y suave
/// (`0 16px 36px`): desplazamiento hacia abajo y difuminado de cada una.
const SOMBRA_CERCANA: (f32, f32) = (2.0, 6.0);
const SOMBRA_LEJANA: (f32, f32) = (16.0, 36.0);

/// Ficha: relleno (arriba, derecha, abajo, izquierda) y separación entre sus dos líneas.
pub(super) const RELLENO_FICHA: (f32, f32, f32, f32) = (10.0, 14.0, 11.0, 12.0);
const SEPARACION_LINEAS_FICHA: f32 = 6.0;
const ICONO_FICHA: f32 = 14.0;
const NOMBRE_FICHA: f32 = 12.0;
const PILA_FICHA: f32 = 40.0;
const NIVEL_FICHA: f32 = 18.0;
const JARRA_FICHA: f32 = 16.0;
/// Ficha de la píldora «+N»: su título, alto de cada fila y tamaño de su texto.
pub const TITULO_RECOGIDOS: &str = "No caben en la barra";
const ALTO_FILA_RECOGIDO: f32 = 24.0;
const TEXTO_FILA_RECOGIDO: f32 = 12.5;
const TEXTO_JARRA: f32 = 13.0;

/// Menú.
const ANCHO_MINIMO_MENU: f32 = 236.0;
const RELLENO_MENU: f32 = 5.0;
const ALTO_OPCION: f32 = 32.0;
const RELLENO_OPCION: f32 = 10.0;
const ICONO_OPCION: f32 = 16.0;
const SEPARACION_ICONO_OPCION: f32 = 10.0;
const TEXTO_OPCION: f32 = 13.0;
/// Título de un grupo de opciones: tamaño y hueco encima y debajo.
const TEXTO_TITULO: f32 = 12.0;
const TITULO: (f32, f32) = (6.0, 2.0);
const FLECHA_SUBMENU: f32 = 14.0;
const RADIO_OPCION: f32 = 6.0;
/// Cabecera: relleno (arriba, lados, abajo), separaciones, Pila pequeña y Nivel.
const RELLENO_CABECERA: (f32, f32, f32) = (8.0, 10.0, 9.0);
const SEPARACION_CABECERA: f32 = 8.0;
const PILA_CABECERA: f32 = 22.0;
const NIVEL_CABECERA: f32 = 12.0;
/// Separador: margen lateral (además del relleno, que ya lo alinea con los resaltes) y
/// hueco encima y debajo.
const MARGEN_SEPARADOR: f32 = 0.0;
const HUECO_SEPARADOR: f32 = 4.0;

/// Interruptor de las opciones que activan o desactivan algo: ancho, alto, bolita y
/// opacidades del fondo apagado y de la bolita apagada.
const ANCHO_INTERRUPTOR: f32 = 30.0;
const ALTO_INTERRUPTOR: f32 = 16.0;
const BOLITA_INTERRUPTOR: f32 = 10.0;
const OPACIDAD_FONDO_APAGADO: f32 = 0.22;
const OPACIDAD_BOLITA_APAGADA: f32 = 0.8;
/// Contador de los submenús: alto (radio la mitad), relleno lateral y tamaño del número.
const ALTO_CONTADOR: f32 = 18.0;
const RELLENO_CONTADOR: f32 = 5.0;
const TEXTO_CONTADOR: f32 = 11.5;

/// Trazo de los iconos del menú en unidades de la rejilla de 24 (la marca, algo más).
const TRAZO_MENU: f32 = 1.6;
const TRAZO_MARCA: f32 = 1.8;
const TRAZO_FLECHA: f32 = 2.0;

/// Colores de la superficie común en un tema.
pub(super) struct Paleta {
    pub(super) superficie: D2D1_COLOR_F,
    pub(super) borde: D2D1_COLOR_F,
    pub(super) texto: D2D1_COLOR_F,
    pub(super) suave: D2D1_COLOR_F,
    pub(super) hover: D2D1_COLOR_F,
    /// Fondo de una opción mientras se mantiene pulsada (E6).
    pub(super) pulsado: D2D1_COLOR_F,
    pub(super) separador: D2D1_COLOR_F,
    /// Opacidad de las sombras negras cercana y lejana.
    pub(super) sombra: (f32, f32),
    /// Filo de luz en el borde de arriba (solo en oscuro).
    pub(super) filo: Option<D2D1_COLOR_F>,
    /// Opacidad de la superficie sobre el fondo acrílico.
    pub(super) acrilico: f32,
}

pub(super) fn paleta(tema: Tema) -> Paleta {
    match tema {
        Tema::Oscuro => Paleta {
            superficie: rgba(0x2B2B2B, 1.0),
            borde: rgba(0xFFFFFF, 0.09),
            texto: rgba(0xF5F5F5, 1.0),
            suave: rgba(0xB4B4B4, 1.0),
            hover: rgba(0xFFFFFF, 0.07),
            pulsado: rgba(0xFFFFFF, 0.11),
            separador: rgba(0xFFFFFF, 0.09),
            sombra: (0.28, 0.42),
            filo: Some(rgba(0xFFFFFF, 0.05)),
            acrilico: 0.74,
        },
        Tema::Claro => Paleta {
            superficie: rgba(0xFFFFFF, 1.0),
            borde: rgba(0x000000, 0.09),
            texto: rgba(0x1A1A1A, 1.0),
            suave: rgba(0x5C5C5C, 1.0),
            hover: rgba(0x000000, 0.05),
            pulsado: rgba(0x000000, 0.085),
            separador: rgba(0x000000, 0.08),
            sombra: (0.08, 0.16),
            filo: None,
            acrilico: 0.72,
        },
    }
}

/// Trazados de los iconos del menú (Tabler outline, rejilla de 24×24, sintaxis SVG).
fn trazados(icono: IconoMenu) -> &'static [&'static str] {
    match icono {
        IconoMenu::Fijar => &[
            "M15 4.5l-4 4l-4 1.5l-1.5 1.5l7 7l1.5-1.5l1.5-4l4-4",
            "M9 15l-4.5 4.5",
            "M14.5 4l5.5 5.5",
        ],
        IconoMenu::Ocultar => &[
            "M10.585 10.587a2 2 0 0 0 2.829 2.828",
            "M16.681 16.673a8.717 8.717 0 0 1-4.681 1.327c-3.6 0-6.6-2-9-6c1.272-2.12 2.712-3.678 4.32-4.674m2.86-1.146a9.055 9.055 0 0 1 1.82-.18c3.6 0 6.6 2 9 6c-.666 1.11-1.379 2.067-2.138 2.87",
            "M3 3l18 18",
        ],
        IconoMenu::Ojo => &[
            "M10 12a2 2 0 1 0 4 0a2 2 0 0 0-4 0",
            "M21 12c-2.4 4-5.4 6-9 6c-3.6 0-6.6-2-9-6c2.4-4 5.4-6 9-6c3.6 0 6.6 2 9 6",
        ],
        IconoMenu::Refrescar => &[
            "M20 11a8.1 8.1 0 0 0-15.5-2m-.5-4v4h4",
            "M4 13a8.1 8.1 0 0 0 15.5 2m.5 4v-4h-4",
        ],
        IconoMenu::Salir => &["M7 6a7.75 7.75 0 1 0 10 0", "M12 4v8"],
        IconoMenu::Altavoz => &[
            "M15 8a5 5 0 0 1 0 8",
            "M17.7 5a9 9 0 0 1 0 14",
            "M6 15h-2a1 1 0 0 1-1-1v-4a1 1 0 0 1 1-1h2l3.5-4.5a.8 .8 0 0 1 1.5 .5v14a.8 .8 0 0 1-1.5 .5l-3.5-4.5",
        ],
        IconoMenu::Cohete => &[
            "M4 13a8 8 0 0 1 7 7a6 6 0 0 0 3-5a9 9 0 0 0 6-8a3 3 0 0 0-3-3a9 9 0 0 0-8 6a6 6 0 0 0-5 3",
            "M7 14a6 6 0 0 0-3 6a6 6 0 0 0 6-3",
            "M14 9a1 1 0 1 0 2 0a1 1 0 1 0-2 0",
        ],
        IconoMenu::Opciones => &[
            "M4 10a2 2 0 1 0 4 0a2 2 0 0 0-4 0",
            "M6 4v4",
            "M6 12v8",
            "M10 16a2 2 0 1 0 4 0a2 2 0 0 0-4 0",
            "M12 4v10",
            "M12 18v2",
            "M16 7a2 2 0 1 0 4 0a2 2 0 0 0-4 0",
            "M18 4v1",
            "M18 9v11",
        ],
        IconoMenu::Texto => &[
            "M4 20h3",
            "M14 20h7",
            "M6.9 15h6.9",
            "M10.2 6.3l5.8 13.7",
            "M5 20l6-16h2l7 16",
        ],
        IconoMenu::Porcentaje => &[
            "M16 17a1 1 0 1 0 2 0a1 1 0 1 0-2 0",
            "M6 7a1 1 0 1 0 2 0a1 1 0 1 0-2 0",
            "M6 18l12-12",
        ],
        IconoMenu::Ajuste => &[
            "M4 12v-6a2 2 0 0 1 2-2h12a2 2 0 0 1 2 2v6",
            "M10 18h-7",
            "M21 18h-7",
            "M6 15l-3 3l3 3",
            "M18 15l3 3l-3 3",
        ],
        IconoMenu::Ninguno | IconoMenu::Dispositivo(_) | IconoMenu::Salida(_) => &[],
    }
}
pub(super) const MARCA: &str = "M5 12l5 5l10-10";
const FLECHA: &str = "M9 6l6 6l-6 6";

impl Pintor {
    /// Dibuja la ficha a la `escala` dada.
    pub fn dibujar_ficha(&self, ficha: &Ficha, tema: Tema, escala: f32) -> Result<Emergente> {
        let s = escala;
        let colores = paleta(tema);
        let (arriba, derecha, abajo, izquierda) = RELLENO_FICHA;
        let borde = grosor_borde(s);
        match ficha {
            Ficha::Indicador(indicador) => {
                // Un Fijado desconectado dice que lo está y cuándo se leyó su Nivel.
                let titulo = if indicador.atenuado {
                    format!("{} · desconectado", indicador.nombre)
                } else {
                    indicador.nombre.clone()
                };
                let nombre = self.texto(&titulo, NOMBRE_FICHA * s, DWRITE_FONT_WEIGHT_NORMAL)?;
                let nivel = self.texto(
                    &format!("{}\u{202F}%", indicador.nivel),
                    NIVEL_FICHA * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                )?;
                let hace = match &indicador.hace {
                    Some(hace) => {
                        Some(self.texto(hace, NOMBRE_FICHA * s, DWRITE_FONT_WEIGHT_NORMAL)?)
                    }
                    None => None,
                };
                let separacion_hace = (8.0 * s).round();
                let ancho_hace = hace
                    .as_ref()
                    .map_or(0.0, |h| separacion_hace + h.ancho.ceil());
                let icono = (ICONO_FICHA * s).round();
                let (ancho_pila, alto_pila) = medidas_pila(PILA_FICHA, s);
                let alto_1 = icono.max(nombre.alto.round());
                let alto_2 = alto_pila.max(nivel.alto.round());
                let hueco_icono = ancho_icono(icono, indicador.tipo).round();
                let ancho_1 = hueco_icono + (6.0 * s).round() + nombre.ancho.ceil();
                let ancho_2 = ancho_pila + (8.0 * s).round() + nivel.ancho.ceil() + ancho_hace;
                let contenido_x = borde + (izquierda * s).round();
                let ancho = contenido_x + ancho_1.max(ancho_2) + (derecha * s).round() + borde;
                let linea_1 = borde + (arriba * s).round();
                let linea_2 = linea_1 + alto_1 + (SEPARACION_LINEAS_FICHA * s).round();
                let alto = linea_2 + alto_2 + (abajo * s).round() + borde;
                self.superficie(ancho, alto, s, &colores, |rt, x0, y0| unsafe {
                    let suave = rt.CreateSolidColorBrush(&colores.suave, None)?;
                    let texto = rt.CreateSolidColorBrush(&colores.texto, None)?;
                    let trazo = self.trazo_redondeado()?;
                    let x = x0 + contenido_x;
                    let y = y0 + linea_1;
                    self.icono(
                        rt,
                        x,
                        y + ((alto_1 - icono) / 2.0).round(),
                        icono,
                        indicador.tipo,
                        &suave,
                        &trazo,
                    )?;
                    escribir(
                        rt,
                        &nombre,
                        x + hueco_icono + (6.0 * s).round(),
                        y,
                        alto_1,
                        &suave,
                    );
                    let y = y0 + linea_2;
                    self.pila(
                        rt,
                        x,
                        y + ((alto_2 - alto_pila) / 2.0).round(),
                        ancho_pila / UNIDADES_PILA.0,
                        f32::from(indicador.nivel),
                        color_relleno(indicador.tramo, indicador.atenuado),
                        tema,
                        Carga::quieta(indicador.cargando),
                    )?;
                    let x_nivel = x + ancho_pila + (8.0 * s).round();
                    escribir(rt, &nivel, x_nivel, y, alto_2, &texto);
                    if let Some(hace) = &hace {
                        let x_hace = x_nivel + nivel.ancho.ceil() + separacion_hace;
                        escribir(rt, hace, x_hace, y, alto_2, &suave);
                    }
                    Ok(())
                })
            }
            Ficha::Selector(selector) => self.ficha_selector(selector, tema, escala),
            Ficha::Recogidos(recogidos) => {
                let px = |dip: f32| (dip * s).round();
                let titulo = self.texto(
                    TITULO_RECOGIDOS,
                    NOMBRE_FICHA * s,
                    DWRITE_FONT_WEIGHT_NORMAL,
                )?;
                let filas = recogidos
                    .iter()
                    .map(|i| {
                        Ok((
                            i,
                            self.texto(
                                &i.nombre,
                                TEXTO_FILA_RECOGIDO * s,
                                DWRITE_FONT_WEIGHT_NORMAL,
                            )?,
                            self.texto(
                                &format!("{}\u{202F}%", i.nivel),
                                TEXTO_FILA_RECOGIDO * s,
                                DWRITE_FONT_WEIGHT_BOLD,
                            )?,
                        ))
                    })
                    .collect::<Result<Vec<_>>>()?;
                let icono = px(ICONO_FICHA);
                let (ancho_pila, alto_pila) = medidas_pila(PILA_CABECERA, s);
                let alto_fila = px(ALTO_FILA_RECOGIDO);
                let hueco = px(8.0);
                let ancho_nivel = filas
                    .iter()
                    .map(|(_, _, n)| n.ancho.ceil())
                    .fold(0.0, f32::max);
                let ancho_nombre = filas
                    .iter()
                    .map(|(_, n, _)| n.ancho.ceil())
                    .fold(0.0, f32::max);
                let columna_iconos = filas
                    .iter()
                    .map(|(i, _, _)| ancho_icono(icono, i.tipo).round())
                    .fold(0.0, f32::max);
                let ancho_filas = columna_iconos
                    + hueco
                    + ancho_nombre
                    + 2.0 * hueco
                    + ancho_pila
                    + px(6.0)
                    + ancho_nivel;
                let contenido_x = borde + (izquierda * s).round();
                let ancho = contenido_x
                    + ancho_filas.max(titulo.ancho.ceil())
                    + (derecha * s).round()
                    + borde;
                let y_titulo = borde + (arriba * s).round();
                let alto_titulo = titulo.alto.round();
                let y_filas = y_titulo + alto_titulo + px(SEPARACION_LINEAS_FICHA);
                let alto = y_filas + alto_fila * filas.len() as f32 + (abajo * s).round() + borde;
                self.superficie(ancho, alto, s, &colores, |rt, x0, y0| unsafe {
                    let suave = rt.CreateSolidColorBrush(&colores.suave, None)?;
                    let texto = rt.CreateSolidColorBrush(&colores.texto, None)?;
                    let trazo = self.trazo_redondeado()?;
                    let x = x0 + contenido_x;
                    escribir(rt, &titulo, x, y0 + y_titulo, alto_titulo, &suave);
                    let derecha_filas = x0 + ancho - borde - (derecha * s).round();
                    for (n, (i, nombre, nivel)) in filas.iter().enumerate() {
                        let y = y0 + y_filas + alto_fila * n as f32;
                        let pincel = if i.atenuado { &suave } else { &texto };
                        self.icono(
                            rt,
                            x,
                            y + ((alto_fila - icono) / 2.0).round(),
                            icono,
                            i.tipo,
                            pincel,
                            &trazo,
                        )?;
                        escribir(rt, nombre, x + columna_iconos + hueco, y, alto_fila, pincel);
                        let x_nivel = derecha_filas - ancho_nivel;
                        escribir(
                            rt,
                            nivel,
                            x_nivel + ancho_nivel - nivel.ancho.ceil(),
                            y,
                            alto_fila,
                            pincel,
                        );
                        self.pila(
                            rt,
                            x_nivel - px(6.0) - ancho_pila,
                            y + ((alto_fila - alto_pila) / 2.0).round(),
                            ancho_pila / UNIDADES_PILA.0,
                            f32::from(i.nivel),
                            color_relleno(i.tramo, i.atenuado),
                            tema,
                            Carga::quieta(i.cargando),
                        )?;
                    }
                    Ok(())
                })
            }
            Ficha::Jarra => {
                let texto = self.texto(
                    crate::nucleo::TEXTO_JARRA,
                    TEXTO_JARRA * s,
                    DWRITE_FONT_WEIGHT_NORMAL,
                )?;
                let jarra = (JARRA_FICHA * s).round();
                let alto_linea = jarra.max(texto.alto.round());
                let contenido_x = borde + (izquierda * s).round();
                let separacion = (6.0 * s).round();
                let ancho = contenido_x
                    + jarra
                    + separacion
                    + texto.ancho.ceil()
                    + (derecha * s).round()
                    + borde;
                let linea = borde + (arriba * s).round();
                let alto = linea + alto_linea + (abajo * s).round() + borde;
                self.superficie(ancho, alto, s, &colores, |rt, x0, y0| unsafe {
                    let pincel = rt.CreateSolidColorBrush(&colores.texto, None)?;
                    let x = x0 + contenido_x;
                    let y = y0 + linea;
                    self.jarra(rt, x, y + ((alto_linea - jarra) / 2.0).round(), jarra, tema)?;
                    escribir(rt, &texto, x + jarra + separacion, y, alto_linea, &pincel);
                    Ok(())
                })
            }
        }
    }

    /// Dibuja `menu` a la `escala` dada, con la opción `resaltada` (índice en
    /// `menu.elementos`) con el fondo de hover.
    pub fn dibujar_menu(
        &self,
        menu: &Menu,
        resaltada: Option<usize>,
        tema: Tema,
        escala: f32,
    ) -> Result<MenuDibujado> {
        let aspecto = AspectoMenu {
            resalte: resaltada.map(ResalteMenu::Fila),
            ..AspectoMenu::default()
        };
        self.dibujar_menu_con(menu, &aspecto, tema, escala)
    }

    /// Como [`Pintor::dibujar_menu`], con el `aspecto` de un momento de sus animaciones.
    pub fn dibujar_menu_con(
        &self,
        menu: &Menu,
        aspecto: &AspectoMenu,
        tema: Tema,
        escala: f32,
    ) -> Result<MenuDibujado> {
        let s = escala;
        let colores = paleta(tema);
        let borde = grosor_borde(s);
        let relleno = (RELLENO_MENU * s).round();
        let px = |dip: f32| (dip * s).round();

        // Textos y anchos.
        let textos = menu
            .elementos
            .iter()
            .map(|e| match e {
                Elemento::Opcion(o) => self
                    .texto(&o.texto, TEXTO_OPCION * s, DWRITE_FONT_WEIGHT_NORMAL)
                    .map(Some),
                Elemento::Titulo(t) => self
                    .texto(t, TEXTO_TITULO * s, DWRITE_FONT_WEIGHT_NORMAL)
                    .map(Some),
                Elemento::Separador => Ok(None),
            })
            .collect::<Result<Vec<_>>>()?;
        let cabecera = match &menu.cabecera {
            Some(c) => Some((
                c,
                self.texto(&c.nombre, TEXTO_OPCION * s, DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
                self.texto(
                    &format!("{}\u{202F}%", c.nivel),
                    NIVEL_CABECERA * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                )?,
            )),
            None => None,
        };
        // Lo que va a la derecha de cada opción: interruptor, contador y flecha, o "Ninguno".
        let derechas = menu
            .elementos
            .iter()
            .map(|e| match e {
                Elemento::Opcion(o) => self.derecha_opcion(o, s),
                Elemento::Separador | Elemento::Titulo(_) => Ok(Derecha::Nada),
            })
            .collect::<Result<Vec<_>>>()?;
        let (ancho_pila, alto_pila) = medidas_pila(PILA_CABECERA, s);
        let mut contenido = px(ANCHO_MINIMO_MENU) - 2.0 * (borde + relleno);
        for ((e, t), d) in menu.elementos.iter().zip(&textos).zip(&derechas) {
            if let (Elemento::Opcion(_), Some(t)) = (e, t) {
                let derecha = match d.ancho(s) {
                    0.0 => 0.0,
                    a => px(SEPARACION_ICONO_OPCION) + a,
                };
                let ancho = 2.0 * px(RELLENO_OPCION)
                    + px(ICONO_OPCION)
                    + px(SEPARACION_ICONO_OPCION)
                    + t.ancho.ceil()
                    + derecha;
                contenido = contenido.max(ancho);
            }
            if let (Elemento::Titulo(_), Some(t)) = (e, t) {
                contenido = contenido.max(2.0 * px(RELLENO_OPCION) + t.ancho.ceil());
            }
        }
        if let Some((c, nombre, nivel)) = &cabecera {
            let ancho = 2.0 * px(RELLENO_CABECERA.1)
                + ancho_icono(px(ICONO_OPCION), c.tipo).round()
                + 3.0 * px(SEPARACION_CABECERA)
                + nombre.ancho.ceil()
                + ancho_pila
                + nivel.ancho.ceil();
            contenido = contenido.max(ancho);
        }

        // Alturas, de arriba abajo (relativas a la superficie).
        let x_contenido = borde + relleno;
        let mut y = borde + relleno;
        let alto_cabecera = cabecera.as_ref().map(|(_, nombre, _)| {
            px(RELLENO_CABECERA.0)
                + px(ICONO_OPCION).max(nombre.alto.round())
                + px(RELLENO_CABECERA.2)
        });
        let y_cabecera = y;
        let linea = grosor_borde(s);
        let mut separadores = Vec::new();
        if let Some(alto) = alto_cabecera {
            y += alto;
            separadores.push(y);
            y += linea + px(HUECO_SEPARADOR);
        }
        let mut filas = Vec::with_capacity(menu.elementos.len());
        // Títulos de grupo: arriba de su línea y alto.
        let mut titulos = Vec::new();
        for (e, t) in menu.elementos.iter().zip(&textos) {
            match e {
                Elemento::Titulo(_) => {
                    let alto =
                        px(TITULO.0) + t.as_ref().map_or(0.0, |t| t.alto.round()) + px(TITULO.1);
                    titulos.push((y + px(TITULO.0), alto - px(TITULO.0) - px(TITULO.1)));
                    y += alto;
                    filas.push(None);
                }
                Elemento::Opcion(_) => {
                    let alto = px(ALTO_OPCION);
                    filas.push(Some(y..y + alto));
                    y += alto;
                }
                Elemento::Separador => {
                    y += px(HUECO_SEPARADOR);
                    separadores.push(y);
                    y += linea + px(HUECO_SEPARADOR);
                    filas.push(None);
                }
            }
        }
        let ancho = contenido + 2.0 * (borde + relleno);
        let alto = y + relleno + borde;

        let mut caja_superficie = None;
        let emergente = self.superficie(ancho, alto, s, &colores, |rt, x0, y0| unsafe {
            caja_superficie = Some((x0, y0));
            let texto = rt.CreateSolidColorBrush(&colores.texto, None)?;
            let suave = rt.CreateSolidColorBrush(&colores.suave, None)?;
            let separador = rt.CreateSolidColorBrush(&colores.separador, None)?;
            let trazo = self.trazo_redondeado()?;
            let izquierda = x0 + x_contenido;

            if let (Some((c, nombre, nivel)), Some(alto)) = (&cabecera, alto_cabecera) {
                let y = y0 + y_cabecera + px(RELLENO_CABECERA.0);
                let alto_linea = alto - px(RELLENO_CABECERA.0) - px(RELLENO_CABECERA.2);
                let mut x = izquierda + px(RELLENO_CABECERA.1);
                let icono = px(ICONO_OPCION);
                self.icono(
                    rt,
                    x,
                    y + ((alto_linea - icono) / 2.0).round(),
                    icono,
                    c.tipo,
                    &texto,
                    &trazo,
                )?;
                x += ancho_icono(icono, c.tipo).round() + px(SEPARACION_CABECERA);
                escribir(rt, nombre, x, y, alto_linea, &texto);
                let derecha = izquierda + contenido - px(RELLENO_CABECERA.1);
                let x_nivel = derecha - nivel.ancho.ceil();
                escribir(rt, nivel, x_nivel, y, alto_linea, &texto);
                let x_pila = x_nivel - px(SEPARACION_CABECERA) - ancho_pila;
                self.pila(
                    rt,
                    x_pila,
                    y + ((alto_linea - alto_pila) / 2.0).round(),
                    ancho_pila / UNIDADES_PILA.0,
                    f32::from(c.nivel),
                    color_relleno(c.tramo, c.atenuado),
                    tema,
                    Carga::default(),
                )?;
            }

            // El resalte: sobre una opción, o a medio camino entre dos.
            let resalte = match aspecto.resalte {
                Some(ResalteMenu::Fila(i)) => match (menu.opcion_elegible(i), filas.get(i)) {
                    (Some(_), Some(Some(f))) => Some((y0 + f.start, 1.0)),
                    _ => None,
                },
                Some(ResalteMenu::Posicion { arriba, opacidad }) => Some((arriba, opacidad)),
                None => None,
            };
            if let Some((arriba, opacidad)) = resalte
                && opacidad > 0.0
            {
                let color = mezclar(colores.hover, colores.pulsado, aspecto.pulsado);
                let pincel = rt.CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        a: color.a * opacidad.min(1.0),
                        ..color
                    },
                    None,
                )?;
                rt.FillRoundedRectangle(
                    &redondeado(
                        izquierda,
                        arriba,
                        izquierda + contenido,
                        arriba + px(ALTO_OPCION),
                        px(RADIO_OPCION),
                    ),
                    &pincel,
                );
            }

            for &y in &separadores {
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: izquierda + px(MARGEN_SEPARADOR),
                        top: y0 + y,
                        right: izquierda + contenido - px(MARGEN_SEPARADOR),
                        bottom: y0 + y + linea,
                    },
                    &separador,
                );
            }

            let mut titulo = titulos.iter();
            for (e, t) in menu.elementos.iter().zip(&textos) {
                if let (Elemento::Titulo(_), Some(t)) = (e, t)
                    && let Some(&(arriba, alto)) = titulo.next()
                {
                    escribir(
                        rt,
                        t,
                        izquierda + px(RELLENO_OPCION),
                        y0 + arriba,
                        alto,
                        &suave,
                    );
                }
            }
            for (i, (((e, fila), t), d)) in menu
                .elementos
                .iter()
                .zip(&filas)
                .zip(&textos)
                .zip(&derechas)
                .enumerate()
            {
                let (Elemento::Opcion(o), Some(fila), Some(t)) = (e, fila, t) else {
                    continue;
                };
                let arriba = y0 + fila.start;
                let alto_fila = fila.end - fila.start;
                let pincel = if o.habilitada { &texto } else { &suave };
                let icono = px(ICONO_OPCION);
                let x = izquierda + px(RELLENO_OPCION);
                let y_icono = arriba + ((alto_fila - icono) / 2.0).round();
                if o.marcada {
                    self.trazos(rt, &[MARCA], x, y_icono, icono, TRAZO_MARCA, pincel)?;
                } else if let IconoMenu::Dispositivo(tipo) = o.icono {
                    self.icono_dispositivo(rt, x, y_icono, icono, tipo, pincel)?;
                } else if let IconoMenu::Salida(tipo) = o.icono {
                    self.icono_salida(rt, x, y_icono, icono, tipo, pincel, TRAZO_MENU)?;
                } else {
                    let grados = match aspecto.giro {
                        Some((j, g)) if j == i => g,
                        _ => 0.0,
                    };
                    let t = trazados(o.icono);
                    self.trazos_girados(rt, t, x, y_icono, icono, TRAZO_MENU, pincel, grados)?;
                }
                let x_texto = x + icono + px(SEPARACION_ICONO_OPCION);
                escribir(rt, t, x_texto, arriba, alto_fila, pincel);
                let derecha = izquierda + contenido - px(RELLENO_OPCION);
                let a_medias = aspecto.interruptores.iter().find(|(j, _)| *j == i);
                let d = match (d, a_medias) {
                    (Derecha::Interruptor(_), Some(&(_, p))) => &Derecha::Interruptor(p),
                    _ => d,
                };
                self.pintar_derecha(rt, d, derecha, arriba, alto_fila, s, &colores)?;
            }
            Ok(())
        })?;
        let (_, y0) = caja_superficie.unwrap_or_default();
        let filas = filas
            .into_iter()
            .map(|f| f.map(|f| (y0 + f.start) as i32..(y0 + f.end) as i32))
            .collect();
        Ok(MenuDibujado {
            imagen: emergente.imagen,
            caja: emergente.caja,
            filas,
        })
    }

    /// Prepara lo que va a la derecha de la opción `o`.
    fn derecha_opcion(&self, o: &crate::menu::Opcion, s: f32) -> Result<Derecha> {
        if let Some(encendido) = o.interruptor {
            return Ok(Derecha::Interruptor(if encendido { 1.0 } else { 0.0 }));
        }
        let Some(submenu) = &o.submenu else {
            return Ok(Derecha::Nada);
        };
        // Un submenú que nunca está vacío (Opciones) solo lleva la flecha.
        if o.vacia.is_empty() {
            return Ok(Derecha::Flecha);
        }
        let cuantas = submenu
            .elementos
            .iter()
            .filter(|e| matches!(e, Elemento::Opcion(_)))
            .count();
        if cuantas == 0 {
            let texto = self.texto(o.vacia, TEXTO_OPCION * s, DWRITE_FONT_WEIGHT_NORMAL)?;
            return Ok(Derecha::Vacia(texto));
        }
        let texto = self.texto(
            &cuantas.to_string(),
            TEXTO_CONTADOR * s,
            DWRITE_FONT_WEIGHT_NORMAL,
        )?;
        Ok(Derecha::Contador(texto))
    }

    /// Pinta lo de la derecha de una opción con su borde derecho en `derecha`, centrado en
    /// la fila que empieza en `arriba` y mide `alto`.
    #[allow(clippy::too_many_arguments)]
    fn pintar_derecha(
        &self,
        rt: &ID2D1RenderTarget,
        d: &Derecha,
        derecha: f32,
        arriba: f32,
        alto: f32,
        s: f32,
        colores: &Paleta,
    ) -> Result<()> {
        let px = |dip: f32| (dip * s).round();
        unsafe {
            let suave = rt.CreateSolidColorBrush(&colores.suave, None)?;
            match d {
                Derecha::Nada => {}
                Derecha::Flecha => {
                    let flecha = px(FLECHA_SUBMENU);
                    let x = derecha - flecha;
                    let y = arriba + ((alto - flecha) / 2.0).round();
                    self.trazos(rt, &[FLECHA], x, y, flecha, TRAZO_FLECHA, &suave)?;
                }
                Derecha::Vacia(texto) => {
                    escribir(
                        rt,
                        texto,
                        derecha - texto.ancho.ceil(),
                        arriba,
                        alto,
                        &suave,
                    );
                }
                Derecha::Contador(numero) => {
                    let flecha = px(FLECHA_SUBMENU);
                    let x = derecha - flecha;
                    let y = arriba + ((alto - flecha) / 2.0).round();
                    self.trazos(rt, &[FLECHA], x, y, flecha, TRAZO_FLECHA, &suave)?;
                    let alto_c = px(ALTO_CONTADOR);
                    let ancho_c = (numero.ancho.ceil() + 2.0 * px(RELLENO_CONTADOR)).max(alto_c);
                    let fin = x - px(4.0);
                    let y_c = arriba + ((alto - alto_c) / 2.0).round();
                    let fondo = rt.CreateSolidColorBrush(&colores.hover, None)?;
                    rt.FillRoundedRectangle(
                        &redondeado(fin - ancho_c, y_c, fin, y_c + alto_c, alto_c / 2.0),
                        &fondo,
                    );
                    let texto = rt.CreateSolidColorBrush(&colores.texto, None)?;
                    let x_n = fin - ancho_c + ((ancho_c - numero.ancho) / 2.0).round();
                    escribir(rt, numero, x_n, y_c, alto_c, &texto);
                }
                Derecha::Interruptor(progreso) => {
                    let (ancho_i, alto_i) = (px(ANCHO_INTERRUPTOR), px(ALTO_INTERRUPTOR));
                    let x = derecha - ancho_i;
                    let y = arriba + ((alto - alto_i) / 2.0).round();
                    pintar_interruptor(
                        rt,
                        x,
                        y,
                        ancho_i,
                        alto_i,
                        px(BOLITA_INTERRUPTOR),
                        *progreso,
                        colores,
                    )?;
                }
            }
        }
        Ok(())
    }

    /// Superficie común de `ancho`×`alto` px (fondo, borde y radio del tema) con su sombra
    /// alrededor. `contenido` dibuja encima con la esquina de la superficie en (x0, y0).
    pub(super) fn superficie(
        &self,
        ancho: f32,
        alto: f32,
        s: f32,
        colores: &Paleta,
        contenido: impl FnOnce(&ID2D1RenderTarget, f32, f32) -> Result<()>,
    ) -> Result<Emergente> {
        // El difuminado de CSS es una gaussiana de desviación la mitad del radio; se deja
        // hueco hasta 3 desviaciones de la sombra lejana para que se apague antes del borde.
        let sigma_lejana = SOMBRA_LEJANA.1 * s / 2.0;
        let hueco = (3.0 * sigma_lejana).ceil();
        let desplazamiento = (SOMBRA_LEJANA.0 * s).round();
        let x0 = hueco;
        let y0 = (hueco - desplazamiento).max(0.0);
        let ancho_total = (x0 + ancho + hueco) as u32;
        let alto_total = (y0 + alto + desplazamiento + hueco) as u32;
        let radio = RADIO_SUPERFICIE * s;
        let borde = grosor_borde(s);
        let superficie = if self.acrilico.get() {
            D2D1_COLOR_F {
                a: colores.acrilico,
                ..colores.superficie
            }
        } else {
            colores.superficie
        };
        let mut imagen = self.pintar(ancho_total, alto_total, |rt| unsafe {
            let fondo = rt.CreateSolidColorBrush(&superficie, None)?;
            let linea = rt.CreateSolidColorBrush(&colores.borde, None)?;
            let caja = redondeado(x0, y0, x0 + ancho, y0 + alto, radio);
            rt.FillRoundedRectangle(&caja, &fondo);
            let mitad = borde / 2.0;
            rt.DrawRoundedRectangle(
                &redondeado(
                    x0 + mitad,
                    y0 + mitad,
                    x0 + ancho - mitad,
                    y0 + alto - mitad,
                    radio - mitad,
                ),
                &linea,
                borde,
                None,
            );
            if let Some(filo) = colores.filo {
                let pincel = rt.CreateSolidColorBrush(&filo, None)?;
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: x0 + radio,
                        top: y0 + borde,
                        right: x0 + ancho - radio,
                        bottom: y0 + 2.0 * borde,
                    },
                    &pincel,
                );
            }
            contenido(rt, x0, y0)
        })?;
        let caja = Caja {
            x: x0 as i32,
            y: y0 as i32,
            ancho: ancho as i32,
            alto: alto as i32,
        };
        let sombra = self.sombra(ancho_total, alto_total, caja, radio, s, colores.sombra);
        poner_sombra(&mut imagen, &sombra);
        Ok(Emergente { imagen, caja })
    }

    /// Icono de Dispositivo (el de la barra) en el color de `pincel`, centrado sobre la
    /// columna de iconos de `lado` px aunque sea más ancho (los mandos), para que los
    /// textos de las opciones sigan alineados.
    fn icono_dispositivo(
        &self,
        rt: &ID2D1RenderTarget,
        x: f32,
        y: f32,
        lado: f32,
        tipo: TipoDispositivo,
        pincel: &ID2D1SolidColorBrush,
    ) -> Result<()> {
        let trazo = self.trazo_redondeado()?;
        let x = (x - (ancho_icono(lado, tipo) - lado) / 2.0).round();
        self.icono(rt, x, y, lado, tipo, pincel, &trazo)
    }

    /// Dibuja los `trazados` SVG (rejilla de 24) en un cuadrado de `lado` px con la esquina
    /// en (x, y), con un trazo de `grosor` unidades de la rejilla.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn trazos(
        &self,
        rt: &ID2D1RenderTarget,
        trazados: &[&str],
        x: f32,
        y: f32,
        lado: f32,
        grosor: f32,
        pincel: &ID2D1SolidColorBrush,
    ) -> Result<()> {
        self.trazos_girados(rt, trazados, x, y, lado, grosor, pincel, 0.0)
    }

    /// Como [`Pintor::trazos`], girados `grados` alrededor del centro del cuadrado.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn trazos_girados(
        &self,
        rt: &ID2D1RenderTarget,
        trazados: &[&str],
        x: f32,
        y: f32,
        lado: f32,
        grosor: f32,
        pincel: &ID2D1SolidColorBrush,
        grados: f32,
    ) -> Result<()> {
        let trazo = self.trazo_redondeado()?;
        unsafe {
            let base = transformacion_actual(rt);
            let giro = if grados == 0.0 {
                Matrix3x2::identity()
            } else {
                Matrix3x2::rotation_around(grados, punto(x + lado / 2.0, y + lado / 2.0))
            };
            rt.SetTransform(&(transformacion(x, y, lado / UNIDADES_ICONO) * giro * base));
            for d in trazados {
                let geometria = self.trazado_svg(d)?;
                rt.DrawGeometry(&geometria, pincel, grosor, &trazo);
            }
            rt.SetTransform(&base);
        }
        Ok(())
    }

    /// Geometría de un trazado SVG (`d`) con las órdenes M, L, H, V, C, A y Z, en
    /// absoluto o relativo. Las figuras quedan huecas (para trazar, no rellenar).
    fn trazado_svg(&self, d: &str) -> Result<ID2D1PathGeometry> {
        let invalido = || {
            Error::new(
                windows::Win32::Foundation::E_INVALIDARG,
                format!("trazado SVG: {d}"),
            )
        };
        let piezas = piezas_svg(d).ok_or_else(invalido)?;
        unsafe {
            let geometria = self.d2d.CreatePathGeometry()?;
            let sink = geometria.Open()?;
            let (mut x, mut y) = (0.0f32, 0.0f32);
            let (mut inicio_x, mut inicio_y) = (0.0, 0.0);
            let mut abierta = false;
            let mut i = 0;
            let mut orden = ' ';
            while i < piezas.len() {
                if let PiezaSvg::Orden(o) = piezas[i] {
                    orden = o;
                    i += 1;
                }
                let relativa = orden.is_ascii_lowercase();
                let mut numeros = |n: usize| -> Option<Vec<f32>> {
                    let v: Option<Vec<f32>> = piezas
                        .get(i..i + n)?
                        .iter()
                        .map(|f| match f {
                            PiezaSvg::Numero(v) => Some(*v),
                            PiezaSvg::Orden(_) => None,
                        })
                        .collect();
                    i += n;
                    v
                };
                let (bx, by) = if relativa { (x, y) } else { (0.0, 0.0) };
                match orden.to_ascii_uppercase() {
                    'M' => {
                        let v = numeros(2).ok_or_else(invalido)?;
                        if abierta {
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        }
                        (x, y) = (bx + v[0], by + v[1]);
                        (inicio_x, inicio_y) = (x, y);
                        sink.BeginFigure(punto(x, y), D2D1_FIGURE_BEGIN_HOLLOW);
                        abierta = true;
                        // Los pares que siguen a una M son líneas.
                        orden = if relativa { 'l' } else { 'L' };
                    }
                    'L' => {
                        let v = numeros(2).ok_or_else(invalido)?;
                        (x, y) = (bx + v[0], by + v[1]);
                        sink.AddLine(punto(x, y));
                    }
                    'H' => {
                        let v = numeros(1).ok_or_else(invalido)?;
                        x = bx + v[0];
                        sink.AddLine(punto(x, y));
                    }
                    'V' => {
                        let v = numeros(1).ok_or_else(invalido)?;
                        y = by + v[0];
                        sink.AddLine(punto(x, y));
                    }
                    'C' => {
                        let v = numeros(6).ok_or_else(invalido)?;
                        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                            point1: punto(bx + v[0], by + v[1]),
                            point2: punto(bx + v[2], by + v[3]),
                            point3: punto(bx + v[4], by + v[5]),
                        });
                        (x, y) = (bx + v[4], by + v[5]);
                    }
                    'A' => {
                        let v = numeros(7).ok_or_else(invalido)?;
                        (x, y) = (bx + v[5], by + v[6]);
                        sink.AddArc(&D2D1_ARC_SEGMENT {
                            point: punto(x, y),
                            size: D2D_SIZE_F {
                                width: v[0],
                                height: v[1],
                            },
                            rotationAngle: v[2],
                            arcSize: if v[3] != 0.0 {
                                D2D1_ARC_SIZE_LARGE
                            } else {
                                D2D1_ARC_SIZE_SMALL
                            },
                            sweepDirection: if v[4] != 0.0 {
                                D2D1_SWEEP_DIRECTION_CLOCKWISE
                            } else {
                                D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
                            },
                        });
                    }
                    'Z' => {
                        if abierta {
                            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                            abierta = false;
                        }
                        (x, y) = (inicio_x, inicio_y);
                    }
                    _ => return Err(invalido()),
                }
            }
            if abierta {
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            sink.Close()?;
            Ok(geometria)
        }
    }
}

/// Cómo se ve un menú en un momento de sus animaciones.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AspectoMenu {
    pub resalte: Option<ResalteMenu>,
    /// Interruptores a medio cambiar: (opción, de 0 apagado a 1 encendido).
    pub interruptores: Vec<(usize, f32)>,
    /// Icono de una opción girando: (opción, grados).
    pub giro: Option<(usize, f32)>,
    /// Cuánto se ve pulsada la opción resaltada (0–1, E6).
    pub pulsado: f32,
}

/// Dónde está el fondo de la opción resaltada.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ResalteMenu {
    /// Sobre la opción `i`.
    Fila(usize),
    /// Con su borde de arriba en la fila `arriba` de la imagen y a esa opacidad (0–1).
    Posicion { arriba: f32, opacidad: f32 },
}

/// Radio de la superficie de las emergentes, en px a la `escala` dada.
pub fn radio_superficie(escala: f32) -> f32 {
    RADIO_SUPERFICIE * escala
}

/// Color (RGB 0–1) de la superficie de las emergentes en un tema, opaca.
pub fn color_superficie(tema: Tema) -> [f32; 3] {
    let c = paleta(tema).superficie;
    [c.r, c.g, c.b]
}

/// Lo que va a la derecha de una opción del menú.
enum Derecha {
    Nada,
    /// Submenú sin contador: solo la flecha.
    Flecha,
    /// Interruptor, de 0 (apagado) a 1 (encendido).
    Interruptor(f32),
    /// Submenú con opciones: cuántas hay (en una píldora) y la flecha.
    Contador(Texto),
    /// Submenú vacío: "Ninguno".
    Vacia(Texto),
}

impl Derecha {
    /// Ancho en píxeles a la `escala` dada.
    fn ancho(&self, s: f32) -> f32 {
        let px = |dip: f32| (dip * s).round();
        match self {
            Derecha::Nada => 0.0,
            Derecha::Flecha => px(FLECHA_SUBMENU),
            Derecha::Interruptor(_) => px(ANCHO_INTERRUPTOR),
            Derecha::Contador(n) => {
                px(FLECHA_SUBMENU)
                    + px(4.0)
                    + (n.ancho.ceil() + 2.0 * px(RELLENO_CONTADOR)).max(px(ALTO_CONTADOR))
            }
            Derecha::Vacia(t) => t.ancho.ceil(),
        }
    }
}

/// Mezcla de dos colores: `a` con `t` = 0, `b` con `t` = 1.
pub(super) fn mezclar(a: D2D1_COLOR_F, b: D2D1_COLOR_F, t: f32) -> D2D1_COLOR_F {
    let t = t.clamp(0.0, 1.0);
    D2D1_COLOR_F {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

/// Interruptor con la esquina en (x, y): fondo redondeado y bolita. `progreso` va de 0
/// (apagado: fondo tenue, bolita a la izquierda) a 1 (encendido: fondo naranja, bolita
/// blanca a la derecha).
#[allow(clippy::too_many_arguments)]
fn pintar_interruptor(
    rt: &ID2D1RenderTarget,
    x: f32,
    y: f32,
    ancho: f32,
    alto: f32,
    bolita: f32,
    progreso: f32,
    colores: &Paleta,
) -> Result<()> {
    let apagado = D2D1_COLOR_F {
        a: OPACIDAD_FONDO_APAGADO,
        ..colores.texto
    };
    let fondo = mezclar(apagado, super::rgb(super::ZUMO), progreso);
    let bolita_apagada = D2D1_COLOR_F {
        a: OPACIDAD_BOLITA_APAGADA,
        ..colores.texto
    };
    let color_bolita = mezclar(bolita_apagada, super::rgb(0xFFFFFF), progreso);
    let margen = ((alto - bolita) / 2.0).round();
    let cx = x + margen + bolita / 2.0 + (ancho - 2.0 * margen - bolita) * progreso.clamp(0.0, 1.0);
    unsafe {
        let pincel = rt.CreateSolidColorBrush(&fondo, None)?;
        rt.FillRoundedRectangle(&redondeado(x, y, x + ancho, y + alto, alto / 2.0), &pincel);
        let pincel = rt.CreateSolidColorBrush(&color_bolita, None)?;
        rt.FillEllipse(
            &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                point: punto(cx, y + alto / 2.0),
                radiusX: bolita / 2.0,
                radiusY: bolita / 2.0,
            },
            &pincel,
        );
    }
    Ok(())
}

enum PiezaSvg {
    Orden(char),
    Numero(f32),
}

/// Trocea un trazado SVG en órdenes y números ("1.6-2.1", ".5" y "-.5" incluidos).
fn piezas_svg(d: &str) -> Option<Vec<PiezaSvg>> {
    let mut piezas = Vec::new();
    let mut numero = String::new();
    let cerrar = |numero: &mut String, piezas: &mut Vec<PiezaSvg>| -> Option<()> {
        if !numero.is_empty() {
            piezas.push(PiezaSvg::Numero(numero.parse().ok()?));
            numero.clear();
        }
        Some(())
    };
    for c in d.chars() {
        match c {
            'M' | 'm' | 'L' | 'l' | 'H' | 'h' | 'V' | 'v' | 'C' | 'c' | 'A' | 'a' | 'Z' | 'z' => {
                cerrar(&mut numero, &mut piezas)?;
                piezas.push(PiezaSvg::Orden(c));
            }
            '-' => {
                cerrar(&mut numero, &mut piezas)?;
                numero.push(c);
            }
            '.' if numero.contains('.') => {
                cerrar(&mut numero, &mut piezas)?;
                numero.push(c);
            }
            '0'..='9' | '.' => numero.push(c),
            ' ' | ',' => cerrar(&mut numero, &mut piezas)?,
            _ => return None,
        }
    }
    cerrar(&mut numero, &mut piezas)?;
    Some(piezas)
}

/// Escribe `texto` con su caja de línea centrada en vertical en la franja que empieza en
/// `y` y mide `alto`, empezando en la columna `x`.
pub(super) fn escribir(
    rt: &ID2D1RenderTarget,
    texto: &Texto,
    x: f32,
    y: f32,
    alto: f32,
    pincel: &ID2D1SolidColorBrush,
) {
    let origen = punto(x.round(), (y + (alto - texto.alto) / 2.0).round());
    unsafe { rt.DrawTextLayout(origen, &texto.layout, pincel, D2D1_DRAW_TEXT_OPTIONS_NONE) };
}

/// Grosor en píxeles de una línea de 1 DIP: nunca menos de un píxel entero.
pub(super) fn grosor_borde(s: f32) -> f32 {
    s.round().max(1.0)
}

/// Ancho y alto en píxeles de una Pila de `ancho` DIP.
fn medidas_pila(ancho: f32, s: f32) -> (f32, f32) {
    let ancho = (ancho * s).round();
    (ancho, ancho * UNIDADES_PILA.1 / UNIDADES_PILA.0)
}

/// Pone debajo de lo ya pintado la sombra negra `sombra` (opacidad 0–1 por píxel).
fn poner_sombra(imagen: &mut Imagen, sombra: &[f32]) {
    for (pixel, &sombra) in imagen.pixeles.as_chunks_mut::<4>().0.iter_mut().zip(sombra) {
        let a = pixel[3] as f32 / 255.0;
        // Lo pintado (premultiplicado) por encima de la sombra negra.
        pixel[3] = ((a + sombra * (1.0 - a)) * 255.0).round().min(255.0) as u8;
    }
}

/// Opacidad por píxel de las dos sombras de una superficie con la forma de `caja`
/// (esquinas de `radio` px) en una imagen de `ancho`×`alto`, con las `opacidades` cercana
/// y lejana.
pub(super) fn calcular_sombra(
    ancho: u32,
    alto: u32,
    caja: Caja,
    radio: f32,
    s: f32,
    opacidades: (f32, f32),
) -> Vec<f32> {
    let capa = |(y, difuminado): (f32, f32)| {
        let desplazada = Caja {
            y: caja.y + (y * s).round() as i32,
            ..caja
        };
        mascara_difuminada(
            ancho as usize,
            alto as usize,
            desplazada,
            radio,
            difuminado * s / 2.0,
        )
    };
    let cercana = capa(SOMBRA_CERCANA);
    let lejana = capa(SOMBRA_LEJANA);
    // Bajo la superficie no hay sombra: así una superficie translúcida (acrílico) no se
    // oscurece.
    let forma = mascara_difuminada(ancho as usize, alto as usize, caja, radio, 0.0);
    cercana
        .iter()
        .zip(&lejana)
        .zip(&forma)
        .map(|((c, l), f)| {
            let (c, l) = (c * opacidades.0, l * opacidades.1);
            (c + l * (1.0 - c)) * (1.0 - f)
        })
        .collect()
}

/// Máscara de la forma de `caja` (esquinas de `radio` px), difuminada con una gaussiana
/// de desviación `sigma` px.
fn mascara_difuminada(ancho: usize, alto: usize, caja: Caja, radio: f32, sigma: f32) -> Vec<f32> {
    // Máscara de la forma, con un píxel de suavizado en el borde.
    let mut mascara = vec![0f32; ancho * alto];
    let (x0, y0) = (caja.x as f32, caja.y as f32);
    let (x1, y1) = (x0 + caja.ancho as f32, y0 + caja.alto as f32);
    for y in 0..alto {
        for x in 0..ancho {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            // Distancia con signo a un rectángulo redondeado.
            let qx = (px - (x0 + x1) / 2.0).abs() - ((x1 - x0) / 2.0 - radio);
            let qy = (py - (y0 + y1) / 2.0).abs() - ((y1 - y0) / 2.0 - radio);
            let fuera = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
            let distancia = fuera + qx.max(qy).min(0.0) - radio;
            mascara[y * ancho + x] = (0.5 - distancia).clamp(0.0, 1.0);
        }
    }
    // Gaussiana aproximada con tres pasadas de caja en cada eje (sin desviación, la forma
    // tal cual).
    if sigma <= 0.0 {
        return mascara;
    }
    for radio_caja in radios_de_caja(sigma) {
        desenfocar_filas(&mut mascara, ancho, alto, radio_caja);
        trasponer(&mut mascara, ancho, alto);
        desenfocar_filas(&mut mascara, alto, ancho, radio_caja);
        trasponer(&mut mascara, alto, ancho);
    }
    mascara
}

/// Radios de las tres cajas que aproximan una gaussiana de desviación `sigma`.
fn radios_de_caja(sigma: f32) -> [usize; 3] {
    let ideal = (12.0 * sigma * sigma / 3.0 + 1.0).sqrt();
    let r = (((ideal - 1.0) / 2.0).round() as usize).max(1);
    [r; 3]
}

fn desenfocar_filas(datos: &mut [f32], ancho: usize, alto: usize, r: usize) {
    let mut fila = vec![0f32; ancho];
    let ventana = (2 * r + 1) as f32;
    for y in 0..alto {
        let original = &datos[y * ancho..(y + 1) * ancho];
        let valor = |i: isize| -> f32 {
            if i < 0 || i >= ancho as isize {
                0.0
            } else {
                original[i as usize]
            }
        };
        let mut suma: f32 = (-(r as isize)..=r as isize).map(valor).sum();
        for (x, celda) in fila.iter_mut().enumerate() {
            *celda = suma / ventana;
            let x = x as isize;
            suma += valor(x + r as isize + 1) - valor(x - r as isize);
        }
        datos[y * ancho..(y + 1) * ancho].copy_from_slice(&fila);
    }
}

fn trasponer(datos: &mut Vec<f32>, ancho: usize, alto: usize) {
    let mut t = vec![0f32; datos.len()];
    for y in 0..alto {
        for x in 0..ancho {
            t[x * alto + y] = datos[y * ancho + x];
        }
    }
    *datos = t;
}
