//! Dibujo de la ficha de un Dispositivo (clic izquierdo sobre su Indicador), variante B
//! "Completa" de los mockups del 01/12/2026: cabecera con nombre y estado, Pila grande y
//! Nivel, gráfica del Nivel con pestañas 24 h / 7 días, cuatro datos en tarjetas y, si el
//! origen sabe más (ratón VXE), una línea al pie.

use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW,
    D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN,
};
use windows::Win32::Graphics::Direct2D::{D2D1_ELLIPSE, ID2D1PathGeometry};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
};
use windows::core::Result;

use super::emergentes::{Caja, escribir, grosor_borde, paleta};
use super::{
    Carga, Pintor, Tema, UNIDADES_PILA, ancho_icono, color_relleno, punto, redondeado, rgb, rgba,
};
use crate::ficha::{Conexion, ModeloFicha, Vista};

// ---------- Medidas (DIP) ----------

const ANCHO: f32 = 340.0;
const RELLENO: f32 = 16.0;
const SEPARACION: f32 = 14.0;

const ICONO: f32 = 16.0;
const NOMBRE: f32 = 13.0;
const ESTADO: f32 = 11.5;
const PUNTO_ESTADO: f32 = 6.0;

const PILA: f32 = 56.0;
const NIVEL: f32 = 28.0;
const RESTANTE: f32 = 12.0;

const PESTANA: f32 = 11.5;
const RELLENO_PESTANA: (f32, f32) = (3.0, 10.0);
const RADIO_PESTANA: f32 = 5.0;
const MARGEN_PESTANAS: f32 = 2.0;

const ALTO_GRAFICA: f32 = 84.0;
const TRAZO_GRAFICA: f32 = 1.8;
const RADIO_CARGA: f32 = 3.0;
const ETIQUETA: f32 = 10.5;

const TARJETA_RELLENO: (f32, f32) = (9.0, 10.0);
const TARJETA_RADIO: f32 = 6.0;
const TARJETA_HUECO: f32 = 8.0;
const TARJETA_TITULO: f32 = 11.0;
const TARJETA_VALOR: f32 = 15.0;
const TARJETA_NOTA: f32 = 10.5;

const EXTRA: f32 = 11.5;
const RAYO: &str = "M13 3l0 7l6 0l-8 11l0 -7l-6 0l8 -11";

/// Puntos de estado: Conectado esmeralda, Dormido azul suave, desconectado gris.
const PUNTO_CONECTADO: u32 = 0x10B981;
const PUNTO_DORMIDO: u32 = 0x60A5FA;
const PUNTO_DESCONECTADO: u32 = 0x8C8C8C;

/// Cómo se ve la ficha en un momento de sus animaciones.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AspectoFicha {
    /// Periodo de la gráfica.
    pub vista: Vista,
    /// Pestaña bajo el ratón.
    pub resaltada: Option<Vista>,
    /// Dónde está el fondo de la pestaña elegida mientras se desliza: 0 sobre "24 h", 1
    /// sobre "7 días". Si no se da, sobre la de `vista`.
    pub pestana: Option<f32>,
}

/// La ficha dibujada, con dónde caen sus pestañas (px de la imagen).
#[derive(Debug, Clone)]
pub struct FichaDibujada {
    pub imagen: super::Imagen,
    pub caja: Caja,
    /// Pestañas "24 h" y "7 días".
    pub pestanas: [Caja; 2],
}

impl FichaDibujada {
    /// La pestaña bajo el punto (x, y) de la imagen.
    pub fn pestana_en(&self, x: i32, y: i32) -> Option<Vista> {
        let dentro = |c: &Caja| x >= c.x && x < c.x + c.ancho && y >= c.y && y < c.y + c.alto;
        if dentro(&self.pestanas[0]) {
            Some(Vista::Dia)
        } else if dentro(&self.pestanas[1]) {
            Some(Vista::Semana)
        } else {
            None
        }
    }

    /// Si el punto (x, y) de la imagen cae dentro de la superficie.
    pub fn dentro(&self, x: i32, y: i32) -> bool {
        let c = self.caja;
        x >= c.x && x < c.x + c.ancho && y >= c.y && y < c.y + c.alto
    }
}

impl Pintor {
    /// Dibuja la ficha del Dispositivo a la `escala` dada, con el `aspecto` de un momento.
    pub fn dibujar_ficha_dispositivo(
        &self,
        modelo: &ModeloFicha,
        aspecto: &AspectoFicha,
        tema: Tema,
        escala: f32,
    ) -> Result<FichaDibujada> {
        let s = escala;
        let px = |dip: f32| (dip * s).round();
        let colores = paleta(tema);
        let borde = grosor_borde(s);
        let ancho = px(ANCHO);
        let x_contenido = borde + px(RELLENO);
        let contenido = ancho - 2.0 * x_contenido;

        // Textos.
        let nombre = self.texto(&modelo.nombre, NOMBRE * s, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
        let estado = self.texto(&modelo.estado, ESTADO * s, DWRITE_FONT_WEIGHT_NORMAL)?;
        let nivel = self.texto(
            &format!("{}\u{202F}%", modelo.nivel),
            NIVEL * s,
            DWRITE_FONT_WEIGHT_BOLD,
        )?;
        let restante = self.texto(&modelo.restante, RESTANTE * s, DWRITE_FONT_WEIGHT_NORMAL)?;
        let titulo_grafica = self.texto("Nivel", PESTANA * s, DWRITE_FONT_WEIGHT_NORMAL)?;
        let pestanas = [("24 h", Vista::Dia), ("7 días", Vista::Semana)].map(|(texto, vista)| {
            let peso = if aspecto.vista == vista {
                DWRITE_FONT_WEIGHT_SEMI_BOLD
            } else {
                DWRITE_FONT_WEIGHT_NORMAL
            };
            self.texto(texto, PESTANA * s, peso)
        });
        let [pestana_dia, pestana_semana] = pestanas;
        let (pestana_dia, pestana_semana) = (pestana_dia?, pestana_semana?);
        let (desde, medio) = match aspecto.vista {
            Vista::Dia => ("hace 24 h", Some("hace 12 h")),
            Vista::Semana => ("hace 7 días", None),
        };
        let etiqueta_desde = self.texto(desde, ETIQUETA * s, DWRITE_FONT_WEIGHT_NORMAL)?;
        let etiqueta_medio = match medio {
            Some(m) => Some(self.texto(m, ETIQUETA * s, DWRITE_FONT_WEIGHT_NORMAL)?),
            None => None,
        };
        let etiqueta_ahora = self.texto("ahora", ETIQUETA * s, DWRITE_FONT_WEIGHT_NORMAL)?;
        let leyenda_hueco = self.texto("desconectado", ETIQUETA * s, DWRITE_FONT_WEIGHT_NORMAL)?;
        let leyenda_carga = self.texto("carga", ETIQUETA * s, DWRITE_FONT_WEIGHT_NORMAL)?;
        let tarjetas = modelo
            .datos
            .iter()
            .map(|d| {
                Ok((
                    self.texto(d.titulo, TARJETA_TITULO * s, DWRITE_FONT_WEIGHT_NORMAL)?,
                    self.texto(&d.valor, TARJETA_VALOR * s, DWRITE_FONT_WEIGHT_BOLD)?,
                    self.texto(&d.nota, TARJETA_NOTA * s, DWRITE_FONT_WEIGHT_NORMAL)?,
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        let extra = match &modelo.extra {
            Some(e) => Some(self.texto(e, EXTRA * s, DWRITE_FONT_WEIGHT_NORMAL)?),
            None => None,
        };

        // De arriba abajo, relativo a la superficie.
        let icono = px(ICONO);
        let mut y = x_contenido;
        let cabecera = y..y + icono.max(nombre.alto.round());
        y = cabecera.end + px(SEPARACION);
        let (ancho_pila, alto_pila) = (px(PILA), px(PILA) * UNIDADES_PILA.1 / UNIDADES_PILA.0);
        let alto_heroe = alto_pila.max(nivel.alto.round() + restante.alto.round());
        let heroe = y..y + alto_heroe;
        y = heroe.end + px(SEPARACION);
        let (relleno_v, relleno_h) = (px(RELLENO_PESTANA.0), px(RELLENO_PESTANA.1));
        let margen = px(MARGEN_PESTANAS);
        let alto_pestana = pestana_dia.alto.round() + 2.0 * relleno_v;
        let fila_pestanas = y..y + alto_pestana + 2.0 * margen;
        y = fila_pestanas.end + px(6.0);
        let grafica = y..y + px(ALTO_GRAFICA);
        y = grafica.end + px(6.0);
        let alto_etiqueta = etiqueta_ahora.alto.round();
        let etiquetas = y..y + alto_etiqueta;
        y = etiquetas.end + px(4.0);
        let leyenda = y..y + alto_etiqueta;
        y = leyenda.end + px(SEPARACION);
        let (tr_v, tr_h) = (px(TARJETA_RELLENO.0), px(TARJETA_RELLENO.1));
        let hueco_tarjeta = px(TARJETA_HUECO);
        let alto_tarjeta = tarjetas
            .iter()
            .map(|(t, v, n)| t.alto.round() + v.alto.round() + n.alto.round())
            .fold(0.0, f32::max)
            + 2.0 * tr_v
            + px(2.0) * 2.0;
        let ancho_tarjeta = ((contenido - hueco_tarjeta) / 2.0).floor();
        let filas_tarjetas = tarjetas.len().div_ceil(2) as f32;
        let bloque_tarjetas =
            y..y + filas_tarjetas * alto_tarjeta + (filas_tarjetas - 1.0).max(0.0) * hueco_tarjeta;
        y = bloque_tarjetas.end;
        let fila_extra = extra.as_ref().map(|e| {
            let fila = y + px(SEPARACION)..y + px(SEPARACION) + px(14.0).max(e.alto.round());
            y = fila.end;
            fila
        });
        let alto = y + px(RELLENO) + borde;

        // Pestañas, a la derecha de su fila.
        let ancho_dia = pestana_dia.ancho.ceil() + 2.0 * relleno_h;
        let ancho_semana = pestana_semana.ancho.ceil() + 2.0 * relleno_h;
        let derecha_pestanas = x_contenido + contenido;
        let x_semana = derecha_pestanas - margen - ancho_semana;
        let x_dia = x_semana - margen - ancho_dia;
        let y_pestana = fila_pestanas.start + margen;

        let color = color_relleno(modelo.tramo, modelo.atenuado);
        let datos_grafica = modelo.grafica(aspecto.vista);
        let mut esquina = (0.0, 0.0);
        let emergente = self.superficie(ancho, alto, s, &colores, |rt, x0, y0| unsafe {
            esquina = (x0, y0);
            let texto = rt.CreateSolidColorBrush(&colores.texto, None)?;
            let suave = rt.CreateSolidColorBrush(&colores.suave, None)?;
            let (pista, activa) = match tema {
                Tema::Oscuro => (rgba(0xFFFFFF, 0.05), rgba(0xFFFFFF, 0.12)),
                Tema::Claro => (rgba(0x000000, 0.04), rgba(0xFFFFFF, 1.0)),
            };
            let pista = rt.CreateSolidColorBrush(&pista, None)?;
            let izquierda = x0 + x_contenido;
            let trazo = self.trazo_redondeado()?;

            // Cabecera: icono, nombre y, a la derecha, punto y estado.
            let alto_cabecera = cabecera.end - cabecera.start;
            let y_cab = y0 + cabecera.start;
            self.icono(
                rt,
                izquierda,
                y_cab + ((alto_cabecera - icono) / 2.0).round(),
                icono,
                modelo.tipo,
                &texto,
                &trazo,
            )?;
            escribir(
                rt,
                &nombre,
                izquierda + ancho_icono(icono, modelo.tipo).round() + px(8.0),
                y_cab,
                alto_cabecera,
                &texto,
            );
            let x_estado = izquierda + contenido - estado.ancho.ceil();
            escribir(rt, &estado, x_estado, y_cab, alto_cabecera, &suave);
            let punto_estado = match modelo.conexion {
                Conexion::Despierto => PUNTO_CONECTADO,
                Conexion::Dormido => PUNTO_DORMIDO,
                Conexion::Desconectado => PUNTO_DESCONECTADO,
            };
            let pincel_punto = rt.CreateSolidColorBrush(&rgb(punto_estado), None)?;
            let r = px(PUNTO_ESTADO) / 2.0;
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: punto(x_estado - px(6.0) - r, y_cab + alto_cabecera / 2.0),
                    radiusX: r,
                    radiusY: r,
                },
                &pincel_punto,
            );

            // Pila grande, Nivel y lo que queda.
            let y_heroe = y0 + heroe.start;
            self.pila(
                rt,
                izquierda,
                y_heroe + ((alto_heroe - alto_pila) / 2.0).round(),
                ancho_pila / UNIDADES_PILA.0,
                f32::from(modelo.nivel),
                color,
                tema,
                Carga::default(),
            )?;
            let x_nivel = izquierda + ancho_pila + px(14.0);
            let alto_textos = nivel.alto.round() + restante.alto.round();
            let y_textos = y_heroe + ((alto_heroe - alto_textos) / 2.0).round();
            escribir(rt, &nivel, x_nivel, y_textos, nivel.alto.round(), &texto);
            escribir(
                rt,
                &restante,
                x_nivel,
                y_textos + nivel.alto.round(),
                restante.alto.round(),
                &suave,
            );

            // Fila de la gráfica: "Nivel" y las pestañas.
            let alto_fila = fila_pestanas.end - fila_pestanas.start;
            escribir(
                rt,
                &titulo_grafica,
                izquierda,
                y0 + fila_pestanas.start,
                alto_fila,
                &suave,
            );
            let x_pista = x0 + x_dia - margen;
            rt.FillRoundedRectangle(
                &redondeado(
                    x_pista,
                    y0 + fila_pestanas.start,
                    x0 + derecha_pestanas,
                    y0 + fila_pestanas.end,
                    px(RADIO_PESTANA) + margen,
                ),
                &pista,
            );
            // Fondo de la pestaña elegida (deslizándose de una a otra).
            let t = aspecto.pestana.unwrap_or(match aspecto.vista {
                Vista::Dia => 0.0,
                Vista::Semana => 1.0,
            });
            let x_activa = x_dia + (x_semana - x_dia) * t;
            let ancho_activa = ancho_dia + (ancho_semana - ancho_dia) * t;
            let pincel_activa = rt.CreateSolidColorBrush(&activa, None)?;
            rt.FillRoundedRectangle(
                &redondeado(
                    x0 + x_activa,
                    y0 + y_pestana,
                    x0 + x_activa + ancho_activa,
                    y0 + y_pestana + alto_pestana,
                    px(RADIO_PESTANA),
                ),
                &pincel_activa,
            );
            if tema == Tema::Claro {
                let filo = rt.CreateSolidColorBrush(&rgba(0x000000, 0.08), None)?;
                rt.DrawRoundedRectangle(
                    &redondeado(
                        x0 + x_activa + 0.5,
                        y0 + y_pestana + 0.5,
                        x0 + x_activa + ancho_activa - 0.5,
                        y0 + y_pestana + alto_pestana - 0.5,
                        px(RADIO_PESTANA),
                    ),
                    &filo,
                    1.0,
                    None,
                );
            }
            for (vista, x, ancho_p, txt) in [
                (Vista::Dia, x_dia, ancho_dia, &pestana_dia),
                (Vista::Semana, x_semana, ancho_semana, &pestana_semana),
            ] {
                if aspecto.resaltada == Some(vista) && aspecto.vista != vista {
                    rt.FillRoundedRectangle(
                        &redondeado(
                            x0 + x,
                            y0 + y_pestana,
                            x0 + x + ancho_p,
                            y0 + y_pestana + alto_pestana,
                            px(RADIO_PESTANA),
                        ),
                        &rt.CreateSolidColorBrush(&colores.hover, None)?,
                    );
                }
                let pincel = if aspecto.vista == vista {
                    &texto
                } else {
                    &suave
                };
                escribir(
                    rt,
                    txt,
                    x0 + x + ((ancho_p - txt.ancho) / 2.0).round(),
                    y0 + y_pestana,
                    alto_pestana,
                    pincel,
                );
            }

            // La gráfica.
            let (gx, gy) = (izquierda, y0 + grafica.start);
            let (gw, gh) = (contenido, grafica.end - grafica.start);
            let linea = grosor_borde(s);
            let base = rt.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    a: 0.18,
                    ..colores.texto
                },
                None,
            )?;
            let mitad = rt.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    a: 0.08,
                    ..colores.texto
                },
                None,
            )?;
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: gx,
                    top: gy + gh - linea,
                    right: gx + gw,
                    bottom: gy + gh,
                },
                &base,
            );
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: gx,
                    top: (gy + gh / 2.0).round(),
                    right: gx + gw,
                    bottom: (gy + gh / 2.0).round() + linea,
                },
                &mitad,
            );
            let hueco = rt.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    a: 0.06,
                    ..colores.texto
                },
                None,
            )?;
            for &(a, b) in &datos_grafica.huecos {
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: gx + a * gw,
                        top: gy,
                        right: gx + b * gw,
                        bottom: gy + gh - linea,
                    },
                    &hueco,
                );
            }
            let margen_v = px(3.0);
            let a_pantalla = |(x, nivel): (f32, f32)| {
                punto(
                    gx + x * gw,
                    gy + margen_v + (100.0 - nivel) / 100.0 * (gh - 2.0 * margen_v),
                )
            };
            let area = rt.CreateSolidColorBrush(&D2D1_COLOR_F { a: 0.16, ..color }, None)?;
            let pincel_linea = rt.CreateSolidColorBrush(&color, None)?;
            for periodo in &datos_grafica.periodos {
                if let Some(relleno) = self.forma_bajo(periodo, &a_pantalla, gy + gh - linea)? {
                    rt.FillGeometry(&relleno, &area, None);
                }
                let linea_periodo = self.linea(periodo, &a_pantalla)?;
                rt.DrawGeometry(&linea_periodo, &pincel_linea, TRAZO_GRAFICA * s, &trazo);
            }
            let superficie = rt.CreateSolidColorBrush(&colores.superficie, None)?;
            for &carga in &datos_grafica.cargas {
                let c = D2D1_ELLIPSE {
                    point: a_pantalla(carga),
                    radiusX: px(RADIO_CARGA),
                    radiusY: px(RADIO_CARGA),
                };
                rt.FillEllipse(&c, &superficie);
                rt.DrawEllipse(&c, &pincel_linea, 1.5 * s, None);
            }

            // Etiquetas bajo la gráfica y leyenda.
            let y_et = y0 + etiquetas.start;
            escribir(rt, &etiqueta_desde, gx, y_et, alto_etiqueta, &suave);
            if let Some(m) = &etiqueta_medio {
                escribir(
                    rt,
                    m,
                    gx + ((gw - m.ancho) / 2.0).round(),
                    y_et,
                    alto_etiqueta,
                    &suave,
                );
            }
            let x_ahora = gx + gw - etiqueta_ahora.ancho.ceil();
            escribir(rt, &etiqueta_ahora, x_ahora, y_et, alto_etiqueta, &suave);
            let y_ley = y0 + leyenda.start;
            let muestra_hueco = rt.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    a: 0.12,
                    ..colores.texto
                },
                None,
            )?;
            let lado = px(8.0);
            let y_muestra = y_ley + ((alto_etiqueta - lado) / 2.0).round();
            rt.FillRoundedRectangle(
                &redondeado(gx, y_muestra, gx + px(10.0), y_muestra + lado, px(2.0)),
                &muestra_hueco,
            );
            let x_texto_hueco = gx + px(15.0);
            escribir(
                rt,
                &leyenda_hueco,
                x_texto_hueco,
                y_ley,
                alto_etiqueta,
                &suave,
            );
            let x_carga = x_texto_hueco + leyenda_hueco.ancho.ceil() + px(14.0);
            let r_carga = px(RADIO_CARGA);
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: punto(x_carga + r_carga, y_ley + alto_etiqueta / 2.0),
                    radiusX: r_carga,
                    radiusY: r_carga,
                },
                &pincel_linea,
                1.5 * s,
                None,
            );
            escribir(
                rt,
                &leyenda_carga,
                x_carga + 2.0 * r_carga + px(5.0),
                y_ley,
                alto_etiqueta,
                &suave,
            );

            // Tarjetas, de dos en dos.
            for (i, (titulo, valor, nota)) in tarjetas.iter().enumerate() {
                let columna = (i % 2) as f32;
                let fila = (i / 2) as f32;
                let tx = izquierda + columna * (ancho_tarjeta + hueco_tarjeta);
                let ty = y0 + bloque_tarjetas.start + fila * (alto_tarjeta + hueco_tarjeta);
                rt.FillRoundedRectangle(
                    &redondeado(
                        tx,
                        ty,
                        tx + ancho_tarjeta,
                        ty + alto_tarjeta,
                        px(TARJETA_RADIO),
                    ),
                    &pista,
                );
                let mut yy = ty + tr_v;
                escribir(rt, titulo, tx + tr_h, yy, titulo.alto.round(), &suave);
                yy += titulo.alto.round() + px(2.0);
                escribir(rt, valor, tx + tr_h, yy, valor.alto.round(), &texto);
                yy += valor.alto.round() + px(2.0);
                escribir(rt, nota, tx + tr_h, yy, nota.alto.round(), &suave);
            }

            // Lo que el origen sabe de más.
            if let (Some(e), Some(fila)) = (&extra, &fila_extra) {
                let alto_fila = fila.end - fila.start;
                let lado = px(14.0);
                self.trazos(
                    rt,
                    &[RAYO],
                    izquierda,
                    y0 + fila.start + ((alto_fila - lado) / 2.0).round(),
                    lado,
                    1.6,
                    &suave,
                )?;
                escribir(
                    rt,
                    e,
                    izquierda + lado + px(6.0),
                    y0 + fila.start,
                    alto_fila,
                    &suave,
                );
            }
            Ok(())
        })?;
        let (x0, y0) = esquina;
        let caja_pestana = |x: f32, ancho_p: f32| Caja {
            x: (x0 + x) as i32,
            y: (y0 + y_pestana) as i32,
            ancho: ancho_p as i32,
            alto: alto_pestana as i32,
        };
        Ok(FichaDibujada {
            imagen: emergente.imagen,
            caja: emergente.caja,
            pestanas: [
                caja_pestana(x_dia, ancho_dia),
                caja_pestana(x_semana, ancho_semana),
            ],
        })
    }

    /// Línea que une los puntos de un periodo.
    fn linea(
        &self,
        periodo: &[(f32, f32)],
        a_pantalla: &impl Fn((f32, f32)) -> windows_numerics::Vector2,
    ) -> Result<ID2D1PathGeometry> {
        unsafe {
            let geometria = self.d2d.CreatePathGeometry()?;
            let sink = geometria.Open()?;
            sink.BeginFigure(a_pantalla(periodo[0]), D2D1_FIGURE_BEGIN_HOLLOW);
            for &p in &periodo[1..] {
                sink.AddLine(a_pantalla(p));
            }
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
            Ok(geometria)
        }
    }

    /// Zona bajo la línea de un periodo, hasta la base `abajo`. `None` si el periodo es un
    /// solo punto.
    fn forma_bajo(
        &self,
        periodo: &[(f32, f32)],
        a_pantalla: &impl Fn((f32, f32)) -> windows_numerics::Vector2,
        abajo: f32,
    ) -> Result<Option<ID2D1PathGeometry>> {
        if periodo.len() < 2 {
            return Ok(None);
        }
        unsafe {
            let geometria = self.d2d.CreatePathGeometry()?;
            let sink = geometria.Open()?;
            let primero = a_pantalla(periodo[0]);
            let ultimo = a_pantalla(periodo[periodo.len() - 1]);
            sink.BeginFigure(punto(primero.X, abajo), D2D1_FIGURE_BEGIN_FILLED);
            for &p in periodo {
                sink.AddLine(a_pantalla(p));
            }
            sink.AddLine(punto(ultimo.X, abajo));
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            Ok(Some(geometria))
        }
    }
}
