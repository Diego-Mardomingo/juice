//! Punto de entrada de juice: instancia única, ventana de control oculta y bucle de mensajes.
//!
//! La ventana de control vigila el entorno de la barra (cada segundo, al moverse la
//! bandeja, al cambiar el tema, la escala o la resolución y cuando Explorer avisa con
//! `TaskbarCreated`) y, según decida el Vigía, crea o repinta el Widget.
//!
//! - `juice.exe`: arranca juice (si ya está en marcha, no hace nada).
//! - `juice.exe --salir`: pide al juice en marcha que se cierre limpiamente (lo usa el despliegue).

#![windows_subsystem = "windows"]

use std::cell::{Cell, RefCell};

use juice::barra::{
    Barra, WM_JUICE_MENU, WM_JUICE_VIGILAR, medir_entorno, pedir_vigilancia, vigilancia_atendida,
};
use juice::dibujo::Pintor;
use juice::inicio::{Inicio, al_arrancar};
use juice::lector::{Lector, WM_JUICE_LECTURAS};
use juice::nucleo::{Lectura, componer};
use juice::preferencias::Preferencias;
use juice::registro::registrar;
use juice::vigia::{Accion, Entorno, decidir};
use windows::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, FindWindowW, GetCursorPos, GetForegroundWindow, GetMessageW, MF_SEPARATOR,
    MF_STRING, MSG, PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW,
    SetForegroundWindow, SetTimer, TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TrackPopupMenu, TranslateMessage, WM_CLOSE, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED,
    WM_NULL, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{PCWSTR, Result, w};

const CLASE_CONTROL: PCWSTR = w!("juice.control");
const MUTEX_INSTANCIA: PCWSTR = w!(r"Local\juice.instancia");

const ID_SALIR: usize = 1;
const ID_REFRESCAR: usize = 2;

/// Temporizador de la vigilancia periódica de la barra.
const TEMPORIZADOR_VIGIA: usize = 1;
/// Cada cuánto se vigila la barra aunque nadie avise (Explorer no avisa de todo).
const INTERVALO_VIGIA_MS: u32 = 1000;

/// Estado del proceso, propiedad del hilo de UI.
struct Juice {
    /// Ventana de control: dueña del Widget.
    control: HWND,
    pintor: Pintor,
    /// El Widget en la barra (`None` si Explorer no está o no se pudo crear).
    barra: Option<Barra>,
    /// Entorno con el que se pintó el Widget por última vez (`None`: hay que pintarlo).
    entorno_pintado: Cell<Option<Entorno>>,
    /// Último fallo al crear o pintar el Widget, para no repetirlo en el registro en cada
    /// vigilancia.
    ultimo_fallo: RefCell<Option<String>>,
    /// Hilo que lee los Dispositivos (`None` si no se pudo arrancar).
    lector: Option<Lector>,
    /// Últimas lecturas recibidas del Lector.
    lecturas: Vec<Lectura>,
    /// Tamaño del último Widget pintado, para registrar solo los cambios.
    tamano_pintado: Cell<Option<(u32, u32)>>,
    /// Preferencias cargadas al arrancar.
    #[allow(dead_code, reason = "las usará el menú")]
    preferencias: Preferencias,
}

thread_local! {
    static JUICE: RefCell<Option<Juice>> = const { RefCell::new(None) };
    /// Mensaje `TaskbarCreated`: Explorer lo difunde al (re)crear la barra.
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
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
    let preferencias = cargar_preferencias();
    TASKBAR_CREATED.set(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
    let control = crear_ventana_control()?;
    let pintor = Pintor::nuevo()?;
    let lector = Lector::arrancar(control);
    JUICE.with_borrow_mut(|j| {
        *j = Some(Juice {
            control,
            pintor,
            barra: None,
            entorno_pintado: Cell::new(None),
            ultimo_fallo: RefCell::new(None),
            lector,
            lecturas: Vec::new(),
            tamano_pintado: Cell::new(None),
            preferencias,
        })
    });
    // La primera vigilancia crea el Widget. Si la barra no está (Explorer arrancando),
    // juice sigue vivo sin Widget hasta que aparezca.
    vigilar();
    unsafe { SetTimer(Some(control), TEMPORIZADOR_VIGIA, INTERVALO_VIGIA_MS, None) };

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

/// Carga las preferencias y, si es el primer arranque, activa el inicio con Windows y
/// guarda que ya se hizo (aunque activarlo falle: no se reintenta en cada arranque).
fn cargar_preferencias() -> Preferencias {
    let mut preferencias = Preferencias::cargar();
    if al_arrancar(&mut preferencias) {
        match Inicio::de_juice().activar() {
            Ok(()) => registrar("inicio: primer arranque, juice se iniciará con Windows"),
            Err(e) => registrar(format!(
                "inicio: no se pudo activar el inicio con Windows: {e}"
            )),
        }
        if let Err(e) = preferencias.guardar() {
            registrar(format!("preferencias: no se pudieron guardar: {e}"));
        }
    }
    preferencias
}

fn pedir_salida_a_la_instancia_en_marcha() {
    unsafe {
        if let Ok(hwnd) = FindWindowW(CLASE_CONTROL, None) {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

/// Recoge las lecturas nuevas del Lector y, si han cambiado, vuelve a pintar.
fn al_llegar_lecturas() {
    let cambiaron = JUICE.with_borrow_mut(|j| {
        let Some(juice) = j else { return false };
        let Some(lecturas) = juice.lector.as_ref().and_then(Lector::recoger) else {
            return false;
        };
        if lecturas == juice.lecturas {
            return false;
        }
        registrar(format!("lecturas: {}", resumen(&lecturas)));
        juice.lecturas = lecturas;
        true
    });
    if cambiaron {
        redibujar();
    }
}

/// Resumen legible de las lecturas para el registro (sin direcciones físicas).
fn resumen(lecturas: &[Lectura]) -> String {
    if lecturas.is_empty() {
        return "ninguna".into();
    }
    lecturas
        .iter()
        .map(|l| {
            let estado = if l.conectado { "" } else { " (desconectado)" };
            format!("{} {} %{estado}", l.nombre, l.nivel)
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Mide el entorno de la barra y aplica lo que decida el Vigía.
///
/// Solo se llama desde mensajes encolados (temporizador, [`WM_JUICE_VIGILAR`]), nunca desde
/// un mensaje enviado: así no puede entrar mientras otra función tiene `JUICE` prestado.
/// Crear y destruir la ventana del Widget se hace sin préstamos activos.
fn vigilar() {
    let actual = medir_entorno();
    let Some((accion, control)) = JUICE.with_borrow(|j| {
        let juice = j.as_ref()?;
        let pintado = juice.entorno_pintado.get();
        let widget_en = juice.barra.as_ref().and_then(Barra::barra_de_tareas);
        Some((
            decidir(pintado.as_ref(), actual.as_ref(), widget_en),
            juice.control,
        ))
    }) else {
        return;
    };
    match accion {
        Accion::Nada => {}
        Accion::Repintar => redibujar(),
        Accion::Crear => {
            // La Barra vieja (si la hay) se suelta fuera del préstamo.
            let vieja = JUICE.with_borrow_mut(|j| {
                let juice = j.as_mut()?;
                juice.entorno_pintado.set(None);
                juice.barra.take()
            });
            drop(vieja);
            match Barra::crear(control) {
                Ok(barra) => {
                    registrar("barra: Widget creado en la barra de tareas");
                    JUICE.with_borrow_mut(|j| {
                        if let Some(juice) = j {
                            juice.barra = Some(barra);
                        }
                    });
                    redibujar();
                }
                Err(e) => registrar_fallo(format!("no se pudo crear el Widget: {e}")),
            }
        }
    }
}

/// Registra un fallo de la barra, salvo que sea el mismo que el anterior (la vigilancia
/// lo reintenta cada segundo).
fn registrar_fallo(fallo: String) {
    JUICE.with_borrow(|j| {
        let Some(juice) = j else { return };
        if juice.ultimo_fallo.borrow().as_deref() != Some(fallo.as_str()) {
            registrar(format!("barra: {fallo}"));
            juice.ultimo_fallo.replace(Some(fallo));
        }
    });
}

/// Vuelve a componer el modelo y pintarlo en la barra con el entorno actual.
///
/// Solo toma prestado `JUICE` para leer: presentar en la barra envía mensajes de ventana
/// que podrían volver a entrar en el procedimiento de control.
fn redibujar() {
    let mut fallo = None;
    JUICE.with_borrow(|j| {
        let Some(Juice {
            pintor,
            barra: Some(barra),
            entorno_pintado,
            ultimo_fallo,
            lecturas,
            tamano_pintado,
            ..
        }) = j
        else {
            return;
        };
        let modelo = componer(lecturas);
        let resultado = medir_entorno()
            .ok_or_else(|| "no se encuentra la barra de tareas".to_string())
            .and_then(|entorno| {
                let textos = modelo.textos_emergentes();
                let imagen = pintor
                    .dibujar_widget(&modelo, entorno.tema, entorno.escala(), entorno.alto_barra)
                    .and_then(|dibujado| {
                        barra.presentar(&dibujado, &textos, &entorno)?;
                        Ok(dibujado.imagen)
                    })
                    .map_err(|e| e.to_string())?;
                Ok((entorno, imagen))
            });
        match resultado {
            Ok((entorno, imagen)) => {
                ultimo_fallo.replace(None);
                let cambio_entorno = entorno_pintado.replace(Some(entorno)) != Some(entorno);
                let tamano = (imagen.ancho, imagen.alto);
                let cambio_tamano = tamano_pintado.replace(Some(tamano)) != Some(tamano);
                if cambio_entorno || cambio_tamano {
                    registrar(format!(
                        "barra: Widget {}×{} px a la izquierda de x={}, escala {} %, tema {:?}",
                        imagen.ancho,
                        imagen.alto,
                        entorno.borde_bandeja,
                        entorno.dpi * 100 / 96,
                        entorno.tema
                    ));
                }
            }
            Err(e) => {
                // Se reintenta en la siguiente vigilancia.
                entorno_pintado.set(None);
                fallo = Some(format!("no se pudo pintar el Widget: {e}"));
            }
        }
    });
    if let Some(fallo) = fallo {
        registrar_fallo(fallo);
    }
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
        let _ = AppendMenuW(menu, MF_STRING, ID_REFRESCAR, w!("Refrescar ahora"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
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
                match mostrar_menu(hwnd, anterior) {
                    ID_SALIR => {
                        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                    ID_REFRESCAR => JUICE.with_borrow(|j| {
                        if let Some(lector) = j.as_ref().and_then(|j| j.lector.as_ref()) {
                            lector.refrescar();
                        }
                    }),
                    _ => {}
                }
                LRESULT(0)
            }
            WM_JUICE_LECTURAS => {
                al_llegar_lecturas();
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TEMPORIZADOR_VIGIA => {
                vigilar();
                LRESULT(0)
            }
            WM_JUICE_VIGILAR => {
                vigilancia_atendida();
                vigilar();
                LRESULT(0)
            }
            // Tema, escala, resolución o barra nueva. Son mensajes enviados (pueden llegar
            // en mitad de otra llamada): se encola la vigilancia en vez de hacerla aquí.
            WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_DPICHANGED => {
                pedir_vigilancia(hwnd);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            _ if msg != 0 && msg == TASKBAR_CREATED.get() => {
                registrar("barra: Explorer ha creado la barra de tareas");
                pedir_vigilancia(hwnd);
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
