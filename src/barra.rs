//! Barra: la ventana del Widget, reparentada dentro de `Shell_TrayWnd` del monitor
//! principal y anclada a la izquierda de la bandeja (`TrayNotifyWnd`). Windows 11 no tiene
//! API pública para esto: es una técnica no documentada que una actualización puede romper.
//!
//! Se presenta con `UpdateLayeredWindow` (alfa por píxel) a partir de lo que pinta el
//! Dibujo. Nunca se activa: hacer clic en ella no roba el foco. Avisa a su dueño de la zona
//! del Widget (un Indicador o la jarra) que hay bajo el ratón ([`WM_JUICE_RATON`]) y de
//! los clics ([`WM_JUICE_MENU`]); la ficha y el menú son cosa del dueño.
//!
//! [`medir_entorno`] lee lo que decide dónde y cómo pintar (barra, bandeja, escala, tema);
//! el Vigía compara medidas y el dueño recrea o repinta el Widget. Para enterarse al
//! momento de que la bandeja crece o encoge, la Barra vigila sus movimientos y avisa al
//! dueño con [`WM_JUICE_VIGILAR`].

use std::cell::{Cell, RefCell};
use std::ops::Range;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{MapWindowPoints, ScreenToClient};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow,
    EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_FOREGROUND, FindWindowExW, FindWindowW,
    GWLP_USERDATA, GetClientRect, GetForegroundWindow, GetParent, GetWindowLongPtrW, GetWindowRect,
    GetWindowThreadProcessId, HWND_TOP, IDC_ARROW, IsWindow, LoadCursorW, MA_NOACTIVATE,
    OBJID_WINDOW, PostMessageW, RegisterClassExW, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, WM_APP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEACTIVATE,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP, WNDCLASSEXW, WS_CHILD,
    WS_CLIPSIBLINGS, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOPARENTNOTIFY, WS_EX_TOOLWINDOW,
};
use windows::core::{Result, w};

use crate::dibujo::{Dibujado, Tema, zona_en};
use crate::emergente::pintar_capa;
use crate::vigia::Entorno;

/// Mensaje que la ventana del Widget envía a su dueño al hacer clic derecho.
/// `wparam` lleva el HWND que estaba en primer plano antes del clic (o 0); `lparam`, la
/// zona del Widget bajo el puntero (índice en [`Dibujado::zonas`]) o -1 si no hay ninguna.
pub const WM_JUICE_MENU: u32 = WM_APP + 1;

/// Como [`WM_JUICE_MENU`], con el botón izquierdo: sobre el Selector abre el desplegable;
/// en lo demás, el mismo menú.
pub const WM_JUICE_CLIC_IZQUIERDO: u32 = WM_APP + 8;

/// Clic central sobre el Widget. `lparam` lleva la zona bajo el puntero o -1.
pub const WM_JUICE_CENTRAL: u32 = WM_APP + 9;

/// Rueda del ratón sobre el Widget. `wparam` lleva el giro con signo (en unidades de
/// `WHEEL_DELTA`, positivo hacia arriba) y `lparam`, la zona bajo el puntero o -1.
pub const WM_JUICE_RUEDA: u32 = WM_APP + 10;

/// Mensaje que la ventana del Widget envía a su dueño cuando cambia la zona bajo el ratón.
/// `lparam` lleva la zona (índice en [`Dibujado::zonas`]) o -1 si el ratón ha salido.
pub const WM_JUICE_RATON: u32 = WM_APP + 4;

/// Mensaje que pide al dueño volver a medir el entorno (la bandeja se ha movido, ha
/// cambiado el tema…). Se envía con [`pedir_vigilancia`].
pub const WM_JUICE_VIGILAR: u32 = WM_APP + 3;
/// Se ha pulsado un botón del ratón sobre el Widget (la zona va en `lparam`, como en
/// [`WM_JUICE_MENU`]): la zona se ve hundida hasta que se suelta.
pub const WM_JUICE_PULSAR: u32 = WM_APP + 12;

/// Encola [`WM_JUICE_VIGILAR`] para `dueno`, salvo que ya haya uno pendiente: la bandeja
/// se mueve en cada fotograma al auto-ocultarse y basta con una medida.
/// El dueño llama a [`vigilancia_atendida`] al atenderlo.
pub fn pedir_vigilancia(dueno: HWND) {
    if !VIGILANCIA_PENDIENTE.replace(true) {
        unsafe {
            if PostMessageW(Some(dueno), WM_JUICE_VIGILAR, WPARAM(0), LPARAM(0)).is_err() {
                VIGILANCIA_PENDIENTE.set(false);
            }
        }
    }
}

/// Marca como atendida la vigilancia pedida con [`pedir_vigilancia`].
pub fn vigilancia_atendida() {
    VIGILANCIA_PENDIENTE.set(false);
}

const CLASE: windows::core::PCWSTR = w!("juice.widget");

/// La ventana del Widget dentro de la barra de tareas.
pub struct Barra {
    /// Ventana del Widget.
    widget: HWND,
    /// `Shell_TrayWnd`, la barra de tareas que la contiene.
    barra_tareas: HWND,
    vigia_primer_plano: HWINEVENTHOOK,
    /// Movimientos de las ventanas de la barra (para seguir a la bandeja).
    vigia_bandeja: HWINEVENTHOOK,
}

impl Barra {
    /// Crea la ventana del Widget dentro de la barra del monitor principal.
    /// `dueno` recibe [`WM_JUICE_MENU`] en los clics, [`WM_JUICE_RATON`] al pasar el ratón
    /// y [`WM_JUICE_VIGILAR`] cuando la bandeja se mueve.
    pub fn crear(dueno: HWND) -> Result<Self> {
        unsafe {
            let barra_tareas = FindWindowW(w!("Shell_TrayWnd"), None)?;
            let bandeja = FindWindowExW(Some(barra_tareas), None, w!("TrayNotifyWnd"), None)
                .unwrap_or_default();
            let instancia = GetModuleHandleW(None)?;
            let clase = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(procedimiento),
                hInstance: instancia.into(),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: CLASE,
                ..Default::default()
            };
            // Falla si ya está registrada (al recrear la ventana): no importa.
            RegisterClassExW(&clase);

            let widget = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOPARENTNOTIFY,
                CLASE,
                w!("juice"),
                WS_CHILD | WS_CLIPSIBLINGS,
                0,
                0,
                1,
                1,
                Some(barra_tareas),
                None,
                Some(instancia.into()),
                None,
            )?;
            // El dueño se guarda en GWLP_USERDATA para el procedimiento de ventana.
            SetWindowLongPtrW(widget, GWLP_USERDATA, dueno.0 as isize);
            // Sigue qué ventana está en primer plano para devolverle el foco tras un clic.
            PRIMER_PLANO_PREVIO.set(GetForegroundWindow());
            let vigia_primer_plano = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(al_cambiar_primer_plano),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
            // Solo los movimientos del hilo de Explorer que lleva la barra: pocos eventos.
            DUENO.set(dueno);
            BANDEJA.set(bandeja);
            let mut proceso = 0;
            let hilo = GetWindowThreadProcessId(barra_tareas, Some(&mut proceso));
            let vigia_bandeja = SetWinEventHook(
                EVENT_OBJECT_LOCATIONCHANGE,
                EVENT_OBJECT_LOCATIONCHANGE,
                None,
                Some(al_moverse_la_bandeja),
                proceso,
                hilo,
                WINEVENT_OUTOFCONTEXT,
            );
            RATON.set(EstadoRaton::default());
            Ok(Self {
                widget,
                barra_tareas,
                vigia_primer_plano,
                vigia_bandeja,
            })
        }
    }

    /// La barra de tareas en la que vive el Widget (como en [`Entorno::barra_tareas`]),
    /// o `None` si su ventana ya no existe (Explorer la destruye al cerrarse).
    pub fn barra_de_tareas(&self) -> Option<usize> {
        unsafe {
            let vivo = IsWindow(Some(self.widget)).as_bool()
                && GetParent(self.widget).is_ok_and(|padre| padre == self.barra_tareas);
            vivo.then_some(self.barra_tareas.0 as usize)
        }
    }

    /// Rectángulo en pantalla de la zona `zona` del Widget presentado (todo el alto del
    /// Widget), o `None` si no existe.
    pub fn rect_zona(&self, zona: usize) -> Option<RECT> {
        let franja = ZONAS.with_borrow(|zonas| zonas.get(zona).cloned())?;
        let mut rect = RECT::default();
        unsafe { GetWindowRect(self.widget, &mut rect).ok()? };
        Some(RECT {
            left: rect.left + franja.start as i32,
            right: rect.left + franja.end as i32,
            ..rect
        })
    }

    /// Rectángulo en pantalla de la barra de tareas.
    pub fn rect_barra(&self) -> Option<RECT> {
        let mut rect = RECT::default();
        unsafe { GetWindowRect(self.barra_tareas, &mut rect).ok()? };
        Some(rect)
    }

    /// Coloca el Widget pegado a la izquierda de la bandeja y le pone la imagen.
    pub fn presentar(&self, dibujado: &Dibujado, entorno: &Entorno) -> Result<()> {
        let imagen = &dibujado.imagen;
        unsafe {
            let x = entorno.borde_bandeja - imagen.ancho as i32;
            let y = (entorno.alto_barra as i32 - imagen.alto as i32) / 2;
            SetWindowPos(
                self.widget,
                Some(HWND_TOP),
                x,
                y,
                imagen.ancho as i32,
                imagen.alto as i32,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?;
            pintar_capa(self.widget, imagen, None, true)?;
        }
        ZONAS.replace(dibujado.zonas.clone());
        Ok(())
    }
}

impl Drop for Barra {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.widget);
            ZONAS.take();
            for vigia in [self.vigia_primer_plano, self.vigia_bandeja] {
                if !vigia.is_invalid() {
                    let _ = UnhookWinEvent(vigia);
                }
            }
        }
    }
}

/// Mide el entorno de la barra de tareas del monitor principal. `None` si la barra o la
/// bandeja no están (Explorer cerrado o arrancando).
pub fn medir_entorno() -> Option<Entorno> {
    unsafe {
        let barra_tareas = FindWindowW(w!("Shell_TrayWnd"), None).ok()?;
        let bandeja = FindWindowExW(Some(barra_tareas), None, w!("TrayNotifyWnd"), None).ok()?;
        let mut rc = RECT::default();
        GetWindowRect(bandeja, &mut rc).ok()?;
        let mut esquina = [POINT {
            x: rc.left,
            y: rc.top,
        }];
        MapWindowPoints(None, Some(barra_tareas), &mut esquina);
        let mut cliente = RECT::default();
        GetClientRect(barra_tareas, &mut cliente).ok()?;
        Some(Entorno {
            barra_tareas: barra_tareas.0 as usize,
            borde_bandeja: esquina[0].x,
            alto_barra: (cliente.bottom - cliente.top).max(1) as u32,
            dpi: GetDpiForWindow(barra_tareas).max(96),
            tema: tema_de_la_barra(),
        })
    }
}

/// Tema de la barra: `SystemUsesLightTheme` (el de Windows, no el de las aplicaciones).
pub fn tema_de_la_barra() -> Tema {
    let mut valor: u32 = 0;
    let mut tamano = size_of::<u32>() as u32;
    let resultado = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut valor as *mut u32).cast()),
            Some(&mut tamano),
        )
    };
    if resultado.is_ok() && valor == 1 {
        Tema::Claro
    } else {
        Tema::Oscuro
    }
}

/// Zona bajo el ratón y si Windows ya avisará cuando salga.
#[derive(Debug, Clone, Copy, Default)]
struct EstadoRaton {
    zona: Option<usize>,
    siguiendo: bool,
}

thread_local! {
    /// Lo que se sabe del ratón sobre el Widget.
    static RATON: Cell<EstadoRaton> = Cell::new(EstadoRaton::default());
    /// Última ventana de otro proceso que ha estado en primer plano.
    static PRIMER_PLANO_PREVIO: Cell<HWND> = Cell::new(HWND::default());
    /// `TrayNotifyWnd` de la barra actual, cuyos movimientos se vigilan.
    static BANDEJA: Cell<HWND> = Cell::new(HWND::default());
    /// Dueño del Widget, al que se pide vigilar cuando se mueve la bandeja.
    static DUENO: Cell<HWND> = Cell::new(HWND::default());
    /// Zonas del Widget presentado, para saber qué hay bajo el puntero al hacer clic.
    static ZONAS: RefCell<Vec<Range<u32>>> = const { RefCell::new(Vec::new()) };
    /// Hay un [`WM_JUICE_VIGILAR`] encolado sin atender.
    static VIGILANCIA_PENDIENTE: Cell<bool> = const { Cell::new(false) };
}

unsafe extern "system" fn al_moverse_la_bandeja(
    _hook: HWINEVENTHOOK,
    _evento: u32,
    hwnd: HWND,
    objeto: i32,
    _hijo: i32,
    _hilo: u32,
    _tiempo: u32,
) {
    if objeto == OBJID_WINDOW.0 && !hwnd.is_invalid() && hwnd == BANDEJA.get() {
        pedir_vigilancia(DUENO.get());
    }
}

unsafe extern "system" fn al_cambiar_primer_plano(
    _hook: HWINEVENTHOOK,
    _evento: u32,
    hwnd: HWND,
    _objeto: i32,
    _hijo: i32,
    _hilo: u32,
    _tiempo: u32,
) {
    if !hwnd.is_invalid() {
        PRIMER_PLANO_PREVIO.set(hwnd);
    }
}

unsafe extern "system" fn procedimiento(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            // El Widget es hija de la barra, así que Windows decide la activación sobre
            // `Shell_TrayWnd`: con MA_NOACTIVATE la barra no se activa, pero la ventana en
            // primer plano se desactiva igualmente (antes de este mensaje). Al soltar el
            // botón se le devuelve el foco (ver `devolver_el_foco`).
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_MBUTTONUP => {
                devolver_el_foco();
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let zona = ZONAS.with_borrow(|zonas| zona_en(zonas, x));
                avisar_al_dueno(hwnd, WM_JUICE_CENTRAL, WPARAM(0), lparam_de_zona(zona));
                LRESULT(0)
            }
            // La rueda llega con el puntero en coordenadas de pantalla.
            WM_MOUSEWHEEL => {
                let giro = ((wparam.0 >> 16) & 0xFFFF) as i16 as isize;
                let mut punto = POINT {
                    x: (lparam.0 & 0xFFFF) as i16 as i32,
                    y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
                };
                let _ = ScreenToClient(hwnd, &mut punto);
                let zona = ZONAS.with_borrow(|zonas| zona_en(zonas, punto.x));
                avisar_al_dueno(
                    hwnd,
                    WM_JUICE_RUEDA,
                    WPARAM(giro as usize),
                    lparam_de_zona(zona),
                );
                LRESULT(0)
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let zona = ZONAS.with_borrow(|zonas| zona_en(zonas, x));
                avisar_al_dueno(hwnd, WM_JUICE_PULSAR, WPARAM(0), lparam_de_zona(zona));
                LRESULT(0)
            }
            // El dueño decide qué abre cada clic y devuelve después el foco.
            WM_LBUTTONUP | WM_RBUTTONUP => {
                let previa = PRIMER_PLANO_PREVIO.get();
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let zona = ZONAS.with_borrow(|zonas| zona_en(zonas, x));
                let mensaje = if msg == WM_LBUTTONUP {
                    WM_JUICE_CLIC_IZQUIERDO
                } else {
                    WM_JUICE_MENU
                };
                avisar_al_dueno(
                    hwnd,
                    mensaje,
                    WPARAM(previa.0 as usize),
                    lparam_de_zona(zona),
                );
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let zona = ZONAS.with_borrow(|zonas| zona_en(zonas, x));
                let mut raton = RATON.get();
                if !raton.siguiendo {
                    let mut seguimiento = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    raton.siguiendo = TrackMouseEvent(&mut seguimiento).is_ok();
                }
                if raton.zona != zona {
                    raton.zona = zona;
                    avisar_zona(hwnd, zona);
                }
                RATON.set(raton);
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                if RATON.replace(EstadoRaton::default()).zona.is_some() {
                    avisar_zona(hwnd, None);
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

/// Encola un mensaje para el dueño del Widget.
fn avisar_al_dueno(widget: HWND, mensaje: u32, wparam: WPARAM, lparam: LPARAM) {
    unsafe {
        let dueno = GetWindowLongPtrW(widget, GWLP_USERDATA);
        let _ = PostMessageW(Some(HWND(dueno as *mut _)), mensaje, wparam, lparam);
    }
}

fn lparam_de_zona(zona: Option<usize>) -> LPARAM {
    LPARAM(zona.map_or(-1, |i| i as isize))
}

fn avisar_zona(widget: HWND, zona: Option<usize>) {
    avisar_al_dueno(widget, WM_JUICE_RATON, WPARAM(0), lparam_de_zona(zona));
}

/// Si el clic dejó Windows sin ventana en primer plano, se la devuelve a la que la tenía.
fn devolver_el_foco() {
    unsafe {
        let previa = PRIMER_PLANO_PREVIO.get();
        if GetForegroundWindow().is_invalid()
            && !previa.is_invalid()
            && IsWindow(Some(previa)).as_bool()
        {
            let _ = SetForegroundWindow(previa);
        }
    }
}
