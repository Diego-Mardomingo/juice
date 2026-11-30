//! Núcleo: lógica pura, sin Windows. Convierte las lecturas de los Dispositivos
//! en el modelo del Widget.

use serde::{Deserialize, Serialize};

use crate::menu::Accion;
use crate::preferencias::Preferencias;

/// Tipo de Dispositivo: decide el icono de su Indicador.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TipoDispositivo {
    Cascos,
    Raton,
    Teclado,
    Mando,
    /// No se ha podido deducir el tipo (o el archivo de preferencias trae uno desconocido).
    #[default]
    #[serde(other)]
    Generico,
}

/// Lo que lee un origen (Bluetooth, VXE…) de un Dispositivo en un ciclo.
#[derive(Debug, Clone, PartialEq)]
pub struct Lectura {
    /// Identidad estable entre reconexiones: familia + identificador físico.
    pub id: String,
    /// Nombre a mostrar.
    pub nombre: String,
    pub tipo: TipoDispositivo,
    /// Nivel 0–100.
    pub nivel: u8,
    /// Si juice puede leer ahora mismo su Nivel.
    pub conectado: bool,
}

/// Franja fija de Nivel que decide el color del relleno de la Pila.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tramo {
    /// 80–100 %
    Esmeralda,
    /// 65–79 %
    Lima,
    /// 50–64 %
    Amarillo,
    /// 35–49 %
    Ambar,
    /// 20–34 %
    Naranja,
    /// 0–19 %
    Rojo,
}

impl Tramo {
    /// Tramo de un Nivel, según la tabla de la ficha de diseño.
    pub fn de(nivel: u8) -> Self {
        match nivel {
            80.. => Tramo::Esmeralda,
            65..=79 => Tramo::Lima,
            50..=64 => Tramo::Amarillo,
            35..=49 => Tramo::Ambar,
            20..=34 => Tramo::Naranja,
            _ => Tramo::Rojo,
        }
    }
}

/// Un Dispositivo tal como se pinta en el Widget.
#[derive(Debug, Clone, PartialEq)]
pub struct Indicador {
    pub id: String,
    /// Nombre a mostrar del Dispositivo.
    pub nombre: String,
    pub tipo: TipoDispositivo,
    pub nivel: u8,
    pub tramo: Tramo,
    /// Texto emergente al pasar el ratón: "Nombre · NN %".
    pub texto: String,
}

/// Lo que el Widget tiene que pintar.
#[derive(Debug, Clone, PartialEq)]
pub enum ModeloWidget {
    /// No hay ningún Indicador que mostrar: se pinta la jarra de juice.
    Jarra,
    /// Indicadores de izquierda a derecha.
    Indicadores(Vec<Indicador>),
}

/// Texto de la ficha de la jarra.
pub const TEXTO_JARRA: &str = "Sin dispositivos conectados";

/// Prefijo de la identidad de los Dispositivos de la familia VXE (ratón con receptor USB).
const FAMILIA_VXE: &str = "vxe:";

/// Compone el modelo del Widget a partir de las lecturas del ciclo y las preferencias del
/// usuario: los Ocultos nunca aparecen.
pub fn componer(lecturas: &[Lectura], preferencias: &Preferencias) -> ModeloWidget {
    let mut visibles: Vec<&Lectura> = lecturas
        .iter()
        .filter(|l| l.conectado && !preferencias.es_oculto(&l.id))
        .collect();
    // Orden estable: el ratón VXE primero; después, por nombre sin distinguir mayúsculas;
    // a igual nombre, por identidad.
    visibles.sort_by_cached_key(|l| {
        (
            !l.id.starts_with(FAMILIA_VXE),
            l.nombre.to_lowercase(),
            l.id.clone(),
        )
    });

    let indicadores: Vec<Indicador> = visibles
        .into_iter()
        .map(|l| {
            let nivel = l.nivel.min(100);
            Indicador {
                id: l.id.clone(),
                nombre: l.nombre.clone(),
                tipo: l.tipo,
                nivel,
                tramo: Tramo::de(nivel),
                texto: format!("{} · {nivel} %", l.nombre),
            }
        })
        .collect();
    if indicadores.is_empty() {
        ModeloWidget::Jarra
    } else {
        ModeloWidget::Indicadores(indicadores)
    }
}

/// Aplica a las preferencias la acción elegida en un menú. `lecturas` (las del último
/// ciclo) dan el nombre y el tipo con que se recuerda un Dispositivo al ocultarlo.
/// Devuelve si las preferencias han cambiado (y hay que guardarlas).
pub fn aplicar(preferencias: &mut Preferencias, accion: &Accion, lecturas: &[Lectura]) -> bool {
    match accion {
        Accion::Ocultar(id) => {
            let recuerdo = preferencias.dispositivos.entry(id.clone()).or_default();
            if let Some(lectura) = lecturas.iter().find(|l| &l.id == id) {
                recuerdo.nombre = lectura.nombre.clone();
                recuerdo.tipo = lectura.tipo;
            }
            let cambia = !recuerdo.oculto;
            recuerdo.oculto = true;
            cambia
        }
        Accion::Mostrar(id) => match preferencias.dispositivos.get_mut(id) {
            Some(recuerdo) if recuerdo.oculto => {
                recuerdo.oculto = false;
                if !recuerdo.vale_la_pena() {
                    preferencias.dispositivos.remove(id);
                }
                true
            }
            _ => false,
        },
        Accion::Refrescar | Accion::AlternarInicio | Accion::Salir => false,
    }
}
