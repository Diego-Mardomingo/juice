//! Barra: la ventana del Widget, reparentada dentro de `Shell_TrayWnd` del monitor
//! principal y anclada a la izquierda de la bandeja (`TrayNotifyWnd`). Windows 11 no tiene
//! API pública para esto: es una técnica no documentada que una actualización puede romper.
//!
//! Se presenta con `UpdateLayeredWindow` (alfa por píxel) a partir de una [`Imagen`]
//! del Dibujo. Nunca se activa: hacer clic en ella no roba el foco.

use std::cell::Cell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, MapWindowPoints,
    SelectObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow,
    EVENT_SYSTEM_FOREGROUND, FindWindowExW, FindWindowW, GWLP_USERDATA, GetClientRect,
    GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, HWND_TOP, IDC_ARROW, IsWindow,
    LoadCursorW, MA_NOACTIVATE, PostMessageW, RegisterClassExW, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ULW_ALPHA, UpdateLayeredWindow,
    WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_APP, WM_LBUTTONUP, WM_MBUTTONUP,
    WM_MOUSEACTIVATE, WM_RBUTTONUP, WNDCLASSEXW, WS_CHILD, WS_CLIPSIBLINGS, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};
use windows::core::{Error, Result, w};

use crate::dibujo::{Imagen, Tema};

/// Mensaje que la ventana del Widget envía a su dueño al hacer clic derecho.
/// `wparam` lleva el HWND que estaba en primer plano antes del clic (o 0).
pub const WM_JUICE_MENU: u32 = WM_APP + 1;

const CLASE: windows::core::PCWSTR = w!("juice.widget");

/// La ventana del Widget dentro de la barra de tareas.
pub struct Barra {
    /// Ventana del Widget.
    widget: HWND,
    /// `Shell_TrayWnd`, la barra de tareas que la contiene.
    barra_tareas: HWND,
    vigia_primer_plano: HWINEVENTHOOK,
}

impl Barra {
    /// Crea la ventana del Widget dentro de la barra del monitor principal.
    /// `dueno` recibe [`WM_JUICE_MENU`] en el clic derecho.
    pub fn crear(dueno: HWND) -> Result<Self> {
        unsafe {
            let barra_tareas = FindWindowW(w!("Shell_TrayWnd"), None)?;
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
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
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
            Ok(Self {
                widget,
                barra_tareas,
                vigia_primer_plano,
            })
        }
    }

    /// Escala DPI del monitor donde está el Widget (1.0 = 100 %).
    pub fn escala(&self) -> f32 {
        unsafe { GetDpiForWindow(self.widget) as f32 / 96.0 }
    }

    /// Alto de la barra en píxeles: el Widget ocupa todo el alto.
    pub fn alto(&self) -> Result<u32> {
        let mut rc = RECT::default();
        unsafe { GetClientRect(self.barra_tareas, &mut rc)? };
        Ok((rc.bottom - rc.top).max(1) as u32)
    }

    /// Coloca el Widget pegado a la izquierda de la bandeja y le pone la imagen.
    pub fn presentar(&self, imagen: &Imagen) -> Result<()> {
        unsafe {
            let x = self.borde_izquierdo_bandeja()? - imagen.ancho as i32;
            let alto_barra = self.alto()? as i32;
            let y = (alto_barra - imagen.alto as i32) / 2;
            SetWindowPos(
                self.widget,
                Some(HWND_TOP),
                x,
                y,
                imagen.ancho as i32,
                imagen.alto as i32,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?;
            pintar_capa(self.widget, imagen)
        }
    }

    /// X del borde izquierdo de la bandeja, en coordenadas de cliente de la barra.
    fn borde_izquierdo_bandeja(&self) -> Result<i32> {
        unsafe {
            let bandeja = FindWindowExW(Some(self.barra_tareas), None, w!("TrayNotifyWnd"), None)?;
            let mut rc = RECT::default();
            GetWindowRect(bandeja, &mut rc)?;
            let mut esquina = [POINT {
                x: rc.left,
                y: rc.top,
            }];
            MapWindowPoints(None, Some(self.barra_tareas), &mut esquina);
            Ok(esquina[0].x)
        }
    }
}

impl Drop for Barra {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.widget);
            if !self.vigia_primer_plano.is_invalid() {
                let _ = UnhookWinEvent(self.vigia_primer_plano);
            }
        }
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
            WM_RBUTTONUP => {
                // El dueño abre el menú y después devuelve el foco a esta ventana.
                let dueno = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
                let previa = PRIMER_PLANO_PREVIO.get();
                let _ = PostMessageW(
                    Some(HWND(dueno as *mut _)),
                    WM_JUICE_MENU,
                    WPARAM(previa.0 as usize),
                    LPARAM(0),
                );
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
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
