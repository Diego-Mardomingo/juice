//! Selector de Salida de audio (parte del Núcleo, lógica pura): qué enseña el Selector en
//! la barra y su desplegable a partir de la instantánea de audio.

use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::preferencias::{Preferencias, SalidaOculta};

/// Tipo de Salida: decide su icono.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TipoSalida {
    Cascos,
    /// Cascos con micrófono.
    CascosMicro,
    Altavoz,
    /// Monitor o televisor (HDMI, DisplayPort).
    Monitor,
    /// Sin tipo conocido (o desconocido en el archivo de preferencias).
    #[serde(other)]
    Generico,
}

impl TipoSalida {
    /// Tipo según el factor de forma del endpoint (`EndpointFormFactor` de Core Audio).
    pub fn de_forma(forma: u32) -> Self {
        match forma {
            1 => TipoSalida::Altavoz,
            3 => TipoSalida::Cascos,
            5 => TipoSalida::CascosMicro,
            9 => TipoSalida::Monitor,
            _ => TipoSalida::Generico,
        }
    }
}

/// Una Salida de audio activa, tal como la lee el Audio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalidaAudio {
    /// Identificador del endpoint de Windows.
    pub id: String,
    /// Nombre completo de Windows ("Auriculares (1MORE SonoFlow)").
    pub nombre: String,
    pub tipo: TipoSalida,
    /// Aparato físico al que pertenece (contenedor de Windows), si se sabe y no es el propio
    /// PC: unos cascos pueden dar varias Salidas.
    pub aparato: Option<String>,
}

/// Corrige el tipo de las Salidas que comparten aparato con unos cascos: los drivers de
/// algunos cascos (los JBL Quantum, por ejemplo) marcan uno de sus canales como altavoces,
/// pero el aparato es el mismo y se pinta como cascos.
pub fn deducir_tipos(salidas: &mut [SalidaAudio]) {
    let es_cascos = |t: TipoSalida| matches!(t, TipoSalida::Cascos | TipoSalida::CascosMicro);
    let aparatos_con_cascos: Vec<String> = salidas
        .iter()
        .filter(|s| es_cascos(s.tipo))
        .filter_map(|s| s.aparato.clone())
        .collect();
    for salida in salidas.iter_mut() {
        let del_mismo_aparato = salida
            .aparato
            .as_ref()
            .is_some_and(|a| aparatos_con_cascos.contains(a));
        if del_mismo_aparato && matches!(salida.tipo, TipoSalida::Altavoz | TipoSalida::Generico) {
            salida.tipo = TipoSalida::Cascos;
        }
    }
}

/// Lo que lee el Audio en un momento: las Salidas activas, la actual y su Volumen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstantaneaAudio {
    pub salidas: Vec<SalidaAudio>,
    /// Identificador de la Salida predeterminada (`None` si no hay).
    pub actual: Option<String>,
    /// Volumen de la actual, 0–100.
    pub volumen: u8,
    pub silenciado: bool,
}

impl InstantaneaAudio {
    /// La Salida actual, si está entre las activas.
    pub fn salida_actual(&self) -> Option<&SalidaAudio> {
        let actual = self.actual.as_deref()?;
        self.salidas.iter().find(|s| s.id == actual)
    }
}

/// El Selector tal como se pinta en el Widget.
#[derive(Debug, Clone, PartialEq)]
pub struct ModeloSelector {
    /// Identificador de la Salida actual.
    pub id: String,
    pub tipo: TipoSalida,
    /// Nombre completo.
    pub nombre: String,
    /// Nombre para la barra (ver [`nombre_corto`]).
    pub nombre_corto: String,
    pub volumen: u8,
    pub silenciado: bool,
    /// Primera línea de la ficha: "Salida de audio · <nombre completo>".
    pub titulo: String,
    /// Segunda línea de la ficha: "40 %" o "Silenciado".
    pub texto_volumen: String,
}

impl ModeloSelector {
    /// Parte llena de la línea de Volumen (0–1): vacía si está silenciado.
    pub fn fraccion(&self) -> f32 {
        if self.silenciado {
            0.0
        } else {
            f32::from(self.volumen.min(100)) / 100.0
        }
    }
}

/// Modelo del Selector, o `None` si no se ve: el usuario lo ha quitado, no se ha podido
/// leer el audio o no hay ninguna Salida activa que sea la actual.
pub fn componer_selector(
    audio: Option<&InstantaneaAudio>,
    preferencias: &Preferencias,
) -> Option<ModeloSelector> {
    if preferencias.selector_oculto {
        return None;
    }
    let audio = audio?;
    let salida = audio.salida_actual()?;
    let volumen = audio.volumen.min(100);
    Some(ModeloSelector {
        id: salida.id.clone(),
        tipo: salida.tipo,
        nombre: salida.nombre.clone(),
        nombre_corto: nombre_corto(&salida.nombre),
        volumen,
        silenciado: audio.silenciado,
        titulo: format!("Salida de audio · {}", salida.nombre),
        texto_volumen: if audio.silenciado {
            "Silenciado".into()
        } else {
            format!("{volumen} %")
        },
    })
}

/// Largo máximo del nombre corto, en caracteres (con los puntos suspensivos).
const LARGO_NOMBRE_CORTO: usize = 12;

/// Pistas de que la interfaz de una Salida es un controlador genérico, cuyo nombre no dice
/// nada al usuario ("Realtek(R) Audio", "NVIDIA High Definition Audio"…).
const CONTROLADORES_GENERICOS: [&str; 6] = [
    "audio",
    "high definition",
    "realtek",
    "nvidia",
    "amd",
    "intel",
];

/// Nombre corto de una Salida para la barra, a partir de su nombre completo de Windows
/// ("Descripción (Interfaz)"): el de la interfaz, salvo que sea un controlador genérico
/// (entonces, la descripción), recortado a 12 caracteres con "…".
pub fn nombre_corto(nombre: &str) -> String {
    let (descripcion, interfaz) = partir_nombre(nombre);
    let elegido = match interfaz {
        Some(interfaz) if !es_generico(interfaz) => interfaz,
        _ => descripcion,
    };
    recortar(elegido.trim(), LARGO_NOMBRE_CORTO)
}

/// Separa "Descripción (Interfaz)" en sus dos partes. La interfaz puede llevar paréntesis
/// dentro ("Realtek(R) Audio"): se busca el que abre el último.
fn partir_nombre(nombre: &str) -> (&str, Option<&str>) {
    let nombre = nombre.trim();
    let Some(dentro) = nombre.strip_suffix(')') else {
        return (nombre, None);
    };
    let mut profundidad = 0;
    for (i, c) in dentro.char_indices().rev() {
        match c {
            ')' => profundidad += 1,
            '(' if profundidad == 0 => {
                let descripcion = dentro[..i].trim();
                if descripcion.is_empty() {
                    break;
                }
                return (descripcion, Some(dentro[i + 1..].trim()));
            }
            '(' => profundidad -= 1,
            _ => {}
        }
    }
    (nombre, None)
}

fn es_generico(interfaz: &str) -> bool {
    let interfaz = interfaz.to_lowercase();
    CONTROLADORES_GENERICOS.iter().any(|g| interfaz.contains(g))
}

/// `texto` con como mucho `largo` caracteres; si sobra, se corta y se acaba en "…".
pub fn recortar(texto: &str, largo: usize) -> String {
    if texto.chars().count() <= largo {
        return texto.to_string();
    }
    let corte: String = texto.chars().take(largo - 1).collect();
    format!("{}…", corte.trim_end())
}

/// Cuánto cambia el Volumen cada paso de rueda (o cada flecha del teclado).
const PASO_VOLUMEN: i32 = 2;

/// Volumen tras `pasos` de rueda (positivos, hacia arriba), acotado a 0–100.
pub fn volumen_con_rueda(volumen: u8, pasos: i32) -> u8 {
    let nuevo = i32::from(volumen).saturating_add(pasos.saturating_mul(PASO_VOLUMEN));
    nuevo.clamp(0, 100) as u8
}

/// Volumen que marca el ratón en la columna `x` sobre la `pista` del deslizador (columnas
/// de su 0 a su 100), acotado a 0–100.
pub fn volumen_en(x: i32, pista: Range<i32>) -> u8 {
    let ancho = pista.end - pista.start;
    if ancho <= 0 {
        return 0;
    }
    let fraccion = (x - pista.start) as f32 / ancho as f32;
    (fraccion * 100.0).round().clamp(0.0, 100.0) as u8
}

/// Una Salida en el desplegable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntradaSalida {
    pub id: String,
    /// Nombre completo.
    pub nombre: String,
    pub tipo: TipoSalida,
    /// Es la Salida actual (lleva ✓).
    pub actual: bool,
}

/// Las Salidas activas para el desplegable, en un orden estable: por nombre sin distinguir
/// mayúsculas (a igual nombre, por identificador).
pub fn entradas(audio: &InstantaneaAudio) -> Vec<EntradaSalida> {
    let mut entradas: Vec<EntradaSalida> = audio
        .salidas
        .iter()
        .map(|s| EntradaSalida {
            id: s.id.clone(),
            nombre: s.nombre.clone(),
            tipo: s.tipo,
            actual: audio.actual.as_deref() == Some(s.id.as_str()),
        })
        .collect();
    entradas.sort_by_cached_key(|e| (e.nombre.to_lowercase(), e.id.clone()));
    entradas
}

/// Lo que enseña el desplegable «Salida de audio».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeloDesplegable {
    /// Volumen de la Salida actual, 0–100.
    pub volumen: u8,
    pub silenciado: bool,
    pub entradas: Vec<EntradaSalida>,
}

/// El desplegable a partir de la instantánea de audio: sin las Salidas ocultas, salvo la
/// actual (se ve siempre, con su ✓, para saber por dónde suena).
pub fn desplegable(audio: &InstantaneaAudio, preferencias: &Preferencias) -> ModeloDesplegable {
    ModeloDesplegable {
        volumen: audio.volumen.min(100),
        silenciado: audio.silenciado,
        entradas: entradas(audio)
            .into_iter()
            .filter(|e| e.actual || !preferencias.salidas_ocultas.contains_key(&e.id))
            .collect(),
    }
}

/// Oculta la Salida `id` del desplegable, recordando su nombre y su tipo. La actual no se
/// oculta (seguiría viéndose). Devuelve si las preferencias han cambiado.
pub fn ocultar_salida(preferencias: &mut Preferencias, audio: &InstantaneaAudio, id: &str) -> bool {
    if audio.actual.as_deref() == Some(id) || preferencias.salidas_ocultas.contains_key(id) {
        return false;
    }
    let Some(salida) = audio.salidas.iter().find(|s| s.id == id) else {
        return false;
    };
    preferencias.salidas_ocultas.insert(
        id.to_string(),
        SalidaOculta {
            nombre: salida.nombre.clone(),
            tipo: salida.tipo,
        },
    );
    true
}

/// Vuelve a mostrar la Salida oculta `id`. Devuelve si las preferencias han cambiado.
pub fn mostrar_salida(preferencias: &mut Preferencias, id: &str) -> bool {
    preferencias.salidas_ocultas.remove(id).is_some()
}
