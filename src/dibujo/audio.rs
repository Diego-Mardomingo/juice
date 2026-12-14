//! Dibujo del Selector de Salida de audio (`DESIGN.md`, «Selector de Salida de audio»):
//! su sitio en la barra, su ficha y el desplegable con el deslizador de Volumen y las
//! Salidas.

use std::ops::Range;

use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F, D2D1_GRADIENT_STOP};
use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, ID2D1RenderTarget, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD,
};
use windows::core::Interface;
use windows::core::Result;
use windows_numerics::Vector2;

use super::emergentes::{Caja, Emergente, MARCA, escribir, grosor_borde, paleta};
use super::{
    AspectoSelector, Pintor, TRAZO_ICONO, Tema, Texto, ZUMO, parametros_capa, punto, redondeado,
    rgb, rgba, transformacion_actual,
};
use crate::nucleo::TipoDispositivo;
use crate::selector::{ModeloDesplegable, ModeloSelector, TipoSalida};
use windows_numerics::Matrix3x2;

// ---------- Medidas (DIP) ----------

/// Hueco a cada lado de la barra vertical entre el Selector y los Indicadores.
pub(super) const HUECO_SEPARACION_SELECTOR: f32 = 10.0;
/// Flecha de salida: lado, opacidad y separación hasta el icono.
const LADO_FLECHA: f32 = 13.0;
const OPACIDAD_FLECHA: f32 = 0.6;
const SEPARACION_FLECHA: f32 = 4.0;
const LADO_ICONO: f32 = 16.0;
const SEPARACION_ICONO: f32 = 6.0;
const TAMANO_NOMBRE: f32 = 12.5;
/// Ancho máximo del nombre; si no cabe, se desvanece por la derecha a partir del 72 %.
const ANCHO_MAXIMO_NOMBRE: f32 = 96.0;
const INICIO_DESVANECIDO: f32 = 0.72;
/// Línea de Volumen: separación bajo el nombre, alto y opacidad de su fondo.
const SEPARACION_LINEA: f32 = 3.0;
const ALTO_LINEA: f32 = 2.0;
const OPACIDAD_FONDO_LINEA: f32 = 0.25;
/// Silenciado: icono y nombre a esta opacidad.
const OPACIDAD_SILENCIADO: f32 = 0.55;

/// Ficha: línea de Volumen grande.
const ANCHO_LINEA_FICHA: f32 = 40.0;
const ALTO_LINEA_FICHA: f32 = 4.0;

/// Desplegable.
const ANCHO_DESPLEGABLE: f32 = 300.0;
const RELLENO_DESPLEGABLE: f32 = 5.0;
const RELLENO_LATERAL: f32 = 10.0;
const TAMANO_TITULO: f32 = 12.0;
const ALTO_FILA_VOLUMEN: f32 = 36.0;
const ALTO_FILA: f32 = 32.0;
const TAMANO_TEXTO: f32 = 13.0;
const ALTO_PISTA: f32 = 4.0;
/// Mando del deslizador (E7): en reposo pequeño y sin halo; activo (ratón encima o
/// arrastrando), más grande y con halo.
const RADIO_MANDO_REPOSO: f32 = 6.0;
const RADIO_MANDO_ACTIVO: f32 = 8.0;
const RADIO_HALO: f32 = 12.0;
const OPACIDAD_HALO: f32 = 0.25;
/// "%" del Volumen (E11): tamaño y separación del número.
const TAMANO_PORCENTAJE: f32 = 11.0;
const SEPARACION_PORCENTAJE: f32 = 1.0;
/// Silenciado: relleno y mando del deslizador a esta opacidad.
const OPACIDAD_DESLIZADOR_SILENCIADO: f32 = 0.4;
const SEPARACION: f32 = 10.0;
const HUECO_SEPARADOR: f32 = 4.0;
const MARGEN_SEPARADOR: f32 = 0.0;
const RADIO_FILA: f32 = 6.0;
/// Trazo de los iconos del desplegable en unidades de la rejilla de 24.
const TRAZO_MENU: f32 = 1.6;
const TRAZO_MARCA: f32 = 1.8;
/// Ojo para ocultar una Salida: lado de su caja, margen a la derecha y separación del
/// nombre.
const LADO_BOTON_OCULTAR: f32 = 24.0;
const MARGEN_BOTON_OCULTAR: f32 = 4.0;
const SEPARACION_BOTON_OCULTAR: f32 = 6.0;

// ---------- Iconos (Tabler outline, rejilla de 24) ----------

const FLECHA_SALIDA: &[&str] = &["M5 12h14", "M13 18l6-6", "M13 6l6 6"];
const CASCOS_MICRO: &[&str] = &[
    "M4 14v-3a8 8 0 1 1 16 0v3",
    "M18 19c0 1.657-2.686 3-6 3",
    "M4 14a2 2 0 0 1 2-2h1a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2h-1a2 2 0 0 1-2-2v-3z",
    "M15 14a2 2 0 0 1 2-2h1a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2h-1a2 2 0 0 1-2-2v-3z",
];
const ALTAVOZ: &[&str] = &[
    "M5 5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-10a2 2 0 0 1-2-2v-14z",
    "M9 14a3 3 0 1 0 6 0a3 3 0 1 0-6 0",
    "M12 7v.01",
];
const MONITOR: &[&str] = &[
    "M3 5a1 1 0 0 1 1-1h16a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1h-16a1 1 0 0 1-1-1v-10z",
    "M7 20h10",
    "M9 16v4",
    "M15 16v4",
];
const MUSICA: &[&str] = &[
    "M3 17a3 3 0 1 0 6 0a3 3 0 0 0-6 0",
    "M13 17a3 3 0 1 0 6 0a3 3 0 0 0-6 0",
    "M9 17v-13h10v13",
    "M9 8h10",
];
const VOLUMEN: &[&str] = &[
    "M15 8a5 5 0 0 1 0 8",
    "M17.7 5a9 9 0 0 1 0 14",
    "M6 15h-2a1 1 0 0 1-1-1v-4a1 1 0 0 1 1-1h2l3.5-4.5a.8 .8 0 0 1 1.5 .5v14a.8 .8 0 0 1-1.5 .5l-3.5-4.5",
];
const SILENCIO: &[&str] = &[
    "M6 15h-2a1 1 0 0 1-1-1v-4a1 1 0 0 1 1-1h2l3.5-4.5a.8 .8 0 0 1 1.5 .5v14a.8 .8 0 0 1-1.5 .5l-3.5-4.5",
    "M16 10l4 4m0-4l-4 4",
];

const OJO_TACHADO: &[&str] = &[
    "M10.585 10.587a2 2 0 0 0 2.829 2.828",
    "M16.681 16.673a8.717 8.717 0 0 1-4.681 1.327c-3.6 0-6.6-2-9-6c1.272-2.12 2.712-3.678 4.32-4.674m2.86-1.146a9.055 9.055 0 0 1 1.82-.18c3.6 0 6.6 2 9 6c-.666 1.11-1.379 2.067-2.138 2.87",
    "M3 3l18 18",
];

// ---------- Selector en la barra ----------

/// El Selector colocado en la fila del Widget (px).
pub(super) struct SelectorColocado<'a> {
    pub(super) modelo: &'a ModeloSelector,
    /// Primera y última columna con dibujo (para el resalte y la separación).
    pub(super) inicio: f32,
    pub(super) fin: f32,
    flecha: (f32, f32, f32),
    icono: (f32, f32, f32),
    nombre: Texto,
    nombre_origen: Vector2,
    /// Columnas que ocupa el nombre y si se ha cortado (entonces se desvanece).
    nombre_caja: (f32, f32),
    nombre_cortado: bool,
    /// Cuánto se ve el nombre (0–1): sin él solo quedan la flecha, el icono y la línea
    /// debajo del icono.
    con_nombre: f32,
    linea: D2D_RECT_F,
}

impl Pintor {
    /// Coloca el Selector con su borde izquierdo en `x`, centrado en vertical en `centro`.
    pub(super) fn colocar_selector<'a>(
        &self,
        modelo: &'a ModeloSelector,
        x: f32,
        centro: f32,
        s: f32,
        con_nombre: f32,
    ) -> Result<SelectorColocado<'a>> {
        let px = |dip: f32| (dip * s).round();
        let lado_flecha = px(LADO_FLECHA);
        let lado_icono = px(LADO_ICONO);
        let icono_x = x + lado_flecha + px(SEPARACION_FLECHA);
        let nombre_x = icono_x + lado_icono + px(SEPARACION_ICONO);
        let tamano = TAMANO_NOMBRE * s;
        let nombre = self.texto(&modelo.nombre_corto, tamano, DWRITE_FONT_WEIGHT_NORMAL)?;
        // La altura se mide con una referencia de mayúscula y descendente, así el nombre y
        // la línea no bailan según las letras del nombre.
        let referencia = self.texto("Hg", tamano, DWRITE_FONT_WEIGHT_NORMAL)?;
        let alto_linea = s.round().max(1.0) * ALTO_LINEA;
        let separacion = px(SEPARACION_LINEA);
        let bloque = referencia.tinta_alto + separacion + alto_linea;
        let arriba = (centro - bloque / 2.0).round();
        let nombre_origen = punto(
            nombre_x - nombre.tinta_izquierda,
            arriba - referencia.tinta_arriba,
        );
        let maximo = px(ANCHO_MAXIMO_NOMBRE);
        let nombre_cortado = nombre.tinta_ancho > maximo;
        let ancho_nombre = nombre.tinta_ancho.round().clamp(1.0, maximo);
        let y_linea = (arriba + referencia.tinta_alto + separacion).round();
        // Sin nombre, el icono va encima de la línea, que mide lo que él. Entre medias
        // (al quitarlo o ponerlo) todo se desliza de una forma a la otra.
        let f = con_nombre.clamp(0.0, 1.0);
        let mezcla = |sin: f32, con: f32| sin + (con - sin) * f;
        let bloque = lado_icono + separacion + alto_linea;
        let icono_y_sin = (centro - bloque / 2.0).round();
        let y_linea_sin = icono_y_sin + lado_icono + separacion;
        let icono_y = mezcla(icono_y_sin, (centro - lado_icono / 2.0).round()).round();
        let y_linea = mezcla(y_linea_sin, y_linea).round();
        let linea = D2D_RECT_F {
            left: mezcla(icono_x, nombre_x).round(),
            top: y_linea,
            right: mezcla(icono_x + lado_icono, nombre_x + ancho_nombre).round(),
            bottom: y_linea + alto_linea,
        };
        let fin = mezcla(icono_x + lado_icono, nombre_x + ancho_nombre);
        let nombre_cortado = nombre_cortado || f < 1.0;
        let ancho_nombre = (ancho_nombre * f).max(1.0);
        Ok(SelectorColocado {
            modelo,
            inicio: x,
            fin,
            con_nombre: f,
            flecha: (x, (centro - lado_flecha / 2.0).round(), lado_flecha),
            icono: (icono_x, icono_y, lado_icono),
            nombre,
            nombre_origen,
            nombre_caja: (nombre_x, nombre_x + ancho_nombre),
            nombre_cortado,
            linea,
        })
    }

    /// Pinta el Selector colocado: flecha, icono, nombre y línea de Volumen.
    pub(super) fn pintar_selector(
        &self,
        rt: &ID2D1RenderTarget,
        s: &SelectorColocado,
        aspecto: &AspectoSelector,
        escala: f32,
        tema: Tema,
    ) -> Result<()> {
        unsafe {
            let color = tema.color_texto();
            let texto = rt.CreateSolidColorBrush(&color, None)?;
            let flecha = rt.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    a: OPACIDAD_FLECHA,
                    ..color
                },
                None,
            )?;
            let (x, y, lado) = s.flecha;
            self.trazos(rt, FLECHA_SALIDA, x, y, lado, TRAZO_ICONO, &flecha)?;

            // Silenciado: icono y nombre atenuados, fundiéndose (M12).
            let silencio = aspecto.silencio.clamp(0.0, 1.0);
            let opacidad = 1.0 - (1.0 - OPACIDAD_SILENCIADO) * silencio;
            let capa = if opacidad < 0.999 {
                let capa = rt.CreateLayer(None)?;
                rt.PushLayer(&parametros_capa(opacidad), &capa);
                Some(capa)
            } else {
                None
            };
            let (x, y, lado) = s.icono;
            let base = transformacion_actual(rt);
            if aspecto.rebote != 1.0 {
                let centro = punto(x + lado / 2.0, y + lado / 2.0);
                let k = aspecto.rebote;
                rt.SetTransform(&(Matrix3x2::scale_around(k, k, centro) * base));
            }
            self.icono_salida(rt, x, y, lado, s.modelo.tipo, &texto, TRAZO_ICONO)?;
            rt.SetTransform(&base);
            if s.con_nombre > 0.0 {
                // Nombre recién cambiado (M13): entra con un fundido subiendo 3 px. Al
                // quitarlo o ponerlo se funde con lo que ocupa.
                let entrada = aspecto.nombre.clamp(0.0, 1.0) * s.con_nombre;
                let capa_nombre = if entrada < 0.999 {
                    let capa = rt.CreateLayer(None)?;
                    rt.PushLayer(&parametros_capa(entrada), &capa);
                    rt.SetTransform(
                        &(Matrix3x2::translation(0.0, (3.0 * escala * (1.0 - entrada)).round())
                            * base),
                    );
                    Some(capa)
                } else {
                    None
                };
                let desvanecido = if s.nombre_cortado {
                    let (desde, hasta) = s.nombre_caja;
                    let paradas = [
                        D2D1_GRADIENT_STOP {
                            position: INICIO_DESVANECIDO,
                            color: rgba(0x000000, 1.0),
                        },
                        D2D1_GRADIENT_STOP {
                            position: 1.0,
                            color: rgba(0x000000, 0.0),
                        },
                    ];
                    let coleccion = rt.CreateGradientStopCollection(
                        &paradas,
                        D2D1_GAMMA_2_2,
                        D2D1_EXTEND_MODE_CLAMP,
                    )?;
                    let degradado = rt.CreateLinearGradientBrush(
                        &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                            startPoint: punto(desde, 0.0),
                            endPoint: punto(hasta, 0.0),
                        },
                        None,
                        &coleccion,
                    )?;
                    let mut parametros = parametros_capa(1.0);
                    parametros.contentBounds = D2D_RECT_F {
                        left: desde,
                        top: f32::MIN,
                        right: hasta,
                        bottom: f32::MAX,
                    };
                    parametros.opacityBrush = std::mem::ManuallyDrop::new(Some(degradado.cast()?));
                    let capa = rt.CreateLayer(None)?;
                    rt.PushLayer(&parametros, &capa);
                    Some(capa)
                } else {
                    None
                };
                rt.DrawTextLayout(
                    s.nombre_origen,
                    &s.nombre.layout,
                    &texto,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
                if desvanecido.is_some() {
                    rt.PopLayer();
                }
                if capa_nombre.is_some() {
                    rt.SetTransform(&base);
                    rt.PopLayer();
                }
            }
            if capa.is_some() {
                rt.PopLayer();
            }

            let fondo = rt.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    a: OPACIDAD_FONDO_LINEA,
                    ..color
                },
                None,
            )?;
            rt.FillRectangle(&s.linea, &fondo);
            let lleno = ((s.linea.right - s.linea.left) * aspecto.fraccion.clamp(0.0, 1.0)).round();
            if lleno > 0.0 {
                let zumo = rt.CreateSolidColorBrush(&rgb(ZUMO), None)?;
                rt.FillRectangle(
                    &D2D_RECT_F {
                        right: s.linea.left + lleno,
                        ..s.linea
                    },
                    &zumo,
                );
            }
        }
        Ok(())
    }

    /// Icono del tipo de Salida en un cuadrado de `lado` px con la esquina en (x, y), con
    /// un trazo de `grosor` unidades de la rejilla de 24.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn icono_salida(
        &self,
        rt: &ID2D1RenderTarget,
        x: f32,
        y: f32,
        lado: f32,
        tipo: TipoSalida,
        pincel: &ID2D1SolidColorBrush,
        grosor: f32,
    ) -> Result<()> {
        let trazados = match tipo {
            TipoSalida::Cascos => {
                let trazo = self.trazo_redondeado()?;
                return self.icono(rt, x, y, lado, TipoDispositivo::Cascos, pincel, &trazo);
            }
            TipoSalida::CascosMicro => CASCOS_MICRO,
            TipoSalida::Altavoz => ALTAVOZ,
            TipoSalida::Monitor => MONITOR,
            TipoSalida::Generico => MUSICA,
        };
        self.trazos(rt, trazados, x, y, lado, grosor, pincel)
    }

    // ---------- Ficha ----------

    /// Ficha del Selector: "Salida de audio · <nombre completo>" con el icono del tipo y,
    /// debajo, la línea de Volumen en grande y el Volumen (o "Silenciado").
    pub(super) fn ficha_selector(
        &self,
        modelo: &ModeloSelector,
        tema: Tema,
        s: f32,
    ) -> Result<Emergente> {
        let px = |dip: f32| (dip * s).round();
        let colores = paleta(tema);
        let (arriba, derecha, abajo, izquierda) = super::emergentes::RELLENO_FICHA;
        let borde = grosor_borde(s);
        let titulo = self.texto(&modelo.titulo, 12.0 * s, DWRITE_FONT_WEIGHT_NORMAL)?;
        let volumen = self.texto(&modelo.texto_volumen, 18.0 * s, DWRITE_FONT_WEIGHT_BOLD)?;
        let icono = px(14.0);
        let ancho_linea = px(ANCHO_LINEA_FICHA);
        let alto_linea = px(ALTO_LINEA_FICHA).max(2.0);
        let alto_1 = icono.max(titulo.alto.round());
        let alto_2 = volumen.alto.round();
        let ancho_1 = icono + px(6.0) + titulo.ancho.ceil();
        let ancho_2 = ancho_linea + px(8.0) + volumen.ancho.ceil();
        let contenido_x = borde + px(izquierda);
        let ancho = contenido_x + ancho_1.max(ancho_2) + px(derecha) + borde;
        let linea_1 = borde + px(arriba);
        let linea_2 = linea_1 + alto_1 + px(6.0);
        let alto = linea_2 + alto_2 + px(abajo) + borde;
        self.superficie(ancho, alto, s, &colores, |rt, x0, y0| unsafe {
            let suave = rt.CreateSolidColorBrush(&colores.suave, None)?;
            let texto = rt.CreateSolidColorBrush(&colores.texto, None)?;
            let x = x0 + contenido_x;
            let y = y0 + linea_1;
            let y_icono = y + ((alto_1 - icono) / 2.0).round();
            self.icono_salida(rt, x, y_icono, icono, modelo.tipo, &suave, TRAZO_ICONO)?;
            escribir(rt, &titulo, x + icono + px(6.0), y, alto_1, &suave);
            let y = y0 + linea_2;
            let y_linea = y + ((alto_2 - alto_linea) / 2.0).round();
            let pista = redondeado(
                x,
                y_linea,
                x + ancho_linea,
                y_linea + alto_linea,
                alto_linea / 2.0,
            );
            let fondo = rt.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    a: OPACIDAD_FONDO_LINEA,
                    ..colores.texto
                },
                None,
            )?;
            rt.FillRoundedRectangle(&pista, &fondo);
            let lleno = (ancho_linea * modelo.fraccion()).round();
            if lleno > 0.0 {
                let zumo = rt.CreateSolidColorBrush(&rgb(ZUMO), None)?;
                rt.FillRoundedRectangle(
                    &redondeado(
                        x,
                        y_linea,
                        x + lleno,
                        y_linea + alto_linea,
                        alto_linea / 2.0,
                    ),
                    &zumo,
                );
            }
            let pincel = if modelo.silenciado { &suave } else { &texto };
            escribir(rt, &volumen, x + ancho_linea + px(8.0), y, alto_2, pincel);
            Ok(())
        })
    }

    // ---------- Desplegable ----------

    /// Dibuja el desplegable «Salida de audio» a la `escala` dada, en reposo. La Salida
    /// bajo el ratón (`resalte`) lleva el fondo de hover y, si no es la actual, el ojo para
    /// ocultarla.
    pub fn dibujar_desplegable(
        &self,
        modelo: &ModeloDesplegable,
        resalte: Option<Resalte>,
        tema: Tema,
        escala: f32,
    ) -> Result<DesplegableDibujado> {
        let aspecto = AspectoDesplegable::default();
        self.dibujar_desplegable_con(modelo, resalte, &aspecto, tema, escala)
    }

    /// Como [`Pintor::dibujar_desplegable`], con el `aspecto` de un momento de sus
    /// animaciones.
    pub fn dibujar_desplegable_con(
        &self,
        modelo: &ModeloDesplegable,
        resalte: Option<Resalte>,
        aspecto: &AspectoDesplegable,
        tema: Tema,
        escala: f32,
    ) -> Result<DesplegableDibujado> {
        let resaltada = resalte.map(Resalte::fila);
        let s = escala;
        let px = |dip: f32| (dip * s).round();
        let colores = paleta(tema);
        let borde = grosor_borde(s);
        let relleno = px(RELLENO_DESPLEGABLE);
        let ancho = px(ANCHO_DESPLEGABLE);
        let x_contenido = borde + relleno;
        let contenido = ancho - 2.0 * x_contenido;
        let lateral = px(RELLENO_LATERAL);

        let titulo = self.texto(
            "Salida de audio",
            TAMANO_TITULO * s,
            DWRITE_FONT_WEIGHT_NORMAL,
        )?;
        let numero = self.texto(
            &modelo.volumen.to_string(),
            TAMANO_TEXTO * s,
            DWRITE_FONT_WEIGHT_BOLD,
        )?;
        let porcentaje = self.texto("%", TAMANO_PORCENTAJE * s, DWRITE_FONT_WEIGHT_NORMAL)?;
        let ancho_porcentaje = porcentaje.ancho.ceil() + px(SEPARACION_PORCENTAJE);
        // Sitio para "100 %": el deslizador no cambia de largo con el número.
        let ancho_numero = self
            .texto("100", TAMANO_TEXTO * s, DWRITE_FONT_WEIGHT_BOLD)?
            .ancho
            .ceil()
            + ancho_porcentaje;
        let icono = px(16.0);
        // El nombre deja sitio al ojo, aunque solo se vea bajo el ratón: así no salta.
        let lado_ojo = px(LADO_BOTON_OCULTAR);
        let ancho_texto_fila = contenido
            - lateral
            - 2.0 * (icono + px(SEPARACION))
            - lado_ojo
            - px(SEPARACION_BOTON_OCULTAR);
        let nombres = modelo
            .entradas
            .iter()
            .map(|e| {
                let peso = if e.actual {
                    DWRITE_FONT_WEIGHT_SEMI_BOLD
                } else {
                    DWRITE_FONT_WEIGHT_NORMAL
                };
                self.texto_ajustado(&e.nombre, TAMANO_TEXTO * s, peso, ancho_texto_fila)
            })
            .collect::<Result<Vec<_>>>()?;

        // De arriba abajo, relativo a la superficie.
        let mut y = x_contenido;
        let y_titulo = y;
        let alto_titulo = px(6.0) + titulo.alto.round() + px(2.0);
        y += alto_titulo;
        let fila_volumen = y..y + px(ALTO_FILA_VOLUMEN);
        y = fila_volumen.end;
        let linea = grosor_borde(s);
        y += px(HUECO_SEPARADOR);
        let y_separador = y;
        y += linea + px(HUECO_SEPARADOR);
        let mut filas = Vec::with_capacity(modelo.entradas.len());
        for _ in &modelo.entradas {
            filas.push(y..y + px(ALTO_FILA));
            y += px(ALTO_FILA);
        }
        let alto = y + relleno + borde;

        // Fila de Volumen (relativa a la superficie).
        let x_icono = x_contenido + lateral;
        let centro_volumen = (fila_volumen.start + fila_volumen.end) / 2.0;
        let y_icono = (centro_volumen - icono / 2.0).round();
        let derecha_numero = x_contenido + contenido - lateral;
        let radio = px(RADIO_MANDO_ACTIVO);
        let pista = (x_icono + icono + px(12.0) + radio)
            ..(derecha_numero - ancho_numero - px(12.0) - radio);
        let holgura_icono = px(6.0);
        // El ojo, pegado a la derecha de la fila.
        let derecha_ojo = x_contenido + contenido - px(MARGEN_BOTON_OCULTAR);
        let ojo = (derecha_ojo - lado_ojo)..derecha_ojo;

        let mut esquina = (0.0, 0.0);
        let emergente = self.superficie(ancho, alto, s, &colores, |rt, x0, y0| unsafe {
            esquina = (x0, y0);
            let texto = rt.CreateSolidColorBrush(&colores.texto, None)?;
            let suave = rt.CreateSolidColorBrush(&colores.suave, None)?;
            let hover = rt.CreateSolidColorBrush(&colores.hover, None)?;
            let separador = rt.CreateSolidColorBrush(&colores.separador, None)?;
            let izquierda = x0 + x_contenido;

            escribir(
                rt,
                &titulo,
                izquierda + lateral,
                y0 + y_titulo + px(6.0),
                titulo.alto.round(),
                &suave,
            );

            // Volumen: icono, deslizador y número.
            let trazados = if modelo.silenciado { SILENCIO } else { VOLUMEN };
            self.trazos(
                rt,
                trazados,
                x0 + x_icono,
                y0 + y_icono,
                icono,
                TRAZO_MENU,
                &texto,
            )?;
            let cy = y0 + centro_volumen;
            let (desde, hasta) = (x0 + pista.start, x0 + pista.end);
            let alto_pista = px(ALTO_PISTA);
            let color_pista = match tema {
                Tema::Oscuro => rgba(0xFFFFFF, 0.18),
                Tema::Claro => rgba(0x000000, 0.14),
            };
            let fondo = rt.CreateSolidColorBrush(&color_pista, None)?;
            let arriba_pista = (cy - alto_pista / 2.0).round();
            rt.FillRoundedRectangle(
                &redondeado(
                    desde,
                    arriba_pista,
                    hasta,
                    arriba_pista + alto_pista,
                    alto_pista / 2.0,
                ),
                &fondo,
            );
            let volumen = aspecto
                .volumen
                .unwrap_or_else(|| f32::from(modelo.volumen))
                .clamp(0.0, 100.0);
            let mando_x = (desde + (hasta - desde) * volumen / 100.0).round();
            let opacidad = if modelo.silenciado {
                OPACIDAD_DESLIZADOR_SILENCIADO
            } else {
                1.0
            };
            let capa = rt.CreateLayer(None)?;
            rt.PushLayer(&parametros_capa(opacidad), &capa);
            let zumo = rt.CreateSolidColorBrush(&rgb(ZUMO), None)?;
            if mando_x > desde {
                rt.FillRoundedRectangle(
                    &redondeado(
                        desde,
                        arriba_pista,
                        mando_x,
                        arriba_pista + alto_pista,
                        alto_pista / 2.0,
                    ),
                    &zumo,
                );
            }
            let activo = aspecto.mando.clamp(0.0, 1.0);
            let circulo = |r: f32| D2D1_ELLIPSE {
                point: punto(mando_x, cy),
                radiusX: r,
                radiusY: r,
            };
            let radio_mando =
                (RADIO_MANDO_REPOSO + (RADIO_MANDO_ACTIVO - RADIO_MANDO_REPOSO) * activo) * s;
            if activo > 0.0 {
                let halo = rt.CreateSolidColorBrush(&rgba(ZUMO, OPACIDAD_HALO * activo), None)?;
                let radio_halo = radio_mando + (RADIO_HALO * s - radio_mando) * activo;
                rt.FillEllipse(&circulo(radio_halo), &halo);
            }
            rt.FillEllipse(&circulo(radio_mando), &zumo);
            rt.PopLayer();
            let alto_volumen = fila_volumen.end - fila_volumen.start;
            let x_porcentaje = x0 + derecha_numero - porcentaje.ancho.ceil();
            escribir(
                rt,
                &numero,
                x_porcentaje - px(SEPARACION_PORCENTAJE) - numero.ancho.ceil(),
                y0 + fila_volumen.start,
                alto_volumen,
                &texto,
            );
            // El "%", más pequeño y atenuado, bajado un píxel para acercarse a la base.
            escribir(
                rt,
                &porcentaje,
                x_porcentaje,
                y0 + fila_volumen.start + px(1.0),
                alto_volumen,
                &suave,
            );

            rt.FillRectangle(
                &D2D_RECT_F {
                    left: izquierda + px(MARGEN_SEPARADOR),
                    top: y0 + y_separador,
                    right: izquierda + contenido - px(MARGEN_SEPARADOR),
                    bottom: y0 + y_separador + linea,
                },
                &separador,
            );

            // Fondo de la fila resaltada (o a medio camino entre dos).
            let fondo_fila = match aspecto.resalte {
                Some(posicion) => Some(posicion),
                None => resaltada
                    .and_then(|i| filas.get(i))
                    .map(|f| (y0 + f.start, 1.0)),
            };
            if let Some((arriba, opacidad)) = fondo_fila
                && opacidad > 0.0
            {
                let pincel = rt.CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        a: colores.hover.a * opacidad.min(1.0),
                        ..colores.hover
                    },
                    None,
                )?;
                rt.FillRoundedRectangle(
                    &redondeado(
                        izquierda,
                        arriba,
                        izquierda + contenido,
                        arriba + px(ALTO_FILA),
                        px(RADIO_FILA),
                    ),
                    &pincel,
                );
            }
            // La ✓ de la Salida actual, o deslizándose hacia ella.
            let fila_actual = modelo.entradas.iter().position(|e| e.actual);
            let marca = aspecto
                .marca
                .or_else(|| fila_actual.and_then(|i| filas.get(i)).map(|f| y0 + f.start));
            if let Some(arriba) = marca {
                let zumo = rt.CreateSolidColorBrush(&rgb(ZUMO), None)?;
                let y_icono = arriba + ((px(ALTO_FILA) - icono) / 2.0).round();
                let x = izquierda + lateral;
                self.trazos(rt, &[MARCA], x, y_icono, icono, TRAZO_MARCA, &zumo)?;
            }
            for (i, ((entrada, fila), nombre)) in
                modelo.entradas.iter().zip(&filas).zip(&nombres).enumerate()
            {
                let arriba = y0 + fila.start;
                let alto_fila = fila.end - fila.start;
                let mut x = izquierda + lateral;
                let y_icono = arriba + ((alto_fila - icono) / 2.0).round();
                x += icono + px(SEPARACION);
                self.icono_salida(rt, x, y_icono, icono, entrada.tipo, &texto, TRAZO_MENU)?;
                x += icono + px(SEPARACION);
                escribir(rt, nombre, x, arriba, alto_fila, &texto);
                if resaltada == Some(i) && !entrada.actual {
                    let sobre_ojo = resalte == Some(Resalte::Ocultar(i));
                    let caja = (
                        x0 + ojo.start,
                        arriba + ((alto_fila - lado_ojo) / 2.0).round(),
                    );
                    if sobre_ojo {
                        rt.FillRoundedRectangle(
                            &redondeado(
                                caja.0,
                                caja.1,
                                caja.0 + lado_ojo,
                                caja.1 + lado_ojo,
                                px(RADIO_FILA),
                            ),
                            &hover,
                        );
                    }
                    let pincel = if sobre_ojo { &texto } else { &suave };
                    let margen = ((lado_ojo - icono) / 2.0).round();
                    self.trazos(
                        rt,
                        OJO_TACHADO,
                        caja.0 + margen,
                        caja.1 + margen,
                        icono,
                        TRAZO_MENU,
                        pincel,
                    )?;
                }
            }
            Ok(())
        })?;
        let (x0, y0) = esquina;
        let a_imagen = |r: &Range<f32>, base: f32| (base + r.start) as i32..(base + r.end) as i32;
        Ok(DesplegableDibujado {
            imagen: emergente.imagen,
            caja: emergente.caja,
            silencio: Caja {
                x: (x0 + x_icono - holgura_icono) as i32,
                y: (y0 + y_icono - holgura_icono) as i32,
                ancho: (icono + 2.0 * holgura_icono) as i32,
                alto: (icono + 2.0 * holgura_icono) as i32,
            },
            pista: a_imagen(&pista, x0),
            radio_mando: radio as i32,
            fila_volumen: a_imagen(&fila_volumen, y0),
            filas: filas.iter().map(|f| a_imagen(f, y0)).collect(),
            ocultar: a_imagen(&ojo, x0),
            ocultables: modelo.entradas.iter().map(|e| !e.actual).collect(),
        })
    }

    /// Prepara `cadena` como [`Pintor::texto`], recortada con "…" para que no pase de
    /// `maximo` px de ancho.
    fn texto_ajustado(
        &self,
        cadena: &str,
        tamano: f32,
        peso: DWRITE_FONT_WEIGHT,
        maximo: f32,
    ) -> Result<Texto> {
        let entero = self.texto(cadena, tamano, peso)?;
        if entero.ancho <= maximo {
            return Ok(entero);
        }
        let letras: Vec<char> = cadena.chars().collect();
        for n in (1..letras.len()).rev() {
            let corte: String = letras[..n].iter().collect();
            let texto = self.texto(&format!("{}…", corte.trim_end()), tamano, peso)?;
            if texto.ancho <= maximo {
                return Ok(texto);
            }
        }
        self.texto("…", tamano, peso)
    }
}

/// Cómo se ve el desplegable en un momento de sus animaciones.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AspectoDesplegable {
    /// Mando del deslizador: 0 en reposo, 1 activo (ratón encima o arrastrando).
    pub mando: f32,
    /// Fondo de la fila resaltada a medio camino: (fila de arriba en la imagen, opacidad).
    /// Si no se da, va sobre la fila de `resalte`.
    pub resalte: Option<(f32, f32)>,
    /// Fila de arriba (en la imagen) de la ✓ mientras se desliza a otra Salida.
    pub marca: Option<f32>,
    /// Volumen que enseña el deslizador mientras va hacia el de verdad.
    pub volumen: Option<f32>,
}

/// Qué hay bajo el puntero en el desplegable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Objetivo {
    /// El icono que silencia o quita el silencio.
    Silencio,
    /// El deslizador de Volumen (la pista o el mando).
    Deslizador,
    /// La Salida `i` de la lista.
    Salida(usize),
    /// El ojo que oculta la Salida `i`.
    Ocultar(usize),
}

/// Qué está bajo el ratón en la lista de Salidas del desplegable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resalte {
    /// La fila de la Salida `i`.
    Fila(usize),
    /// El ojo de la Salida `i` (que también resalta su fila).
    Ocultar(usize),
}

impl Resalte {
    /// La fila resaltada.
    pub fn fila(self) -> usize {
        match self {
            Resalte::Fila(i) | Resalte::Ocultar(i) => i,
        }
    }
}

/// El desplegable dibujado, con dónde cae cada cosa (px de la imagen).
#[derive(Debug, Clone)]
pub struct DesplegableDibujado {
    pub imagen: super::Imagen,
    pub caja: Caja,
    /// Zona del icono de silencio.
    pub silencio: Caja,
    /// Columnas del 0 al 100 del deslizador.
    pub pista: Range<i32>,
    /// Radio del mando: el deslizador recibe el clic hasta esa distancia de la pista.
    pub radio_mando: i32,
    /// Filas de la fila de Volumen.
    pub fila_volumen: Range<i32>,
    /// Filas de cada Salida, en el orden de `ModeloDesplegable::entradas`.
    pub filas: Vec<Range<i32>>,
    /// Columnas del ojo para ocultar, en cualquier fila.
    pub ocultar: Range<i32>,
    /// Qué filas se pueden ocultar (todas menos la actual).
    pub ocultables: Vec<bool>,
}

impl DesplegableDibujado {
    /// Qué hay bajo el punto (x, y) de la imagen, o `None` si nada pulsable.
    pub fn objetivo_en(&self, x: i32, y: i32) -> Option<Objetivo> {
        let c = self.caja;
        if x < c.x || x >= c.x + c.ancho || y < c.y || y >= c.y + c.alto {
            return None;
        }
        let s = self.silencio;
        if x >= s.x && x < s.x + s.ancho && y >= s.y && y < s.y + s.alto {
            return Some(Objetivo::Silencio);
        }
        if self.fila_volumen.contains(&y)
            && x >= self.pista.start - self.radio_mando
            && x <= self.pista.end + self.radio_mando
        {
            return Some(Objetivo::Deslizador);
        }
        let i = self.filas.iter().position(|f| f.contains(&y))?;
        let sobre_ojo = self.ocultar.contains(&x) && self.ocultables.get(i) == Some(&true);
        Some(if sobre_ojo {
            Objetivo::Ocultar(i)
        } else {
            Objetivo::Salida(i)
        })
    }
}
