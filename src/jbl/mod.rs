//! Origen JBL: los cascos JBL Quantum 360 con receptor USB 2,4 GHz `VID_0ECB&PID_2115`.
//!
//! - El receptor guarda en informes de característica si los cascos están al otro lado
//!   (`0x68`) y su Nivel (`0x49`). Se leen en ese orden: con los cascos desconectados, el
//!   Nivel no vale (el receptor sigue dando el último).
//! - Con el receptor enchufado y los cascos apagados, están desconectados.
//! - No informa de la carga.
//! - El protocolo está en [`codec`]; el acceso a Windows, en [`hid`]. Ver
//!   `docs/research/jbl-quantum-360-bateria.md`.

pub mod codec;
pub mod hid;

use hid::Receptor;

use crate::nucleo::{Lectura, TipoDispositivo};

/// Identidad estable de los cascos: familia JBL + VID:PID del receptor.
pub const ID: &str = "jbl:0ECB:2115";

/// Nombre a mostrar de los cascos.
pub const NOMBRE: &str = "JBL Quantum 360";

/// Lo que se sabe de los cascos tras preguntar al receptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Estado {
    /// El receptor no está enchufado.
    SinReceptor,
    /// El receptor está, pero los cascos no (apagados o fuera de alcance): desconectados.
    Desconectados,
    /// Los cascos están al otro lado y este es su Nivel.
    Conectados(u8),
}

/// Pregunta al receptor por los cascos. Un `Err` dice qué falló por el camino.
pub fn consultar() -> Result<Estado, String> {
    let Some(receptor) = Receptor::abrir()? else {
        return Ok(Estado::SinReceptor);
    };
    let enlace = codec::enlace(&receptor.leer(codec::ENLACE)?)
        .map_err(|e| format!("informe de enlace inválido: {e:?}"))?;
    if !enlace {
        return Ok(Estado::Desconectados);
    }
    let nivel = codec::nivel(&receptor.leer(codec::BATERIA)?)
        .map_err(|e| format!("informe de batería inválido: {e:?}"))?;
    Ok(Estado::Conectados(nivel))
}

/// La Lectura de los cascos Conectados con este Nivel.
pub fn lectura(nivel: u8) -> Lectura {
    Lectura {
        id: ID.into(),
        nombre: NOMBRE.into(),
        tipo: TipoDispositivo::Cascos,
        nivel,
        conectado: true,
        dormido: false,
        cargando: false,
        bateria: None,
    }
}
