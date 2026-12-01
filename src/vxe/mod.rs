//! Origen ratón VXE: el ratón con receptor USB 2,4 GHz `VID_373B&PID_1085`.
//!
//! - El receptor expone en su interfaz MI_01 una colección de fabricante (en el equipo del
//!   usuario, `COL05`, página `FF02`) con informes de entrada y salida de 17 bytes: es la
//!   única que habla el protocolo, y se elige por ese largo de informe de salida.
//! - Cada lectura pregunta primero por el enlace (si el ratón está al otro lado) y, si lo
//!   está, por la batería. El receptor contesta aunque el ratón esté apagado o dormido; en
//!   ese caso dice que no hay enlace y no contesta a la petición de batería.
//! - El ratón se duerme a los 6–10 s de dejarlo quieto: la [`Memoria`] lo sigue contando
//!   como Conectado (Dormido) con su último Nivel durante [`SIESTA_MAXIMA`].
//! - El protocolo está en [`codec`]; el acceso a Windows, en [`hid`].

pub mod codec;
pub mod hid;

use std::thread;
use std::time::{Duration, Instant};

use codec::{Bateria, Comando, InformeInvalido, LARGO, Mensaje, interpretar, peticion};
use hid::Receptor;

use crate::nucleo::{DetalleBateria, Lectura, TipoDispositivo};
use crate::registro::registrar;

/// Identidad estable del ratón: familia VXE + VID:PID del receptor.
pub const ID: &str = "vxe:373B:1085";

/// Nombre a mostrar del ratón.
pub const NOMBRE: &str = "Ratón VXE";

/// Cuánto se espera la respuesta a una petición. El receptor contesta en milisegundos.
const ESPERA_RESPUESTA: Duration = Duration::from_millis(500);

/// Cada cuánto la escucha de avisos vuelve a buscar el receptor si no está enchufado.
const REINTENTO_ESCUCHA: Duration = Duration::from_secs(10);

/// Lo que se sabe del ratón tras preguntar al receptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Estado {
    /// El receptor no está enchufado.
    SinReceptor,
    /// El receptor está, pero el ratón no (apagado, dormido o fuera de alcance).
    RatonDesconectado,
    /// El ratón está al otro lado y esta es su batería.
    Conectado(Bateria),
}

/// Pregunta al receptor por el ratón. Un `Err` dice qué falló por el camino.
pub fn consultar() -> Result<Estado, String> {
    let Some(receptor) = Receptor::abrir(LARGO as u16)? else {
        return Ok(Estado::SinReceptor);
    };
    match preguntar(&receptor, Comando::Enlace)? {
        Some(Mensaje::Enlace { conectado: false }) => return Ok(Estado::RatonDesconectado),
        Some(Mensaje::Enlace { conectado: true }) => {}
        None => return Err("sin respuesta al enlace".into()),
        Some(otro) => return Err(format!("respuesta inesperada al enlace: {otro:?}")),
    }
    match preguntar(&receptor, Comando::Bateria)? {
        Some(Mensaje::Bateria(bateria)) => Ok(Estado::Conectado(bateria)),
        // El ratón se ha dormido entre las dos preguntas: el receptor ya no le llega.
        None => Ok(Estado::RatonDesconectado),
        Some(otro) => Err(format!("respuesta inesperada a la batería: {otro:?}")),
    }
}

/// Cuánto sigue contando como Conectado un ratón Dormido desde la última vez que se leyó
/// su Nivel.
pub const SIESTA_MAXIMA: Duration = Duration::from_secs(15 * 60);

/// Lo que el origen VXE recuerda entre ciclos para no confundir Dormido con desconectado.
///
/// El ratón se duerme a los 6–10 s de dejarlo quieto y entonces el receptor dice que no hay
/// enlace, igual que con el ratón apagado. Mientras se haya leído hace menos de
/// [`SIESTA_MAXIMA`], cuenta como Dormido: Conectado y con su último Nivel.
#[derive(Debug, Default)]
pub struct Memoria {
    /// Última batería leída y cuándo.
    ultimo: Option<(Bateria, Instant)>,
}

impl Memoria {
    /// Convierte la consulta al receptor (de [`consultar`]) hecha en `ahora` en la Lectura
    /// del ratón para el Lector. Un `Err` cuenta como Dormido: el receptor está, pero no ha
    /// contestado bien. Sin receptor, el ratón desaparece y se olvida su Nivel.
    pub fn leer(&mut self, consulta: Result<Estado, String>, ahora: Instant) -> Option<Lectura> {
        let (bateria, dormido) = match consulta {
            Ok(Estado::Conectado(bateria)) => {
                self.ultimo = Some((bateria, ahora));
                (bateria, false)
            }
            Ok(Estado::SinReceptor) => {
                self.ultimo = None;
                return None;
            }
            Ok(Estado::RatonDesconectado) | Err(_) => match self.ultimo {
                Some((bateria, momento))
                    if ahora.saturating_duration_since(momento) < SIESTA_MAXIMA =>
                {
                    (bateria, true)
                }
                _ => return None,
            },
        };
        Some(Lectura {
            id: ID.into(),
            nombre: NOMBRE.into(),
            tipo: TipoDispositivo::Raton,
            nivel: bateria.nivel,
            conectado: true,
            dormido,
            bateria: Some(DetalleBateria {
                milivoltios: bateria.milivoltios,
                cargando: bateria.cargando,
            }),
        })
    }
}

/// Envía la petición de un comando y espera su respuesta, descartando por el camino los
/// informes que no lo son (avisos, respuestas a otros comandos, informes inválidos).
/// `Ok(None)` si no llega en [`ESPERA_RESPUESTA`].
fn preguntar(receptor: &Receptor, comando: Comando) -> Result<Option<Mensaje>, String> {
    receptor.enviar(&peticion(comando))?;
    let limite = Instant::now() + ESPERA_RESPUESTA;
    let mut ultimo_invalido: Option<InformeInvalido> = None;
    loop {
        let resta = limite.saturating_duration_since(Instant::now());
        let informe = if resta.is_zero() {
            None
        } else {
            receptor.recibir(Some(resta))?
        };
        let Some(informe) = informe else {
            // Informes llegaron, pero ninguno válido: eso sí es un fallo.
            return match ultimo_invalido {
                Some(e) => Err(format!(
                    "{comando:?} sin respuesta válida (último informe: {e:?})"
                )),
                None => Ok(None),
            };
        };
        match interpretar(&informe) {
            Ok(m @ Mensaje::Enlace { .. }) if comando == Comando::Enlace => return Ok(Some(m)),
            Ok(m @ Mensaje::Bateria(_)) if comando == Comando::Bateria => return Ok(Some(m)),
            Ok(_) => {}
            Err(e) => ultimo_invalido = Some(e),
        }
    }
}

/// Arranca un hilo que escucha los avisos no solicitados del receptor (`08 0A …`) y llama
/// a `avisar` con cada uno, y también cuando el receptor vuelve a enchufarse. Si `avisar`
/// devuelve `false`, el hilo termina. Sin receptor, lo busca cada [`REINTENTO_ESCUCHA`].
/// Mientras espera no consume CPU y no impide que el proceso termine.
pub fn escuchar_avisos(avisar: impl Fn() -> bool + Send + 'static) -> std::io::Result<()> {
    thread::Builder::new()
        .name("avisos vxe".into())
        .spawn(move || escuchar(&avisar))
        .map(|_| ())
}

fn escuchar(avisar: &dyn Fn() -> bool) {
    // El Lector ya lee al arrancar: solo se avisa si el receptor aparece más tarde.
    let mut avisar_al_abrir = false;
    let mut ultimo_fallo = String::new();
    loop {
        match Receptor::abrir(LARGO as u16) {
            Ok(Some(receptor)) => {
                if avisar_al_abrir && !avisar() {
                    return;
                }
                loop {
                    match receptor.recibir(None) {
                        Ok(Some(informe)) => {
                            if interpretar(&informe) == Ok(Mensaje::Aviso) && !avisar() {
                                return;
                            }
                        }
                        Ok(None) => {}
                        // Lo normal: se ha desenchufado el receptor.
                        Err(_) => break,
                    }
                }
            }
            Ok(None) => {}
            Err(fallo) => {
                if fallo != ultimo_fallo {
                    registrar(format!(
                        "vxe: la escucha de avisos no pudo abrir el receptor: {fallo}"
                    ));
                    ultimo_fallo = fallo;
                }
            }
        }
        // Si se vuelve a abrir, es que el receptor ha vuelto: hay que leerlo ya.
        avisar_al_abrir = true;
        thread::sleep(REINTENTO_ESCUCHA);
    }
}
