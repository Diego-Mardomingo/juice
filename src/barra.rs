//! Barra: la ventana del Widget, reparentada dentro de `Shell_TrayWnd` del monitor
//! principal y anclada a la izquierda de la bandeja (`TrayNotifyWnd`). Windows 11 no tiene
//! API pública para esto: es una técnica no documentada que una actualización puede romper.
//!
//! Se presenta con `UpdateLayeredWindow` (alfa por píxel) a partir de lo que pinta el
//! Dibujo. Nunca se activa: hacer clic en ella no roba el foco. Cada zona del Widget (un
//! Indicador o la jarra) tiene su texto emergente en un tooltip nativo.
//!
//! [`medir_entorno`] lee lo que decide dónde y cómo pintar (barra, bandeja, escala, tema);
//! el Vigía compara medidas y el dueño recrea o repinta el Widget. Para enterarse al
//! momento de que la bandeja crece o encoge, la Barra vigila sus movimientos y avisa al
//! dueño con [`WM_JUICE_VIGILAR`].

use std::cell::{Cell, RefCell};
use std::ops::Range;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, MapWindowPoints,
    SelectObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Controls::{
    ICC_BAR_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, NMHDR, TOOLTIPS_CLASSW,
    TTF_SUBCLASS, TTM_ADDTOOLW, TTM_DELTOOLW, TTM_NEWTOOLRECTW, TTM_UPDATETIPTEXTW, TTN_SHOW,
    TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow,
    EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_FOREGROUND, FindWindowExW, FindWindowW,
    GWLP_USERDATA, GetClientRect, GetForegroundWindow, GetParent, GetWindowLongPtrW, GetWindowRect,
    GetWindowThreadProcessId, HWND_TOP, IDC_ARROW, IsWindow, LoadCursorW, MA_NOACTIVATE,
    OBJID_WINDOW, PostMessageW, RegisterClassExW, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
    SWP_SHOWWINDOW, SendMessageW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ULW_ALPHA,
    UpdateLayeredWindow, WINDOW_STYLE, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_APP,
    WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEACTIVATE, WM_NOTIFY, WM_RBUTTONUP, WNDCLASSEXW, WS_CHILD,
    WS_CLIPSIBLINGS, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOPARENTNOTIFY, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{Error, PWSTR, Result, w};

use crate::dibujo::{Dibujado, Imagen, Tema, zona_en};
use crate::vigia::Entorno;

/// Mensaje que la ventana del Widget envía a su dueño al hacer clic derecho.
/// `wparam` lleva el HWND que estaba en primer plano antes del clic (o 0); `lparam`, la
/// zona del Widget bajo el puntero (índice en [`Dibujado::zonas`]) o -1 si no hay ninguna.
pub const WM_JUICE_MENU: u32 = WM_APP + 1;

/// Mensaje que pide al dueño volver a medir el entorno (la bandeja se ha movido, ha
/// cambiado el tema…). Se envía con [`pedir_vigilancia`].
pub const WM_JUICE_VIGILAR: u32 = WM_APP + 3;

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
    /// Tooltip nativo con una herramienta por zona del Widget (inválido si no se pudo crear).
    tooltip: HWND,
    /// Herramientas que tiene ahora el tooltip: rectángulo de la zona (en coordenadas de
    /// cliente del Widget) y su texto; la herramienta `i` es la zona `i`.
    herramientas: RefCell<Vec<(RECT, String)>>,
}

impl Barra {
    /// Crea la ventana del Widget dentro de la barra del monitor principal.
    /// `dueno` recibe [`WM_JUICE_MENU`] en el clic derecho y [`WM_JUICE_VIGILAR`] cuando
    /// la bandeja se mueve.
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
            // Popup propiedad del dueño (no de la barra: es de otro proceso), por encima de
            // la barra y visible aunque juice no esté en primer plano.
            let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_BAR_CLASSES,
            });
            let tooltip = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                TOOLTIPS_CLASSW,
                None,
                WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP | TTS_NOPREFIX),
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                Some(dueno),
                None,
                Some(instancia.into()),
                None,
            )
            .unwrap_or_default();
            Ok(Self {
                widget,
                barra_tareas,
                vigia_primer_plano,
                vigia_bandeja,
                tooltip,
                herramientas: RefCell::new(Vec::new()),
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

    /// Coloca el Widget pegado a la izquierda de la bandeja, le pone la imagen y da a
    /// cada zona su texto emergente (`textos[i]` para `dibujado.zonas[i]`).
    pub fn presentar(
        &self,
        dibujado: &Dibujado,
        textos: &[String],
        entorno: &Entorno,
    ) -> Result<()> {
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
            pintar_capa(self.widget, imagen)?;
        }
        debug_assert_eq!(dibujado.zonas.len(), textos.len(), "un texto por zona");
        ZONAS.replace(dibujado.zonas.clone());
        self.poner_textos(&dibujado.zonas, imagen.alto, textos);
        Ok(())
    }

    /// Sincroniza las herramientas del tooltip con las zonas y sus textos. Solo cambia lo
    /// que ha cambiado: si el tooltip está a la vista, su texto se actualiza en el sitio.
    fn poner_textos(&self, zonas: &[Range<u32>], alto: u32, textos: &[String]) {
        if self.tooltip.is_invalid() {
            return;
        }
        let nuevos: Vec<(RECT, String)> = zonas
            .iter()
            .zip(textos)
            .map(|(zona, texto)| {
                let rect = RECT {
                    left: zona.start as i32,
                    top: 0,
                    right: zona.end as i32,
                    bottom: alto as i32,
                };
                (rect, texto.clone())
            })
            .collect();
        let enviar = |mensaje: u32, id: usize, rect: RECT, texto: &str| {
            let mut texto: Vec<u16> = texto.encode_utf16().chain([0]).collect();
            let herramienta = TTTOOLINFOW {
                cbSize: size_of::<TTTOOLINFOW>() as u32,
                uFlags: TTF_SUBCLASS,
                hwnd: self.widget,
                uId: id,
                rect,
                lpszText: PWSTR(texto.as_mut_ptr()),
                ..Default::default()
            };
            unsafe {
                SendMessageW(
                    self.tooltip,
                    mensaje,
                    None,
                    Some(LPARAM(&herramienta as *const _ as isize)),
                );
            }
        };
        let mut actuales = self.herramientas.borrow_mut();
        for (id, (rect, texto)) in nuevos.iter().enumerate() {
            match actuales.get(id) {
                None => enviar(TTM_ADDTOOLW, id, *rect, texto),
                Some((rect_actual, texto_actual)) => {
                    if rect_actual != rect {
                        enviar(TTM_NEWTOOLRECTW, id, *rect, "");
                    }
                    if texto_actual != texto {
                        enviar(TTM_UPDATETIPTEXTW, id, *rect, texto);
                    }
                }
            }
        }
        for id in nuevos.len()..actuales.len() {
            enviar(TTM_DELTOOLW, id, RECT::default(), "");
        }
        *actuales = nuevos;
    }
}

impl Drop for Barra {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.widget);
            if !self.tooltip.is_invalid() {
                let _ = DestroyWindow(self.tooltip);
            }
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

/// Copia la imagen (BGRA premultiplicado) a un DIB y la presenta con alfa por píxel.
///
/// Los píxeles con alfa 0 de una ventana en capas dejan pasar los clics a la barra de
/// debajo; para que todo el rectángulo del Widget reciba el ratón, se les da alfa 1
/// (negro al 0,4 %, invisible).
unsafe fn pintar_capa(hwnd: HWND, imagen: &Imagen) -> Result<()> {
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
            for pixel in destino.as_chunks_mut::<4>().0 {
                if pixel[3] == 0 {
                    *pixel = [0, 0, 0, 1];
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
                None,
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

thread_local! {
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
            WM_LBUTTONUP | WM_MBUTTONUP => {
                devolver_el_foco();
                LRESULT(0)
            }
            // El tooltip va a aparecer: se coloca encima de la barra, como los de Windows.
            WM_NOTIFY => {
                let aviso = &*(lparam.0 as *const NMHDR);
                if aviso.code == TTN_SHOW {
                    colocar_tooltip(hwnd, aviso.hwndFrom, aviso.idFrom);
                    return LRESULT(1);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_RBUTTONUP => {
                // El dueño abre el menú y después devuelve el foco a esta ventana.
                let dueno = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
                let previa = PRIMER_PLANO_PREVIO.get();
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let zona = ZONAS.with_borrow(|zonas| zona_en(zonas, x));
                let _ = PostMessageW(
                    Some(HWND(dueno as *mut _)),
                    WM_JUICE_MENU,
                    WPARAM(previa.0 as usize),
                    LPARAM(zona.map_or(-1, |i| i as isize)),
                );
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

/// Separación entre el tooltip y el borde superior de la barra, en DIP.
const SEPARACION_TOOLTIP: i32 = 8;

/// Coloca el `tooltip` encima de la barra de tareas, centrado sobre la zona `zona` del
/// `widget` y sin salirse por los lados de la barra.
fn colocar_tooltip(widget: HWND, tooltip: HWND, zona: usize) {
    unsafe {
        let (mut rect_widget, mut rect_tooltip, mut rect_barra) = Default::default();
        let Ok(barra) = GetParent(widget) else { return };
        if GetWindowRect(widget, &mut rect_widget).is_err()
            || GetWindowRect(tooltip, &mut rect_tooltip).is_err()
            || GetWindowRect(barra, &mut rect_barra).is_err()
        {
            return;
        }
        let Some(centro) = ZONAS.with_borrow(|zonas| {
            zonas
                .get(zona)
                .map(|z| rect_widget.left + ((z.start + z.end) / 2) as i32)
        }) else {
            return;
        };
        let RECT {
            left: izquierda,
            right: derecha,
            ..
        } = rect_barra;
        let ancho = rect_tooltip.right - rect_tooltip.left;
        let alto = rect_tooltip.bottom - rect_tooltip.top;
        let separacion = SEPARACION_TOOLTIP * GetDpiForWindow(widget).max(96) as i32 / 96;
        let x = (centro - ancho / 2).clamp(izquierda, (derecha - ancho).max(izquierda));
        let y = rect_barra.top - alto - separacion;
        let _ = SetWindowPos(
            tooltip,
            None,
            x,
            y,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER,
        );
    }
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
