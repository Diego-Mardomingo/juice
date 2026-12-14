//! Punto de entrada de juice: instancia única, ventana de control oculta y bucle de mensajes.
//!
//! La ventana de control vigila el entorno de la barra (cada segundo, al moverse la
//! bandeja, al cambiar el tema, la escala o la resolución y cuando Explorer avisa con
//! `TaskbarCreated`) y, según decida el Vigía, crea o repinta el Widget. También lleva la
//! interacción: resalta el Indicador bajo el ratón, enseña su ficha tras un retardo, abre
//! el menú con el clic derecho y, con el izquierdo, la ficha del Dispositivo con su
//! historial (o el desplegable de Salidas sobre el Selector).
//!
//! - `juice.exe`: arranca juice (si ya está en marcha, no hace nada).
//! - `juice.exe --salir`: pide al juice en marcha que se cierre limpiamente.
//! - `juice.exe --desinstalar`: cierra el juice en marcha y lo quita todo, datos incluidos
//!   (lo lanza Windows desde Configuración ▸ Aplicaciones instaladas).

#![windows_subsystem = "windows"]

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use juice::animacion;
use juice::apps::{self, MedidorApps, WM_JUICE_APPS};
use juice::audio::{AVISO_VOLUMEN, Audio, WM_JUICE_AUDIO};
use juice::barra::{
    Barra, WM_JUICE_CENTRAL, WM_JUICE_CLIC_IZQUIERDO, WM_JUICE_MENU, WM_JUICE_PULSAR,
    WM_JUICE_RATON, WM_JUICE_RUEDA, WM_JUICE_VIGILAR, medir_entorno, pedir_vigilancia,
    vigilancia_atendida,
};
use juice::dibujo::{Ficha, Pintor};
use juice::emergente::{
    self, Ancla, VentanaFicha, WM_JUICE_ACCION, WM_JUICE_MENU_CERRADO, abrir_desplegable,
    abrir_ficha_dispositivo, abrir_menu, pasos_de_rueda,
};
use juice::ficha::{ModeloFicha, componer_ficha};
use juice::historial::Historiales;
use juice::inicio::{Inicio, al_arrancar};
use juice::instalacion::{self, Instalacion};
use juice::lector::{Lector, WM_JUICE_LECTURAS};
use juice::menu::{self, menu_de_indicador, menu_de_recogidos, menu_de_selector, menu_general};
use juice::movimiento::{MovimientoWidget, Raton};
use juice::nucleo::{
    Lectura, ModeloWidget, Vista, Zona, ajustar, aplicar, componer, recordar_lecturas,
};
use juice::preferencias::Preferencias;
use juice::registro::registrar;
use juice::selector::{
    InstantaneaAudio, ModeloDesplegable, componer_selector, desplegable, ocultar_salida,
    volumen_con_rueda,
};
use juice::vigia::{Accion, Entorno, decidir};
use windows::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW,
    GetForegroundWindow, GetMessageW, HSHELL_WINDOWCREATED, HSHELL_WINDOWDESTROYED, KillTimer,
    MB_ICONWARNING, MB_OK, MSG, MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterShellHookWindow, RegisterWindowMessageW, SetTimer, TranslateMessage, WM_CLOSE,
    WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ENDSESSION, WM_SETTINGCHANGE, WM_TIMER,
    WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{HSTRING, PCWSTR, Result, w};

const CLASE_CONTROL: PCWSTR = w!("juice.control");
const MUTEX_INSTANCIA: PCWSTR = w!(r"Local\juice.instancia");

/// Temporizador de la vigilancia periódica de la barra.
const TEMPORIZADOR_VIGIA: usize = 1;
/// Temporizador del retardo antes de enseñar la ficha.
const TEMPORIZADOR_FICHA: usize = 2;
/// Temporizador de la siguiente pasada del brillo de un Dispositivo que carga.
const TEMPORIZADOR_BARRIDO: usize = 3;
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
    /// Último modelo pintado: de él salen la ficha y la cabecera del menú.
    modelo: RefCell<ModeloWidget>,
    /// Las Salidas de audio (`None` si Core Audio no se pudo preparar).
    audio: Option<Audio>,
    /// Última instantánea del audio (`None` si no se ha podido leer).
    instantanea_audio: Option<InstantaneaAudio>,
    /// La ficha (`None` si no se pudo crear su ventana).
    ficha: Option<VentanaFicha>,
    /// Zona del Widget bajo el ratón.
    zona_raton: Cell<Option<usize>>,
    /// Zona con un botón del ratón pulsado (se hunde, E6 y M7).
    zona_pulsada: Cell<Option<usize>>,
    /// Lo que se está animando en el Widget.
    movimiento: RefCell<MovimientoWidget>,
    /// En el fotograma anterior algo se movía: falta pintar el valor final.
    widget_pendiente: Cell<bool>,
    /// Zona cuya ficha está a la vista.
    ficha_en: Cell<Option<usize>>,
    /// Zona sobre la que está abierto el menú.
    menu_en: Cell<Option<usize>>,
    /// Zona sobre la que se abrió la última emergente y cuál era (para que un clic que
    /// abriría lo mismo la cierre).
    ultimo_menu_en: Cell<Option<(usize, Abierta)>>,
    /// Preferencias del usuario (Ocultos, Fijados, últimos Niveles), cargadas al arrancar.
    preferencias: RefCell<Preferencias>,
    /// Historial de Nivel de cada Dispositivo, para su ficha. Se guarda con las
    /// preferencias.
    historiales: RefCell<Historiales>,
    /// Cuándo se guardaron las preferencias y el historial por última vez.
    guardado: Cell<Option<Instant>>,
    /// Hilo que mide hasta dónde llegan las apps de la barra (`None` si no arrancó).
    medidor_apps: Option<MedidorApps>,
    /// Borde derecho de las apps en la barra (px de cliente), si se sabe.
    fin_apps: Cell<Option<i32>>,
    /// Último ajuste automático: con qué modelo, sitio y escala se hizo y qué salió. Medir
    /// cuesta, y en cada fotograma de una animación el modelo es el mismo.
    ajuste: RefCell<Option<(ModeloWidget, i32, u32, ModeloWidget)>>,
    /// Mensaje `SHELLHOOK`: Windows avisa de ventanas que se abren o se cierran.
    shellhook: u32,
}

/// Qué emergente abre un clic sobre el Widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Abierta {
    Menu,
    Desplegable,
    Ficha,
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
    if std::env::args().any(|a| a == instalacion::ARGUMENTO_DESINSTALAR) {
        desinstalar();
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
    // Fondo acrílico en las emergentes (E10).
    emergente::activar_acrilico(&pintor, true);
    let lector = Lector::arrancar(control);
    let ficha = VentanaFicha::crear(control)
        .inspect_err(|e| registrar(format!("ficha: no se pudo crear su ventana: {e}")))
        .ok();
    let mut audio = Audio::iniciar(control)
        .inspect_err(|e| registrar(format!("audio: no se pudo preparar Core Audio: {e}")))
        .ok();
    let instantanea_audio = audio.as_mut().and_then(leer_audio);
    let medidor_apps = MedidorApps::arrancar(control);
    // Abrir o cerrar ventanas cambia los botones de la barra: se vuelven a medir.
    let shellhook = unsafe {
        if RegisterShellHookWindow(control).as_bool() {
            RegisterWindowMessageW(w!("SHELLHOOK"))
        } else {
            registrar("apps: no se pudo escuchar la apertura de ventanas");
            0
        }
    };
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
            modelo: RefCell::new(ModeloWidget::default()),
            audio,
            instantanea_audio,
            ficha,
            zona_raton: Cell::new(None),
            zona_pulsada: Cell::new(None),
            movimiento: RefCell::new(MovimientoWidget::nuevo()),
            widget_pendiente: Cell::new(false),
            ficha_en: Cell::new(None),
            menu_en: Cell::new(None),
            ultimo_menu_en: Cell::new(None),
            preferencias: RefCell::new(preferencias),
            historiales: RefCell::new(Historiales::cargar()),
            guardado: Cell::new(None),
            medidor_apps,
            fin_apps: Cell::new(None),
            ajuste: RefCell::new(None),
            shellhook,
        })
    });
    // Reloj de las animaciones: avisa en cada refresco de pantalla mientras algo se mueve.
    animacion::fijar_efectos(animacion::leer_efectos_de_windows());
    let destino = control.0 as isize;
    match animacion::Reloj::nuevo(move || unsafe {
        let _ = PostMessageW(
            Some(HWND(destino as *mut _)),
            WM_JUICE_FOTOGRAMA,
            WPARAM(0),
            LPARAM(0),
        );
    }) {
        Ok(reloj) => animacion::instalar_reloj(reloj),
        Err(e) => {
            // Sin reloj no hay fotogramas: todo salta al estado final.
            animacion::fijar_efectos(false);
            registrar(format!("animaciones: no se pudo crear el reloj: {e}"));
        }
    }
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
///
/// Si el archivo ya existía (aunque esté corrupto) no es el primer arranque: un archivo
/// dañado no debe reactivar el inicio que el usuario desactivó.
fn cargar_preferencias() -> Preferencias {
    let mut preferencias = Preferencias::cargar();
    if juice::preferencias::ruta().is_some_and(|r| r.exists()) {
        preferencias.primer_arranque_hecho = true;
    }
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

/// Cierra el juice en marcha y quita la instalación entera. El `.exe` que desinstala se
/// borra cuando termina este proceso.
fn desinstalar() {
    let Some(instalacion) = Instalacion::de_juice() else {
        return;
    };
    instalacion::cerrar_juice_en_marcha(Duration::from_secs(5));
    // Las preferencias y el registro se van con los datos: no se registra nada.
    match instalacion.desinstalar() {
        Ok(true) => {
            let _ = instalacion::borrar_al_terminar(&instalacion.exe());
        }
        Ok(false) => {}
        Err(e) => unsafe {
            let texto = HSTRING::from(format!("No se ha podido desinstalar juice del todo: {e}"));
            MessageBoxW(None, &texto, w!("juice"), MB_OK | MB_ICONWARNING);
        },
    }
}

fn pedir_salida_a_la_instancia_en_marcha() {
    unsafe {
        if let Ok(hwnd) = FindWindowW(CLASE_CONTROL, None) {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

/// Recoge las lecturas nuevas del Lector y, si han cambiado, vuelve a pintar.
///
/// En cada lectura se recuerdan los Niveles de los Conectados (para los Fijados). Las
/// preferencias se guardan como mucho cada [`INTERVALO_GUARDADO`] por esto (y siempre al
/// salir). Se repinta aunque las lecturas no cambien si hay algún Fijado atenuado: su
/// "hace X" avanza.
fn al_llegar_lecturas() {
    let repintar = JUICE.with_borrow_mut(|j| {
        let Some(juice) = j else { return false };
        let Some(lecturas) = juice.lector.as_ref().and_then(Lector::recoger) else {
            return false;
        };
        let ahora = ahora_unix();
        let recordadas = recordar_lecturas(&mut juice.preferencias.borrow_mut(), &lecturas, ahora);
        let mut historiales = juice.historiales.borrow_mut();
        // Un ratón Dormido no se anota: su Nivel es el último que se leyó despierto, y el
        // rato dormido no es uso.
        for l in lecturas.iter().filter(|l| l.conectado && !l.dormido) {
            historiales.de(&l.id).anotar(l.nivel, ahora);
        }
        drop(historiales);
        let hay_conectados = lecturas.iter().any(|l| l.conectado);
        if (recordadas || hay_conectados)
            && juice
                .guardado
                .get()
                .is_none_or(|t| t.elapsed() >= INTERVALO_GUARDADO)
        {
            guardar_preferencias(juice);
        }
        let hay_atenuados = juice
            .modelo
            .borrow()
            .lista_indicadores()
            .iter()
            .any(|i| i.atenuado);
        if lecturas == juice.lecturas {
            return hay_atenuados;
        }
        registrar(format!("lecturas: {}", resumen(&lecturas)));
        juice.lecturas = lecturas;
        true
    });
    if repintar {
        redibujar();
    }
    actualizar_ficha_abierta();
}

/// Si está abierta la ficha de un Dispositivo, la vuelve a componer con lo último leído.
fn actualizar_ficha_abierta() {
    let Some(id) = emergente::ficha_dispositivo_abierta() else {
        return;
    };
    let modelo = JUICE.with_borrow(|j| {
        let juice = j.as_ref()?;
        let modelo = juice.modelo.borrow();
        let indicador = modelo.lista_indicadores().iter().find(|i| i.id == id)?;
        Some(ficha_de(juice, indicador))
    });
    if let Some(modelo) = modelo {
        emergente::actualizar_ficha_dispositivo(modelo);
    }
}

/// La ficha del Dispositivo de `indicador`, con su última lectura y su historial.
fn ficha_de(juice: &Juice, indicador: &juice::nucleo::Indicador) -> ModeloFicha {
    let lectura = juice.lecturas.iter().find(|l| l.id == indicador.id);
    let historiales = juice.historiales.borrow();
    componer_ficha(
        indicador,
        lectura,
        historiales.get(&indicador.id),
        ahora_unix(),
    )
}

/// Cada cuánto, como mucho, se guardan las preferencias y el historial solo porque han
/// cambiado los últimos Niveles o hay Dispositivos Conectados.
const INTERVALO_GUARDADO: Duration = Duration::from_secs(5 * 60);

/// Hora actual en segundos Unix.
fn ahora_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Guarda las preferencias y el historial (condensado: sin lo que ya no hace falta).
fn guardar_preferencias(juice: &Juice) {
    juice.guardado.set(Some(Instant::now()));
    if let Err(e) = juice.preferencias.borrow().guardar() {
        registrar(format!("preferencias: no se pudieron guardar: {e}"));
    }
    let mut historiales = juice.historiales.borrow_mut();
    historiales.condensar(ahora_unix());
    if let Err(e) = historiales.guardar() {
        registrar(format!("historial: no se pudo guardar: {e}"));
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
        Accion::Repintar => {
            medir_apps_pronto();
            redibujar();
        }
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

/// Pide medir pronto hasta dónde llegan las apps de la barra.
fn medir_apps_pronto() {
    JUICE.with_borrow(|j| {
        if let Some(medidor) = j.as_ref().and_then(|j| j.medidor_apps.as_ref()) {
            medidor.medir_pronto();
        }
    });
}

/// Mensaje `SHELLHOOK` registrado (0 si no se pudo).
fn shellhook() -> u32 {
    JUICE.with_borrow(|j| j.as_ref().map_or(0, |j| j.shellhook))
}

/// Abre la ficha del Dispositivo `id` (uno de los recogidos en «+N») sobre la píldora.
fn abrir_ficha_de_recogido(control: HWND, id: &str) {
    let preparado = JUICE.with_borrow(|j| {
        let juice = j.as_ref()?;
        let modelo = juice.modelo.borrow();
        let zona = (0..modelo.cuantas_zonas())
            .find(|&z| matches!(modelo.zona(z), Some(Zona::Recogidos(_))))?;
        let indicador = modelo.indicador(id)?;
        let ficha = ficha_de(juice, indicador);
        Some((juice.pintor.clone(), ficha, ancla_de(juice, zona)?, zona))
    });
    let Some((pintor, ficha, ancla, zona)) = preparado else {
        return;
    };
    // El menú ya ha devuelto el foco a la ventana de antes: a ella vuelve al cerrar.
    let anterior = unsafe { GetForegroundWindow() };
    match abrir_ficha_dispositivo(control, &pintor, ficha, &ancla, anterior) {
        Ok(()) => JUICE.with_borrow(|j| {
            if let Some(juice) = j {
                juice.menu_en.set(Some(zona));
                juice.ultimo_menu_en.set(Some((zona, Abierta::Ficha)));
            }
        }),
        Err(e) => registrar(format!("emergente: no se pudo abrir: {e}")),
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
    pintar_widget();
    // Si la ficha está a la vista, se actualiza con el modelo nuevo (el Nivel ha podido
    // cambiar mientras se ve).
    if let Some(zona) = JUICE.with_borrow(|j| j.as_ref().and_then(|j| j.ficha_en.get())) {
        mostrar_ficha(zona);
    }
}

/// Compone el modelo del Widget y lo pinta en la barra como se ve ahora (con lo que
/// se esté animando a medio camino).
fn pintar_widget() {
    let mut fallo = None;
    JUICE.with_borrow(|j| {
        let Some(
            juice @ Juice {
                pintor,
                barra: Some(barra),
                entorno_pintado,
                ultimo_fallo,
                tamano_pintado,
                ..
            },
        ) = j
        else {
            return;
        };
        let entorno = medir_entorno();
        let modelo = modelo_ajustado(juice, entorno.as_ref());
        let ahora = std::time::Instant::now();
        let raton = Raton {
            encima: juice.zona_raton.get(),
            abierta: juice.menu_en.get(),
            pulsada: juice.zona_pulsada.get(),
        };
        let mut movimiento = juice.movimiento.borrow_mut();
        movimiento.seguir(&modelo, raton, ahora);
        movimiento.limpiar(ahora);
        let aspecto = movimiento.aspecto(&modelo, ahora);
        let animando = movimiento.en_marcha(ahora);
        let proximo_barrido = movimiento.proximo_barrido(ahora);
        drop(movimiento);
        if animando {
            juice.widget_pendiente.set(true);
            animacion::pedir_fotogramas();
        } else if let Some(espera) = proximo_barrido {
            // Entre pasadas del brillo no se piden fotogramas: se despierta para la siguiente.
            let ms = (espera.as_millis() as u32).saturating_add(1);
            unsafe { SetTimer(Some(juice.control), TEMPORIZADOR_BARRIDO, ms, None) };
        }
        let resultado = entorno
            .ok_or_else(|| "no se encuentra la barra de tareas".to_string())
            .and_then(|entorno| {
                let imagen = pintor
                    .dibujar_widget_con(
                        &modelo,
                        &aspecto,
                        entorno.tema,
                        entorno.escala(),
                        entorno.alto_barra,
                    )
                    .and_then(|dibujado| {
                        barra.presentar(&dibujado, &entorno)?;
                        Ok(dibujado.imagen)
                    })
                    .map_err(|e| e.to_string())?;
                Ok((entorno, imagen))
            });
        juice.modelo.replace(modelo);
        match resultado {
            Ok((entorno, imagen)) => {
                ultimo_fallo.replace(None);
                let cambio_entorno = entorno_pintado.replace(Some(entorno)) != Some(entorno);
                let tamano = (imagen.ancho, imagen.alto);
                let cambio_tamano = tamano_pintado.replace(Some(tamano)) != Some(tamano);
                // Mientras se anima el ancho cambia en cada fotograma: se apunta al final.
                if cambio_entorno || (cambio_tamano && !animando) {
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
    // Si la ficha está a la vista, se actualiza con el modelo nuevo (el Nivel ha podido
    // cambiar mientras se ve).
    if let Some(zona) = JUICE.with_borrow(|j| j.as_ref().and_then(|j| j.ficha_en.get())) {
        mostrar_ficha(zona);
    }
}

/// Compone el modelo del Widget con lo que el usuario ha quitado en Opciones y, con el
/// ajuste automático, compactado para que quepa entre las apps y la bandeja.
fn modelo_ajustado(juice: &Juice, entorno: Option<&Entorno>) -> ModeloWidget {
    let preferencias = juice.preferencias.borrow();
    let base = ModeloWidget {
        selector: componer_selector(juice.instantanea_audio.as_ref(), &preferencias),
        indicadores: componer(&juice.lecturas, &preferencias, ahora_unix()),
        vista: Vista::de(&preferencias),
        recogidos: Vec::new(),
    };
    let (Some(entorno), Some(fin_apps), false) = (
        entorno,
        juice.fin_apps.get(),
        preferencias.ajuste_automatico_apagado,
    ) else {
        return base;
    };
    let libre = apps::espacio_libre(entorno.borde_bandeja, fin_apps, entorno.escala());
    if let Some((antes, sitio, dpi, ajustado)) = &*juice.ajuste.borrow()
        && *antes == base
        && *sitio == libre
        && *dpi == entorno.dpi
    {
        return ajustado.clone();
    }
    let escala = entorno.escala();
    let ajustado = ajustar(base.clone(), |m| {
        juice
            .pintor
            .ancho_widget(m, escala)
            .is_ok_and(|ancho| ancho as i32 <= libre)
    });
    // Se apunta cada vez que cambia lo que el ajuste ha tenido que quitar (no lo que
    // quitó el usuario en Opciones).
    let quitado = |base: &ModeloWidget, a: &ModeloWidget| {
        let porcentajes = a.vista.sin_porcentajes && !base.vista.sin_porcentajes;
        let nombre = a.vista.sin_nombre_salida && !base.vista.sin_nombre_salida;
        let en_la_barra = a.lista_indicadores().len() + a.recogidos.len();
        let fijados = base.lista_indicadores().len() - en_la_barra;
        (porcentajes, fijados, nombre, a.recogidos.len())
    };
    let ahora = quitado(&base, &ajustado);
    let antes = juice
        .ajuste
        .borrow()
        .as_ref()
        .map(|(b, _, _, a)| quitado(b, a))
        .unwrap_or_default();
    if antes != ahora {
        let (porcentajes, fijados, nombre, recogidos) = ahora;
        registrar(format!(
            "ajuste: {libre} px libres; quita porcentajes: {porcentajes}, \
             fijados desconectados: {fijados}, nombre de la salida: {nombre}, \
             recogidos: {recogidos}"
        ));
    }
    juice
        .ajuste
        .replace(Some((base, libre, entorno.dpi, ajustado.clone())));
    ajustado
}

/// Dónde anclar una ventana emergente sobre la zona `zona` del Widget.
fn ancla_de(juice: &Juice, zona: usize) -> Option<Ancla> {
    let barra = juice.barra.as_ref()?;
    let rect = barra.rect_zona(zona)?;
    let entorno = medir_entorno()?;
    Some(Ancla {
        centro_x: (rect.left + rect.right) / 2,
        barra: barra.rect_barra()?,
        tema: entorno.tema,
        escala: entorno.escala(),
    })
}

/// Enseña (o actualiza) la ficha de la zona `zona`; si la zona ya no existe, la esconde.
fn mostrar_ficha(zona: usize) {
    JUICE.with_borrow(|j| {
        let Some(juice) = j else { return };
        let Some(ventana) = &juice.ficha else { return };
        let modelo = juice.modelo.borrow();
        let ficha = modelo.zona(zona).map(|z| match z {
            Zona::Jarra => Ficha::Jarra,
            Zona::Selector(s) => Ficha::Selector(s),
            Zona::Indicador(i) => Ficha::Indicador(i),
            Zona::Recogidos(r) => Ficha::Recogidos(r),
        });
        let mostrada = ficha
            .zip(ancla_de(juice, zona))
            .map(|(ficha, ancla)| ventana.mostrar(&juice.pintor, &ficha, &ancla));
        match mostrada {
            Some(Ok(())) => juice.ficha_en.set(Some(zona)),
            Some(Err(e)) => {
                registrar(format!("ficha: no se pudo enseñar: {e}"));
                ventana.ocultar();
                juice.ficha_en.set(None);
            }
            None => {
                ventana.ocultar();
                juice.ficha_en.set(None);
            }
        }
    });
}

/// Esconde la ficha desvaneciéndola; con `ya`, de golpe (se abre un menú encima).
fn ocultar_ficha(control: HWND, ya: bool) {
    unsafe {
        let _ = KillTimer(Some(control), TEMPORIZADOR_FICHA);
    }
    JUICE.with_borrow(|j| {
        if let Some(juice) = j {
            juice.ficha_en.set(None);
            if let Some(ficha) = &juice.ficha {
                if ya {
                    ficha.ocultar_ya();
                } else {
                    ficha.ocultar();
                }
            }
        }
    });
}

/// El ratón ha pasado a la zona `zona` del Widget (`None`: ha salido).
fn al_mover_el_raton(control: HWND, zona: Option<usize>) {
    let Some((ficha_visible, menu_abierto)) = JUICE.with_borrow(|j| {
        let juice = j.as_ref()?;
        juice.zona_raton.set(zona);
        Some((
            juice.ficha_en.get().is_some(),
            juice.menu_en.get().is_some(),
        ))
    }) else {
        return;
    };
    redibujar();
    match zona {
        None => ocultar_ficha(control, false),
        // Con el menú abierto no hay ficha.
        Some(_) if menu_abierto => {}
        // Si ya se ve una ficha, se pasa a la nueva zona sin esperar, como los tooltips.
        Some(zona) if ficha_visible => mostrar_ficha(zona),
        Some(_) => unsafe {
            SetTimer(
                Some(control),
                TEMPORIZADOR_FICHA,
                GetDoubleClickTime(),
                None,
            );
        },
    }
}

/// Clic sobre la zona `zona` del Widget. El derecho abre el menú sobre ella; el izquierdo,
/// la ficha del Dispositivo sobre un Indicador, el desplegable de Salidas sobre el
/// Selector y el menú general sobre la jarra. `anterior` es la ventana que estaba en
/// primer plano antes del clic.
fn al_hacer_clic(control: HWND, anterior: HWND, zona: Option<usize>, izquierdo: bool) {
    let zona = zona.unwrap_or(0);
    let que = JUICE.with_borrow(|j| {
        let modelo = j.as_ref()?.modelo.borrow();
        Some(match modelo.zona(zona) {
            Some(Zona::Selector(_)) if izquierdo => Abierta::Desplegable,
            Some(Zona::Indicador(_)) if izquierdo => Abierta::Ficha,
            _ => Abierta::Menu,
        })
    });
    let Some(que) = que else { return };
    // Un clic que abriría lo mismo que está abierto (o que acaba de cerrarse porque el
    // propio clic le quitó el primer plano) lo cierra: hace de interruptor. Si abriría
    // otra cosa (clic derecho con el desplegable abierto), la abre en su lugar.
    let ultimo = JUICE.with_borrow(|j| j.as_ref().and_then(|j| j.ultimo_menu_en.get()));
    if ultimo == Some((zona, que))
        && (emergente::hay_abierto() || emergente::recien_cerrado_por_clic())
    {
        emergente::cerrar_menu(true);
        emergente::cerrar_desplegable(true);
        emergente::cerrar_ficha_dispositivo(true);
        return;
    }
    ocultar_ficha(control, true);
    let preparado = JUICE.with_borrow(|j| {
        let juice = j.as_ref()?;
        let ancla = ancla_de(juice, zona)?;
        // La marca se lee del registro cada vez que se abre el menú.
        let inicio_activo = Inicio::de_juice().esta_activo();
        let preferencias = juice.preferencias.borrow();
        let modelo = juice.modelo.borrow();
        let emergente = match (que, modelo.zona(zona)) {
            (Abierta::Desplegable, _) => Emergente::Desplegable(desplegable(
                juice.instantanea_audio.as_ref()?,
                &preferencias,
            )),
            (Abierta::Ficha, Some(Zona::Indicador(indicador))) => {
                Emergente::Ficha(Box::new(ficha_de(juice, indicador)))
            }
            (_, Some(Zona::Indicador(indicador))) => {
                Emergente::Menu(menu_de_indicador(indicador, &preferencias, inicio_activo))
            }
            (_, Some(Zona::Selector(_))) => {
                Emergente::Menu(menu_de_selector(&preferencias, inicio_activo))
            }
            (_, Some(Zona::Recogidos(recogidos))) => {
                Emergente::Menu(menu_de_recogidos(recogidos, &preferencias, inicio_activo))
            }
            _ => Emergente::Menu(menu_general(&preferencias, inicio_activo)),
        };
        Some((juice.pintor.clone(), emergente, ancla))
    });
    let Some((pintor, emergente, ancla)) = preparado else {
        return;
    };
    // Sin préstamos de JUICE: abrir una emergente envía mensajes de ventana.
    let abierto = match emergente {
        Emergente::Menu(menu) => abrir_menu(control, &pintor, menu, &ancla, anterior),
        Emergente::Desplegable(modelo) => {
            abrir_desplegable(control, &pintor, modelo, &ancla, anterior)
        }
        Emergente::Ficha(modelo) => {
            abrir_ficha_dispositivo(control, &pintor, *modelo, &ancla, anterior)
        }
    };
    match abierto {
        Ok(()) => {
            JUICE.with_borrow(|j| {
                if let Some(juice) = j {
                    juice.menu_en.set(Some(zona));
                    juice.ultimo_menu_en.set(Some((zona, que)));
                }
            });
            redibujar();
        }
        Err(e) => registrar(format!("emergente: no se pudo abrir: {e}")),
    }
}

/// Lo que abre un clic sobre el Widget.
enum Emergente {
    /// El menú general o el de un Indicador.
    Menu(menu::Menu),
    /// El desplegable de Salidas (clic izquierdo sobre el Selector).
    Desplegable(ModeloDesplegable),
    /// La ficha de un Dispositivo (clic izquierdo sobre su Indicador).
    Ficha(Box<ModeloFicha>),
}

/// Clic central: sobre el Selector, silencia o quita el silencio.
fn al_hacer_clic_central(control: HWND, zona: Option<usize>) {
    if zona_es_selector(zona) {
        ejecutar(control, menu::Accion::AlternarSilencio);
    }
}

/// Rueda sobre el Selector: sube o baja el Volumen.
fn al_girar_la_rueda(control: HWND, zona: Option<usize>, giro: i32) {
    if !zona_es_selector(zona) {
        return;
    }
    let volumen = JUICE.with_borrow(|j| {
        let audio = j.as_ref()?.instantanea_audio.as_ref()?;
        Some(volumen_con_rueda(audio.volumen, pasos_de_rueda(giro)))
    });
    if let Some(volumen) = volumen {
        ejecutar(control, menu::Accion::Volumen(volumen));
    }
}

fn zona_es_selector(zona: Option<usize>) -> bool {
    JUICE.with_borrow(|j| {
        let (Some(juice), Some(zona)) = (j.as_ref(), zona) else {
            return false;
        };
        matches!(juice.modelo.borrow().zona(zona), Some(Zona::Selector(_)))
    })
}

/// Lee el audio; un fallo se registra y deja el Selector sin dato.
fn leer_audio(audio: &mut Audio) -> Option<InstantaneaAudio> {
    audio
        .leer()
        .inspect_err(|e| registrar(format!("audio: no se pudo leer: {e}")))
        .ok()
}

/// Windows ha avisado de un cambio en el audio (de la clase `clase`): se vuelve a leer y,
/// si algo ha cambiado, se repintan el Selector y el desplegable abierto.
fn al_cambiar_el_audio(clase: usize) {
    let cambio = JUICE.with_borrow_mut(|j| {
        let juice = j.as_mut()?;
        let audio = juice.audio.as_mut()?;
        audio.atendido(clase);
        let nueva = match (&juice.instantanea_audio, clase) {
            (Some(vieja), AVISO_VOLUMEN) => {
                let (volumen, silenciado) = audio.leer_volumen()?;
                InstantaneaAudio {
                    volumen,
                    silenciado,
                    ..vieja.clone()
                }
            }
            _ => leer_audio(audio)?,
        };
        if juice.instantanea_audio.as_ref() == Some(&nueva) {
            return None;
        }
        let actual_antes = juice.instantanea_audio.as_ref().map(|i| i.actual.clone());
        if actual_antes != Some(nueva.actual.clone()) {
            let nombre = nueva
                .salida_actual()
                .map_or("ninguna", |s| s.nombre.as_str());
            registrar(format!("audio: Salida actual {nombre}"));
        }
        let modelo = desplegable(&nueva, &juice.preferencias.borrow());
        juice.instantanea_audio = Some(nueva);
        Some(modelo)
    });
    if let Some(modelo) = cambio {
        redibujar();
        emergente::actualizar_desplegable(modelo);
    }
}

/// Apunta qué zona del Widget está pulsada (o ninguna) y repinta si cambia.
fn fijar_pulsada(zona: Option<usize>) {
    let cambia = JUICE.with_borrow(|j| {
        j.as_ref()
            .is_some_and(|juice| juice.zona_pulsada.replace(zona) != zona)
    });
    if cambia {
        pintar_widget();
    }
}

/// Mensaje del reloj de animaciones: toca avanzar un fotograma.
const WM_JUICE_FOTOGRAMA: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 11;

/// Avanza un fotograma de todo lo que se anima; si ya nada se mueve, para el reloj.
fn fotograma() {
    let ahora = std::time::Instant::now();
    let emergentes = emergente::fotograma(ahora);
    let widget = fotograma_widget(ahora);
    if let Some(reloj) = animacion::reloj() {
        if !(emergentes || widget) {
            reloj.parar();
        }
        reloj.atendido();
    }
}

/// Avanza las animaciones del Widget. `true` si alguna sigue.
fn fotograma_widget(ahora: std::time::Instant) -> bool {
    let (animando, pendiente) = JUICE.with_borrow(|j| match j {
        Some(juice) => (
            juice.movimiento.borrow().en_marcha(ahora),
            juice.widget_pendiente.replace(false),
        ),
        None => (false, false),
    });
    if animando || pendiente {
        pintar_widget();
    }
    animando
}

fn al_cerrar_el_menu() {
    // El aviso llega encolado: si entretanto se abrió otro, ese sigue resaltando su zona.
    if emergente::hay_abierto() {
        return;
    }
    JUICE.with_borrow(|j| {
        if let Some(juice) = j {
            juice.menu_en.set(None);
        }
    });
    redibujar();
}

fn ejecutar(control: HWND, accion: menu::Accion) {
    match accion {
        menu::Accion::Salir => unsafe {
            let _ = PostMessageW(Some(control), WM_CLOSE, WPARAM(0), LPARAM(0));
        },
        menu::Accion::AlternarInicio => {
            let inicio = Inicio::de_juice();
            let (activar, resultado) = if inicio.esta_activo() {
                (false, inicio.desactivar())
            } else {
                (true, inicio.activar())
            };
            match resultado {
                Ok(()) => registrar(format!(
                    "inicio con Windows: {}",
                    if activar { "activado" } else { "desactivado" }
                )),
                Err(e) => registrar(format!("inicio con Windows: no se pudo cambiar: {e}")),
            }
        }
        menu::Accion::AbrirFicha(id) => abrir_ficha_de_recogido(control, &id),
        menu::Accion::AlternarSelector
        | menu::Accion::AlternarNombreSalida
        | menu::Accion::AlternarPorcentajes
        | menu::Accion::AlternarFijadosDesconectados
        | menu::Accion::AlternarAjusteAutomatico
        | menu::Accion::MostrarSalida(_)
        | menu::Accion::Fijar(_)
        | menu::Accion::NoFijar(_)
        | menu::Accion::Ocultar(_)
        | menu::Accion::Mostrar(_) => {
            let cambiaron = JUICE.with_borrow(|j| {
                let Some(juice) = j else { return false };
                if !aplicar(
                    &mut juice.preferencias.borrow_mut(),
                    &accion,
                    &juice.lecturas,
                ) {
                    return false;
                }
                registrar(format!("preferencias: {accion:?}"));
                guardar_preferencias(juice);
                true
            });
            if cambiaron {
                redibujar();
            }
        }
        menu::Accion::Volumen(volumen) => {
            let hecho = JUICE.with_borrow_mut(|j| {
                let juice = j.as_mut()?;
                if let Err(e) = juice.audio.as_ref()?.fijar_volumen(volumen) {
                    registrar(format!("audio: no se pudo cambiar el Volumen: {e}"));
                    return None;
                }
                // Al momento, sin esperar al aviso de Windows: la rueda acumula bien.
                juice.instantanea_audio.as_mut()?.volumen = volumen;
                Some(())
            });
            if hecho.is_some() {
                redibujar();
            }
        }
        menu::Accion::AlternarSilencio => {
            let hecho = JUICE.with_borrow_mut(|j| {
                let juice = j.as_mut()?;
                let instantanea = juice.instantanea_audio.as_mut()?;
                let silenciado = !instantanea.silenciado;
                if let Err(e) = juice.audio.as_ref()?.fijar_silencio(silenciado) {
                    registrar(format!("audio: no se pudo cambiar el silencio: {e}"));
                    return None;
                }
                instantanea.silenciado = silenciado;
                Some(desplegable(instantanea, &juice.preferencias.borrow()))
            });
            if let Some(modelo) = hecho {
                redibujar();
                emergente::actualizar_desplegable(modelo);
            }
        }
        menu::Accion::OcultarSalida(id) => {
            let modelo = JUICE.with_borrow(|j| {
                let juice = j.as_ref()?;
                let audio = juice.instantanea_audio.as_ref()?;
                if !ocultar_salida(&mut juice.preferencias.borrow_mut(), audio, &id) {
                    return None;
                }
                registrar("preferencias: Salida oculta");
                guardar_preferencias(juice);
                Some(desplegable(audio, &juice.preferencias.borrow()))
            });
            if let Some(modelo) = modelo {
                emergente::actualizar_desplegable(modelo);
            }
        }
        menu::Accion::ElegirSalida(id) => JUICE.with_borrow(|j| {
            // Windows avisa del cambio y entonces se repinta.
            if let Some(audio) = j.as_ref().and_then(|j| j.audio.as_ref())
                && let Err(e) = audio.cambiar_salida(&id)
            {
                registrar(format!("audio: no se pudo cambiar la Salida: {e}"));
            }
        }),
        menu::Accion::Refrescar => JUICE.with_borrow(|j| {
            if let Some(lector) = j.as_ref().and_then(|j| j.lector.as_ref()) {
                lector.refrescar();
            }
        }),
    }
}

/// Ventana oculta de nivel superior: recibe los mensajes del Widget, es la dueña de la
/// ficha y los menús y es la que encuentra `--salir`.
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

unsafe extern "system" fn procedimiento_control(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_JUICE_PULSAR => {
                fijar_pulsada(zona_de(lparam));
                LRESULT(0)
            }
            WM_JUICE_MENU | WM_JUICE_CLIC_IZQUIERDO => {
                fijar_pulsada(None);
                let anterior = HWND(wparam.0 as *mut _);
                let izquierdo = msg == WM_JUICE_CLIC_IZQUIERDO;
                al_hacer_clic(hwnd, anterior, zona_de(lparam), izquierdo);
                LRESULT(0)
            }
            WM_JUICE_CENTRAL => {
                al_hacer_clic_central(hwnd, zona_de(lparam));
                LRESULT(0)
            }
            WM_JUICE_RUEDA => {
                al_girar_la_rueda(hwnd, zona_de(lparam), wparam.0 as isize as i32);
                LRESULT(0)
            }
            WM_JUICE_AUDIO => {
                al_cambiar_el_audio(wparam.0);
                LRESULT(0)
            }
            WM_JUICE_RATON => {
                if zona_de(lparam).is_none() {
                    fijar_pulsada(None);
                }
                al_mover_el_raton(hwnd, zona_de(lparam));
                LRESULT(0)
            }
            WM_JUICE_MENU_CERRADO => {
                al_cerrar_el_menu();
                LRESULT(0)
            }
            WM_JUICE_ACCION => {
                if let Some(accion) = emergente::tomar_accion() {
                    ejecutar(hwnd, accion);
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TEMPORIZADOR_FICHA => {
                let _ = KillTimer(Some(hwnd), TEMPORIZADOR_FICHA);
                let zona = JUICE.with_borrow(|j| {
                    let juice = j.as_ref()?;
                    juice
                        .menu_en
                        .get()
                        .is_none()
                        .then(|| juice.zona_raton.get())?
                });
                if let Some(zona) = zona {
                    mostrar_ficha(zona);
                }
                LRESULT(0)
            }
            WM_JUICE_FOTOGRAMA => {
                fotograma();
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TEMPORIZADOR_BARRIDO => {
                let _ = KillTimer(Some(hwnd), TEMPORIZADOR_BARRIDO);
                pintar_widget();
                LRESULT(0)
            }
            WM_JUICE_LECTURAS => {
                al_llegar_lecturas();
                LRESULT(0)
            }
            WM_JUICE_APPS => {
                let fin = Some(lparam.0 as i32).filter(|&x| x != apps::SIN_DATO);
                let cambia = JUICE.with_borrow(|j| {
                    j.as_ref()
                        .is_some_and(|juice| juice.fin_apps.replace(fin) != fin)
                });
                if cambia {
                    redibujar();
                }
                LRESULT(0)
            }
            _ if msg != 0 && msg == shellhook() => {
                // Una ventana nueva o que se va cambia los botones de la barra.
                if matches!(
                    wparam.0 as u32,
                    HSHELL_WINDOWCREATED | HSHELL_WINDOWDESTROYED
                ) {
                    medir_apps_pronto();
                }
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
                if msg == WM_SETTINGCHANGE && animacion::reloj().is_some() {
                    animacion::fijar_efectos(animacion::leer_efectos_de_windows());
                }
                pedir_vigilancia(hwnd);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            _ if msg != 0 && msg == TASKBAR_CREATED.get() => {
                registrar("barra: Explorer ha creado la barra de tareas");
                pedir_vigilancia(hwnd);
                LRESULT(0)
            }
            // Windows se apaga o cierra la sesión: el proceso puede acabar sin WM_CLOSE.
            WM_ENDSESSION if wparam.0 != 0 => {
                JUICE.with_borrow(|j| {
                    if let Some(juice) = j {
                        guardar_preferencias(juice);
                    }
                });
                LRESULT(0)
            }
            WM_CLOSE => {
                // Quitar el Widget de la barra antes de terminar.
                registrar("juice sale");
                emergente::cerrar_menu(false);
                emergente::cerrar_desplegable(false);
                emergente::cerrar_ficha_dispositivo(false);
                let juice = JUICE.with_borrow_mut(Option::take);
                if let Some(juice) = &juice {
                    guardar_preferencias(juice);
                }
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

/// Zona del Widget que lleva un mensaje de la Barra en `lparam` (-1: ninguna).
fn zona_de(lparam: LPARAM) -> Option<usize> {
    usize::try_from(lparam.0).ok()
}
