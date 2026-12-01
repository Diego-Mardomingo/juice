//! Fondo acrílico de las emergentes (E10): lo que hay detrás, desenfocado y más saturado,
//! bajo una superficie translúcida, como los menús de Windows 11.
//!
//! No usa la API no documentada de composición: al abrir una emergente se captura el
//! escritorio de detrás (sin las ventanas en capas, así que juice no sale en la captura), se
//! reduce, se desenfoca y se guarda. Después [`componer`] lo pone debajo de la superficie
//! de cada imagen. Si algo cambia detrás mientras la emergente está abierta, el fondo no
//! se entera: las emergentes duran poco.

use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, ReleaseDC, SRCCOPY, SelectObject,
};

use crate::dibujo::{Caja, Imagen};

/// Cuánto se reduce la captura antes de desenfocarla (el desenfoque es grande: no se
/// nota y cuesta 16 veces menos).
const REDUCCION: usize = 4;
/// Desenfoque (desviación de la gaussiana) en DIP, como `blur(30px)`.
const DESENFOQUE: f32 = 30.0;
/// Saturación del fondo, como `saturate(1.6)`.
const SATURACION: f32 = 1.6;
/// Grano: variación máxima por píxel (de 0 a 1), para que no se vea plano.
const GRANO: f32 = 0.012;

/// El escritorio de detrás, reducido y desenfocado.
pub struct Fondo {
    /// Esquina de la zona capturada en pantalla.
    izquierda: i32,
    arriba: i32,
    ancho: usize,
    alto: usize,
    /// RGB de 0 a 1, fila a fila.
    pixeles: Vec<[f32; 3]>,
}

impl Fondo {
    /// Color (RGB 0–1) del punto de pantalla (x, y), interpolado; fuera de la zona, el del
    /// borde más cercano.
    fn color(&self, x: f32, y: f32) -> [f32; 3] {
        let fx = ((x - self.izquierda as f32) / REDUCCION as f32 - 0.5)
            .clamp(0.0, (self.ancho - 1) as f32);
        let fy =
            ((y - self.arriba as f32) / REDUCCION as f32 - 0.5).clamp(0.0, (self.alto - 1) as f32);
        let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.ancho - 1), (y0 + 1).min(self.alto - 1));
        let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
        let p = |x: usize, y: usize| self.pixeles[y * self.ancho + x];
        let mut c = [0.0; 3];
        for (i, canal) in c.iter_mut().enumerate() {
            let arriba = p(x0, y0)[i] * (1.0 - tx) + p(x1, y0)[i] * tx;
            let abajo = p(x0, y1)[i] * (1.0 - tx) + p(x1, y1)[i] * tx;
            *canal = arriba * (1.0 - ty) + abajo * ty;
        }
        c
    }
}

/// Captura la zona `zona` de la pantalla y la prepara como fondo acrílico a la `escala`
/// dada. `None` si Windows no deja capturarla.
pub fn capturar(zona: RECT, escala: f32) -> Option<Fondo> {
    let ancho = (zona.right - zona.left).max(0) as usize;
    let alto = (zona.bottom - zona.top).max(0) as usize;
    if ancho < REDUCCION || alto < REDUCCION {
        return None;
    }
    let bgra = capturar_pantalla(zona.left, zona.top, ancho, alto)?;
    // Reducir: media de cada bloque de REDUCCION × REDUCCION.
    let (an, al) = (ancho / REDUCCION, alto / REDUCCION);
    let mut canales = [
        vec![0f32; an * al],
        vec![0f32; an * al],
        vec![0f32; an * al],
    ];
    let n = (REDUCCION * REDUCCION) as f32 * 255.0;
    for y in 0..al {
        for x in 0..an {
            let mut suma = [0u32; 3];
            for dy in 0..REDUCCION {
                let fila = (y * REDUCCION + dy) * ancho;
                for dx in 0..REDUCCION {
                    let p = &bgra[(fila + x * REDUCCION + dx) * 4..][..3];
                    suma[0] += u32::from(p[2]);
                    suma[1] += u32::from(p[1]);
                    suma[2] += u32::from(p[0]);
                }
            }
            for c in 0..3 {
                canales[c][y * an + x] = suma[c] as f32 / n;
            }
        }
    }
    let sigma = DESENFOQUE * escala / REDUCCION as f32;
    for canal in &mut canales {
        desenfocar(canal, an, al, sigma);
    }
    let pixeles = (0..an * al)
        .map(|i| saturar([canales[0][i], canales[1][i], canales[2][i]]))
        .collect();
    Some(Fondo {
        izquierda: zona.left,
        arriba: zona.top,
        ancho: an,
        alto: al,
        pixeles,
    })
}

/// Sube la saturación de un color RGB (0–1).
fn saturar(c: [f32; 3]) -> [f32; 3] {
    let luz = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    c.map(|v| (luz + (v - luz) * SATURACION).clamp(0.0, 1.0))
}

/// Pone el `fondo` debajo de la superficie (`caja`, esquinas de `radio` px) de una imagen
/// cuya esquina está en `esquina` (pantalla). Sin fondo, pone el color `solido` (RGB 0–1):
/// la superficie queda opaca, como sin acrílico.
pub fn componer(
    imagen: &mut Imagen,
    caja: Caja,
    radio: f32,
    esquina: POINT,
    fondo: Option<&Fondo>,
    solido: [f32; 3],
) {
    let ancho = imagen.ancho as usize;
    let (x0, y0) = (caja.x as f32, caja.y as f32);
    let (x1, y1) = (x0 + caja.ancho as f32, y0 + caja.alto as f32);
    let filas = caja.y.max(0) as usize..((caja.y + caja.alto) as usize).min(imagen.alto as usize);
    let columnas = caja.x.max(0) as usize..((caja.x + caja.ancho) as usize).min(ancho);
    for y in filas {
        for x in columnas.clone() {
            // Cuánto del píxel cae dentro de la forma redondeada.
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let qx = (px - (x0 + x1) / 2.0).abs() - ((x1 - x0) / 2.0 - radio);
            let qy = (py - (y0 + y1) / 2.0).abs() - ((y1 - y0) / 2.0 - radio);
            let fuera = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
            let distancia = fuera + qx.max(qy).min(0.0) - radio;
            let cubre = (0.5 - distancia).clamp(0.0, 1.0);
            if cubre <= 0.0 {
                continue;
            }
            let color = match fondo {
                Some(f) => {
                    let c = f.color(esquina.x as f32 + px, esquina.y as f32 + py);
                    let g = grano(x as u32, y as u32);
                    c.map(|v| (v + g).clamp(0.0, 1.0))
                }
                None => solido,
            };
            let pixel = &mut imagen.pixeles[(y * ancho + x) * 4..][..4];
            let a = f32::from(pixel[3]) / 255.0;
            // Lo pintado (premultiplicado) por encima del fondo.
            let debajo = cubre * (1.0 - a);
            for (i, canal) in [2usize, 1, 0].into_iter().enumerate() {
                let v = f32::from(pixel[canal]) / 255.0 + color[i] * debajo;
                pixel[canal] = (v * 255.0).round().clamp(0.0, 255.0) as u8;
            }
            pixel[3] = ((a + debajo) * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// Grano fijo por píxel, entre −GRANO y +GRANO.
fn grano(x: u32, y: u32) -> f32 {
    let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65535.0 * 2.0 * GRANO - GRANO
}

/// Gaussiana aproximada con tres pasadas de caja en cada eje (bordes repetidos).
fn desenfocar(datos: &mut [f32], ancho: usize, alto: usize, sigma: f32) {
    let ideal = (12.0 * sigma * sigma / 3.0 + 1.0).sqrt();
    let r = (((ideal - 1.0) / 2.0).round() as usize).max(1);
    let mut aux = vec![0f32; datos.len()];
    for _ in 0..3 {
        caja_filas(datos, &mut aux, ancho, alto, r);
        caja_columnas(&aux, datos, ancho, alto, r);
    }
}

fn caja_filas(origen: &[f32], destino: &mut [f32], ancho: usize, alto: usize, r: usize) {
    let ventana = (2 * r + 1) as f32;
    for y in 0..alto {
        let fila = &origen[y * ancho..(y + 1) * ancho];
        let valor = |i: isize| fila[i.clamp(0, ancho as isize - 1) as usize];
        let mut suma: f32 = (-(r as isize)..=r as isize).map(valor).sum();
        for x in 0..ancho {
            destino[y * ancho + x] = suma / ventana;
            let x = x as isize;
            suma += valor(x + r as isize + 1) - valor(x - r as isize);
        }
    }
}

fn caja_columnas(origen: &[f32], destino: &mut [f32], ancho: usize, alto: usize, r: usize) {
    let ventana = (2 * r + 1) as f32;
    for x in 0..ancho {
        let valor = |i: isize| origen[i.clamp(0, alto as isize - 1) as usize * ancho + x];
        let mut suma: f32 = (-(r as isize)..=r as isize).map(valor).sum();
        for y in 0..alto {
            destino[y * ancho + x] = suma / ventana;
            let y = y as isize;
            suma += valor(y + r as isize + 1) - valor(y - r as isize);
        }
    }
}

/// Píxeles BGRA de la zona de pantalla, de arriba abajo. Sin `CAPTUREBLT`, las ventanas
/// en capas (las emergentes de juice) no salen.
fn capturar_pantalla(x: i32, y: i32, ancho: usize, alto: usize) -> Option<Vec<u8>> {
    unsafe {
        let pantalla = GetDC(None);
        if pantalla.is_invalid() {
            return None;
        }
        let dc = CreateCompatibleDC(Some(pantalla));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: ancho as i32,
                biHeight: -(alto as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let resultado = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
        {
            Ok(dib) => {
                let anterior = SelectObject(dc, dib.into());
                let copiado = BitBlt(
                    dc,
                    0,
                    0,
                    ancho as i32,
                    alto as i32,
                    Some(pantalla),
                    x,
                    y,
                    SRCCOPY,
                )
                .is_ok();
                let pixeles = copiado.then(|| {
                    std::slice::from_raw_parts(bits.cast::<u8>(), ancho * alto * 4).to_vec()
                });
                SelectObject(dc, anterior);
                let _ = DeleteObject(dib.into());
                pixeles
            }
            Err(_) => None,
        };
        let _ = DeleteDC(dc);
        ReleaseDC(None, pantalla);
        resultado
    }
}
