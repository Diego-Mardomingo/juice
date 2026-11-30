//! Núcleo: lógica pura, sin Windows. Convierte las lecturas de los Dispositivos
//! en el modelo del Widget.

use serde::{Deserialize, Serialize};

use crate::menu::Accion;
use crate::preferencias::{Preferencias, Recuerdo, UltimoNivel};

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
    /// Un Fijado desconectado: se pinta atenuado, con la Pila en gris y su último Nivel.
    pub atenuado: bool,
    /// Cuándo se leyó el Nivel de un atenuado ("hace 10 min"); `None` si está Conectado.
    pub hace: Option<String>,
    /// Texto en una línea: "Nombre · NN %" o "Nombre · desconectado · NN % hace X".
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

/// Prefijos de identidad de las familias que van delante, en su orden: el ratón VXE y los
/// cascos JBL (los dos con receptor USB). El resto (Bluetooth) va detrás.
const FAMILIAS_DELANTE: [&str; 2] = ["vxe:", "jbl:"];

/// Puesto de la familia de un Dispositivo en el orden de los Indicadores.
fn puesto_de_familia(id: &str) -> usize {
    FAMILIAS_DELANTE
        .iter()
        .position(|familia| id.starts_with(familia))
        .unwrap_or(FAMILIAS_DELANTE.len())
}

/// Compone el modelo del Widget a partir de las lecturas del ciclo, las preferencias del
/// usuario y la hora `ahora` (segundos Unix):
/// - los Conectados aparecen; los Ocultos, nunca;
/// - un Fijado que no está Conectado (desconectado o sin lectura, como el ratón dormido)
///   aparece atenuado con su último Nivel, salvo que nunca se haya leído;
/// - orden estable: el ratón VXE primero, después los cascos JBL y después por nombre sin
///   distinguir mayúsculas (a igual nombre, por identidad), así un Fijado conserva su sitio
///   al desconectarse.
pub fn componer(lecturas: &[Lectura], preferencias: &Preferencias, ahora: u64) -> ModeloWidget {
    let conectados: Vec<&Lectura> = lecturas.iter().filter(|l| l.conectado).collect();
    let mut indicadores: Vec<Indicador> = conectados
        .iter()
        .filter(|l| !preferencias.es_oculto(&l.id))
        .map(|l| {
            let nivel = l.nivel.min(100);
            Indicador {
                id: l.id.clone(),
                nombre: l.nombre.clone(),
                tipo: l.tipo,
                nivel,
                tramo: Tramo::de(nivel),
                atenuado: false,
                hace: None,
                texto: format!("{} · {nivel} %", l.nombre),
            }
        })
        .collect();
    let fijados_desconectados = preferencias
        .dispositivos
        .iter()
        .filter(|(id, r)| r.fijado && !r.oculto && !conectados.iter().any(|l| &l.id == *id));
    for (id, recuerdo) in fijados_desconectados {
        let Some(ultimo) = recuerdo.ultimo else {
            continue;
        };
        let nivel = ultimo.nivel.min(100);
        let hace = hace(ahora.saturating_sub(ultimo.momento));
        indicadores.push(Indicador {
            id: id.clone(),
            nombre: recuerdo.nombre.clone(),
            tipo: recuerdo.tipo,
            nivel,
            tramo: Tramo::de(nivel),
            atenuado: true,
            texto: format!("{} · desconectado · {nivel} % {hace}", recuerdo.nombre),
            hace: Some(hace),
        });
    }
    indicadores.sort_by_cached_key(|i| {
        (
            puesto_de_familia(&i.id),
            i.nombre.to_lowercase(),
            i.id.clone(),
        )
    });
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
        Accion::Fijar(id) => {
            let recuerdo = preferencias.dispositivos.entry(id.clone()).or_default();
            if let Some(lectura) = lecturas.iter().find(|l| &l.id == id) {
                recuerdo.nombre = lectura.nombre.clone();
                recuerdo.tipo = lectura.tipo;
            }
            let cambia = !recuerdo.fijado;
            recuerdo.fijado = true;
            cambia
        }
        Accion::NoFijar(id) => match preferencias.dispositivos.get_mut(id) {
            Some(recuerdo) if recuerdo.fijado => {
                recuerdo.fijado = false;
                if !recuerdo.vale_la_pena() {
                    preferencias.dispositivos.remove(id);
                }
                true
            }
            _ => false,
        },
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

/// Recuerda el Nivel, el momento (`ahora`, segundos Unix), el nombre y el tipo de cada
/// lectura Conectada. Devuelve si ha cambiado algo.
pub fn recordar_lecturas(
    preferencias: &mut Preferencias,
    lecturas: &[Lectura],
    ahora: u64,
) -> bool {
    let mut cambio = false;
    for l in lecturas.iter().filter(|l| l.conectado) {
        let recuerdo = preferencias.dispositivos.entry(l.id.clone()).or_default();
        let nuevo = Recuerdo {
            nombre: l.nombre.clone(),
            tipo: l.tipo,
            ultimo: Some(UltimoNivel {
                nivel: l.nivel.min(100),
                momento: ahora,
            }),
            ..recuerdo.clone()
        };
        if *recuerdo != nuevo {
            *recuerdo = nuevo;
            cambio = true;
        }
    }
    cambio
}

/// Cuánto hace que pasó algo, en español legible: "hace un momento", "hace 5 min",
/// "hace 3 h", "hace 1 día", "hace 4 días".
pub fn hace(segundos: u64) -> String {
    const MINUTO: u64 = 60;
    const HORA: u64 = 60 * MINUTO;
    const DIA: u64 = 24 * HORA;
    match segundos {
        s if s < MINUTO => "hace un momento".into(),
        s if s < HORA => format!("hace {} min", s / MINUTO),
        s if s < DIA => format!("hace {} h", s / HORA),
        s if s < 2 * DIA => "hace 1 día".into(),
        s => format!("hace {} días", s / DIA),
    }
}
