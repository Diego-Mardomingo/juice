//! Códec del protocolo JBL ("HIDV1"): lógica pura, sin Windows.
//!
//! El receptor guarda cada dato en un informe de característica: el byte 0 es el ID del
//! informe y el byte 1, el valor. Los bytes de detrás son relleno.

/// ID del informe de enlace: si los cascos están al otro lado.
pub const ENLACE: u8 = 0x68;

/// ID del informe de batería: Nivel 0–100.
pub const BATERIA: u8 = 0x49;

/// Por qué un informe no se puede interpretar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InformeInvalido {
    /// No llega ni al byte del valor: trae el largo que medía.
    Corto(usize),
    /// Trae otro ID de informe (el firmware devuelve otro informe cuando no sabe contestar).
    IdInforme(u8),
    /// El valor es imposible (Nivel por encima de 100).
    FueraDeRango(u8),
}

/// Interpreta el informe de enlace ([`ENLACE`]): `true` si los cascos están Conectados
/// (encendidos y al alcance del receptor).
pub fn enlace(informe: &[u8]) -> Result<bool, InformeInvalido> {
    Ok(valor(informe, ENLACE)? == 0x01)
}

/// Interpreta el informe de batería ([`BATERIA`]): el Nivel de los cascos.
pub fn nivel(informe: &[u8]) -> Result<u8, InformeInvalido> {
    match valor(informe, BATERIA)? {
        nivel @ 0..=100 => Ok(nivel),
        otro => Err(InformeInvalido::FueraDeRango(otro)),
    }
}

/// El byte del valor de un informe, si el informe es el pedido.
fn valor(informe: &[u8], id: u8) -> Result<u8, InformeInvalido> {
    match *informe {
        [primero, valor, ..] if primero == id => Ok(valor),
        [otro, _, ..] => Err(InformeInvalido::IdInforme(otro)),
        _ => Err(InformeInvalido::Corto(informe.len())),
    }
}
