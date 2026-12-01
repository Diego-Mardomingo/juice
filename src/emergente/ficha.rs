//! La ficha de un Dispositivo (clic izquierdo sobre su Indicador): se abre encima de la
//! barra como el menú, recibe el teclado y se cierra con Esc, con un clic fuera o con otro
//! clic sobre el mismo Indicador. Sus pestañas cambian el periodo de la gráfica (24 h o
//! 7 días) con el ratón o con las flechas. Al cerrarse avisa con [`WM_JUICE_MENU_CERRADO`].

use std::cell::RefCell;
use std::time::Instant;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_LEFT, VK_RIGHT, VK_TAB};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, IsWindow, PostMessageW, SetForegroundWindow, WA_INACTIVE, WINDOW_EX_STYLE,
    WM_ACTIVATE, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_NCHITTEST,
};
use windows::core::{PCWSTR, Result, w};

use super::{
    Ancla, Aparicion, CERRADO_POR_CLIC_FUERA, Capa, DESPLAZAMIENTO_APARICION, HTTRANSPARENT,
    WM_JUICE_MENU_CERRADO, capturar_fondo, cerrar_desplegable, cerrar_menu, colocar_encima,
    despedir, en_la_sombra, mover_capa, pintar_capa_con_alfa, poner_acrilico, punto_de,
    seguir_salida_del_raton,
};
use crate::animacion::{Animado, Curva, duracion, pedir_fotogramas};
use crate::dibujo::{AspectoFicha, FichaDibujada, Pintor};
use crate::ficha::{ModeloFicha, Vista};

const CLASE_FICHA_DISPOSITIVO: PCWSTR = w!("juice.ficha.dispositivo");

/// La ficha de un Dispositivo a la vista.
struct EstadoFicha {
    dueno: HWND,
    pintor: Pintor,
    ancla: Ancla,
    capa: Capa,
    modelo: ModeloFicha,
    dibujado: FichaDibujada,
    /// Esquina de la imagen en pantalla.
    origen: POINT,
    vista: Vista,
    /// Pestaña bajo el ratón.
    resaltada: Option<Vista>,
    /// Fondo de la pestaña elegida deslizándose (0 sobre "24 h", 1 sobre "7 días").
    pestana: Animado,
    aparicion: Aparicion,
    dibujo_pendiente: bool,
    aparicion_pendiente: bool,
    siguiendo_raton: bool,
    /// Ventana en primer plano antes de abrirla, para devolverle el foco.
    anterior: HWND,
}

thread_local! {
    static FICHA_DISPOSITIVO: RefCell<Option<EstadoFicha>> = const { RefCell::new(None) };
}

/// Abre la ficha del Dispositivo encima de la barra, centrada sobre el ancla (su
/// Indicador), y le da el teclado. Cierra antes el menú o el desplegable que hubiera.
pub fn abrir_ficha_dispositivo(
    dueno: HWND,
    pintor: &Pintor,
    modelo: ModeloFicha,
    ancla: &Ancla,
    anterior: HWND,
) -> Result<()> {
    cerrar_menu(false);
    cerrar_desplegable(false);
    cerrar_ficha_dispositivo(false);
    capturar_fondo(ancla);
    let vista = Vista::default();
    let aspecto = AspectoFicha {
        vista,
        ..Default::default()
    };
    let mut dibujado =
        pintor.dibujar_ficha_dispositivo(&modelo, &aspecto, ancla.tema, ancla.escala)?;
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
        CLASE_FICHA_DISPOSITIVO,
        WINDOW_EX_STYLE(0),
        Some(procedimiento_ficha),
    )?;
    let hwnd = capa.hwnd;
    let ahora = Instant::now();
    let aparicion = Aparicion::entrando(ahora, 0.0, DESPLAZAMIENTO_APARICION * ancla.escala);
    capa.presentar(
        &dibujado.imagen,
        aparicion.sobre(origen, ahora),
        aparicion.alfa(ahora),
    )?;
    FICHA_DISPOSITIVO.set(Some(EstadoFicha {
        dueno,
        pintor: pintor.clone(),
        ancla: *ancla,
        capa,
        modelo,
        dibujado,
        origen,
        vista,
        resaltada: None,
        pestana: Animado::quieto(posicion(vista)),
        aparicion,
        dibujo_pendiente: false,
        aparicion_pendiente: true,
        siguiendo_raton: false,
        anterior,
    }));
    unsafe {
        let _ = SetForegroundWindow(hwnd);
    }
    pedir_fotogramas();
    Ok(())
}

/// Vuelve a dibujar la ficha abierta con `modelo` (han llegado lecturas nuevas), si es la
/// de ese mismo Dispositivo.
pub fn actualizar_ficha_dispositivo(modelo: ModeloFicha) {
    FICHA_DISPOSITIVO.with(|f| {
        let Ok(mut f) = f.try_borrow_mut() else {
            return;
        };
        let Some(f) = f.as_mut() else { return };
        if f.modelo.id != modelo.id || f.modelo == modelo {
            return;
        }
        f.modelo = modelo;
        f.repintar(Instant::now());
    });
}

/// El Dispositivo cuya ficha está abierta, si hay una.
pub fn ficha_dispositivo_abierta() -> Option<String> {
    FICHA_DISPOSITIVO.with(|f| {
        f.try_borrow()
            .ok()
            .and_then(|f| f.as_ref().map(|f| f.modelo.id.clone()))
    })
}

/// Hay una ficha de Dispositivo abierta (o se está abriendo o cerrando ahora mismo).
pub(super) fn hay_ficha_abierta() -> bool {
    FICHA_DISPOSITIVO.with(|f| f.try_borrow().map_or(true, |f| f.is_some()))
}

/// Cierra la ficha (si está abierta). Con `devolver_foco`, el primer plano vuelve a la
/// ventana que lo tenía antes de abrirla.
pub fn cerrar_ficha_dispositivo(devolver_foco: bool) {
    // El estado sale del préstamo antes de tocar ventanas: destruirlas envía mensajes.
    let Some(estado) =
        FICHA_DISPOSITIVO.with(|f| f.try_borrow_mut().ok().and_then(|mut f| f.take()))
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

/// Avanza las animaciones de la ficha. `true` si alguna sigue.
pub(super) fn fotograma_ficha_dispositivo(ahora: Instant) -> bool {
    FICHA_DISPOSITIVO.with(|f| {
        let Ok(mut f) = f.try_borrow_mut() else {
            return true;
        };
        let Some(f) = f.as_mut() else {
            return false;
        };
        let dibujo = f.pestana.en_marcha(ahora);
        let aparicion = f.aparicion.en_marcha(ahora);
        if dibujo || f.dibujo_pendiente {
            f.dibujo_pendiente = dibujo;
            f.repintar(ahora);
        } else if aparicion || f.aparicion_pendiente {
            mover_capa(
                f.capa.hwnd,
                f.aparicion.sobre(f.origen, ahora),
                f.aparicion.alfa(ahora),
            );
        }
        f.aparicion_pendiente = aparicion;
        dibujo || aparicion
    })
}

/// Dónde está el fondo de la pestaña de `vista`: 0 sobre "24 h", 1 sobre "7 días".
fn posicion(vista: Vista) -> f32 {
    match vista {
        Vista::Dia => 0.0,
        Vista::Semana => 1.0,
    }
}

/// Qué ha pasado en la ficha, decidido con el estado prestado y aplicado después.
enum EfectoFicha {
    Nada,
    Cerrar { devolver_foco: bool },
}

impl EstadoFicha {
    fn repintar(&mut self, ahora: Instant) {
        let aspecto = AspectoFicha {
            vista: self.vista,
            resaltada: self.resaltada,
            pestana: Some(self.pestana.valor(ahora)),
        };
        let Ok(dibujado) = self.pintor.dibujar_ficha_dispositivo(
            &self.modelo,
            &aspecto,
            self.ancla.tema,
            self.ancla.escala,
        ) else {
            return;
        };
        // Con o sin la línea del pie cambia el alto: se recoloca sobre la barra.
        self.origen = colocar_encima(&self.ancla, dibujado.caja);
        self.dibujado = dibujado;
        poner_acrilico(
            &mut self.dibujado.imagen,
            self.dibujado.caja,
            self.origen,
            self.ancla.tema,
            self.ancla.escala,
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
        if self.pestana.en_marcha(ahora) {
            self.dibujo_pendiente = true;
            pedir_fotogramas();
        }
    }

    /// Enseña la gráfica de `vista`; el fondo de la pestaña se desliza hasta ella.
    fn elegir(&mut self, vista: Vista) {
        if self.vista == vista {
            return;
        }
        let ahora = Instant::now();
        self.vista = vista;
        self.pestana
            .ir_a(posicion(vista), ahora, duracion(150), Curva::SalidaSuave);
        self.repintar(ahora);
    }

    fn al_pulsar(&mut self, x: i32, y: i32) -> EfectoFicha {
        if let Some(vista) = self.dibujado.pestana_en(x, y) {
            self.elegir(vista);
            return EfectoFicha::Nada;
        }
        if self.dibujado.dentro(x, y) {
            EfectoFicha::Nada
        } else {
            // Clic en la sombra: como un clic fuera.
            EfectoFicha::Cerrar {
                devolver_foco: false,
            }
        }
    }

    fn al_mover(&mut self, hwnd: HWND, x: i32, y: i32) {
        if !self.siguiendo_raton {
            self.siguiendo_raton = true;
            seguir_salida_del_raton(hwnd);
        }
        let resaltada = self.dibujado.pestana_en(x, y);
        if resaltada != self.resaltada {
            self.resaltada = resaltada;
            self.repintar(Instant::now());
        }
    }

    fn al_pulsar_tecla(&mut self, tecla: u16) -> EfectoFicha {
        match tecla {
            t if t == VK_LEFT.0 => self.elegir(Vista::Dia),
            t if t == VK_RIGHT.0 => self.elegir(Vista::Semana),
            t if t == VK_TAB.0 => self.elegir(match self.vista {
                Vista::Dia => Vista::Semana,
                Vista::Semana => Vista::Dia,
            }),
            t if t == VK_ESCAPE.0 => {
                return EfectoFicha::Cerrar {
                    devolver_foco: true,
                };
            }
            _ => {}
        }
        EfectoFicha::Nada
    }
}

fn aplicar(efecto: EfectoFicha) {
    match efecto {
        EfectoFicha::Nada => {}
        EfectoFicha::Cerrar { devolver_foco } => cerrar_ficha_dispositivo(devolver_foco),
    }
}

/// Aplica `f` al estado de la ficha si no está prestado.
fn con_ficha(f: impl FnOnce(&mut EstadoFicha) -> EfectoFicha) -> EfectoFicha {
    FICHA_DISPOSITIVO.with(|e| match e.try_borrow_mut() {
        Ok(mut e) => e.as_mut().map_or(EfectoFicha::Nada, f),
        Err(_) => EfectoFicha::Nada,
    })
}

unsafe extern "system" fn procedimiento_ficha(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_NCHITTEST => {
                let caja = FICHA_DISPOSITIVO.with(|f| {
                    let f = f.try_borrow().ok()?;
                    f.as_ref().map(|f| f.dibujado.caja)
                });
                match caja {
                    Some(caja) if en_la_sombra(hwnd, lparam, caja) => LRESULT(HTTRANSPARENT),
                    _ => DefWindowProcW(hwnd, msg, wparam, lparam),
                }
            }
            WM_LBUTTONDOWN => {
                let (x, y) = punto_de(lparam);
                aplicar(con_ficha(|f| f.al_pulsar(x, y)));
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let (x, y) = punto_de(lparam);
                con_ficha(|f| {
                    f.al_mover(hwnd, x, y);
                    EfectoFicha::Nada
                });
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                con_ficha(|f| {
                    f.siguiendo_raton = false;
                    if f.resaltada.take().is_some() {
                        f.repintar(Instant::now());
                    }
                    EfectoFicha::Nada
                });
                LRESULT(0)
            }
            WM_KEYDOWN => {
                aplicar(con_ficha(|f| f.al_pulsar_tecla(wparam.0 as u16)));
                LRESULT(0)
            }
            // Clic fuera (otra ventana pasa a primer plano): se cierra.
            WM_ACTIVATE if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE => {
                if FICHA_DISPOSITIVO.with(|f| f.try_borrow().is_ok_and(|f| f.is_some())) {
                    CERRADO_POR_CLIC_FUERA.set(Some(Instant::now()));
                    cerrar_ficha_dispositivo(false);
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}
