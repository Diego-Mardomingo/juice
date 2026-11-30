//! Códec del protocolo VXE: lógica pura, sin Windows.

/// Largo de todo paquete, contando el ID de informe.
pub const LARGO: usize = 17;

/// ID de informe de peticiones, respuestas y avisos.
const ID_INFORME: u8 = 0x08;

/// Byte de comando de los avisos no solicitados del receptor.
const AVISO: u8 = 0x0A;

/// Comandos que juice envía al receptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comando {
    /// Estado del enlace: si el ratón está al otro lado.
    Enlace = 0x03,
    /// Nivel, carga y tensión de la batería del ratón.
    Bateria = 0x04,
}

/// Construye la petición de 17 bytes de un comando.
pub fn peticion(comando: Comando) -> [u8; LARGO] {
    let mut paquete = [0u8; LARGO];
    paquete[0] = ID_INFORME;
    paquete[1] = comando as u8;
    paquete[LARGO - 1] = checksum(&paquete);
    paquete
}

/// Lo que dice un informe de entrada del receptor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mensaje {
    /// Respuesta a [`Comando::Enlace`].
    Enlace { conectado: bool },
    /// Respuesta a [`Comando::Bateria`].
    Bateria(Bateria),
    /// Aviso no solicitado `08 0A …`: algo cambió en el ratón (alimentación, cable…) y
    /// conviene volver a leerlo.
    Aviso,
    /// Respuesta a un comando que juice no usa.
    Otro { comando: u8 },
}

/// Estado de la batería del ratón.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bateria {
    /// Nivel 0–100.
    pub nivel: u8,
    /// Con el cable puesto.
    pub cargando: bool,
    /// Tensión de la batería.
    pub milivoltios: u16,
}

/// Por qué un informe no se puede interpretar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InformeInvalido {
    /// No mide [`LARGO`] bytes: trae el largo que medía.
    Largo(usize),
    /// No empieza por el ID de informe del protocolo: trae el que traía.
    IdInforme(u8),
    /// El último byte no cuadra con la suma de los demás.
    Checksum,
    /// Un campo trae un valor imposible (Nivel por encima de 100, sí/no distinto de 0 y 1).
    FueraDeRango,
}

/// Interpreta un informe de entrada del receptor (ID de informe incluido).
pub fn interpretar(informe: &[u8]) -> Result<Mensaje, InformeInvalido> {
    if informe.len() != LARGO {
        return Err(InformeInvalido::Largo(informe.len()));
    }
    if informe[0] != ID_INFORME {
        return Err(InformeInvalido::IdInforme(informe[0]));
    }
    // Los avisos no llevan checksum: su último byte es una marca fija.
    if informe[1] == AVISO {
        return Ok(Mensaje::Aviso);
    }
    if informe[LARGO - 1] != checksum(informe) {
        return Err(InformeInvalido::Checksum);
    }
    match informe[1] {
        0x03 => {
            let conectado = si_o_no(informe[6])?;
            Ok(Mensaje::Enlace { conectado })
        }
        0x04 => {
            let nivel = informe[6];
            if nivel > 100 {
                return Err(InformeInvalido::FueraDeRango);
            }
            Ok(Mensaje::Bateria(Bateria {
                nivel,
                cargando: si_o_no(informe[7])?,
                milivoltios: u16::from_be_bytes([informe[8], informe[9]]),
            }))
        }
        comando => Ok(Mensaje::Otro { comando }),
    }
}

/// Un byte que solo puede valer 0 o 1.
fn si_o_no(byte: u8) -> Result<bool, InformeInvalido> {
    match byte {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(InformeInvalido::FueraDeRango),
    }
}

/// `(0x55 − suma de los bytes 0..15) & 0xFF`.
fn checksum(paquete: &[u8]) -> u8 {
    let suma = paquete[..LARGO - 1]
        .iter()
        .fold(0u8, |suma, &b| suma.wrapping_add(b));
    0x55u8.wrapping_sub(suma)
}
