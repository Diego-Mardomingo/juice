//! Ventanas emergentes de juice: la ficha (al pasar el ratón), los menús y el desplegable
//! de Salidas de audio, con el estilo propio de la variante A "Ficha". Son ventanas en
//! capas (alfa por píxel) encima de la barra, dibujadas por el Pintor.
//!
//! - La ficha no se activa ni recibe el ratón: solo se enseña y se esconde.
//! - El menú se activa para recibir el teclado (flechas, Intro, Esc) y se cierra al elegir,
//!   al hacer clic fuera (pierde la activación) o con Esc. Al elegir avisa a su dueño con
//!   [`WM_JUICE_ACCION`] (la acción se recoge con [`tomar_accion`]); al cerrarse, con
//!   [`WM_JUICE_MENU_CERRADO`].
//! - El desplegable de Salidas se activa igual que el menú (teclado: flechas, Intro, Esc) y
//!   se cierra al elegir una Salida, con Esc o al hacer clic fuera; arrastrar el
//!   deslizador no lo cierra. Manda sus acciones (Volumen, silencio, elegir Salida) como el
//!   menú y al cerrarse avisa también con [`WM_JUICE_MENU_CERRADO`].

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetMonitorInfoW,
    MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, SelectObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_DELETE,
    VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SPACE, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GWL_EXSTYLE, GetWindowLongPtrW, GetWindowRect,
    HWND_TOPMOST, IDC_ARROW, IsWindow, LoadCursorW, MA_NOACTIVATE, PostMessageW, RegisterClassExW,
    SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, ULW_ALPHA, UpdateLayeredWindow, WA_INACTIVE,
    WINDOW_EX_STYLE, WM_ACTIVATE, WM_APP, WM_CAPTURECHANGED, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCHITTEST, WM_RBUTTONDOWN,
    WM_RBUTTONUP, WNDCLASSEXW, WNDPROC, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{Error, PCWSTR, Result, w};

use crate::acrilico::{self, Fondo};
use crate::animacion::{Animado, Curva, duracion, efectos_activos, pedir_fotogramas};
use crate::dibujo::{
    AspectoDesplegable, AspectoMenu, Caja, DesplegableDibujado, Ficha, Imagen, MenuDibujado,
    Objetivo, Pintor, Resalte, ResalteMenu, Tema, color_superficie, radio_superficie,
};
use crate::menu::{Accion, Direccion, Elemento, Menu};
use crate::selector::{ModeloDesplegable, volumen_con_rueda, volumen_en};

mod ficha;
pub use ficha::{
    abrir_ficha_dispositivo, actualizar_ficha_dispositivo, cerrar_ficha_dispositivo,
    ficha_dispositivo_abierta,
};

/// El menú ha elegido una acción: el dueño la recoge con [`tomar_accion`].
pub const WM_JUICE_ACCION: u32 = WM_APP + 5;
/// El menú se ha cerrado (con o sin elegir nada).
pub const WM_JUICE_MENU_CERRADO: u32 = WM_APP + 6;

/// Separación entre una ventana emergente y el borde superior de la barra, en DIP.
const SEPARACION_BARRA: f32 = 8.0;
/// Separación entre el menú y su submenú, en DIP.
const SEPARACION_SUBMENU: f32 = 2.0;

const CLASE_FICHA: PCWSTR = w!("juice.ficha");
const CLASE_MENU: PCWSTR = w!("juice.menu");

/// Dónde colocar una ventana emergente: encima de la barra de tareas (`barra`, en
/// coordenadas de pantalla) y centrada sobre la columna `centro_x`.
#[derive(Debug, Clone, Copy)]
pub struct Ancla {
    pub centro_x: i32,
    pub barra: RECT,
    pub tema: Tema,
    pub escala: f32,
}

/// Esquina de la imagen para que la superficie `caja` quede encima de la barra, centrada
/// sobre el ancla y sin salirse de los lados de la barra.
fn colocar_encima(ancla: &Ancla, caja: Caja) -> POINT {
    let RECT {
        left, right, top, ..
    } = ancla.barra;
    let separacion = (SEPARACION_BARRA * ancla.escala).round() as i32;
    let x = (ancla.centro_x - caja.ancho / 2).clamp(left, (right - caja.ancho).max(left));
    let y = top - separacion - caja.alto;
    POINT {
        x: x - caja.x,
        y: y - caja.y,
    }
}

// ---------- Capa: ventana emergente en capas ----------

/// Ventana emergente en capas, propiedad de `dueno`, siempre encima. Se destruye al soltarla.
struct Capa {
    hwnd: HWND,
}

impl Capa {
    fn crear(dueno: HWND, clase: PCWSTR, estilo: WINDOW_EX_STYLE) -> Result<Self> {
        Self::crear_con(dueno, clase, estilo, Some(procedimiento))
    }

    /// Como `crear`, con su propio procedimiento de ventana.
    fn crear_con(
        dueno: HWND,
        clase: PCWSTR,
        estilo: WINDOW_EX_STYLE,
        procedimiento: WNDPROC,
    ) -> Result<Self> {
        unsafe {
            let instancia = GetModuleHandleW(None)?;
            let registro = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: procedimiento,
                hInstance: instancia.into(),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: clase,
                ..Default::default()
            };
            // Falla si ya está registrada: no importa.
            RegisterClassExW(&registro);
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | estilo,
                clase,
                w!("juice"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                Some(dueno),
                None,
                Some(instancia.into()),
                None,
            )?;
            Ok(Self { hwnd })
        }
    }

    /// Pone la imagen con su esquina en `donde` (pantalla) y opacidad `alfa`, y la enseña
    /// sin activarla.
    fn presentar(&self, imagen: &Imagen, donde: POINT, alfa: u8) -> Result<()> {
        unsafe {
            pintar_capa_con_alfa(self.hwnd, imagen, Some(donde), false, alfa)?;
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            // Por encima de la barra, que también es "siempre encima".
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        Ok(())
    }
}

impl Drop for Capa {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// Copia la imagen (BGRA premultiplicado) a un DIB y la presenta en la ventana en capas
/// `hwnd` con alfa por píxel, en `donde` (pantalla) si se indica.
///
/// Los píxeles con alfa 0 dejan pasar el ratón a lo que haya debajo. Con `todo_recibe_raton`
/// se les da alfa 1 (negro al 0,4 %, invisible) para que todo el rectángulo reciba el ratón.
///
/// # Safety
/// `hwnd` tiene que ser una ventana en capas (`WS_EX_LAYERED`).
pub(crate) unsafe fn pintar_capa(
    hwnd: HWND,
    imagen: &Imagen,
    donde: Option<POINT>,
    todo_recibe_raton: bool,
) -> Result<()> {
    unsafe { pintar_capa_con_alfa(hwnd, imagen, donde, todo_recibe_raton, 255) }
}

/// Como [`pintar_capa`], con toda la ventana a la opacidad `alfa` (0–255).
///
/// # Safety
/// `hwnd` tiene que ser una ventana en capas (`WS_EX_LAYERED`).
unsafe fn pintar_capa_con_alfa(
    hwnd: HWND,
    imagen: &Imagen,
    donde: Option<POINT>,
    todo_recibe_raton: bool,
    alfa: u8,
) -> Result<()> {
    unsafe {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: imagen.ancho as i32,
                biHeight: -(imagen.alto as i32), // de arriba abajo
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return Err(Error::from_thread());
        }
        let mut bits = std::ptr::null_mut();
        let resultado = (|| {
            let dib = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let destino = std::slice::from_raw_parts_mut(bits.cast::<u8>(), imagen.pixeles.len());
            destino.copy_from_slice(&imagen.pixeles);
            if todo_recibe_raton {
                for pixel in destino.as_chunks_mut::<4>().0 {
                    if pixel[3] == 0 {
                        *pixel = [0, 0, 0, 1];
                    }
                }
            }
            let anterior = SelectObject(dc, dib.into());
            let mezcla = mezcla(alfa);
            let tamano = SIZE {
                cx: imagen.ancho as i32,
                cy: imagen.alto as i32,
            };
            let r = UpdateLayeredWindow(
                hwnd,
                None,
                donde.as_ref().map(|p| p as *const POINT),
                Some(&tamano),
                Some(dc),
                Some(&POINT::default()),
                Default::default(),
                Some(&mezcla),
                ULW_ALPHA,
            );
            SelectObject(dc, anterior);
            let _ = DeleteObject(dib.into());
            r
        })();
        let _ = DeleteDC(dc);
        resultado
    }
}

fn mezcla(alfa: u8) -> BLENDFUNCTION {
    BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: alfa,
        AlphaFormat: AC_SRC_ALPHA as u8,
    }
}

/// Mueve la ventana en capas `hwnd` a `donde` y le pone la opacidad `alfa`, sin
/// redibujarla (lo que cuesta un fotograma de una aparición).
fn mover_capa(hwnd: HWND, donde: POINT, alfa: u8) {
    unsafe {
        let _ = UpdateLayeredWindow(
            hwnd,
            None,
            Some(&donde),
            None,
            None,
            None,
            Default::default(),
            Some(&mezcla(alfa)),
            ULW_ALPHA,
        );
    }
}

// ---------- Fondo acrílico (E10) ----------

thread_local! {
    /// Las emergentes llevan fondo acrílico.
    static ACRILICO: Cell<bool> = const { Cell::new(false) };
    /// El escritorio de detrás, capturado al abrir la última emergente.
    static FONDO: RefCell<Option<Fondo>> = const { RefCell::new(None) };
}

/// Activa o quita el fondo acrílico de las emergentes (el `pintor` pinta entonces su
/// superficie translúcida).
pub fn activar_acrilico(pintor: &Pintor, activo: bool) {
    ACRILICO.set(activo);
    pintor.fijar_acrilico(activo);
}

/// Captura el escritorio donde pueden caer las emergentes de este `ancla`.
fn capturar_fondo(ancla: &Ancla) {
    if !ACRILICO.get() {
        return;
    }
    let s = ancla.escala;
    let trabajo = area_de_trabajo(POINT {
        x: ancla.centro_x,
        y: ancla.barra.top,
    });
    let alcance = (600.0 * s) as i32;
    let zona = RECT {
        left: (ancla.centro_x - alcance).max(trabajo.left),
        right: (ancla.centro_x + alcance).min(trabajo.right),
        top: (ancla.barra.top - (800.0 * s) as i32).max(trabajo.top),
        bottom: ancla.barra.top.min(trabajo.bottom),
    };
    FONDO.set(acrilico::capturar(zona, s));
}

/// Pone el fondo acrílico bajo la superficie (`caja`) de una imagen que va con su esquina
/// en `esquina` (pantalla). Sin captura, la superficie queda opaca.
fn poner_acrilico(imagen: &mut Imagen, caja: Caja, esquina: POINT, tema: Tema, escala: f32) {
    if !ACRILICO.get() {
        return;
    }
    FONDO.with_borrow(|fondo| {
        acrilico::componer(
            imagen,
            caja,
            radio_superficie(escala),
            esquina,
            fondo.as_ref(),
            color_superficie(tema),
        );
    });
}

// ---------- Aparición: cómo entra y sale una emergente (M1, M2, M5) ----------

/// Cuánto sube al aparecer y baja al irse una emergente, en DIP.
const DESPLAZAMIENTO_APARICION: f32 = 4.0;
/// Cuánto se desliza el submenú desde el lado del menú, en DIP.
const DESPLAZAMIENTO_SUBMENU: f32 = 6.0;

/// Opacidad (0–1) y desplazamiento (px) animados de una emergente sobre su sitio.
#[derive(Debug, Clone, Copy)]
struct Aparicion {
    alfa: Animado,
    dx: Animado,
    dy: Animado,
}

impl Aparicion {
    /// Quieta y a la vista.
    fn quieta() -> Self {
        Self {
            alfa: Animado::quieto(1.0),
            dx: Animado::quieto(0.0),
            dy: Animado::quieto(0.0),
        }
    }

    /// Entrando: de transparente y desplazada (`dx`, `dy` px) a su sitio.
    fn entrando(ahora: Instant, dx: f32, dy: f32) -> Self {
        let mut a = Self {
            alfa: Animado::quieto(0.0),
            dx: Animado::quieto(dx),
            dy: Animado::quieto(dy),
        };
        a.alfa.ir_a(1.0, ahora, duracion(160), Curva::SalidaSuave);
        a.dx.ir_a(0.0, ahora, duracion(180), Curva::SalidaSuave);
        a.dy.ir_a(0.0, ahora, duracion(180), Curva::SalidaSuave);
        a
    }

    /// Empieza a irse: se funde y baja `dy` px.
    fn salir(&mut self, ahora: Instant, dy: f32) {
        self.alfa
            .ir_a(0.0, ahora, duracion(110), Curva::EntradaSuave);
        self.dy.ir_a(dy, ahora, duracion(110), Curva::EntradaSuave);
    }

    fn en_marcha(&self, ahora: Instant) -> bool {
        self.alfa.en_marcha(ahora) || self.dx.en_marcha(ahora) || self.dy.en_marcha(ahora)
    }

    fn alfa(&self, ahora: Instant) -> u8 {
        (self.alfa.valor(ahora).clamp(0.0, 1.0) * 255.0).round() as u8
    }

    /// `origen` movido lo que diga la aparición en `ahora`.
    fn sobre(&self, origen: POINT, ahora: Instant) -> POINT {
        POINT {
            x: origen.x + self.dx.valor(ahora).round() as i32,
            y: origen.y + self.dy.valor(ahora).round() as i32,
        }
    }
}

/// Emergentes ya cerradas que se están desvaneciendo (M2). Se destruyen al acabar.
struct Fantasma {
    capa: Capa,
    origen: POINT,
    aparicion: Aparicion,
}

thread_local! {
    static FANTASMAS: RefCell<Vec<Fantasma>> = const { RefCell::new(Vec::new()) };
}

/// Despide la ventana de una emergente cerrada: deja de recibir el ratón y se desvanece
/// bajando un poco desde donde estaba. Sin animaciones, se destruye ya.
fn despedir(capa: Capa, origen: POINT, mut aparicion: Aparicion, escala: f32) {
    if !efectos_activos() {
        return;
    }
    let ahora = Instant::now();
    unsafe {
        let estilo = GetWindowLongPtrW(capa.hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(
            capa.hwnd,
            GWL_EXSTYLE,
            estilo | (WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0) as isize,
        );
    }
    aparicion.salir(ahora, DESPLAZAMIENTO_APARICION * escala);
    FANTASMAS.with_borrow_mut(|f| {
        f.push(Fantasma {
            capa,
            origen,
            aparicion,
        })
    });
    pedir_fotogramas();
}

fn fotograma_fantasmas(ahora: Instant) -> bool {
    let acabados: Vec<Fantasma> = FANTASMAS.with_borrow_mut(|f| {
        for fantasma in f.iter() {
            let a = &fantasma.aparicion;
            mover_capa(
                fantasma.capa.hwnd,
                a.sobre(fantasma.origen, ahora),
                a.alfa(ahora),
            );
        }
        let (acabados, siguen) = std::mem::take(f)
            .into_iter()
            .partition(|fantasma| !fantasma.aparicion.en_marcha(ahora));
        *f = siguen;
        acabados
    });
    // Las ventanas se destruyen fuera del préstamo.
    drop(acabados);
    FANTASMAS.with_borrow(|f| !f.is_empty())
}

/// Avanza las animaciones de las emergentes hasta `ahora`. `true` si alguna sigue.
pub fn fotograma(ahora: Instant) -> bool {
    let fantasmas = fotograma_fantasmas(ahora);
    let ficha = fotograma_ficha(ahora);
    let menu = fotograma_menu(ahora);
    let desplegable = fotograma_desplegable(ahora);
    let ficha_dispositivo = ficha::fotograma_ficha_dispositivo(ahora);
    fantasmas || ficha || menu || desplegable || ficha_dispositivo
}

// ---------- Ficha ----------

/// La ficha que aparece al pasar el ratón por el Widget. No recibe el ratón.
pub struct VentanaFicha {
    capa: Capa,
}

/// Cómo se mueve la ficha (M1, M2, M3).
struct AnimFicha {
    hwnd: HWND,
    /// Esquina de la imagen en pantalla: `x` se desliza al pasar a otro Indicador.
    x: Animado,
    y: i32,
    aparicion: Aparicion,
    escala: f32,
    /// Se está viendo (o yéndose).
    visible: bool,
    ocultando: bool,
}

thread_local! {
    static FICHA: RefCell<Option<AnimFicha>> = const { RefCell::new(None) };
}

impl AnimFicha {
    fn donde(&self, ahora: Instant) -> POINT {
        self.aparicion.sobre(
            POINT {
                x: self.x.valor(ahora).round() as i32,
                y: self.y,
            },
            ahora,
        )
    }
}

impl VentanaFicha {
    pub fn crear(dueno: HWND) -> Result<Self> {
        let capa = Capa::crear(dueno, CLASE_FICHA, WS_EX_NOACTIVATE | WS_EX_TRANSPARENT)?;
        FICHA.set(Some(AnimFicha {
            hwnd: capa.hwnd,
            x: Animado::quieto(0.0),
            y: 0,
            aparicion: Aparicion::quieta(),
            escala: 1.0,
            visible: false,
            ocultando: false,
        }));
        Ok(Self { capa })
    }

    /// Dibuja `ficha` y la enseña encima de la barra, centrada sobre el ancla. Si ya se
    /// veía, se desliza hasta su nuevo sitio y el contenido nuevo entra con un fundido.
    pub fn mostrar(&self, pintor: &Pintor, ficha: &Ficha, ancla: &Ancla) -> Result<()> {
        let mut dibujo = pintor.dibujar_ficha(ficha, ancla.tema, ancla.escala)?;
        let destino = colocar_encima(ancla, dibujo.caja);
        let oculta = FICHA.with_borrow(|f| f.as_ref().is_none_or(|f| !f.visible || f.ocultando));
        if oculta {
            capturar_fondo(ancla);
        }
        poner_acrilico(
            &mut dibujo.imagen,
            dibujo.caja,
            destino,
            ancla.tema,
            ancla.escala,
        );
        let ahora = Instant::now();
        let nueva = FICHA.with_borrow_mut(|f| {
            let f = f.as_mut()?;
            let nueva = !f.visible || f.aparicion.alfa.valor(ahora) < 0.05;
            f.escala = ancla.escala;
            f.y = destino.y;
            let mismo_sitio = !f.ocultando && f.x.destino() == destino.x as f32;
            if nueva {
                let dy = DESPLAZAMIENTO_APARICION * ancla.escala;
                f.x.saltar(destino.x as f32);
                f.aparicion = Aparicion::entrando(ahora, 0.0, dy);
            } else if mismo_sitio {
                // Mismo Indicador con datos nuevos: se repinta sin moverse ni fundirse.
            } else {
                f.x.ir_a(destino.x as f32, ahora, duracion(190), Curva::SalidaSuave);
                // El contenido nuevo entra con un fundido (desde donde fuera la opacidad).
                let desde = f.aparicion.alfa.valor(ahora).min(0.55);
                f.aparicion.alfa.saltar(desde);
                f.aparicion
                    .alfa
                    .ir_a(1.0, ahora, duracion(170), Curva::SalidaSuave);
                f.aparicion
                    .dy
                    .ir_a(0.0, ahora, duracion(180), Curva::SalidaSuave);
            }
            f.visible = true;
            f.ocultando = false;
            Some((nueva, f.donde(ahora), f.aparicion.alfa(ahora)))
        });
        let Some((nueva, donde, alfa)) = nueva else {
            return Ok(());
        };
        unsafe {
            pintar_capa_con_alfa(self.capa.hwnd, &dibujo.imagen, Some(donde), false, alfa)?;
            if nueva {
                let _ = ShowWindow(self.capa.hwnd, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(
                    self.capa.hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
        pedir_fotogramas();
        Ok(())
    }

    /// Se esconde de golpe.
    pub fn ocultar_ya(&self) {
        FICHA.with_borrow_mut(|f| {
            if let Some(f) = f.as_mut() {
                f.visible = false;
                f.ocultando = false;
                f.aparicion = Aparicion::quieta();
            }
        });
        unsafe {
            let _ = ShowWindow(self.capa.hwnd, SW_HIDE);
        }
    }

    /// Se funde y baja un poco; al acabar, se esconde.
    pub fn ocultar(&self) {
        let ahora = Instant::now();
        let animar = FICHA.with_borrow_mut(|f| {
            let f = f.as_mut()?;
            if !f.visible || f.ocultando {
                return Some(false);
            }
            f.ocultando = true;
            f.aparicion
                .salir(ahora, DESPLAZAMIENTO_APARICION * f.escala);
            Some(true)
        });
        if animar == Some(true) {
            pedir_fotogramas();
        }
    }
}

fn fotograma_ficha(ahora: Instant) -> bool {
    FICHA.with_borrow_mut(|f| {
        let Some(f) = f.as_mut() else { return false };
        if !f.visible {
            return false;
        }
        let sigue = f.aparicion.en_marcha(ahora) || f.x.en_marcha(ahora);
        mover_capa(f.hwnd, f.donde(ahora), f.aparicion.alfa(ahora));
        if f.ocultando && !sigue {
            f.visible = false;
            f.ocultando = false;
            unsafe {
                let _ = ShowWindow(f.hwnd, SW_HIDE);
            }
        }
        sigue
    })
}

// ---------- Menú ----------

/// Un menú a la vista (el principal o el submenú).
struct MenuVisible {
    capa: Capa,
    menu: Menu,
    dibujado: MenuDibujado,
    /// Esquina de la imagen en pantalla.
    origen: POINT,
    resaltada: Option<usize>,
    /// Se está siguiendo la salida del ratón (`TrackMouseEvent`).
    siguiendo_raton: bool,
    aparicion: Aparicion,
    /// El fondo de la opción resaltada, deslizándose de una a otra (M4).
    resalte: Option<AnimResalte>,
    /// Interruptores cambiando (M14) e icono girando ("Refrescar ahora").
    interruptores: Vec<(usize, Animado)>,
    giro: Option<(usize, Animado)>,
    /// Opción resaltada pulsada (E6).
    pulsado: Animado,
    /// En el fotograma anterior algo se movía: hace falta uno más con el valor final.
    dibujo_pendiente: bool,
    aparicion_pendiente: bool,
}

/// El fondo de la opción resaltada de un menú o del desplegable: dónde está y cuánto se ve.
#[derive(Debug, Clone, Copy)]
struct AnimResalte {
    arriba: Animado,
    opacidad: Animado,
}

impl AnimResalte {
    fn en_marcha(&self, ahora: Instant) -> bool {
        self.arriba.en_marcha(ahora) || self.opacidad.en_marcha(ahora)
    }

    fn valor(&self, ahora: Instant) -> (f32, f32) {
        (self.arriba.valor(ahora), self.opacidad.valor(ahora))
    }
}

/// Lleva el resalte a la fila que empieza en `destino` (px de la imagen), o lo apaga.
/// Si ya se veía, se desliza; si no, aparece en su sitio con un fundido.
fn mover_resalte(resalte: &mut Option<AnimResalte>, destino: Option<f32>, ahora: Instant) {
    match (resalte.as_mut(), destino) {
        (None, Some(y)) => {
            let mut opacidad = Animado::quieto(0.0);
            opacidad.ir_a(1.0, ahora, duracion(120), Curva::SalidaSuave);
            *resalte = Some(AnimResalte {
                arriba: Animado::quieto(y),
                opacidad,
            });
        }
        (Some(r), Some(y)) => {
            if r.opacidad.valor(ahora) < 0.05 {
                r.arriba.saltar(y);
            } else {
                r.arriba.ir_a(y, ahora, duracion(110), Curva::SalidaSuave);
            }
            r.opacidad
                .ir_a(1.0, ahora, duracion(120), Curva::SalidaSuave);
        }
        (Some(r), None) => r
            .opacidad
            .ir_a(0.0, ahora, duracion(120), Curva::EntradaSuave),
        (None, None) => {}
    }
}

impl MenuVisible {
    fn nuevo(
        capa: Capa,
        menu: Menu,
        dibujado: MenuDibujado,
        origen: POINT,
        aparicion: Aparicion,
    ) -> Self {
        Self {
            capa,
            menu,
            dibujado,
            origen,
            resaltada: None,
            siguiendo_raton: false,
            aparicion,
            resalte: None,
            interruptores: Vec::new(),
            giro: None,
            pulsado: Animado::quieto(0.0),
            dibujo_pendiente: false,
            aparicion_pendiente: true,
        }
    }

    fn aspecto(&self, ahora: Instant) -> AspectoMenu {
        AspectoMenu {
            resalte: self.resalte.map(|r| {
                let (arriba, opacidad) = r.valor(ahora);
                ResalteMenu::Posicion { arriba, opacidad }
            }),
            interruptores: self
                .interruptores
                .iter()
                .map(|(i, a)| (*i, a.valor(ahora)))
                .collect(),
            giro: self.giro.map(|(i, a)| (i, a.valor(ahora))),
            pulsado: self.pulsado.valor(ahora),
        }
    }

    /// Algo del dibujo (no de la ventana) se está moviendo.
    fn dibujo_en_marcha(&self, ahora: Instant) -> bool {
        self.resalte.is_some_and(|r| r.en_marcha(ahora))
            || self.interruptores.iter().any(|(_, a)| a.en_marcha(ahora))
            || self.giro.is_some_and(|(_, a)| a.en_marcha(ahora))
            || self.pulsado.en_marcha(ahora)
    }

    /// Lo vuelve a dibujar como está en `ahora` y lo presenta.
    fn redibujar(&mut self, pintor: &Pintor, tema: Tema, escala: f32, ahora: Instant) {
        let aspecto = self.aspecto(ahora);
        if let Ok(mut dibujado) = pintor.dibujar_menu_con(&self.menu, &aspecto, tema, escala) {
            poner_acrilico(
                &mut dibujado.imagen,
                dibujado.caja,
                self.origen,
                tema,
                escala,
            );
            self.dibujado = dibujado;
            unsafe {
                let _ = pintar_capa_con_alfa(
                    self.capa.hwnd,
                    &self.dibujado.imagen,
                    Some(self.aparicion.sobre(self.origen, ahora)),
                    false,
                    self.aparicion.alfa(ahora),
                );
            }
        }
        if self.dibujo_en_marcha(ahora) {
            self.dibujo_pendiente = true;
            pedir_fotogramas();
        }
    }

    /// Avanza un fotograma. `true` si sigue moviéndose.
    fn fotograma(&mut self, pintor: &Pintor, tema: Tema, escala: f32, ahora: Instant) -> bool {
        let dibujo = self.dibujo_en_marcha(ahora);
        let aparicion = self.aparicion.en_marcha(ahora);
        if dibujo || self.dibujo_pendiente {
            self.dibujo_pendiente = dibujo;
            self.redibujar(pintor, tema, escala, ahora);
        } else if aparicion || self.aparicion_pendiente {
            mover_capa(
                self.capa.hwnd,
                self.aparicion.sobre(self.origen, ahora),
                self.aparicion.alfa(ahora),
            );
        }
        self.aparicion_pendiente = aparicion;
        if !dibujo {
            self.interruptores.clear();
            self.giro = None;
        }
        dibujo || aparicion
    }

    /// Despide su ventana (se desvanece) y suelta lo demás.
    fn despedir(self, escala: f32) {
        despedir(self.capa, self.origen, self.aparicion, escala);
    }
    fn caja_en_pantalla(&self) -> RECT {
        let c = self.dibujado.caja;
        RECT {
            left: self.origen.x + c.x,
            top: self.origen.y + c.y,
            right: self.origen.x + c.x + c.ancho,
            bottom: self.origen.y + c.y + c.alto,
        }
    }
}

struct EstadoMenu {
    dueno: HWND,
    pintor: Pintor,
    tema: Tema,
    escala: f32,
    /// Monitor en el que se abre el menú (área de trabajo), para colocar el submenú.
    trabajo: RECT,
    principal: MenuVisible,
    /// Submenú abierto y la opción del principal que lo abre.
    submenu: Option<(usize, MenuVisible)>,
    /// El teclado mueve el submenú en vez del principal.
    teclado_en_submenu: bool,
    /// Última posición del cursor (pantalla) vista en un `WM_MOUSEMOVE`. Windows también
    /// lo envía sin que el ratón se mueva (al aparecer una ventana bajo el cursor): esos
    /// no deben quitarle el resalte al teclado.
    ultimo_cursor: Option<POINT>,
    /// Ventana en primer plano antes de abrir el menú, para devolverle el foco.
    anterior: HWND,
    /// Acción que se elegirá (y cerrará el menú) en ese momento: "Refrescar ahora" deja
    /// ver el giro de su icono antes de cerrar.
    cierre_pendiente: Option<(Instant, Accion)>,
}

thread_local! {
    static MENU: RefCell<Option<EstadoMenu>> = const { RefCell::new(None) };
    /// Acciones elegidas que el dueño aún no ha recogido, en orden.
    static ACCIONES: RefCell<VecDeque<Accion>> = const { RefCell::new(VecDeque::new()) };
    /// Cuándo se cerró el último menú porque el usuario hizo clic fuera.
    static CERRADO_POR_CLIC_FUERA: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Abre `menu` encima de la barra, centrado sobre el ancla, y le da el teclado. Cierra
/// antes el menú o el desplegable que hubiera abierto. `anterior` es la ventana a la que devolver el foco al
/// cerrarlo con Esc o al elegir.
pub fn abrir_menu(
    dueno: HWND,
    pintor: &Pintor,
    menu: Menu,
    ancla: &Ancla,
    anterior: HWND,
) -> Result<()> {
    cerrar_menu(false);
    cerrar_desplegable(false);
    cerrar_ficha_dispositivo(false);
    capturar_fondo(ancla);
    let mut dibujado = pintor.dibujar_menu(&menu, None, ancla.tema, ancla.escala)?;
    let origen = colocar_encima(ancla, dibujado.caja);
    poner_acrilico(
        &mut dibujado.imagen,
        dibujado.caja,
        origen,
        ancla.tema,
        ancla.escala,
    );
    let capa = Capa::crear(dueno, CLASE_MENU, WINDOW_EX_STYLE(0))?;
    let hwnd = capa.hwnd;
    let ahora = Instant::now();
    let aparicion = Aparicion::entrando(ahora, 0.0, DESPLAZAMIENTO_APARICION * ancla.escala);
    let estado = EstadoMenu {
        dueno,
        pintor: pintor.clone(),
        tema: ancla.tema,
        escala: ancla.escala,
        trabajo: area_de_trabajo(POINT {
            x: ancla.centro_x,
            y: ancla.barra.top,
        }),
        principal: MenuVisible::nuevo(capa, menu, dibujado, origen, aparicion),
        submenu: None,
        teclado_en_submenu: false,
        ultimo_cursor: None,
        anterior,
        cierre_pendiente: None,
    };
    // La imagen se presenta antes de guardar el estado (los mensajes que envía Windows al
    // enseñarla no deben encontrar el estado prestado) y se activa después.
    estado.principal.capa.presentar(
        &estado.principal.dibujado.imagen,
        aparicion.sobre(origen, ahora),
        aparicion.alfa(ahora),
    )?;
    MENU.set(Some(estado));
    pedir_fotogramas();
    unsafe {
        let _ = SetForegroundWindow(hwnd);
    }
    Ok(())
}

/// Hay un menú, el desplegable o la ficha de un Dispositivo abiertos.
pub fn hay_abierto() -> bool {
    let menu = MENU.with(|m| m.try_borrow().map_or(true, |m| m.is_some()));
    let desplegable = DESPLEGABLE.with(|d| d.try_borrow().map_or(true, |d| d.is_some()));
    menu || desplegable || ficha::hay_ficha_abierta()
}

/// El último menú se cerró por un clic fuera hace muy poco: el clic que lo cerró era
/// sobre el Widget y no debe volver a abrirlo.
pub fn recien_cerrado_por_clic() -> bool {
    CERRADO_POR_CLIC_FUERA
        .get()
        .is_some_and(|t| t.elapsed() < Duration::from_millis(400))
}

/// La siguiente acción elegida en el menú o el desplegable (cada una, una sola vez).
pub fn tomar_accion() -> Option<Accion> {
    ACCIONES.with_borrow_mut(VecDeque::pop_front)
}

/// Cierra el menú abierto (si lo hay). Con `devolver_foco`, el primer plano vuelve a la
/// ventana que lo tenía antes de abrirlo.
pub fn cerrar_menu(devolver_foco: bool) {
    // El estado sale del préstamo antes de tocar ventanas: destruirlas envía mensajes.
    let Some(estado) = MENU.take() else { return };
    unsafe {
        if devolver_foco
            && !estado.anterior.is_invalid()
            && IsWindow(Some(estado.anterior)).as_bool()
        {
            let _ = SetForegroundWindow(estado.anterior);
        }
        let _ = PostMessageW(
            Some(estado.dueno),
            WM_JUICE_MENU_CERRADO,
            WPARAM(0),
            LPARAM(0),
        );
    }
    let escala = estado.escala;
    if let Some((_, submenu)) = estado.submenu {
        submenu.despedir(escala);
    }
    estado.principal.despedir(escala);
}

fn elegir(accion: Accion) {
    let dueno = MENU.with_borrow(|m| m.as_ref().map(|m| m.dueno));
    ACCIONES.with_borrow_mut(|a| a.push_back(accion));
    cerrar_menu(true);
    if let Some(dueno) = dueno {
        unsafe {
            let _ = PostMessageW(Some(dueno), WM_JUICE_ACCION, WPARAM(0), LPARAM(0));
        }
    }
}

/// Área de trabajo del monitor que contiene `punto`.
fn area_de_trabajo(punto: POINT) -> RECT {
    unsafe {
        let monitor = MonitorFromPoint(punto, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(monitor, &mut info);
        info.rcWork
    }
}

/// Qué ha pasado en el menú, decidido con el estado prestado y aplicado después.
enum Efecto {
    Nada,
    Elegir(Accion),
    /// Mandar la acción al dueño sin cerrar (un interruptor).
    Avisar(Accion),
    Cerrar {
        devolver_foco: bool,
    },
    AbrirSubmenu {
        opcion: usize,
        con_teclado: bool,
    },
    CerrarSubmenu,
}

impl EstadoMenu {
    fn nivel_de(&mut self, hwnd: HWND) -> Option<(&mut MenuVisible, bool)> {
        if self.principal.capa.hwnd == hwnd {
            return Some((&mut self.principal, false));
        }
        match &mut self.submenu {
            Some((_, nivel)) if nivel.capa.hwnd == hwnd => Some((nivel, true)),
            _ => None,
        }
    }

    /// Resalta la opción `opcion` de un nivel y lo vuelve a dibujar si ha cambiado.
    fn resaltar(&mut self, en_submenu: bool, opcion: Option<usize>) {
        let (pintor, tema, escala) = (&self.pintor, self.tema, self.escala);
        let nivel = if en_submenu {
            match &mut self.submenu {
                Some((_, n)) => n,
                None => return,
            }
        } else {
            &mut self.principal
        };
        let opcion = opcion.filter(|&i| nivel.menu.opcion_elegible(i).is_some());
        if nivel.resaltada == opcion {
            return;
        }
        nivel.resaltada = opcion;
        let ahora = Instant::now();
        let destino = opcion
            .and_then(|i| nivel.dibujado.filas.get(i).cloned().flatten())
            .map(|f| f.start as f32);
        mover_resalte(&mut nivel.resalte, destino, ahora);
        nivel.pulsado.saltar(0.0);
        nivel.redibujar(pintor, tema, escala, ahora);
    }

    /// Qué hace elegir la opción `i` de un nivel. Un interruptor cambia en el sitio y el
    /// menú sigue abierto.
    fn activar(&mut self, en_submenu: bool, i: usize, con_teclado: bool) -> Efecto {
        let (pintor, tema, escala) = (&self.pintor, self.tema, self.escala);
        let nivel = if en_submenu {
            match &mut self.submenu {
                Some((_, n)) => n,
                None => return Efecto::Nada,
            }
        } else {
            &mut self.principal
        };
        if let Some(Elemento::Opcion(o)) = nivel.menu.elementos.get_mut(i)
            && o.habilitada
            && let (Some(encendido), Some(accion)) = (o.interruptor, o.accion.clone())
        {
            o.interruptor = Some(!encendido);
            let ahora = Instant::now();
            let (desde, hasta) = if encendido { (1.0, 0.0) } else { (0.0, 1.0) };
            let mut progreso = Animado::quieto(desde);
            progreso.ir_a(hasta, ahora, duracion(150), Curva::SalidaSuave);
            nivel.interruptores.retain(|(j, _)| *j != i);
            nivel.interruptores.push((i, progreso));
            nivel.redibujar(pintor, tema, escala, ahora);
            return Efecto::Avisar(accion);
        }
        // "Refrescar ahora": el icono da una vuelta y el menú se cierra un poco después.
        if let Some(o) = nivel.menu.opcion_elegible(i)
            && o.accion == Some(Accion::Refrescar)
            && efectos_activos()
            && self.cierre_pendiente.is_none()
        {
            let ahora = Instant::now();
            let mut giro = Animado::quieto(0.0);
            giro.ir_a(360.0, ahora, duracion(500), Curva::SuaveAmbos);
            nivel.giro = Some((i, giro));
            nivel.redibujar(pintor, tema, escala, ahora);
            self.cierre_pendiente = Some((ahora + duracion(280), Accion::Refrescar));
            return Efecto::Nada;
        }
        match nivel.menu.opcion_elegible(i) {
            Some(o) if o.submenu.is_some() && !en_submenu => Efecto::AbrirSubmenu {
                opcion: i,
                con_teclado,
            },
            Some(o) => o.accion.clone().map_or(Efecto::Nada, Efecto::Elegir),
            None => Efecto::Nada,
        }
    }

    fn al_mover_raton(&mut self, hwnd: HWND, x: i32, y: i32) -> Efecto {
        let Some(origen) = self.nivel_de(hwnd).map(|(nivel, _)| nivel.origen) else {
            return Efecto::Nada;
        };
        let cursor = POINT {
            x: origen.x + x,
            y: origen.y + y,
        };
        if self.ultimo_cursor.replace(cursor) == Some(cursor) {
            return Efecto::Nada;
        }
        let Some((nivel, en_submenu)) = self.nivel_de(hwnd) else {
            return Efecto::Nada;
        };
        if !nivel.siguiendo_raton {
            nivel.siguiendo_raton = true;
            seguir_salida_del_raton(hwnd);
        }
        let opcion = nivel.dibujado.opcion_en(x, y);
        self.teclado_en_submenu = en_submenu;
        self.resaltar(en_submenu, opcion);
        if en_submenu {
            return Efecto::Nada;
        }
        // En el principal: pasar por una opción con submenú lo abre; por otra, lo cierra.
        let abre = opcion.filter(|&i| {
            self.principal
                .menu
                .opcion_elegible(i)
                .is_some_and(|o| o.submenu.is_some())
        });
        match (abre, &self.submenu) {
            (Some(i), Some((abierto, _))) if *abierto == i => Efecto::Nada,
            (Some(i), _) => Efecto::AbrirSubmenu {
                opcion: i,
                con_teclado: false,
            },
            (None, Some(_)) if opcion.is_some() => Efecto::CerrarSubmenu,
            _ => Efecto::Nada,
        }
    }

    fn al_salir_el_raton(&mut self, hwnd: HWND) {
        let Some((nivel, en_submenu)) = self.nivel_de(hwnd) else {
            return;
        };
        nivel.siguiendo_raton = false;
        // Con un submenú abierto, su opción sigue resaltada en el principal.
        if en_submenu || self.submenu.is_none() {
            self.resaltar(en_submenu, None);
        }
    }

    /// Botón pulsado sobre la opción resaltada: su fondo se intensifica (E6).
    fn al_pulsar(&mut self, hwnd: HWND) {
        let (pintor, tema, escala) = (self.pintor.clone(), self.tema, self.escala);
        let Some((nivel, _)) = self.nivel_de(hwnd) else {
            return;
        };
        if nivel.resaltada.is_some() {
            let ahora = Instant::now();
            nivel
                .pulsado
                .ir_a(1.0, ahora, duracion(80), Curva::SalidaSuave);
            nivel.redibujar(&pintor, tema, escala, ahora);
        }
    }

    fn al_hacer_clic(&mut self, hwnd: HWND, x: i32, y: i32) -> Efecto {
        let (pintor, tema, escala) = (self.pintor.clone(), self.tema, self.escala);
        let Some((nivel, en_submenu)) = self.nivel_de(hwnd) else {
            return Efecto::Nada;
        };
        if nivel.pulsado.destino() > 0.0 {
            let ahora = Instant::now();
            nivel
                .pulsado
                .ir_a(0.0, ahora, duracion(140), Curva::SalidaSuave);
            nivel.redibujar(&pintor, tema, escala, ahora);
        }
        let c = nivel.dibujado.caja;
        let dentro = x >= c.x && x < c.x + c.ancho && y >= c.y && y < c.y + c.alto;
        match nivel.dibujado.opcion_en(x, y) {
            Some(i) => self.activar(en_submenu, i, false),
            // Clic en la sombra: como un clic fuera.
            None if !dentro => Efecto::Cerrar {
                devolver_foco: false,
            },
            None => Efecto::Nada,
        }
    }

    fn al_pulsar_tecla(&mut self, tecla: u16) -> Efecto {
        let en_submenu = self.teclado_en_submenu && self.submenu.is_some();
        let nivel = match (&self.submenu, en_submenu) {
            (Some((_, n)), true) => n,
            _ => &self.principal,
        };
        let resaltada = nivel.resaltada;
        let mover = |direccion| nivel.menu.siguiente(resaltada, direccion);
        match tecla {
            t if t == VK_DOWN.0 => {
                let i = mover(Direccion::Abajo);
                self.resaltar(en_submenu, i);
                Efecto::Nada
            }
            t if t == VK_UP.0 => {
                let i = mover(Direccion::Arriba);
                self.resaltar(en_submenu, i);
                Efecto::Nada
            }
            t if t == VK_RIGHT.0 && !en_submenu => match resaltada {
                Some(i) => match self.activar(false, i, true) {
                    efecto @ Efecto::AbrirSubmenu { .. } => efecto,
                    _ => Efecto::Nada,
                },
                None => Efecto::Nada,
            },
            t if (t == VK_LEFT.0 || t == VK_ESCAPE.0) && en_submenu => Efecto::CerrarSubmenu,
            t if t == VK_ESCAPE.0 => Efecto::Cerrar {
                devolver_foco: true,
            },
            t if t == VK_RETURN.0 || t == VK_SPACE.0 => match resaltada {
                Some(i) => self.activar(en_submenu, i, true),
                None => Efecto::Nada,
            },
            _ => Efecto::Nada,
        }
    }
}

/// Pide a Windows un `WM_MOUSELEAVE` cuando el ratón salga de `hwnd`.
fn seguir_salida_del_raton(hwnd: HWND) {
    let mut seguimiento = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    unsafe {
        let _ = TrackMouseEvent(&mut seguimiento);
    }
}

/// Abre el submenú de la opción `opcion` del menú principal, a su derecha (o a su
/// izquierda si no cabe).
fn abrir_submenu(opcion: usize, con_teclado: bool) {
    // Se prepara con el estado prestado; la ventana se crea y se enseña fuera del préstamo.
    let preparado = MENU.with_borrow(|m| {
        let m = m.as_ref()?;
        let Some(Elemento::Opcion(o)) = m.principal.menu.elementos.get(opcion) else {
            return None;
        };
        let submenu = o.submenu.clone()?;
        let dibujado = m
            .pintor
            .dibujar_menu(&submenu, None, m.tema, m.escala)
            .ok()?;
        let fila = m.principal.dibujado.filas.get(opcion)?.clone()?;
        let principal = m.principal.caja_en_pantalla();
        let separacion = (SEPARACION_SUBMENU * m.escala).round() as i32;
        let c = dibujado.caja;
        // La primera opción del submenú, a la altura de la opción que lo abre.
        let primera = dibujado
            .filas
            .iter()
            .flatten()
            .next()
            .map_or(c.y, |f| f.start);
        let mut x = principal.right + separacion;
        if x + c.ancho > m.trabajo.right {
            x = principal.left - separacion - c.ancho;
        }
        let y = (m.principal.origen.y + fila.start - (primera - c.y))
            .min(m.trabajo.bottom - c.alto)
            .max(m.trabajo.top);
        let origen = POINT {
            x: x - c.x,
            y: y - c.y,
        };
        // Entra deslizándose desde el lado del menú.
        let lado = if x > principal.left { -1.0 } else { 1.0 };
        let dx = lado * DESPLAZAMIENTO_SUBMENU * m.escala;
        Some((m.dueno, submenu, dibujado, origen, dx, m.tema, m.escala))
    });
    let Some((dueno, submenu, mut dibujado, origen, dx, tema, escala)) = preparado else {
        return;
    };
    poner_acrilico(&mut dibujado.imagen, dibujado.caja, origen, tema, escala);
    cerrar_submenu();
    let Ok(capa) = Capa::crear(dueno, CLASE_MENU, WS_EX_NOACTIVATE) else {
        return;
    };
    let ahora = Instant::now();
    let mut aparicion = Aparicion::entrando(ahora, dx, 0.0);
    aparicion.alfa = Animado::quieto(0.0);
    aparicion
        .alfa
        .ir_a(1.0, ahora, duracion(140), Curva::SalidaSuave);
    aparicion.dx = Animado::quieto(dx);
    aparicion
        .dx
        .ir_a(0.0, ahora, duracion(140), Curva::SalidaSuave);
    let donde = aparicion.sobre(origen, ahora);
    if capa
        .presentar(&dibujado.imagen, donde, aparicion.alfa(ahora))
        .is_err()
    {
        return;
    }
    let nivel = MenuVisible::nuevo(capa, submenu, dibujado, origen, aparicion);
    pedir_fotogramas();
    MENU.with_borrow_mut(|m| {
        if let Some(m) = m {
            m.submenu = Some((opcion, nivel));
            m.teclado_en_submenu = con_teclado;
            if con_teclado {
                let primera = m
                    .submenu
                    .as_ref()
                    .and_then(|(_, n)| n.menu.siguiente(None, Direccion::Abajo));
                m.resaltar(true, primera);
            }
        }
    });
}

fn cerrar_submenu() {
    let submenu = MENU.with_borrow_mut(|m| {
        let m = m.as_mut()?;
        m.teclado_en_submenu = false;
        m.submenu.take().map(|(_, n)| (n, m.escala))
    });
    // La ventana se despide fuera del préstamo.
    if let Some((nivel, escala)) = submenu {
        nivel.despedir(escala);
    }
}

fn fotograma_menu(ahora: Instant) -> bool {
    let (sigue, cierre) = MENU.with(|m| {
        let Ok(mut m) = m.try_borrow_mut() else {
            return (true, None);
        };
        let Some(m) = m.as_mut() else {
            return (false, None);
        };
        let (pintor, tema, escala) = (m.pintor.clone(), m.tema, m.escala);
        let mut sigue = m.principal.fotograma(&pintor, tema, escala, ahora);
        if let Some((_, submenu)) = &mut m.submenu {
            sigue |= submenu.fotograma(&pintor, tema, escala, ahora);
        }
        let cierre = match &m.cierre_pendiente {
            Some((cuando, _)) if ahora >= *cuando => m.cierre_pendiente.take().map(|(_, a)| a),
            _ => None,
        };
        (sigue || m.cierre_pendiente.is_some(), cierre)
    });
    if let Some(accion) = cierre {
        elegir(accion);
    }
    sigue
}

fn aplicar(efecto: Efecto) {
    match efecto {
        Efecto::Nada => {}
        Efecto::Elegir(accion) => elegir(accion),
        Efecto::Avisar(accion) => {
            let dueno = MENU.with_borrow(|m| m.as_ref().map(|m| m.dueno));
            mandar(dueno, accion);
        }
        Efecto::Cerrar { devolver_foco } => cerrar_menu(devolver_foco),
        Efecto::AbrirSubmenu {
            opcion,
            con_teclado,
        } => abrir_submenu(opcion, con_teclado),
        Efecto::CerrarSubmenu => cerrar_submenu(),
    }
}

/// Coordenadas de cliente de un mensaje de ratón.
fn punto_de(lparam: LPARAM) -> (i32, i32) {
    let x = (lparam.0 & 0xFFFF) as i16 as i32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
    (x, y)
}

/// `HTTRANSPARENT` (`winuser.h`): el clic pasa a la ventana de debajo si es de este hilo.
const HTTRANSPARENT: isize = -1;

/// El punto de pantalla de `lparam` cae en la sombra de la ventana `hwnd` (fuera de su
/// `caja`). La sombra del menú y del desplegable tapa un poco el Widget: un clic ahí debe
/// llegarle a él (p. ej. clic derecho en el Selector con el desplegable abierto).
fn en_la_sombra(hwnd: HWND, lparam: LPARAM, caja: Caja) -> bool {
    let mut ventana = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut ventana) }.is_err() {
        return false;
    }
    let (x, y) = punto_de(lparam);
    let (x, y) = (x - ventana.left, y - ventana.top);
    !(x >= caja.x && x < caja.x + caja.ancho && y >= caja.y && y < caja.y + caja.alto)
}

/// Aplica `f` al estado del menú si no está prestado (Windows puede enviar mensajes
/// mientras se crea o destruye una ventana con el estado en uso: esos se ignoran).
fn con_estado(f: impl FnOnce(&mut EstadoMenu) -> Efecto) -> Efecto {
    MENU.with(|m| match m.try_borrow_mut() {
        Ok(mut m) => m.as_mut().map_or(Efecto::Nada, f),
        Err(_) => Efecto::Nada,
    })
}

unsafe extern "system" fn procedimiento(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_NCHITTEST => {
                let caja = MENU.with(|m| {
                    let m = m.try_borrow().ok()?;
                    let m = m.as_ref()?;
                    if m.principal.capa.hwnd == hwnd {
                        return Some(m.principal.dibujado.caja);
                    }
                    match &m.submenu {
                        Some((_, n)) if n.capa.hwnd == hwnd => Some(n.dibujado.caja),
                        _ => None,
                    }
                });
                match caja {
                    Some(caja) if en_la_sombra(hwnd, lparam, caja) => LRESULT(HTTRANSPARENT),
                    _ => DefWindowProcW(hwnd, msg, wparam, lparam),
                }
            }
            // El submenú no se activa al hacer clic: el principal se queda el teclado.
            WM_MOUSEACTIVATE => {
                let es_principal = MENU.with(|m| {
                    m.try_borrow()
                        .ok()
                        .and_then(|m| m.as_ref().map(|m| m.principal.capa.hwnd == hwnd))
                        .unwrap_or(false)
                });
                if es_principal {
                    DefWindowProcW(hwnd, msg, wparam, lparam)
                } else {
                    LRESULT(MA_NOACTIVATE as isize)
                }
            }
            WM_MOUSEMOVE => {
                let (x, y) = punto_de(lparam);
                aplicar(con_estado(|m| m.al_mover_raton(hwnd, x, y)));
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                con_estado(|m| {
                    m.al_salir_el_raton(hwnd);
                    Efecto::Nada
                });
                LRESULT(0)
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
                con_estado(|m| {
                    m.al_pulsar(hwnd);
                    Efecto::Nada
                });
                LRESULT(0)
            }
            WM_LBUTTONUP | WM_RBUTTONUP => {
                let (x, y) = punto_de(lparam);
                aplicar(con_estado(|m| m.al_hacer_clic(hwnd, x, y)));
                LRESULT(0)
            }
            WM_KEYDOWN => {
                aplicar(con_estado(|m| m.al_pulsar_tecla(wparam.0 as u16)));
                LRESULT(0)
            }
            // Clic fuera (otra ventana pasa a primer plano): el menú se cierra.
            WM_ACTIVATE if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE => {
                let es_principal = MENU.with(|m| {
                    m.try_borrow()
                        .ok()
                        .and_then(|m| m.as_ref().map(|m| m.principal.capa.hwnd == hwnd))
                        .unwrap_or(false)
                });
                if es_principal {
                    CERRADO_POR_CLIC_FUERA.set(Some(Instant::now()));
                    cerrar_menu(false);
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

// ---------- Desplegable de Salidas ----------

const CLASE_DESPLEGABLE: PCWSTR = w!("juice.desplegable");

/// El desplegable «Salida de audio» a la vista.
struct EstadoDesplegable {
    dueno: HWND,
    pintor: Pintor,
    ancla: Ancla,
    capa: Capa,
    modelo: ModeloDesplegable,
    dibujado: DesplegableDibujado,
    /// Esquina de la imagen en pantalla.
    origen: POINT,
    /// Fila (o su ojo) bajo el ratón o elegida con las flechas.
    resaltada: Option<Resalte>,
    /// Se está arrastrando el mando del deslizador (con el ratón capturado).
    arrastrando: bool,
    /// El ratón está sobre el deslizador (el mando se ve activo).
    sobre_deslizador: bool,
    aparicion: Aparicion,
    /// Fondo de la fila resaltada deslizándose (M4), ✓ deslizándose a la Salida elegida
    /// (M13), Volumen siguiendo al de verdad (M11) y mando creciendo (M15).
    resalte: Option<AnimResalte>,
    marca: Option<Animado>,
    volumen: Animado,
    mando: Animado,
    /// Cuándo cerrarse tras elegir una Salida (deja ver la ✓ llegar).
    cierre_pendiente: Option<Instant>,
    dibujo_pendiente: bool,
    aparicion_pendiente: bool,
    siguiendo_raton: bool,
    /// Última posición del cursor (cliente) vista en un `WM_MOUSEMOVE`, como en el menú.
    ultimo_cursor: Option<(i32, i32)>,
    /// Ventana en primer plano antes de abrirlo, para devolverle el foco.
    anterior: HWND,
}

thread_local! {
    static DESPLEGABLE: RefCell<Option<EstadoDesplegable>> = const { RefCell::new(None) };
}

/// Abre el desplegable encima de la barra, centrado sobre el ancla (el Selector), y le da
/// el teclado. Cierra antes el menú o el desplegable que hubiera abierto.
pub fn abrir_desplegable(
    dueno: HWND,
    pintor: &Pintor,
    modelo: ModeloDesplegable,
    ancla: &Ancla,
    anterior: HWND,
) -> Result<()> {
    cerrar_menu(false);
    cerrar_desplegable(false);
    cerrar_ficha_dispositivo(false);
    capturar_fondo(ancla);
    let mut dibujado = pintor.dibujar_desplegable(&modelo, None, ancla.tema, ancla.escala)?;
    let origen = colocar_encima(ancla, dibujado.caja);
    poner_acrilico(
        &mut dibujado.imagen,
        dibujado.caja,
        origen,
        ancla.tema,
        ancla.escala,
    );
    let capa = Capa::crear_con(
        dueno,
        CLASE_DESPLEGABLE,
        WINDOW_EX_STYLE(0),
        Some(procedimiento_desplegable),
    )?;
    let hwnd = capa.hwnd;
    let ahora = Instant::now();
    let aparicion = Aparicion::entrando(ahora, 0.0, DESPLAZAMIENTO_APARICION * ancla.escala);
    capa.presentar(
        &dibujado.imagen,
        aparicion.sobre(origen, ahora),
        aparicion.alfa(ahora),
    )?;
    let volumen = Animado::quieto(f32::from(modelo.volumen));
    DESPLEGABLE.set(Some(EstadoDesplegable {
        dueno,
        pintor: pintor.clone(),
        ancla: *ancla,
        capa,
        modelo,
        dibujado,
        origen,
        resaltada: None,
        arrastrando: false,
        sobre_deslizador: false,
        aparicion,
        resalte: None,
        marca: None,
        volumen,
        mando: Animado::quieto(0.0),
        cierre_pendiente: None,
        dibujo_pendiente: false,
        aparicion_pendiente: true,
        siguiendo_raton: false,
        ultimo_cursor: None,
        anterior,
    }));
    unsafe {
        let _ = SetForegroundWindow(hwnd);
    }
    pedir_fotogramas();
    Ok(())
}

/// Vuelve a dibujar el desplegable abierto con `modelo` (el audio ha cambiado). Mientras
/// se arrastra el deslizador manda el Volumen que marca el ratón, no el que llega de
/// Windows (que va un poco por detrás).
pub fn actualizar_desplegable(mut modelo: ModeloDesplegable) {
    DESPLEGABLE.with(|d| {
        let Ok(mut d) = d.try_borrow_mut() else {
            return;
        };
        let Some(d) = d.as_mut() else { return };
        if d.arrastrando {
            modelo.volumen = d.modelo.volumen;
        }
        if d.modelo == modelo {
            return;
        }
        let ahora = Instant::now();
        if !d.arrastrando {
            let volumen = f32::from(modelo.volumen);
            d.volumen
                .ir_a(volumen, ahora, duracion(110), Curva::SalidaSuave);
        }
        // Si la Salida actual cambia desde fuera, la ✓ se desliza a la nueva.
        let actual = |m: &ModeloDesplegable| m.entradas.iter().position(|e| e.actual);
        if d.marca.is_none()
            && d.modelo.entradas.len() == modelo.entradas.len()
            && let (Some(antes), Some(ahora_i)) = (actual(&d.modelo), actual(&modelo))
            && antes != ahora_i
        {
            d.marca = d.deslizar_marca(antes, ahora_i, ahora);
        }
        d.modelo = modelo;
        d.resaltada = d.resaltada.filter(|r| r.fila() < d.modelo.entradas.len());
        d.repintar();
    });
}

/// Cierra el desplegable (si está abierto). Con `devolver_foco`, el primer plano vuelve a
/// la ventana que lo tenía antes de abrirlo.
pub fn cerrar_desplegable(devolver_foco: bool) {
    // El estado sale del préstamo antes de tocar ventanas: destruirlas envía mensajes.
    let Some(estado) = DESPLEGABLE.with(|d| d.try_borrow_mut().ok().and_then(|mut d| d.take()))
    else {
        return;
    };
    unsafe {
        if devolver_foco
            && !estado.anterior.is_invalid()
            && IsWindow(Some(estado.anterior)).as_bool()
        {
            let _ = SetForegroundWindow(estado.anterior);
        }
        let _ = PostMessageW(
            Some(estado.dueno),
            WM_JUICE_MENU_CERRADO,
            WPARAM(0),
            LPARAM(0),
        );
    }
    let escala = estado.ancla.escala;
    despedir(estado.capa, estado.origen, estado.aparicion, escala);
}

fn fotograma_desplegable(ahora: Instant) -> bool {
    let (sigue, cerrar) = DESPLEGABLE.with(|d| {
        let Ok(mut d) = d.try_borrow_mut() else {
            return (true, false);
        };
        let Some(d) = d.as_mut() else {
            return (false, false);
        };
        let dibujo = d.dibujo_en_marcha(ahora);
        let aparicion = d.aparicion.en_marcha(ahora);
        if dibujo || d.dibujo_pendiente {
            d.dibujo_pendiente = dibujo;
            d.repintar_en(ahora);
        } else if aparicion || d.aparicion_pendiente {
            mover_capa(
                d.capa.hwnd,
                d.aparicion.sobre(d.origen, ahora),
                d.aparicion.alfa(ahora),
            );
        }
        d.aparicion_pendiente = aparicion;
        if !dibujo && d.marca.is_some_and(|m| !m.en_marcha(ahora)) {
            d.marca = None;
        }
        let cerrar = d.cierre_pendiente.is_some_and(|t| ahora >= t);
        (dibujo || aparicion || d.cierre_pendiente.is_some(), cerrar)
    });
    if cerrar {
        cerrar_desplegable(true);
    }
    sigue
}

/// Qué ha pasado en el desplegable, decidido con el estado prestado y aplicado después.
enum EfectoDesplegable {
    Nada,
    /// Mandar la acción al dueño sin cerrar (Volumen, silencio).
    Avisar(Accion),
    /// Mandar la acción y cerrar devolviendo el foco (elegir una Salida).
    Elegir(Accion),
    Cerrar {
        devolver_foco: bool,
    },
}

impl EstadoDesplegable {
    fn repintar(&mut self) {
        self.repintar_en(Instant::now());
    }

    fn aspecto(&self, ahora: Instant) -> AspectoDesplegable {
        AspectoDesplegable {
            mando: self.mando.valor(ahora),
            resalte: self.resalte.map(|r| r.valor(ahora)),
            marca: self.marca.map(|m| m.valor(ahora)),
            volumen: Some(self.volumen.valor(ahora)),
        }
    }

    fn dibujo_en_marcha(&self, ahora: Instant) -> bool {
        self.resalte.is_some_and(|r| r.en_marcha(ahora))
            || self.marca.is_some_and(|m| m.en_marcha(ahora))
            || self.volumen.en_marcha(ahora)
            || self.mando.en_marcha(ahora)
    }

    /// La ✓ de la fila `desde` a la fila `hasta`, deslizándose.
    fn deslizar_marca(&self, desde: usize, hasta: usize, ahora: Instant) -> Option<Animado> {
        let arriba = |i: usize| self.dibujado.filas.get(i).map(|f| f.start as f32);
        let mut marca = Animado::quieto(arriba(desde)?);
        marca.ir_a(arriba(hasta)?, ahora, duracion(170), Curva::SalidaSuave);
        Some(marca)
    }

    /// El mando va hacia activo (ratón encima o arrastrando) o hacia reposo.
    fn animar_mando(&mut self) {
        let activo = if self.arrastrando || self.sobre_deslizador {
            1.0
        } else {
            0.0
        };
        self.mando
            .ir_a(activo, Instant::now(), duracion(120), Curva::SalidaSuave);
    }

    fn repintar_en(&mut self, ahora: Instant) {
        let aspecto = self.aspecto(ahora);
        let Ok(dibujado) = self.pintor.dibujar_desplegable_con(
            &self.modelo,
            self.resaltada,
            &aspecto,
            self.ancla.tema,
            self.ancla.escala,
        ) else {
            return;
        };
        // Si cambia el número de Salidas cambia el alto: se recoloca sobre la barra.
        self.origen = colocar_encima(&self.ancla, dibujado.caja);
        self.dibujado = dibujado;
        let (tema, escala) = (self.ancla.tema, self.ancla.escala);
        poner_acrilico(
            &mut self.dibujado.imagen,
            self.dibujado.caja,
            self.origen,
            tema,
            escala,
        );
        unsafe {
            let _ = pintar_capa_con_alfa(
                self.capa.hwnd,
                &self.dibujado.imagen,
                Some(self.aparicion.sobre(self.origen, ahora)),
                false,
                self.aparicion.alfa(ahora),
            );
        }
        if self.dibujo_en_marcha(ahora) {
            self.dibujo_pendiente = true;
            pedir_fotogramas();
        }
    }

    fn resaltar(&mut self, resalte: Option<Resalte>) {
        if self.resaltada != resalte {
            let fila_antes = self.resaltada.map(Resalte::fila);
            self.resaltada = resalte;
            let fila = resalte.map(Resalte::fila);
            if fila != fila_antes {
                let destino = fila
                    .and_then(|i| self.dibujado.filas.get(i))
                    .map(|f| f.start as f32);
                mover_resalte(&mut self.resalte, destino, Instant::now());
            }
            self.repintar();
        }
    }

    /// Oculta la Salida `i`: sale de la lista al momento y se avisa al dueño. La actual no
    /// se oculta.
    fn ocultar_salida(&mut self, i: usize) -> EfectoDesplegable {
        match self.modelo.entradas.get(i) {
            Some(e) if !e.actual => {
                let id = e.id.clone();
                self.modelo.entradas.remove(i);
                self.resaltada = None;
                self.repintar();
                EfectoDesplegable::Avisar(Accion::OcultarSalida(id))
            }
            _ => EfectoDesplegable::Nada,
        }
    }

    /// Pone el Volumen (al momento en el dibujo) y lo manda al dueño si ha cambiado.
    fn poner_volumen(&mut self, volumen: u8) -> EfectoDesplegable {
        if self.modelo.volumen == volumen {
            return EfectoDesplegable::Nada;
        }
        self.modelo.volumen = volumen;
        if self.arrastrando {
            self.volumen.saltar(f32::from(volumen));
        } else {
            let ahora = Instant::now();
            let destino = f32::from(volumen);
            self.volumen
                .ir_a(destino, ahora, duracion(110), Curva::SalidaSuave);
        }
        self.repintar();
        EfectoDesplegable::Avisar(Accion::Volumen(volumen))
    }

    /// Elige la Salida `i`: la ✓ se desliza hasta ella y el desplegable se cierra justo
    /// después (sin animaciones, al momento).
    fn elegir_salida(&mut self, i: usize) -> EfectoDesplegable {
        let Some(e) = self.modelo.entradas.get(i) else {
            return EfectoDesplegable::Nada;
        };
        let accion = Accion::ElegirSalida(e.id.clone());
        if !efectos_activos() || e.actual {
            return EfectoDesplegable::Elegir(accion);
        }
        if self.cierre_pendiente.is_some() {
            return EfectoDesplegable::Nada;
        }
        let ahora = Instant::now();
        if let Some(antes) = self.modelo.entradas.iter().position(|e| e.actual) {
            self.marca = self.deslizar_marca(antes, i, ahora);
        }
        for (j, entrada) in self.modelo.entradas.iter_mut().enumerate() {
            entrada.actual = j == i;
        }
        self.cierre_pendiente = Some(ahora + duracion(260));
        self.repintar_en(ahora);
        pedir_fotogramas();
        EfectoDesplegable::Avisar(accion)
    }

    fn al_pulsar(&mut self, hwnd: HWND, x: i32, y: i32) -> EfectoDesplegable {
        let c = self.dibujado.caja;
        let dentro = x >= c.x && x < c.x + c.ancho && y >= c.y && y < c.y + c.alto;
        match self.dibujado.objetivo_en(x, y) {
            Some(Objetivo::Deslizador) => {
                self.arrastrando = true;
                self.animar_mando();
                unsafe {
                    SetCapture(hwnd);
                }
                self.poner_volumen(volumen_en(x, self.dibujado.pista.clone()))
            }
            Some(Objetivo::Silencio) => {
                self.modelo.silenciado = !self.modelo.silenciado;
                self.repintar();
                EfectoDesplegable::Avisar(Accion::AlternarSilencio)
            }
            // Las Salidas se eligen (u ocultan) al soltar.
            Some(Objetivo::Salida(_) | Objetivo::Ocultar(_)) => EfectoDesplegable::Nada,
            // Clic en la sombra: como un clic fuera.
            None if !dentro => EfectoDesplegable::Cerrar {
                devolver_foco: false,
            },
            None => EfectoDesplegable::Nada,
        }
    }

    fn al_soltar(&mut self, x: i32, y: i32) -> EfectoDesplegable {
        // El ratón se suelta fuera del préstamo (ver `procedimiento_desplegable`).
        if self.arrastrando {
            self.arrastrando = false;
            self.sobre_deslizador = self.dibujado.objetivo_en(x, y) == Some(Objetivo::Deslizador);
            self.animar_mando();
            self.repintar();
            return EfectoDesplegable::Nada;
        }
        match self.dibujado.objetivo_en(x, y) {
            Some(Objetivo::Salida(i)) => self.elegir_salida(i),
            Some(Objetivo::Ocultar(i)) => self.ocultar_salida(i),
            _ => EfectoDesplegable::Nada,
        }
    }

    fn al_mover(&mut self, hwnd: HWND, x: i32, y: i32) -> EfectoDesplegable {
        if self.ultimo_cursor.replace((x, y)) == Some((x, y)) {
            return EfectoDesplegable::Nada;
        }
        if self.arrastrando {
            return self.poner_volumen(volumen_en(x, self.dibujado.pista.clone()));
        }
        if !self.siguiendo_raton {
            self.siguiendo_raton = true;
            seguir_salida_del_raton(hwnd);
        }
        let objetivo = self.dibujado.objetivo_en(x, y);
        let sobre_deslizador = objetivo == Some(Objetivo::Deslizador);
        let resalte = match objetivo {
            Some(Objetivo::Salida(i)) => Some(Resalte::Fila(i)),
            Some(Objetivo::Ocultar(i)) => Some(Resalte::Ocultar(i)),
            _ => None,
        };
        if sobre_deslizador != self.sobre_deslizador {
            self.sobre_deslizador = sobre_deslizador;
            self.animar_mando();
        }
        self.resaltar(resalte);
        if self.mando.en_marcha(Instant::now()) {
            self.repintar();
        }
        EfectoDesplegable::Nada
    }

    fn al_pulsar_tecla(&mut self, tecla: u16) -> EfectoDesplegable {
        let n = self.modelo.entradas.len();
        match tecla {
            t if (t == VK_DOWN.0 || t == VK_UP.0) && n > 0 => {
                let fila = match (self.resaltada.map(Resalte::fila), t == VK_DOWN.0) {
                    (None, true) => 0,
                    (None, false) => n - 1,
                    (Some(i), true) => (i + 1) % n,
                    (Some(i), false) => (i + n - 1) % n,
                };
                self.resaltar(Some(Resalte::Fila(fila)));
                EfectoDesplegable::Nada
            }
            t if t == VK_RIGHT.0 => self.poner_volumen(volumen_con_rueda(self.modelo.volumen, 1)),
            t if t == VK_LEFT.0 => self.poner_volumen(volumen_con_rueda(self.modelo.volumen, -1)),
            t if t == VK_RETURN.0 || t == VK_SPACE.0 => match self.resaltada {
                Some(r) => self.elegir_salida(r.fila()),
                None => EfectoDesplegable::Nada,
            },
            t if t == VK_DELETE.0 => match self.resaltada {
                Some(r) => self.ocultar_salida(r.fila()),
                None => EfectoDesplegable::Nada,
            },
            t if t == VK_ESCAPE.0 => EfectoDesplegable::Cerrar {
                devolver_foco: true,
            },
            _ => EfectoDesplegable::Nada,
        }
    }
}

/// Encola `accion` para el dueño y le avisa.
fn mandar(dueno: Option<HWND>, accion: Accion) {
    ACCIONES.with_borrow_mut(|a| a.push_back(accion));
    if let Some(dueno) = dueno {
        unsafe {
            let _ = PostMessageW(Some(dueno), WM_JUICE_ACCION, WPARAM(0), LPARAM(0));
        }
    }
}

fn aplicar_desplegable(efecto: EfectoDesplegable) {
    let dueno = || {
        DESPLEGABLE.with(|d| {
            d.try_borrow()
                .ok()
                .and_then(|d| d.as_ref().map(|d| d.dueno))
        })
    };
    match efecto {
        EfectoDesplegable::Nada => {}
        EfectoDesplegable::Avisar(accion) => mandar(dueno(), accion),
        EfectoDesplegable::Elegir(accion) => {
            let d = dueno();
            cerrar_desplegable(true);
            mandar(d, accion);
        }
        EfectoDesplegable::Cerrar { devolver_foco } => cerrar_desplegable(devolver_foco),
    }
}

/// Aplica `f` al estado del desplegable si no está prestado.
fn con_desplegable(
    f: impl FnOnce(&mut EstadoDesplegable) -> EfectoDesplegable,
) -> EfectoDesplegable {
    DESPLEGABLE.with(|d| match d.try_borrow_mut() {
        Ok(mut d) => d.as_mut().map_or(EfectoDesplegable::Nada, f),
        Err(_) => EfectoDesplegable::Nada,
    })
}

unsafe extern "system" fn procedimiento_desplegable(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_NCHITTEST => {
                let caja = DESPLEGABLE.with(|d| {
                    let d = d.try_borrow().ok()?;
                    d.as_ref().map(|d| d.dibujado.caja)
                });
                match caja {
                    Some(caja) if en_la_sombra(hwnd, lparam, caja) => LRESULT(HTTRANSPARENT),
                    _ => DefWindowProcW(hwnd, msg, wparam, lparam),
                }
            }
            WM_LBUTTONDOWN => {
                let (x, y) = punto_de(lparam);
                aplicar_desplegable(con_desplegable(|d| d.al_pulsar(hwnd, x, y)));
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let (x, y) = punto_de(lparam);
                aplicar_desplegable(con_desplegable(|d| d.al_soltar(x, y)));
                // Soltar la captura envía WM_CAPTURECHANGED: sin el estado prestado.
                if GetCapture() == hwnd {
                    let _ = ReleaseCapture();
                }
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let (x, y) = punto_de(lparam);
                aplicar_desplegable(con_desplegable(|d| d.al_mover(hwnd, x, y)));
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                con_desplegable(|d| {
                    d.siguiendo_raton = false;
                    if !d.arrastrando {
                        d.sobre_deslizador = false;
                        d.animar_mando();
                        d.resaltar(None);
                        d.repintar();
                    }
                    EfectoDesplegable::Nada
                });
                LRESULT(0)
            }
            WM_CAPTURECHANGED => {
                con_desplegable(|d| {
                    d.arrastrando = false;
                    EfectoDesplegable::Nada
                });
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                let giro = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
                aplicar_desplegable(con_desplegable(|d| {
                    d.poner_volumen(volumen_con_rueda(d.modelo.volumen, pasos_de_rueda(giro)))
                }));
                LRESULT(0)
            }
            WM_KEYDOWN => {
                aplicar_desplegable(con_desplegable(|d| d.al_pulsar_tecla(wparam.0 as u16)));
                LRESULT(0)
            }
            // Clic fuera (otra ventana pasa a primer plano): se cierra.
            WM_ACTIVATE if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE => {
                if DESPLEGABLE.with(|d| d.try_borrow().is_ok_and(|d| d.is_some())) {
                    CERRADO_POR_CLIC_FUERA.set(Some(Instant::now()));
                    cerrar_desplegable(false);
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

/// Pasos de rueda de un giro (`WHEEL_DELTA` = 120 por muesca). Las ruedas finas y los
/// paneles táctiles mandan giros menores: cuentan como un paso.
pub fn pasos_de_rueda(giro: i32) -> i32 {
    match giro / 120 {
        0 => giro.signum(),
        pasos => pasos,
    }
}
