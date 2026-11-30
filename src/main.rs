//! Punto de entrada de juice: instancia única, ventana de control oculta y bucle de mensajes.
//!
//! - `juice.exe`: arranca juice (si ya está en marcha, no hace nada).
//! - `juice.exe --salir`: pide al juice en marcha que se cierre limpiamente (lo usa el despliegue).

#![windows_subsystem = "windows"]

use std::cell::RefCell;

use juice::barra::{Barra, WM_JUICE_MENU, tema_de_la_barra};
use juice::dibujo::Pintor;
use juice::nucleo::componer;
use juice::registro::registrar;
use windows::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, FindWindowW, GetCursorPos, GetForegroundWindow, GetMessageW, MF_STRING, MSG,
    PostMessageW, PostQuitMessage, RegisterClassExW, SetForegroundWindow, TPM_BOTTOMALIGN,
    TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WM_CLOSE,
    WM_DESTROY, WM_NULL, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{PCWSTR, Result, w};

const CLASE_CONTROL: PCWSTR = w!("juice.control");
const MUTEX_INSTANCIA: PCWSTR = w!(r"Local\juice.instancia");

const ID_SALIR: usize = 1;

/// Estado del proceso, propiedad del hilo de UI.
struct Juice {
    pintor: Pintor,
    barra: Option<Barra>,
}

thread_local! {
    static JUICE: RefCell<Option<Juice>> = const { RefCell::new(None) };
}

fn main() -> Result<()> {
    if std::env::args().any(|a| a == "--salir") {
        pedir_salida_a_la_instancia_en_marcha();
        return Ok(());
    }

    // Instancia única: el mutex vive mientras viva el proceso.
    let _mutex = unsafe { CreateMutexW(None, false, MUTEX_INSTANCIA)? };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        return Ok(());
    }

    registrar(format!("juice {} arranca", env!("CARGO_PKG_VERSION")));
    let control = crear_ventana_control()?;
    let pintor = Pintor::nuevo()?;
    // Si la barra no está (Explorer arrancando), juice sigue vivo sin Widget.
    let barra = match Barra::crear(control) {
        Ok(barra) => Some(barra),
        Err(e) => {
            registrar(format!("barra: no se pudo crear el Widget: {e}"));
            None
        }
    };
    JUICE.with_borrow_mut(|j| *j = Some(Juice { pintor, barra }));
    redibujar();

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

fn pedir_salida_a_la_instancia_en_marcha() {
    unsafe {
        if let Ok(hwnd) = FindWindowW(CLASE_CONTROL, None) {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

/// Vuelve a componer el modelo y pintarlo en la barra.
fn redibujar() {
    JUICE.with_borrow(|j| {
        let Some(Juice {
            pintor,
            barra: Some(barra),
        }) = j
        else {
            return;
        };
        let modelo = componer(&[]);
        let tema = tema_de_la_barra();
        let escala = barra.escala();
        let resultado = barra.alto().and_then(|alto| {
            let imagen = pintor.dibujar_widget(&modelo, tema, escala, alto)?;
            barra.presentar(&imagen)?;
            Ok(imagen)
        });
        match resultado {
            Ok(imagen) => registrar(format!(
                "barra: Widget {}×{} px, escala {escala}, tema {tema:?}",
                imagen.ancho, imagen.alto
            )),
            Err(e) => registrar(format!("barra: no se pudo pintar el Widget: {e}")),
        }
    });
}

/// Ventana oculta de nivel superior: recibe los mensajes del Widget, es la dueña de los
/// menús y es la que encuentra `--salir`.
fn crear_ventana_control() -> Result<HWND> {
    unsafe {
        let instancia = GetModuleHandleW(None)?;
        let clase = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedimiento_control),
            hInstance: instancia.into(),
            lpszClassName: CLASE_CONTROL,
            ..Default::default()
        };
        RegisterClassExW(&clase);
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CLASE_CONTROL,
            w!("juice"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instancia.into()),
            None,
        )
    }
}

/// Menú contextual nativo. Devuelve el identificador elegido (0 si se cancela).
///
/// Para que el menú se cierre al hacer clic fuera, su dueña tiene que estar en primer
/// plano; al terminar se devuelve el foco a `anterior` (la que lo tenía antes del clic),
/// salvo que el usuario haya cerrado el menú haciendo clic en otra ventana.
fn mostrar_menu(control: HWND, anterior: HWND) -> usize {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return 0;
        };
        let _ = AppendMenuW(menu, MF_STRING, ID_SALIR, w!("Salir"));

        let mut cursor = POINT::default();
        let _ = GetCursorPos(&mut cursor);
        let _ = SetForegroundWindow(control);
        let elegido = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            cursor.x,
            cursor.y,
            None,
            control,
            None,
        )
        .0 as usize;
        let _ = PostMessageW(Some(control), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);

        if GetForegroundWindow() == control && !anterior.is_invalid() {
            let _ = SetForegroundWindow(anterior);
        }
        elegido
    }
}

unsafe extern "system" fn procedimiento_control(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_JUICE_MENU => {
                // Sin préstamos de JUICE activos: el menú tiene su propio bucle de mensajes.
                let anterior = HWND(wparam.0 as *mut _);
                if mostrar_menu(hwnd, anterior) == ID_SALIR {
                    let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                // Quitar el Widget de la barra antes de terminar.
                registrar("juice sale");
                let juice = JUICE.with_borrow_mut(Option::take);
                drop(juice);
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}
