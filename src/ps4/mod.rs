//! Origen mando de PS4 (DualShock 4), por cable USB, por Bluetooth o por el adaptador
//! inalámbrico de Sony.
//!
//! - Windows no guarda su batería: se lee de los informes de entrada que el mando manda sin
//!   parar (ver [`codec`]). Basta con abrir su colección y esperar el siguiente.
//! - Por Bluetooth, el mando empieza mandando informes cortos sin batería. Al ver uno se le
//!   pide el informe de calibración, que lo pasa a los completos hasta que se desconecte
//!   (lo mismo que hacen Steam o el driver de Linux).
//! - La colección solo está mientras el mando está conectado: si está, está Conectado.

pub mod codec;

use std::time::{Duration, Instant};

use codec::{ACTIVAR_COMPLETOS, Conexion, Informe, interpretar};

use crate::hid::{
    Coleccion, Solapada, abrir_para_hablar, colecciones, leer_caracteristica, leer_entrada,
};
use crate::nucleo::{Lectura, TipoDispositivo};

/// Nombre a mostrar del mando.
pub const NOMBRE: &str = "Mando de PS4";

/// Fragmento (en minúsculas) del VID de Sony en la ruta de sus colecciones: `vid_054c` por
/// USB, `vid&0002054c` por Bluetooth.
const SONY: &str = "054c";

/// PID de los DualShock 4 (primera y segunda versión) y del adaptador inalámbrico.
const PID_MANDOS: [u16; 2] = [0x05C4, 0x09CC];
const PID_ADAPTADOR: u16 = 0x0BA0;

/// Página de uso y uso de la colección del mando: escritorio genérico, gamepad.
const PAGINA_DE_USO: u16 = 0x0001;
const USO: u16 = 0x0005;

/// Cuánto se espera, como mucho, un informe con la batería. El mando manda cientos por
/// segundo: si en este tiempo no llega ninguno, es que no está mandando.
const ESPERA_INFORMES: Duration = Duration::from_millis(250);

/// Cuánto se espera el informe de calibración que activa los informes completos.
const ESPERA_ACTIVAR: Duration = Duration::from_millis(500);

/// Un mando presente.
struct Mando {
    coleccion: Coleccion,
    conexion: Conexion,
    pid: u16,
}

/// Identidad estable del mando: familia PS4 + VID:PID (del adaptador si llega por él).
pub fn id(pid: u16) -> String {
    format!("ps4:054C:{pid:04X}")
}

/// PID y conexión de un mando o adaptador de Sony por la ruta de su colección. `None` si
/// la ruta no es de uno.
pub fn por_ruta(ruta: &str) -> Option<(u16, Conexion)> {
    let ruta = ruta.to_ascii_lowercase();
    let bluetooth = ruta.contains("{00001124-");
    [PID_ADAPTADOR]
        .into_iter()
        .chain(PID_MANDOS)
        .find(|pid| {
            let pid = format!("{pid:04x}");
            ruta.contains(&format!("pid_{pid}")) || ruta.contains(&format!("pid&{pid}"))
        })
        .map(|pid| {
            let conexion = match (pid, bluetooth) {
                (PID_ADAPTADOR, _) => Conexion::Adaptador,
                (_, true) => Conexion::Bluetooth,
                (_, false) => Conexion::Usb,
            };
            (pid, conexion)
        })
}

/// Los mandos presentes, sin repetir PID (con dos mandos iguales, sale el primero).
fn mandos() -> Result<Vec<Mando>, String> {
    let mut lista: Vec<Mando> = Vec::new();
    for coleccion in colecciones(SONY)? {
        if coleccion.pagina_de_uso != PAGINA_DE_USO || coleccion.uso != USO {
            continue;
        }
        let Some((pid, conexion)) = por_ruta(&coleccion.ruta) else {
            continue;
        };
        if lista.iter().all(|m| m.pid != pid) {
            lista.push(Mando {
                coleccion,
                conexion,
                pid,
            });
        }
    }
    Ok(lista)
}

/// Lee los mandos presentes. Lo que falla se anota en `fallos` y ese mando no aparece.
pub fn leer(fallos: &mut Vec<String>) -> Vec<Lectura> {
    let mandos = match mandos() {
        Ok(m) => m,
        Err(e) => {
            fallos.push(format!("ps4: {e}"));
            return Vec::new();
        }
    };
    let mut lecturas = Vec::new();
    for mando in mandos {
        match bateria(&mando) {
            Ok(Some(b)) => lecturas.push(Lectura {
                id: id(mando.pid),
                nombre: NOMBRE.into(),
                tipo: TipoDispositivo::MandoPs,
                nivel: b.nivel,
                conectado: true,
                dormido: false,
                cargando: b.cargando,
                bateria: None,
            }),
            Ok(None) => {}
            Err(e) => fallos.push(format!("ps4: {e}")),
        }
    }
    lecturas
}

/// La batería de un mando. `Ok(None)` si no hay mando al otro lado del adaptador o si no
/// manda informes completos a tiempo.
fn bateria(mando: &Mando) -> Result<Option<codec::Bateria>, String> {
    let manejador = abrir_para_hablar(&mando.coleccion.ruta)
        .map_err(|e| format!("no se pudo abrir el mando: {e}"))?;
    let solapada = Solapada::nueva()?;
    let largo = usize::from(mando.coleccion.largo_entrada);
    let limite = Instant::now() + ESPERA_INFORMES;
    let mut activado = false;
    let mut ultimo_invalido = None;
    loop {
        let resta = limite.saturating_duration_since(Instant::now());
        if resta.is_zero() {
            return match ultimo_invalido {
                Some(e) => Err(format!("sin informe válido (último: {e:?})")),
                None => Ok(None),
            };
        }
        let Some(informe) = leer_entrada(&manejador, &solapada, largo, Some(resta))
            .map_err(|e| format!("la lectura falló: {e}"))?
        else {
            continue;
        };
        match interpretar(&informe, mando.conexion) {
            Ok(Informe::Bateria(b)) => return Ok(Some(b)),
            Ok(Informe::SinMando) => return Ok(None),
            Ok(Informe::Corto) if !activado => {
                activado = true;
                leer_caracteristica(
                    &manejador,
                    &solapada,
                    ACTIVAR_COMPLETOS,
                    usize::from(mando.coleccion.largo_caracteristica),
                    ESPERA_ACTIVAR,
                )
                .map_err(|e| format!("no se pudieron activar los informes completos: {e}"))?;
            }
            // Los cortos que ya estaban en cola antes de activar los completos.
            Ok(Informe::Corto) => {}
            Err(e) => ultimo_invalido = Some(e),
        }
    }
}
