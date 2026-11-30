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
    Imagen, Pintor, Tema, Texto, UNIDADES_ICONO, UNIDADES_PILA, color_relleno, punto, redondeado,
    rgba, transformacion,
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
/// Sombra `0 8px 24px`: desplazamiento hacia abajo y difuminado.
const SOMBRA_Y: f32 = 8.0;
const SOMBRA_DIFUMINADO: f32 = 24.0;

/// Ficha: relleno (arriba, derecha, abajo, izquierda) y separación entre sus dos líneas.
pub(super) const RELLENO_FICHA: (f32, f32, f32, f32) = (10.0, 14.0, 11.0, 12.0);
const SEPARACION_LINEAS_FICHA: f32 = 6.0;
const ICONO_FICHA: f32 = 14.0;
const NOMBRE_FICHA: f32 = 12.0;
const PILA_FICHA: f32 = 40.0;
const NIVEL_FICHA: f32 = 18.0;
const JARRA_FICHA: f32 = 16.0;
const TEXTO_JARRA: f32 = 13.0;

/// Menú.
const ANCHO_MINIMO_MENU: f32 = 236.0;
const RELLENO_MENU: f32 = 4.0;
const ALTO_OPCION: f32 = 32.0;
const RELLENO_OPCION: f32 = 10.0;
const ICONO_OPCION: f32 = 16.0;
const SEPARACION_ICONO_OPCION: f32 = 10.0;
const TEXTO_OPCION: f32 = 13.0;
const FLECHA_SUBMENU: f32 = 14.0;
const RADIO_OPCION: f32 = 4.0;
/// Cabecera: relleno (arriba, lados, abajo), separaciones, Pila pequeña y Nivel.
const RELLENO_CABECERA: (f32, f32, f32) = (8.0, 10.0, 9.0);
const SEPARACION_CABECERA: f32 = 8.0;
const PILA_CABECERA: f32 = 22.0;
const NIVEL_CABECERA: f32 = 12.0;
/// Separador: margen lateral y hueco encima y debajo.
const MARGEN_SEPARADOR: f32 = 6.0;
const HUECO_SEPARADOR: f32 = 4.0;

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
    pub(super) separador: D2D1_COLOR_F,
    /// Opacidad de la sombra negra.
    pub(super) sombra: f32,
}

pub(super) fn paleta(tema: Tema) -> Paleta {
    match tema {
        Tema::Oscuro => Paleta {
            superficie: rgba(0x2B2B2B, 1.0),
            borde: rgba(0xFFFFFF, 0.09),
            texto: rgba(0xF5F5F5, 1.0),
            suave: rgba(0xB4B4B4, 1.0),
            hover: rgba(0xFFFFFF, 0.07),
            separador: rgba(0xFFFFFF, 0.09),
            sombra: 0.45,
        },
        Tema::Claro => Paleta {
            superficie: rgba(0xFFFFFF, 1.0),
            borde: rgba(0x000000, 0.09),
            texto: rgba(0x1A1A1A, 1.0),
            suave: rgba(0x5C5C5C, 1.0),
            hover: rgba(0x000000, 0.05),
            separador: rgba(0x000000, 0.08),
            sombra: 0.16,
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
                    &format!("{} %", indicador.nivel),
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
                let ancho_1 = icono + (6.0 * s).round() + nombre.ancho.ceil();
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
                        x + icono + (6.0 * s).round(),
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
                        indicador.nivel,
                        color_relleno(indicador.tramo, indicador.atenuado),
                        tema,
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
                Elemento::Separador => Ok(None),
            })
            .collect::<Result<Vec<_>>>()?;
        let cabecera = match &menu.cabecera {
            Some(c) => Some((
                c,
                self.texto(&c.nombre, TEXTO_OPCION * s, DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
                self.texto(
                    &format!("{} %", c.nivel),
                    NIVEL_CABECERA * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                )?,
            )),
            None => None,
        };
        let (ancho_pila, alto_pila) = medidas_pila(PILA_CABECERA, s);
        let mut contenido = px(ANCHO_MINIMO_MENU) - 2.0 * (borde + relleno);
        for (e, t) in menu.elementos.iter().zip(&textos) {
            if let (Elemento::Opcion(o), Some(t)) = (e, t) {
                let flecha = if o.submenu.is_some() {
                    px(SEPARACION_ICONO_OPCION) + px(FLECHA_SUBMENU)
                } else {
                    0.0
                };
                let ancho = 2.0 * px(RELLENO_OPCION)
                    + px(ICONO_OPCION)
                    + px(SEPARACION_ICONO_OPCION)
                    + t.ancho.ceil()
                    + flecha;
                contenido = contenido.max(ancho);
            }
        }
        if let Some((_, nombre, nivel)) = &cabecera {
            let ancho = 2.0 * px(RELLENO_CABECERA.1)
                + px(ICONO_OPCION)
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
        for e in &menu.elementos {
            match e {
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
            let hover = rt.CreateSolidColorBrush(&colores.hover, None)?;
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
                x += icono + px(SEPARACION_CABECERA);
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
                    c.nivel,
                    color_relleno(c.tramo, c.atenuado),
                    tema,
                )?;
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

            for (i, ((e, fila), t)) in menu.elementos.iter().zip(&filas).zip(&textos).enumerate() {
                let (Elemento::Opcion(o), Some(fila), Some(t)) = (e, fila, t) else {
                    continue;
                };
                let arriba = y0 + fila.start;
                let alto_fila = fila.end - fila.start;
                if resaltada == Some(i) && o.habilitada {
                    rt.FillRoundedRectangle(
                        &redondeado(
                            izquierda,
                            arriba,
                            izquierda + contenido,
                            arriba + alto_fila,
                            px(RADIO_OPCION),
                        ),
                        &hover,
                    );
                }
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
                    self.trazos(rt, trazados(o.icono), x, y_icono, icono, TRAZO_MENU, pincel)?;
                }
                let x_texto = x + icono + px(SEPARACION_ICONO_OPCION);
                escribir(rt, t, x_texto, arriba, alto_fila, pincel);
                if o.submenu.is_some() {
                    let flecha = px(FLECHA_SUBMENU);
                    let x = izquierda + contenido - px(RELLENO_OPCION) - flecha;
                    let y = arriba + ((alto_fila - flecha) / 2.0).round();
                    self.trazos(rt, &[FLECHA], x, y, flecha, TRAZO_FLECHA, &suave)?;
                }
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
        // hueco hasta 3 desviaciones para que la sombra se apague antes del borde.
        let sigma = SOMBRA_DIFUMINADO * s / 2.0;
        let hueco = (3.0 * sigma).ceil();
        let desplazamiento = (SOMBRA_Y * s).round();
        let x0 = hueco;
        let y0 = (hueco - desplazamiento).max(0.0);
        let ancho_total = (x0 + ancho + hueco) as u32;
        let alto_total = (y0 + alto + desplazamiento + hueco) as u32;
        let radio = RADIO_SUPERFICIE * s;
        let borde = grosor_borde(s);
        let mut imagen = self.pintar(ancho_total, alto_total, |rt| unsafe {
            let fondo = rt.CreateSolidColorBrush(&colores.superficie, None)?;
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
            contenido(rt, x0, y0)
        })?;
        let caja = Caja {
            x: x0 as i32,
            y: y0 as i32,
            ancho: ancho as i32,
            alto: alto as i32,
        };
        poner_sombra(
            &mut imagen,
            Caja {
                y: caja.y + desplazamiento as i32,
                ..caja
            },
            radio,
            sigma,
            colores.sombra,
        );
        Ok(Emergente { imagen, caja })
    }

    /// Icono de Dispositivo (el de la barra) en el color de `pincel`.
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
        let trazo = self.trazo_redondeado()?;
        unsafe {
            rt.SetTransform(&transformacion(x, y, lado / UNIDADES_ICONO));
            for d in trazados {
                let geometria = self.trazado_svg(d)?;
                rt.DrawGeometry(&geometria, pincel, grosor, &trazo);
            }
            rt.SetTransform(&Matrix3x2::identity());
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

/// Pone debajo de lo ya pintado una sombra negra con la forma de `caja` (esquinas de
/// `radio` px), difuminada con una gaussiana de desviación `sigma` px y opacidad `opacidad`.
fn poner_sombra(imagen: &mut Imagen, caja: Caja, radio: f32, sigma: f32, opacidad: f32) {
    let (ancho, alto) = (imagen.ancho as usize, imagen.alto as usize);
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
    // Gaussiana aproximada con tres pasadas de caja en cada eje.
    for radio_caja in radios_de_caja(sigma) {
        desenfocar_filas(&mut mascara, ancho, alto, radio_caja);
        trasponer(&mut mascara, ancho, alto);
        desenfocar_filas(&mut mascara, alto, ancho, radio_caja);
        trasponer(&mut mascara, alto, ancho);
    }
    for (pixel, m) in imagen
        .pixeles
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(mascara)
    {
        let sombra = m * opacidad;
        let a = pixel[3] as f32 / 255.0;
        // Lo pintado (premultiplicado) por encima de la sombra negra.
        pixel[3] = ((a + sombra * (1.0 - a)) * 255.0).round().min(255.0) as u8;
    }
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
