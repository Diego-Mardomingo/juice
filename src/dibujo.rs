//! Dibujo: convierte el modelo del Widget en una imagen de 32 bits con alfa por píxel
//! (Direct2D sobre un bitmap WIC) y en las zonas que ocupa cada Indicador en ella (para
//! saber qué hay bajo el puntero). La misma función sirve para la barra, para el icono
//! del `.exe` y para las pruebas de instantánea.
//!
//! Medidas en DIP (1 DIP = 1 px al 100 %); la `escala` las pasa a píxeles.

use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F,
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL, D2D1_CAP_STYLE_ROUND,
    D2D1_COMBINE_MODE_INTERSECT, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_LAYER_OPTIONS_NONE, D2D1_LAYER_PARAMETERS,
    D2D1_LINE_JOIN_ROUND, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
    D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory, ID2D1Factory, ID2D1PathGeometry,
    ID2D1RenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_METRICS, DWriteCreateFactory,
    IDWriteFactory, IDWriteTextLayout,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
    GUID_WICPixelFormat32bppPBGRA, IWICBitmap, IWICImagingFactory, WICBitmapCacheOnLoad,
    WICBitmapDitherTypeNone, WICBitmapEncoderNoCache, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    STATFLAG_NONAME, STREAM_SEEK_SET,
};
use windows::core::{HSTRING, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

use crate::nucleo::{Indicador, ModeloIndicadores, ModeloWidget, TipoDispositivo, Tramo};
use crate::selector::ModeloSelector;

mod audio;
mod emergentes;
mod ficha;
use audio::HUECO_SEPARACION_SELECTOR;
pub use audio::{AspectoDesplegable, DesplegableDibujado, Objetivo, Resalte};
pub use emergentes::{
    AspectoMenu, Caja, Emergente, Ficha, MenuDibujado, ResalteMenu, color_superficie,
    radio_superficie,
};
pub use ficha::{AspectoFicha, FichaDibujada};

/// Barra vertical entre el Selector y los Indicadores: alto y opacidad (`currentColor`).
const ALTO_SEPARACION_SELECTOR: f32 = 18.0;
const OPACIDAD_SEPARACION_SELECTOR: f32 = 0.28;

/// Tema de la barra de tareas (no el de las aplicaciones).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tema {
    Claro,
    Oscuro,
}

impl Tema {
    /// Color del texto y los contornos de la barra en este tema.
    fn color_texto(self) -> D2D1_COLOR_F {
        match self {
            Tema::Oscuro => rgb(0xF5F5F5),
            Tema::Claro => rgb(0x1A1A1A),
        }
    }
}

/// Color del relleno de la Pila en cada Tramo (tabla de la ficha de diseño).
fn color_tramo(tramo: Tramo) -> D2D1_COLOR_F {
    rgb(match tramo {
        Tramo::Esmeralda => 0x10B981,
        Tramo::Lima => 0x84CC16,
        Tramo::Amarillo => 0xD4C13A,
        Tramo::Ambar => 0xF59E0B,
        Tramo::Naranja => 0xF97316,
        Tramo::Rojo => 0xEF4444,
    })
}

/// Relleno de la Pila de un Fijado desconectado: gris neutro.
const GRIS_PILA: u32 = 0x8C8C8C;
/// Opacidad de un Indicador atenuado.
const OPACIDAD_ATENUADO: f32 = 0.4;

/// Color del relleno de la Pila: el del Tramo, o gris si el Indicador está atenuado.
fn color_relleno(tramo: Tramo, atenuado: bool) -> D2D1_COLOR_F {
    if atenuado {
        rgb(GRIS_PILA)
    } else {
        color_tramo(tramo)
    }
}

/// Capa sin recorte que pinta lo que contiene con `opacidad`.
fn parametros_capa(opacidad: f32) -> D2D1_LAYER_PARAMETERS {
    D2D1_LAYER_PARAMETERS {
        contentBounds: D2D_RECT_F {
            left: f32::MIN,
            top: f32::MIN,
            right: f32::MAX,
            bottom: f32::MAX,
        },
        geometricMask: std::mem::ManuallyDrop::new(None),
        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        maskTransform: Matrix3x2::identity(),
        opacity: opacidad,
        opacityBrush: std::mem::ManuallyDrop::new(None),
        layerOptions: D2D1_LAYER_OPTIONS_NONE,
    }
}

/// Imagen BGRA de 8 bits por canal con alfa premultiplicado, fila a fila sin relleno.
#[derive(Clone, PartialEq, Eq)]
pub struct Imagen {
    pub ancho: u32,
    pub alto: u32,
    pub pixeles: Vec<u8>,
}

impl std::fmt::Debug for Imagen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Imagen {}×{}", self.ancho, self.alto)
    }
}

/// El Widget dibujado: la imagen y dónde cae cada Indicador en ella.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dibujado {
    pub imagen: Imagen,
    /// Franjas de columnas (px) de cada zona, de izquierda a derecha: una por Indicador
    /// (en el orden del modelo) o una sola para la jarra. Juntas cubren todo el ancho de
    /// la imagen sin huecos: el borde entre dos Indicadores está en mitad de su separación.
    pub zonas: Vec<std::ops::Range<u32>>,
}

/// Zona de `zonas` (como en [`Dibujado::zonas`]) bajo la columna `x` de la imagen
/// (coordenadas de cliente del Widget), o `None` si `x` queda fuera.
pub fn zona_en(zonas: &[std::ops::Range<u32>], x: i32) -> Option<usize> {
    let x = u32::try_from(x).ok()?;
    zonas.iter().position(|zona| zona.contains(&x))
}

// ---------- Medidas (DIP) ----------

/// Lado de la jarra cuando el Widget no tiene Indicadores.
const LADO_JARRA: f32 = 20.0;
/// Hueco a izquierda y derecha del contenido (zona de clic, separación de la bandeja).
const MARGEN: f32 = 6.0;

/// Indicador: [icono] [Pila] [Nivel], con estas separaciones.
const LADO_ICONO: f32 = 16.0;
const ANCHO_PILA: f32 = 28.0;
const SEPARACION_INTERNA: f32 = 5.0;
const SEPARACION_ENTRE_INDICADORES: f32 = 18.0;

/// La Pila se dibuja en las unidades de `battery.svg` (30×15) y se escala a [`ANCHO_PILA`].
const UNIDADES_PILA: (f32, f32) = (30.0, 15.0);
/// Opacidad del contorno y el borne de la Pila.
const OPACIDAD_CONTORNO_PILA: f32 = 0.55;
/// Los iconos de Dispositivo se dibujan en una rejilla de 24×24 (como Tabler) y se
/// escalan a [`LADO_ICONO`].
const UNIDADES_ICONO: f32 = 24.0;
/// Trazo de los iconos en unidades de la rejilla: el de Tabler outline (≈1,3 px a 16 px).
const TRAZO_ICONO: f32 = 2.0;
/// Tamaño del Nivel (negrita 700).
const TAMANO_NIVEL: f32 = 13.0;
/// Fuente de la barra de Windows 11, con la de Windows 10 de reserva.
const FUENTES: [&str; 2] = ["Segoe UI Variable Text", "Segoe UI"];

const ZUMO: u32 = 0xEF9F27;
/// Grosor del contorno de la jarra, en unidades del lienzo de 32×32.
const TRAZO_JARRA: f32 = 1.8;

/// Fábricas de Direct2D, DirectWrite y WIC. Vive en un único hilo (los clones comparten
/// las fábricas).
#[derive(Clone)]
pub struct Pintor {
    d2d: ID2D1Factory,
    dwrite: IDWriteFactory,
    wic: IWICImagingFactory,
    /// Familia de fuente del Nivel (la primera de [`FUENTES`] que esté instalada).
    fuente: HSTRING,
    /// Últimas sombras calculadas: desenfocarlas cuesta, y al animar una emergente se
    /// redibuja muchas veces con la misma forma.
    sombras: std::rc::Rc<std::cell::RefCell<CacheSombras>>,
    /// Las emergentes llevan fondo acrílico: su superficie se pinta translúcida y quien
    /// las enseña pone debajo el escritorio desenfocado (ver `acrilico`).
    acrilico: std::rc::Rc<std::cell::Cell<bool>>,
}

/// Lo que decide una sombra: tamaño de la imagen, caja, radio, escala y opacidades.
#[derive(Clone, Copy, PartialEq)]
struct ClaveSombra {
    ancho: u32,
    alto: u32,
    caja: Caja,
    radio: f32,
    escala: f32,
    opacidades: (f32, f32),
}

/// Sombras recordadas, de la más antigua a la más reciente.
type CacheSombras = Vec<(ClaveSombra, std::rc::Rc<Vec<f32>>)>;

/// Cuántas sombras se recuerdan.
const SOMBRAS_EN_CACHE: usize = 8;

/// Texto preparado para dibujar, en píxeles: su caja de tinta (lo que de verdad se pinta)
/// relativa al origen del texto, y su caja de línea (ancho de avance y alto de línea,
/// como la caja de un texto en CSS).
struct Texto {
    layout: IDWriteTextLayout,
    tinta_izquierda: f32,
    tinta_arriba: f32,
    tinta_ancho: f32,
    tinta_alto: f32,
    ancho: f32,
    alto: f32,
}

impl Pintor {
    pub fn nuevo() -> Result<Self> {
        let wic = fabrica_wic()?;
        unsafe {
            let d2d = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let fuente = elegir_fuente(&dwrite);
            Ok(Self {
                d2d,
                dwrite,
                wic,
                fuente,
                sombras: Default::default(),
                acrilico: Default::default(),
            })
        }
    }

    /// Prepara el texto del Nivel ("NN %", con espacio fino) a la `escala` dada.
    fn texto_nivel(&self, nivel: u8, escala: f32) -> Result<Texto> {
        self.texto(
            &format!("{nivel}\u{202F}%"),
            TAMANO_NIVEL * escala,
            DWRITE_FONT_WEIGHT_BOLD,
        )
    }

    /// Prepara `cadena` en una sola línea, con la fuente de la barra a `tamano` píxeles.
    fn texto(&self, cadena: &str, tamano: f32, peso: DWRITE_FONT_WEIGHT) -> Result<Texto> {
        // Caja de maquetación holgada: la tinta se mide como lo que sobresale de ella.
        const CAJA: f32 = 1000.0;
        unsafe {
            let formato = self.dwrite.CreateTextFormat(
                &self.fuente,
                None,
                peso,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                tamano,
                w!("es-es"),
            )?;
            let texto: Vec<u16> = cadena.encode_utf16().collect();
            let layout = self.dwrite.CreateTextLayout(&texto, &formato, CAJA, CAJA)?;
            let sobresale = layout.GetOverhangMetrics()?;
            let mut medidas = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut medidas)?;
            let tinta_izquierda = -sobresale.left;
            let tinta_arriba = -sobresale.top;
            Ok(Texto {
                layout,
                tinta_izquierda,
                tinta_arriba,
                tinta_ancho: CAJA + sobresale.right - tinta_izquierda,
                tinta_alto: CAJA + sobresale.bottom - tinta_arriba,
                ancho: medidas.widthIncludingTrailingWhitespace,
                alto: medidas.height,
            })
        }
    }

    /// Dibuja el Widget a la `escala` dada, con `alto` píxeles (el alto de la barra).
    /// El ancho lo decide el contenido. La zona `resaltada` (la que está bajo el ratón)
    /// lleva un fondo suave.
    pub fn dibujar_indicadores(
        &self,
        modelo: &ModeloIndicadores,
        tema: Tema,
        escala: f32,
        alto: u32,
        resaltada: Option<usize>,
    ) -> Result<Dibujado> {
        let barra = ModeloWidget {
            selector: None,
            indicadores: modelo.clone(),
        };
        self.dibujar_widget(&barra, tema, escala, alto, resaltada)
    }

    /// Dibuja el Widget entero: el Selector (si se ve), una barra vertical de separación y
    /// los Indicadores; o la jarra si no hay nada. Las zonas van en el orden de
    /// [`ModeloWidget::zona`].
    pub fn dibujar_widget(
        &self,
        modelo: &ModeloWidget,
        tema: Tema,
        escala: f32,
        alto: u32,
        resaltada: Option<usize>,
    ) -> Result<Dibujado> {
        let aspecto = AspectoWidget::en_reposo(modelo, resaltada);
        self.dibujar_widget_con(modelo, &aspecto, tema, escala, alto)
    }

    /// Como [`Pintor::dibujar_widget`], con el `aspecto` de un momento de sus animaciones.
    pub fn dibujar_widget_con(
        &self,
        modelo: &ModeloWidget,
        aspecto: &AspectoWidget,
        tema: Tema,
        escala: f32,
        alto: u32,
    ) -> Result<Dibujado> {
        if !modelo.muestra_jarra() || !aspecto.fantasmas.is_empty() {
            return self.dibujar_fila(modelo, aspecto, tema, escala, alto);
        }
        let ancho = ((2.0 * MARGEN + LADO_JARRA) * escala).ceil() as u32;
        let lado_px = LADO_JARRA * escala;
        let x = (MARGEN * escala).round();
        let y = ((alto as f32 - lado_px) / 2.0).round();
        let zona = aspecto.zonas.first().copied().unwrap_or_default();
        let imagen = self.pintar(ancho, alto, |rt| {
            resalte(rt, x, x + lado_px, alto, escala, tema, zona)?;
            self.jarra(rt, x, y, lado_px, tema)
        })?;
        Ok(Dibujado {
            imagen,
            // Una sola zona (la jarra) que va de 0 a `ancho`.
            zonas: std::iter::once(0..ancho).collect(),
        })
    }

    /// Fila de izquierda a derecha, centrada en vertical: el Selector, la separación y los
    /// Indicadores (con los que se están yendo en su sitio). Las posiciones se redondean a
    /// píxeles enteros para que el dibujo sea nítido.
    fn dibujar_fila(
        &self,
        modelo: &ModeloWidget,
        aspecto: &AspectoWidget,
        tema: Tema,
        escala: f32,
        alto: u32,
    ) -> Result<Dibujado> {
        let selector = modelo.selector.as_ref();
        let centro = alto as f32 / 2.0;
        let unidad_pila = ANCHO_PILA / UNIDADES_PILA.0 * escala;
        let alto_pila = UNIDADES_PILA.1 * unidad_pila;

        // Los Indicadores de la lista y, en su sitio, los que se están yendo.
        struct Elemento<'a> {
            indicador: &'a Indicador,
            aspecto: AspectoIndicador,
            /// Su zona (los que se van no tienen).
            zona: Option<usize>,
        }
        let lista = modelo.lista_indicadores();
        let primera = usize::from(selector.is_some());
        let mut elementos = Vec::with_capacity(lista.len() + aspecto.fantasmas.len());
        for i in 0..=lista.len() {
            for f in aspecto.fantasmas.iter().filter(|f| f.antes_de == i) {
                elementos.push(Elemento {
                    indicador: &f.indicador,
                    aspecto: f.aspecto,
                    zona: None,
                });
            }
            if let Some(indicador) = lista.get(i) {
                elementos.push(Elemento {
                    indicador,
                    aspecto: aspecto
                        .indicadores
                        .get(i)
                        .copied()
                        .unwrap_or_else(|| AspectoIndicador::de(indicador)),
                    zona: Some(primera + i),
                });
            }
        }

        struct Colocado<'a> {
            elemento: Elemento<'a>,
            icono_x: f32,
            pila_x: f32,
            texto: Texto,
            /// Origen del texto: su tinta empieza en `texto_x` y queda centrada en vertical.
            texto_origen: Vector2,
            /// Última columna con dibujo cuando se ve entero.
            fin: f32,
        }

        let lado_icono = LADO_ICONO * escala;
        let icono_y = (centro - lado_icono / 2.0).round();

        let mut x = (MARGEN * escala).round();
        let mut fin = x;
        // Bordes entre zonas: en mitad de la separación entre dos Indicadores, o en la
        // barra vertical entre el Selector y los Indicadores.
        let mut bordes = Vec::with_capacity(lista.len());
        let aspecto_selector =
            selector.map(|s| aspecto.selector.unwrap_or_else(|| AspectoSelector::de(s)));
        let selector = match selector {
            Some(modelo) => {
                let colocado = self.colocar_selector(modelo, x, centro, escala)?;
                fin = colocado.fin;
                Some(colocado)
            }
            None => None,
        };
        let separacion = match (&selector, elementos.is_empty()) {
            (Some(_), false) => {
                let hueco = (HUECO_SEPARACION_SELECTOR * escala).round();
                let grosor = escala.round().max(1.0);
                let sx = fin + hueco;
                bordes.push((sx + grosor / 2.0).round() as u32);
                x = sx + grosor + hueco;
                Some(sx)
            }
            _ => None,
        };
        let mut colocados = Vec::with_capacity(elementos.len());
        let mut reales = 0;
        for elemento in elementos {
            if elemento.zona.is_some() {
                if reales > 0 {
                    bordes.push(((fin + x) / 2.0).round() as u32);
                }
                reales += 1;
            }
            let a = elemento.aspecto.aparicion.clamp(0.0, 1.0);
            let icono_x = x;
            let pila_x = (x + (LADO_ICONO + SEPARACION_INTERNA) * escala).round();
            let texto_x = (pila_x + (ANCHO_PILA + SEPARACION_INTERNA) * escala).round();
            let nivel = elemento.aspecto.nivel.round().clamp(0.0, 100.0) as u8;
            let texto = self.texto_nivel(nivel, escala)?;
            let texto_origen = punto(
                texto_x - texto.tinta_izquierda,
                (centro - texto.tinta_alto / 2.0 - texto.tinta_arriba).round(),
            );
            let fin_entero = texto_x + texto.tinta_ancho;
            // Uno que aparece o se va ocupa solo parte de su sitio.
            fin = icono_x + (fin_entero - icono_x) * a;
            x = (fin + SEPARACION_ENTRE_INDICADORES * escala * a).round();
            colocados.push(Colocado {
                elemento,
                icono_x,
                pila_x,
                texto,
                texto_origen,
                fin: fin_entero,
            });
        }
        let ancho = (fin + MARGEN * escala).ceil() as u32;
        let zonas = std::iter::once(0)
            .chain(bordes.iter().copied())
            .zip(bordes.iter().copied().chain(std::iter::once(ancho)))
            .map(|(desde, hasta)| desde..hasta)
            .collect();
        let zona = |i: usize| aspecto.zonas.get(i).copied().unwrap_or_default();

        let imagen = self.pintar(ancho, alto, |rt| unsafe {
            let pila_y = (centro - alto_pila / 2.0).round();
            let color_texto = rt.CreateSolidColorBrush(&tema.color_texto(), None)?;
            let trazo = self.trazo_redondeado()?;
            if let (Some(s), Some(a)) = (&selector, aspecto_selector) {
                let z = zona(0);
                resalte(rt, s.inicio, s.fin, alto, escala, tema, z)?;
                let base = transformacion_actual(rt);
                rt.SetTransform(&(hundir(z.pulsado, (s.inicio + s.fin) / 2.0, centro) * base));
                self.pintar_selector(rt, s, &a, escala, tema)?;
                rt.SetTransform(&base);
            }
            if let Some(sx) = separacion {
                let mut color = tema.color_texto();
                color.a = OPACIDAD_SEPARACION_SELECTOR;
                let pincel = rt.CreateSolidColorBrush(&color, None)?;
                let alto_barra = (ALTO_SEPARACION_SELECTOR * escala).round();
                let arriba = (centro - alto_barra / 2.0).round();
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: sx,
                        top: arriba,
                        right: sx + escala.round().max(1.0),
                        bottom: arriba + alto_barra,
                    },
                    &pincel,
                );
            }
            for c in &colocados {
                let e = &c.elemento;
                let a = e.aspecto;
                let z = e.zona.map(zona).unwrap_or_default();
                resalte(rt, c.icono_x, c.fin, alto, escala, tema, z)?;
                // Atenuado (y lo que aparece o se va) en una capa, para que lo que se
                // solapa no se oscurezca.
                let aparicion = a.aparicion.clamp(0.0, 1.0);
                let opacidad =
                    aparicion * (1.0 - (1.0 - OPACIDAD_ATENUADO) * a.atenuado.clamp(0.0, 1.0));
                let capa = if opacidad < 0.999 {
                    let capa = rt.CreateLayer(None)?;
                    rt.PushLayer(&parametros_capa(opacidad), &capa);
                    Some(capa)
                } else {
                    None
                };
                let base = transformacion_actual(rt);
                let subida = DESPLAZAMIENTO_APARICION * escala * (1.0 - aparicion);
                let medio = (c.icono_x + c.fin) / 2.0;
                rt.SetTransform(
                    &(hundir(z.pulsado, medio, centro)
                        * Matrix3x2::translation(0.0, subida)
                        * base),
                );
                self.icono(
                    rt,
                    c.icono_x,
                    icono_y,
                    lado_icono,
                    e.indicador.tipo,
                    &color_texto,
                    &trazo,
                )?;
                let relleno = color_animado(e.indicador.tramo, &a);
                self.pila(rt, c.pila_x, pila_y, unidad_pila, a.nivel, relleno, tema)?;
                rt.DrawTextLayout(
                    c.texto_origen,
                    &c.texto.layout,
                    &color_texto,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
                rt.SetTransform(&base);
                if capa.is_some() {
                    rt.PopLayer();
                }
            }
            Ok(())
        })?;
        Ok(Dibujado { imagen, zonas })
    }

    /// Estilo de trazo con remates y uniones redondeados (jarra e iconos).
    fn trazo_redondeado(&self) -> Result<ID2D1StrokeStyle> {
        unsafe {
            self.d2d.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.0,
                    ..Default::default()
                },
                None,
            )
        }
    }

    /// Icono de trazo fino del tipo de Dispositivo (geometría de Tabler outline, rejilla
    /// de 24×24) en un cuadrado de `lado` px con la esquina en (x, y), con el `pincel`
    /// del color del texto de la barra.
    #[allow(clippy::too_many_arguments)]
    fn icono(
        &self,
        rt: &ID2D1RenderTarget,
        x: f32,
        y: f32,
        lado: f32,
        tipo: TipoDispositivo,
        pincel: &ID2D1SolidColorBrush,
        trazo: &ID2D1StrokeStyle,
    ) -> Result<()> {
        unsafe {
            let base = transformacion_actual(rt);
            rt.SetTransform(&(transformacion(x, y, lado / UNIDADES_ICONO) * base));
            let caja = |izquierda, arriba, derecha, abajo, radio| {
                rt.DrawRoundedRectangle(
                    &redondeado(izquierda, arriba, derecha, abajo, radio),
                    pincel,
                    TRAZO_ICONO,
                    trazo,
                );
            };
            let linea = |x0, y0, x1, y1| {
                rt.DrawLine(punto(x0, y0), punto(x1, y1), pincel, TRAZO_ICONO, trazo);
            };
            // Los "puntos" de Tabler (l0 .01 con remate redondo): círculos del grosor del trazo.
            let punto_relleno = |cx, cy| {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: punto(cx, cy),
                        radiusX: TRAZO_ICONO / 2.0,
                        radiusY: TRAZO_ICONO / 2.0,
                    },
                    pincel,
                );
            };

            match tipo {
                TipoDispositivo::Cascos => {
                    // headphones: dos almohadillas y la diadema M4 15 v-3 a8 8 0 0 1 16 0 v3
                    caja(4.0, 13.0, 9.0, 20.0, 2.0);
                    caja(15.0, 13.0, 20.0, 20.0, 2.0);
                    let diadema = self.d2d.CreatePathGeometry()?;
                    let sink = diadema.Open()?;
                    sink.BeginFigure(punto(4.0, 15.0), D2D1_FIGURE_BEGIN_HOLLOW);
                    sink.AddLine(punto(4.0, 12.0));
                    sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: punto(20.0, 12.0),
                        size: D2D_SIZE_F {
                            width: 8.0,
                            height: 8.0,
                        },
                        rotationAngle: 0.0,
                        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                        arcSize: D2D1_ARC_SIZE_SMALL,
                    });
                    sink.AddLine(punto(20.0, 15.0));
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    sink.Close()?;
                    rt.DrawGeometry(&diadema, pincel, TRAZO_ICONO, trazo);
                }
                TipoDispositivo::Raton => {
                    // mouse: cuerpo y rueda.
                    caja(6.0, 3.0, 18.0, 21.0, 4.0);
                    linea(12.0, 7.0, 12.0, 11.0);
                }
                TipoDispositivo::Teclado => {
                    // keyboard: marco, dos filas de teclas y la barra espaciadora.
                    caja(2.0, 6.0, 22.0, 18.0, 2.0);
                    for tecla in [6.0, 10.0, 14.0, 18.0] {
                        punto_relleno(tecla, 10.0);
                    }
                    punto_relleno(6.0, 14.0);
                    punto_relleno(18.0, 14.0);
                    linea(10.0, 14.0, 14.0, 14.0);
                }
                TipoDispositivo::Mando => {
                    // device-gamepad: cuerpo, cruceta y dos botones.
                    caja(2.0, 6.0, 22.0, 18.0, 2.0);
                    linea(6.0, 12.0, 10.0, 12.0);
                    linea(8.0, 10.0, 8.0, 14.0);
                    punto_relleno(15.0, 11.0);
                    punto_relleno(18.0, 13.0);
                }
                TipoDispositivo::Generico => {
                    // bluetooth: M7 8 l10 8 l-5 4 v-16 l5 4 l-10 8
                    let runa = self.d2d.CreatePathGeometry()?;
                    let sink = runa.Open()?;
                    sink.BeginFigure(punto(7.0, 8.0), D2D1_FIGURE_BEGIN_HOLLOW);
                    for (px, py) in [
                        (17.0, 16.0),
                        (12.0, 20.0),
                        (12.0, 4.0),
                        (17.0, 8.0),
                        (7.0, 16.0),
                    ] {
                        sink.AddLine(punto(px, py));
                    }
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    sink.Close()?;
                    rt.DrawGeometry(&runa, pincel, TRAZO_ICONO, trazo);
                }
            }

            rt.SetTransform(&base);
            Ok(())
        }
    }

    /// Pila variante 5 "contorno tenue" (`battery.svg`, unidades 30×15) con la esquina en
    /// (x, y) px: contorno y borne tenues del color del tema, relleno sólido del Tramo
    /// proporcional al Nivel (mínimo visible 1,5 unidades).
    #[allow(clippy::too_many_arguments)]
    fn pila(
        &self,
        rt: &ID2D1RenderTarget,
        x: f32,
        y: f32,
        unidad: f32,
        nivel: f32,
        relleno: D2D1_COLOR_F,
        tema: Tema,
    ) -> Result<()> {
        unsafe {
            let base = transformacion_actual(rt);
            rt.SetTransform(&(transformacion(x, y, unidad) * base));
            let mut color = tema.color_texto();
            color.a = OPACIDAD_CONTORNO_PILA;
            let contorno = rt.CreateSolidColorBrush(&color, None)?;
            let relleno = rt.CreateSolidColorBrush(&relleno, None)?;

            // Cuerpo: rect x0.6 y0.6 w25.4 h13.8 rx3, trazo 1.2.
            rt.DrawRoundedRectangle(&redondeado(0.6, 0.6, 26.0, 14.4, 3.0), &contorno, 1.2, None);

            // Borne: M27.2 5.1 h0.6 a1.6 1.6 0 0 1 1.6 1.6 v1.6 a1.6 1.6 0 0 1 -1.6 1.6 h-0.6 Z
            let borne = self.d2d.CreatePathGeometry()?;
            let sink = borne.Open()?;
            let arco = |hasta: Vector2| D2D1_ARC_SEGMENT {
                point: hasta,
                size: D2D_SIZE_F {
                    width: 1.6,
                    height: 1.6,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            };
            sink.BeginFigure(punto(27.2, 5.1), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(punto(27.8, 5.1));
            sink.AddArc(&arco(punto(29.4, 6.7)));
            sink.AddLine(punto(29.4, 8.3));
            sink.AddArc(&arco(punto(27.8, 9.9)));
            sink.AddLine(punto(27.2, 9.9));
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            rt.FillGeometry(&borne, &contorno, None);

            // Relleno: rect desde (2.4, 2.4) de alto 10.2 y ancho max(1.5, 21.8·Nivel/100),
            // recortado por el hueco interior redondeado (rx 0.9).
            let ancho = (21.8 * nivel.clamp(0.0, 100.0) / 100.0).max(1.5);
            let hueco = self
                .d2d
                .CreateRoundedRectangleGeometry(&redondeado(2.4, 2.4, 24.2, 12.6, 0.9))?;
            let relleno_nivel = self.d2d.CreateRectangleGeometry(&D2D_RECT_F {
                left: 2.4,
                top: 2.4,
                right: 2.4 + ancho,
                bottom: 12.6,
            })?;
            let forma = self.d2d.CreatePathGeometry()?;
            let sink = forma.Open()?;
            hueco.CombineWithGeometry(
                &relleno_nivel,
                D2D1_COMBINE_MODE_INTERSECT,
                None,
                0.01,
                &sink,
            )?;
            sink.Close()?;
            rt.FillGeometry(&forma, &relleno, None);

            rt.SetTransform(&base);
            Ok(())
        }
    }

    /// Pinta la superficie de las emergentes translúcida (para el fondo acrílico) o no.
    pub fn fijar_acrilico(&self, activo: bool) {
        self.acrilico.set(activo);
    }

    /// Sombra de una superficie (ver `emergentes::calcular_sombra`), de la caché si ya se
    /// calculó una igual.
    fn sombra(
        &self,
        ancho: u32,
        alto: u32,
        caja: Caja,
        radio: f32,
        escala: f32,
        opacidades: (f32, f32),
    ) -> std::rc::Rc<Vec<f32>> {
        let clave = ClaveSombra {
            ancho,
            alto,
            caja,
            radio,
            escala,
            opacidades,
        };
        let mut cache = self.sombras.borrow_mut();
        if let Some(i) = cache.iter().position(|(c, _)| *c == clave) {
            let entrada = cache.remove(i);
            let sombra = entrada.1.clone();
            cache.push(entrada);
            return sombra;
        }
        let sombra = std::rc::Rc::new(emergentes::calcular_sombra(
            ancho, alto, caja, radio, escala, opacidades,
        ));
        if cache.len() >= SOMBRAS_EN_CACHE {
            cache.remove(0);
        }
        cache.push((clave, sombra.clone()));
        sombra
    }

    /// Icono cuadrado de la jarra de `lado` píxeles (para el `.ico` del ejecutable).
    pub fn dibujar_icono(&self, lado: u32, tema: Tema) -> Result<Imagen> {
        self.pintar(lado, lado, |rt| self.jarra(rt, 0.0, 0.0, lado as f32, tema))
    }

    /// Crea un bitmap transparente de `ancho`×`alto`, ejecuta `dibujo` y devuelve los píxeles.
    fn pintar(
        &self,
        ancho: u32,
        alto: u32,
        dibujo: impl FnOnce(&ID2D1RenderTarget) -> Result<()>,
    ) -> Result<Imagen> {
        unsafe {
            let bitmap: IWICBitmap = self.wic.CreateBitmap(
                ancho,
                alto,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapCacheOnLoad,
            )?;
            let propiedades = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                // 96 ppp: trabajamos en píxeles y aplicamos la escala nosotros.
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let rt = self
                .d2d
                .CreateWicBitmapRenderTarget(&bitmap, &propiedades)?;
            // Sin ClearType: sobre fondo transparente solo vale el suavizado en grises.
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            rt.BeginDraw();
            rt.Clear(Some(&D2D1_COLOR_F::default()));
            let resultado = dibujo(&rt);
            rt.EndDraw(None, None)?;
            resultado?;
            drop(rt);

            let mut pixeles = vec![0u8; (ancho * alto * 4) as usize];
            bitmap.CopyPixels(std::ptr::null(), ancho * 4, &mut pixeles)?;
            Ok(Imagen {
                ancho,
                alto,
                pixeles,
            })
        }
    }

    /// Jarra de juice (dibujada en un lienzo de 32×32 unidades) en un cuadrado de `lado` px
    /// con la esquina en (x, y). Contorno del color del tema, trazo 1,8, zumo `#EF9F27`.
    fn jarra(&self, rt: &ID2D1RenderTarget, x: f32, y: f32, lado: f32, tema: Tema) -> Result<()> {
        unsafe {
            let base = transformacion_actual(rt);
            rt.SetTransform(&(transformacion(x, y, lado / 32.0) * base));

            let zumo = rt.CreateSolidColorBrush(&rgb(ZUMO), None)?;
            let contorno = rt.CreateSolidColorBrush(&tema.color_texto(), None)?;
            let trazo = self.trazo_redondeado()?;

            // Zumo: M8.4 14 L21.6 14 L21 27 L9 27 Z
            let liquido = self.poligono(&[(8.4, 14.0), (21.6, 14.0), (21.0, 27.0), (9.0, 27.0)])?;
            rt.FillGeometry(&liquido, &zumo, None);

            // Cuerpo con pico: M4 6 L23 6 L22 28 L8 28 L7.4 10 Z
            let cuerpo = self.poligono(&[
                (4.0, 6.0),
                (23.0, 6.0),
                (22.0, 28.0),
                (8.0, 28.0),
                (7.4, 10.0),
            ])?;
            rt.DrawGeometry(&cuerpo, &contorno, TRAZO_JARRA, &trazo);

            // Asa: M23 12 C29 12 29 22 22.4 22
            let asa = self.d2d.CreatePathGeometry()?;
            let sink = asa.Open()?;
            sink.BeginFigure(punto(23.0, 12.0), D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: punto(29.0, 12.0),
                point2: punto(29.0, 22.0),
                point3: punto(22.4, 22.0),
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
            rt.DrawGeometry(&asa, &contorno, TRAZO_JARRA, &trazo);

            rt.SetTransform(&base);
            Ok(())
        }
    }

    /// Polígono cerrado y relleno.
    fn poligono(&self, puntos: &[(f32, f32)]) -> Result<ID2D1PathGeometry> {
        unsafe {
            let geometria = self.d2d.CreatePathGeometry()?;
            let sink = geometria.Open()?;
            let (x0, y0) = puntos[0];
            sink.BeginFigure(punto(x0, y0), D2D1_FIGURE_BEGIN_FILLED);
            for &(x, y) in &puntos[1..] {
                sink.AddLine(punto(x, y));
            }
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            Ok(geometria)
        }
    }
}

/// Alto del fondo del Indicador bajo el ratón, separación a cada lado y radio (DIP).
const ALTO_RESALTE: f32 = 40.0;
const HOLGURA_RESALTE: f32 = 5.0;
const RADIO_RESALTE: f32 = 6.0;

/// Fondo suave de una zona del Widget (blanco al 8 % / negro al 6 %; pulsada, al 13 % /
/// 10 %), de la columna `desde` a `hasta` (px) más una holgura a cada lado, centrado en
/// vertical, a la opacidad de `zona.fondo`.
fn resalte(
    rt: &ID2D1RenderTarget,
    desde: f32,
    hasta: f32,
    alto: u32,
    escala: f32,
    tema: Tema,
    zona: AspectoZona,
) -> Result<()> {
    let opacidad = zona.fondo.clamp(0.0, 1.0);
    if opacidad <= 0.0 {
        return Ok(());
    }
    let holgura = (HOLGURA_RESALTE * escala).round();
    let alto_resalte = (ALTO_RESALTE * escala).round().min(alto as f32);
    let arriba = ((alto as f32 - alto_resalte) / 2.0).round();
    let (normal, pulsado) = match tema {
        Tema::Oscuro => (rgba(0xFFFFFF, 0.08), rgba(0xFFFFFF, 0.13)),
        Tema::Claro => (rgba(0x000000, 0.06), rgba(0x000000, 0.10)),
    };
    let mut color = emergentes::mezclar(normal, pulsado, zona.pulsado);
    color.a *= opacidad;
    unsafe {
        let pincel = rt.CreateSolidColorBrush(&color, None)?;
        let radio = RADIO_RESALTE * escala;
        rt.FillRoundedRectangle(
            &redondeado(
                desde - holgura,
                arriba,
                hasta + holgura,
                arriba + alto_resalte,
                radio,
            ),
            &pincel,
        );
    }
    Ok(())
}

/// Lo que se hunde una zona pulsada (M7): al 97 %, alrededor de su centro.
fn hundir(pulsado: f32, cx: f32, cy: f32) -> Matrix3x2 {
    let k = 1.0 - 0.03 * pulsado.clamp(0.0, 1.0);
    if k >= 1.0 {
        return Matrix3x2::identity();
    }
    Matrix3x2::scale_around(k, k, punto(cx, cy))
}

/// Relleno de la Pila en un momento de sus animaciones: el color del Tramo (fundiéndose
/// desde el anterior si acaba de cambiar) y, si se está atenuando, hacia el gris.
fn color_animado(tramo: Tramo, a: &AspectoIndicador) -> D2D1_COLOR_F {
    let color = match a.color_desde {
        Some((desde, progreso)) => {
            emergentes::mezclar(color_tramo(desde), color_tramo(tramo), progreso)
        }
        None => color_tramo(tramo),
    };
    emergentes::mezclar(color, rgb(GRIS_PILA), a.atenuado)
}

/// Lo que sube un Indicador al aparecer (y baja al irse), en DIP.
const DESPLAZAMIENTO_APARICION: f32 = 4.0;

/// Cómo se ve el Widget en un momento de sus animaciones.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AspectoWidget {
    /// Por zona, en el orden de [`ModeloWidget::zona`].
    pub zonas: Vec<AspectoZona>,
    /// Por Indicador de la lista, en orden.
    pub indicadores: Vec<AspectoIndicador>,
    /// Indicadores que ya no están en la lista y se están yendo (M10).
    pub fantasmas: Vec<IndicadorQueSeVa>,
    pub selector: Option<AspectoSelector>,
}

impl AspectoWidget {
    /// Quieto, con la zona `resaltada` bajo el ratón.
    pub fn en_reposo(modelo: &ModeloWidget, resaltada: Option<usize>) -> Self {
        let zonas = (0..=modelo.lista_indicadores().len())
            .map(|i| AspectoZona {
                fondo: if resaltada == Some(i) { 1.0 } else { 0.0 },
                pulsado: 0.0,
            })
            .collect();
        Self {
            zonas,
            indicadores: modelo
                .lista_indicadores()
                .iter()
                .map(AspectoIndicador::de)
                .collect(),
            fantasmas: Vec::new(),
            selector: modelo.selector.as_ref().map(AspectoSelector::de),
        }
    }
}

/// Fondo de una zona: cuánto se ve (0–1) y cuánto está pulsada (0–1).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AspectoZona {
    pub fondo: f32,
    pub pulsado: f32,
}

/// Un Indicador en un momento de sus animaciones.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AspectoIndicador {
    /// Nivel que se enseña (cuenta hacia el de verdad, M8).
    pub nivel: f32,
    /// Tramo del que viene el color y cuánto se ha fundido ya hacia el actual.
    pub color_desde: Option<(Tramo, f32)>,
    /// 0 normal, 1 atenuado (M9).
    pub atenuado: f32,
    /// 0 sin sitio ni opacidad, 1 entero (M10).
    pub aparicion: f32,
}

impl AspectoIndicador {
    /// Quieto, tal como dice el modelo.
    pub fn de(indicador: &Indicador) -> Self {
        Self {
            nivel: f32::from(indicador.nivel),
            color_desde: None,
            atenuado: if indicador.atenuado { 1.0 } else { 0.0 },
            aparicion: 1.0,
        }
    }
}

/// Un Indicador que se está yendo: se pinta antes del Indicador `antes_de` de la lista.
#[derive(Debug, Clone, PartialEq)]
pub struct IndicadorQueSeVa {
    pub antes_de: usize,
    pub indicador: Indicador,
    pub aspecto: AspectoIndicador,
}

/// El Selector en un momento de sus animaciones.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AspectoSelector {
    /// Parte llena de la línea de Volumen (M11, M12).
    pub fraccion: f32,
    /// 0 normal, 1 silenciado: icono y nombre atenuados (M12).
    pub silencio: f32,
    /// Entrada del nombre tras cambiar de Salida: 0 recién cambiado, 1 en su sitio (M13).
    pub nombre: f32,
    /// Tamaño del icono (rebote al silenciar, M12): 1 normal.
    pub rebote: f32,
}

impl AspectoSelector {
    /// Quieto, tal como dice el modelo.
    pub fn de(selector: &ModeloSelector) -> Self {
        Self {
            fraccion: selector.fraccion(),
            silencio: if selector.silenciado { 1.0 } else { 0.0 },
            nombre: 1.0,
            rebote: 1.0,
        }
    }
}

/// Escala uniforme `unidad` y traslado a (x, y).
/// La transformación que tiene ahora el lienzo: los dibujos se colocan encima de ella
/// (así se puede encoger o girar algo ya colocado).
fn transformacion_actual(rt: &ID2D1RenderTarget) -> Matrix3x2 {
    let mut m = Matrix3x2::identity();
    unsafe { rt.GetTransform(&mut m) };
    m
}

fn transformacion(x: f32, y: f32, unidad: f32) -> Matrix3x2 {
    Matrix3x2 {
        M11: unidad,
        M12: 0.0,
        M21: 0.0,
        M22: unidad,
        M31: x,
        M32: y,
    }
}

fn redondeado(
    izquierda: f32,
    arriba: f32,
    derecha: f32,
    abajo: f32,
    radio: f32,
) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: izquierda,
            top: arriba,
            right: derecha,
            bottom: abajo,
        },
        radiusX: radio,
        radiusY: radio,
    }
}

fn punto(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

/// Color `hex` con opacidad `a`.
fn rgba(hex: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { a, ..rgb(hex) }
}

fn rgb(hex: u32) -> D2D1_COLOR_F {
    let canal = |desplazamiento: u32| ((hex >> desplazamiento) & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F {
        r: canal(16),
        g: canal(8),
        b: canal(0),
        a: 1.0,
    }
}

/// La primera familia de [`FUENTES`] instalada en el sistema.
fn elegir_fuente(dwrite: &IDWriteFactory) -> HSTRING {
    let instalada = |nombre: &HSTRING| unsafe {
        let mut coleccion = None;
        if dwrite
            .GetSystemFontCollection(&mut coleccion, false)
            .is_err()
        {
            return false;
        }
        let Some(coleccion) = coleccion else {
            return false;
        };
        let (mut indice, mut existe) = (0, Default::default());
        coleccion
            .FindFamilyName(nombre, &mut indice, &mut existe)
            .is_ok()
            && existe.as_bool()
    };
    FUENTES
        .into_iter()
        .map(HSTRING::from)
        .find(instalada)
        .unwrap_or_else(|| HSTRING::from(FUENTES[FUENTES.len() - 1]))
}

fn fabrica_wic() -> Result<IWICImagingFactory> {
    unsafe {
        // Puede devolver S_FALSE o RPC_E_CHANGED_MODE si el hilo ya tiene COM: no importa.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
    }
}

// ---------- PNG ----------

/// Codifica la imagen como PNG (BGRA sin premultiplicar).
pub fn codificar_png(img: &Imagen) -> Result<Vec<u8>> {
    let directo = despremultiplicar(&img.pixeles);
    unsafe {
        let wic = fabrica_wic()?;
        let flujo = CreateStreamOnHGlobal(Default::default(), true)?;
        let codificador = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        codificador.Initialize(&flujo, WICBitmapEncoderNoCache)?;
        let mut marco = None;
        codificador.CreateNewFrame(&mut marco, std::ptr::null_mut())?;
        let marco = marco.expect("CreateNewFrame sin marco");
        marco.Initialize(None)?;
        marco.SetSize(img.ancho, img.alto)?;
        let mut formato = GUID_WICPixelFormat32bppBGRA;
        marco.SetPixelFormat(&mut formato)?;
        marco.WritePixels(img.alto, img.ancho * 4, &directo)?;
        marco.Commit()?;
        codificador.Commit()?;

        let mut estado = Default::default();
        flujo.Stat(&mut estado, STATFLAG_NONAME)?;
        flujo.Seek(0, STREAM_SEEK_SET, None)?;
        let mut bytes = vec![0u8; estado.cbSize as usize];
        let mut leidos = 0u32;
        flujo
            .Read(
                bytes.as_mut_ptr().cast(),
                bytes.len() as u32,
                Some(&mut leidos),
            )
            .ok()?;
        bytes.truncate(leidos as usize);
        Ok(bytes)
    }
}

/// Decodifica un PNG a una imagen BGRA premultiplicada.
pub fn decodificar_png(bytes: &[u8]) -> Result<Imagen> {
    unsafe {
        let wic = fabrica_wic()?;
        let flujo = wic.CreateStream()?;
        flujo.InitializeFromMemory(bytes)?;
        let decodificador =
            wic.CreateDecoderFromStream(&flujo, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let marco = decodificador.GetFrame(0)?;
        let conversor = wic.CreateFormatConverter()?;
        conversor.Initialize(
            &marco,
            &GUID_WICPixelFormat32bppBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let (mut ancho, mut alto) = (0, 0);
        conversor.GetSize(&mut ancho, &mut alto)?;
        let mut pixeles = vec![0u8; (ancho * alto * 4) as usize];
        conversor.CopyPixels(std::ptr::null(), ancho * 4, &mut pixeles)?;
        Ok(Imagen {
            ancho,
            alto,
            pixeles: premultiplicar(&pixeles),
        })
    }
}

fn despremultiplicar(pixeles: &[u8]) -> Vec<u8> {
    let mut salida = pixeles.to_vec();
    for p in salida.as_chunks_mut::<4>().0 {
        let a = p[3] as u32;
        for c in &mut p[..3] {
            // Píxel totalmente transparente (a = 0): color 0.
            *c = (*c as u32 * 255 + a / 2)
                .checked_div(a)
                .map_or(0, |v| v.min(255) as u8);
        }
    }
    salida
}

fn premultiplicar(pixeles: &[u8]) -> Vec<u8> {
    let mut salida = pixeles.to_vec();
    for p in salida.as_chunks_mut::<4>().0 {
        let a = p[3] as u32;
        for c in &mut p[..3] {
            *c = ((*c as u32 * a + 127) / 255) as u8;
        }
    }
    salida
}
