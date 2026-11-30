//! Origen ratón VXE: el ratón con receptor USB 2,4 GHz `VID_373B&PID_1085`.
//!
//! - El receptor expone en su interfaz MI_01 una colección de fabricante (en el equipo del
//!   usuario, `COL05`, página `FF02`) con informes de entrada y salida de 17 bytes: es la
//!   única que habla el protocolo, y se elige por ese largo de informe de salida.
//! - Cada lectura pregunta primero por el enlace (si el ratón está al otro lado) y, si lo
//!   está, por la batería. El receptor contesta aunque el ratón esté apagado o dormido; en
//!   ese caso dice que no hay enlace y no contesta a la petición de batería.
//! - El protocolo está en [`codec`]; el acceso a Windows, en [`hid`].

pub mod codec;
pub mod hid;

use std::thread;
use std::time::{Duration, Instant};

use codec::{Bateria, Comando, InformeInvalido, LARGO, Mensaje, interpretar, peticion};
use hid::Receptor;

use crate::nucleo::{Lectura, TipoDispositivo};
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
        Mensaje::Enlace { conectado: false } => return Ok(Estado::RatonDesconectado),
        Mensaje::Enlace { conectado: true } => {}
        otro => return Err(format!("respuesta inesperada al enlace: {otro:?}")),
    }
    match preguntar(&receptor, Comando::Bateria)? {
        Mensaje::Bateria(bateria) => Ok(Estado::Conectado(bateria)),
        otro => Err(format!("respuesta inesperada a la batería: {otro:?}")),
    }
}

/// Lee el ratón VXE para el Lector. Solo devuelve [`Lectura`] si el ratón está Conectado:
/// sin receptor, con el ratón apagado o si algo falla (`Err`), el ratón no aparece.
pub fn leer() -> Result<Option<Lectura>, String> {
    Ok(match consultar()? {
        Estado::Conectado(bateria) => Some(Lectura {
            id: ID.into(),
            nombre: NOMBRE.into(),
            tipo: TipoDispositivo::Raton,
            nivel: bateria.nivel,
            conectado: true,
        }),
        Estado::SinReceptor | Estado::RatonDesconectado => None,
    })
}

/// Envía la petición de un comando y espera su respuesta, descartando por el camino los
/// informes que no lo son (avisos, respuestas a otros comandos, informes inválidos).
fn preguntar(receptor: &Receptor, comando: Comando) -> Result<Mensaje, String> {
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
            let detalle =
                ultimo_invalido.map_or(String::new(), |e| format!(" (último informe: {e:?})"));
            return Err(format!("sin respuesta a {comando:?}{detalle}"));
        };
        match interpretar(&informe) {
            Ok(m @ Mensaje::Enlace { .. }) if comando == Comando::Enlace => return Ok(m),
            Ok(m @ Mensaje::Bateria(_)) if comando == Comando::Bateria => return Ok(m),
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
