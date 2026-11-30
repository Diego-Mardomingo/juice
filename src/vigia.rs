//! Vigía: decide qué hacer con el Widget cuando cambia el entorno de la barra (tema,
//! escala, resolución, ancho de la bandeja, Explorer reiniciado). Lógica pura: medir el
//! entorno y aplicar la decisión es cosa de la Barra y del bucle de mensajes.

use crate::dibujo::Tema;

/// Todo lo que decide dónde y cómo se pinta el Widget, medido en la barra de tareas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entorno {
    /// Identidad de la ventana `Shell_TrayWnd` (cambia si Explorer se reinicia).
    pub barra_tareas: usize,
    /// X del borde izquierdo de la bandeja, en coordenadas de cliente de la barra.
    pub borde_bandeja: i32,
    /// Alto de la barra en píxeles.
    pub alto_barra: u32,
    /// DPI del monitor de la barra (96 = 100 %).
    pub dpi: u32,
    pub tema: Tema,
}

impl Entorno {
    /// Escala de la barra (1.0 = 100 %).
    pub fn escala(&self) -> f32 {
        self.dpi as f32 / 96.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accion {
    Nada,
    /// Crear el Widget en la barra de tareas actual (y pintarlo).
    Crear,
    /// Volver a pintar el Widget y recolocarlo con el entorno actual.
    Repintar,
}

/// Qué hacer, sabiendo con qué entorno se pintó el Widget por última vez (`pintado`), el
/// que hay ahora (`actual`, `None` si no hay barra de tareas) y la barra de tareas en la
/// que vive el Widget (`widget_en`, `None` si no hay Widget o su ventana ya no existe).
///
/// Si no se puede medir la barra no se toca nada: suele ser una medida transitoria
/// (Explorer reorganizando la bandeja) y, si Explorer se ha cerrado, Windows ya ha
/// destruido el Widget junto con la barra.
pub fn decidir(
    pintado: Option<&Entorno>,
    actual: Option<&Entorno>,
    widget_en: Option<usize>,
) -> Accion {
    match actual {
        None => Accion::Nada,
        Some(actual) if widget_en != Some(actual.barra_tareas) => Accion::Crear,
        Some(actual) if pintado != Some(actual) => Accion::Repintar,
        Some(_) => Accion::Nada,
    }
}
