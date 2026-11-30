//! Dibujo: convierte el modelo del Widget en una imagen de 32 bits con alfa por píxel
//! (Direct2D sobre un bitmap WIC). La misma función sirve para la barra, para el icono
//! del `.exe` y para las pruebas de instantánea.
//!
//! Medidas en DIP (1 DIP = 1 px al 100 %); la `escala` las pasa a píxeles.

use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_CAP_STYLE_ROUND, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_LINE_JOIN_ROUND,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1CreateFactory, ID2D1Factory, ID2D1PathGeometry, ID2D1RenderTarget,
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
use windows::core::Result;
use windows_numerics::{Matrix3x2, Vector2};

use crate::nucleo::ModeloWidget;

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

// ---------- Medidas (DIP) ----------

/// Lado de la jarra cuando el Widget no tiene Indicadores.
const LADO_JARRA: f32 = 20.0;
/// Hueco a izquierda y derecha del contenido (zona de clic, separación de la bandeja).
const MARGEN: f32 = 6.0;

const ZUMO: u32 = 0xEF9F27;
/// Grosor del contorno de la jarra, en unidades del lienzo de 32×32.
const TRAZO_JARRA: f32 = 1.8;

/// Fábricas de Direct2D y WIC. Vive en un único hilo.
pub struct Pintor {
    d2d: ID2D1Factory,
    wic: IWICImagingFactory,
}

impl Pintor {
    pub fn nuevo() -> Result<Self> {
        let wic = fabrica_wic()?;
        let d2d = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        Ok(Self { d2d, wic })
    }

    /// Dibuja el Widget a la `escala` dada, con `alto` píxeles (el alto de la barra).
    /// El ancho lo decide el contenido.
    pub fn dibujar_widget(
        &self,
        modelo: &ModeloWidget,
        tema: Tema,
        escala: f32,
        alto: u32,
    ) -> Result<Imagen> {
        match modelo {
            ModeloWidget::Jarra => {
                let ancho = ((2.0 * MARGEN + LADO_JARRA) * escala).ceil() as u32;
                let lado_px = LADO_JARRA * escala;
                let x = (MARGEN * escala).round();
                let y = ((alto as f32 - lado_px) / 2.0).round();
                self.pintar(ancho, alto, |rt| self.jarra(rt, x, y, lado_px, tema))
            }
        }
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
            let unidad = lado / 32.0;
            rt.SetTransform(&Matrix3x2 {
                M11: unidad,
                M12: 0.0,
                M21: 0.0,
                M22: unidad,
                M31: x,
                M32: y,
            });

            let zumo = rt.CreateSolidColorBrush(&rgb(ZUMO), None)?;
            let contorno = rt.CreateSolidColorBrush(&tema.color_texto(), None)?;
            let trazo = self.d2d.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.0,
                    ..Default::default()
                },
                None,
            )?;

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

            rt.SetTransform(&Matrix3x2::identity());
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

fn punto(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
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
