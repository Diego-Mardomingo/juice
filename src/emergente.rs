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
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowRect, HWND_TOPMOST, IDC_ARROW, IsWindow, LoadCursorW,
    MA_NOACTIVATE, PostMessageW, RegisterClassExW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetWindowPos, ShowWindow, ULW_ALPHA,
    UpdateLayeredWindow, WA_INACTIVE, WINDOW_EX_STYLE, WM_ACTIVATE, WM_APP, WM_CAPTURECHANGED,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_NCHITTEST, WM_RBUTTONUP, WNDCLASSEXW, WNDPROC, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{Error, PCWSTR, Result, w};

use crate::dibujo::{
    AspectoDesplegable, Caja, DesplegableDibujado, Ficha, Imagen, MenuDibujado, Objetivo, Pintor, Resalte, Tema,
};
use crate::menu::{Accion, Direccion, Elemento, Menu};
use crate::selector::{ModeloDesplegable, volumen_con_rueda, volumen_en};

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

    /// Pone la imagen con su esquina en `donde` (pantalla) y la enseña sin activarla.
    fn presentar(&self, imagen: &Imagen, donde: POINT) -> Result<()> {
        unsafe {
            pintar_capa(self.hwnd, imagen, Some(donde), false)?;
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

    fn ocultar(&self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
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
            let mezcla = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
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

// ---------- Ficha ----------

/// La ficha que aparece al pasar el ratón por el Widget. No recibe el ratón.
pub struct VentanaFicha {
    capa: Capa,
}

impl VentanaFicha {
    pub fn crear(dueno: HWND) -> Result<Self> {
        let capa = Capa::crear(dueno, CLASE_FICHA, WS_EX_NOACTIVATE | WS_EX_TRANSPARENT)?;
        Ok(Self { capa })
    }

    /// Dibuja `ficha` y la enseña encima de la barra, centrada sobre el ancla.
    pub fn mostrar(&self, pintor: &Pintor, ficha: &Ficha, ancla: &Ancla) -> Result<()> {
        let dibujo = pintor.dibujar_ficha(ficha, ancla.tema, ancla.escala)?;
        self.capa
            .presentar(&dibujo.imagen, colocar_encima(ancla, dibujo.caja))
    }

    pub fn ocultar(&self) {
        self.capa.ocultar();
    }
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
}

impl MenuVisible {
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
    let dibujado = pintor.dibujar_menu(&menu, None, ancla.tema, ancla.escala)?;
    let origen = colocar_encima(ancla, dibujado.caja);
    let capa = Capa::crear(dueno, CLASE_MENU, WINDOW_EX_STYLE(0))?;
    let hwnd = capa.hwnd;
    let estado = EstadoMenu {
        dueno,
        pintor: pintor.clone(),
        tema: ancla.tema,
        escala: ancla.escala,
        trabajo: area_de_trabajo(POINT {
            x: ancla.centro_x,
            y: ancla.barra.top,
        }),
        principal: MenuVisible {
            capa,
            menu,
            dibujado,
            origen,
            resaltada: None,
            siguiendo_raton: false,
        },
        submenu: None,
        teclado_en_submenu: false,
        ultimo_cursor: None,
        anterior,
    };
    // La imagen se presenta antes de guardar el estado (los mensajes que envía Windows al
    // enseñarla no deben encontrar el estado prestado) y se activa después.
    estado
        .principal
        .capa
        .presentar(&estado.principal.dibujado.imagen, origen)?;
    MENU.set(Some(estado));
    unsafe {
        let _ = SetForegroundWindow(hwnd);
    }
    Ok(())
}

/// Hay un menú o el desplegable abierto.
pub fn hay_abierto() -> bool {
    let menu = MENU.with(|m| m.try_borrow().map_or(true, |m| m.is_some()));
    let desplegable = DESPLEGABLE.with(|d| d.try_borrow().map_or(true, |d| d.is_some()));
    menu || desplegable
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
    drop(estado);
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
    Cerrar { devolver_foco: bool },
    AbrirSubmenu { opcion: usize, con_teclado: bool },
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
        if let Ok(dibujado) = pintor.dibujar_menu(&nivel.menu, opcion, tema, escala) {
            nivel.dibujado = dibujado;
            unsafe {
                let _ = pintar_capa(nivel.capa.hwnd, &nivel.dibujado.imagen, None, false);
            }
        }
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
            if let Ok(dibujado) = pintor.dibujar_menu(&nivel.menu, nivel.resaltada, tema, escala) {
                nivel.dibujado = dibujado;
                unsafe {
                    let _ = pintar_capa(nivel.capa.hwnd, &nivel.dibujado.imagen, None, false);
                }
            }
            return Efecto::Avisar(accion);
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

    fn al_hacer_clic(&mut self, hwnd: HWND, x: i32, y: i32) -> Efecto {
        let Some((nivel, en_submenu)) = self.nivel_de(hwnd) else {
            return Efecto::Nada;
        };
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
        Some((m.dueno, submenu, dibujado, origen))
    });
    let Some((dueno, submenu, dibujado, origen)) = preparado else {
        return;
    };
    cerrar_submenu();
    let Ok(capa) = Capa::crear(dueno, CLASE_MENU, WS_EX_NOACTIVATE) else {
        return;
    };
    if capa.presentar(&dibujado.imagen, origen).is_err() {
        return;
    }
    let nivel = MenuVisible {
        capa,
        menu: submenu,
        dibujado,
        origen,
        resaltada: None,
        siguiendo_raton: false,
    };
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
        m.submenu.take()
    });
    // La ventana se destruye fuera del préstamo.
    drop(submenu);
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
    let dibujado = pintor.dibujar_desplegable(&modelo, None, ancla.tema, ancla.escala)?;
    let origen = colocar_encima(ancla, dibujado.caja);
    let capa = Capa::crear_con(
        dueno,
        CLASE_DESPLEGABLE,
        WINDOW_EX_STYLE(0),
        Some(procedimiento_desplegable),
    )?;
    let hwnd = capa.hwnd;
    capa.presentar(&dibujado.imagen, origen)?;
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
        siguiendo_raton: false,
        ultimo_cursor: None,
        anterior,
    }));
    unsafe {
        let _ = SetForegroundWindow(hwnd);
    }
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
    drop(estado);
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
        let aspecto = AspectoDesplegable {
            mando: if self.arrastrando || self.sobre_deslizador {
                1.0
            } else {
                0.0
            },
        };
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
        unsafe {
            let _ = pintar_capa(
                self.capa.hwnd,
                &self.dibujado.imagen,
                Some(self.origen),
                false,
            );
        }
    }

    fn resaltar(&mut self, resalte: Option<Resalte>) {
        if self.resaltada != resalte {
            self.resaltada = resalte;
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
        self.repintar();
        EfectoDesplegable::Avisar(Accion::Volumen(volumen))
    }

    fn elegir_salida(&self, i: usize) -> EfectoDesplegable {
        match self.modelo.entradas.get(i) {
            Some(e) => EfectoDesplegable::Elegir(Accion::ElegirSalida(e.id.clone())),
            None => EfectoDesplegable::Nada,
        }
    }

    fn al_pulsar(&mut self, hwnd: HWND, x: i32, y: i32) -> EfectoDesplegable {
        let c = self.dibujado.caja;
        let dentro = x >= c.x && x < c.x + c.ancho && y >= c.y && y < c.y + c.alto;
        match self.dibujado.objetivo_en(x, y) {
            Some(Objetivo::Deslizador) => {
                self.arrastrando = true;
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
            self.sobre_deslizador =
                self.dibujado.objetivo_en(x, y) == Some(Objetivo::Deslizador);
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
            self.resaltada = resalte;
            self.repintar();
        } else {
            self.resaltar(resalte);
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
                        d.resaltada = None;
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
