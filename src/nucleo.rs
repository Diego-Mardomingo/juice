//! Núcleo: lógica pura, sin Windows. Convierte las lecturas de los Dispositivos
//! en el modelo del Widget.

/// Lo que lee un origen (Bluetooth, VXE…) de un Dispositivo en un ciclo.
#[derive(Debug, Clone, PartialEq)]
pub struct Lectura {
    /// Identidad estable entre reconexiones: familia + identificador físico.
    pub id: String,
    /// Nombre a mostrar.
    pub nombre: String,
    /// Nivel 0–100.
    pub nivel: u8,
    /// Si juice puede leer ahora mismo su Nivel.
    pub conectado: bool,
}

/// Lo que el Widget tiene que pintar.
#[derive(Debug, Clone, PartialEq)]
pub enum ModeloWidget {
    /// No hay ningún Indicador que mostrar: se pinta la jarra de juice.
    Jarra,
}

/// Compone el modelo del Widget a partir de las lecturas del ciclo.
pub fn componer(_lecturas: &[Lectura]) -> ModeloWidget {
    ModeloWidget::Jarra
}
