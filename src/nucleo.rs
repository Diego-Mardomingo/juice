//! Núcleo: lógica pura, sin Windows. Convierte las lecturas de los Dispositivos
//! en el modelo del Widget.

use serde::{Deserialize, Serialize};

use crate::menu::Accion;
use crate::preferencias::{Preferencias, Recuerdo, UltimoNivel};
use crate::selector::ModeloSelector;

/// Tipo de Dispositivo: decide el icono de su Indicador.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TipoDispositivo {
    Cascos,
    Raton,
    Teclado,
    /// Mando que no es ni de Xbox ni de PlayStation.
    Mando,
    /// Mando de Xbox.
    MandoXbox,
    /// Mando de PlayStation (DualShock, DualSense).
    MandoPs,
    /// No se ha podido deducir el tipo (o el archivo de preferencias trae uno desconocido).
    #[default]
    #[serde(other)]
    Generico,
}

impl TipoDispositivo {
    /// Un mando se distingue por su nombre: «Xbox Wireless Controller», «DualSense…».
    /// Cualquier otro tipo se queda como está.
    pub fn precisar_mando(self, nombre: &str) -> Self {
        if self != TipoDispositivo::Mando {
            return self;
        }
        let nombre = nombre.to_lowercase();
        if nombre.contains("xbox") {
            TipoDispositivo::MandoXbox
        } else if ["playstation", "dualshock", "dualsense", "ps4", "ps5"]
            .iter()
            .any(|marca| nombre.contains(marca))
        {
            TipoDispositivo::MandoPs
        } else {
            self
        }
    }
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
    /// Ratón Dormido: cuenta como Conectado, con su último Nivel.
    pub dormido: bool,
    /// Cargando con el cable (solo lo saben el ratón VXE y el mando de PS4).
    pub cargando: bool,
    /// Lo que el origen sabe de la batería además del Nivel (solo el ratón VXE).
    pub bateria: Option<DetalleBateria>,
}

/// Lo que algunos Dispositivos (el ratón VXE) dicen de su batería además del Nivel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DetalleBateria {
    /// Tensión de la batería.
    pub milivoltios: u16,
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
    /// Conectado y cargando con el cable.
    pub cargando: bool,
    /// Cuándo se leyó el Nivel de un atenuado ("hace 10 min"); `None` si está Conectado.
    pub hace: Option<String>,
    /// Texto en una línea: "Nombre · NN %" o "Nombre · desconectado · NN % hace X".
    pub texto: String,
}

/// Lo que el Widget tiene que pintar.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum ModeloIndicadores {
    /// No hay ningún Indicador que mostrar: se pinta la jarra de juice.
    #[default]
    Jarra,
    /// Indicadores de izquierda a derecha.
    Indicadores(Vec<Indicador>),
}

/// El Widget entero: el Selector de audio (si se ve) a la izquierda, los Indicadores y,
/// si no caben todos, la píldora «+N» con los recogidos.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ModeloWidget {
    /// El Selector de audio, si se ve.
    pub selector: Option<ModeloSelector>,
    /// Los Indicadores, o la jarra si no hay ninguno (que solo se pinta si tampoco hay
    /// Selector ni recogidos).
    pub indicadores: ModeloIndicadores,
    /// Qué partes se quitan para ocupar menos.
    pub vista: Vista,
    /// Los Indicadores que no caben en la barra, recogidos en la píldora «+N» del final.
    pub recogidos: Vec<Indicador>,
}

/// Partes del Widget que se pueden quitar para que ocupe menos: las quita el usuario en
/// Opciones o el ajuste automático cuando no cabe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Vista {
    /// Los Indicadores sin el Nivel en número (solo icono y Pila).
    pub sin_porcentajes: bool,
    /// El Selector sin el nombre de la Salida (solo icono y línea de Volumen).
    pub sin_nombre_salida: bool,
}

impl Vista {
    /// Lo que el usuario ha quitado en Opciones.
    pub fn de(preferencias: &Preferencias) -> Self {
        Self {
            sin_porcentajes: preferencias.porcentajes_ocultos,
            sin_nombre_salida: preferencias.nombre_salida_oculto,
        }
    }
}

/// Lo que hay en una zona del Widget.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Zona<'a> {
    /// La jarra de juice (no hay nada más que pintar).
    Jarra,
    /// El Selector de audio.
    Selector(&'a ModeloSelector),
    /// Un Indicador.
    Indicador(&'a Indicador),
    /// La píldora «+N» con los Indicadores que no caben.
    Recogidos(&'a [Indicador]),
}

impl ModeloWidget {
    /// La jarra solo se pinta si no hay ni Indicadores ni Selector ni recogidos.
    pub fn muestra_jarra(&self) -> bool {
        self.selector.is_none()
            && matches!(self.indicadores, ModeloIndicadores::Jarra)
            && self.recogidos.is_empty()
    }

    /// Los Indicadores a pintar (ninguno si no hay).
    pub fn lista_indicadores(&self) -> &[Indicador] {
        match &self.indicadores {
            ModeloIndicadores::Indicadores(i) => i,
            ModeloIndicadores::Jarra => &[],
        }
    }

    /// Qué hay en la zona `i` del Widget, de izquierda a derecha: el Selector (si se ve),
    /// los Indicadores y la píldora de los recogidos (si hay); o solo la jarra.
    pub fn zona(&self, i: usize) -> Option<Zona<'_>> {
        if self.muestra_jarra() {
            return (i == 0).then_some(Zona::Jarra);
        }
        let i = match &self.selector {
            Some(s) if i == 0 => return Some(Zona::Selector(s)),
            Some(_) => i - 1,
            None => i,
        };
        let lista = self.lista_indicadores();
        match lista.get(i) {
            Some(indicador) => Some(Zona::Indicador(indicador)),
            None if i == lista.len() && !self.recogidos.is_empty() => {
                Some(Zona::Recogidos(&self.recogidos))
            }
            None => None,
        }
    }

    /// Cuántas zonas tiene el Widget.
    pub fn cuantas_zonas(&self) -> usize {
        (0..).take_while(|&i| self.zona(i).is_some()).count()
    }

    /// Busca un Indicador por identidad, en la barra o entre los recogidos.
    pub fn indicador(&self, id: &str) -> Option<&Indicador> {
        self.lista_indicadores()
            .iter()
            .chain(&self.recogidos)
            .find(|i| i.id == id)
    }
}

/// Ajuste automático: si el Widget no `cabe`, lo compacta paso a paso hasta que quepa:
/// 1. quita los porcentajes;
/// 2. quita los Fijados desconectados;
/// 3. quita el nombre de la Salida;
/// 4. recoge los últimos Indicadores, de uno en uno, en la píldora «+N».
///
/// Cada paso se suma a los anteriores. Si ni recogiéndolos todos cabe, se queda así.
pub fn ajustar(
    mut modelo: ModeloWidget,
    mut cabe: impl FnMut(&ModeloWidget) -> bool,
) -> ModeloWidget {
    if cabe(&modelo) {
        return modelo;
    }
    let pasos: [fn(&mut ModeloWidget) -> bool; 3] = [
        |m| !std::mem::replace(&mut m.vista.sin_porcentajes, true),
        |m| match &mut m.indicadores {
            ModeloIndicadores::Indicadores(lista) => {
                let antes = lista.len();
                lista.retain(|i| !i.atenuado);
                let cambia = lista.len() != antes;
                if lista.is_empty() {
                    m.indicadores = ModeloIndicadores::Jarra;
                }
                cambia
            }
            ModeloIndicadores::Jarra => false,
        },
        |m| m.selector.is_some() && !std::mem::replace(&mut m.vista.sin_nombre_salida, true),
    ];
    for paso in pasos {
        if paso(&mut modelo) && cabe(&modelo) {
            return modelo;
        }
    }
    while let ModeloIndicadores::Indicadores(lista) = &mut modelo.indicadores {
        let ultimo = lista
            .pop()
            .expect("una lista de Indicadores nunca está vacía");
        if lista.is_empty() {
            modelo.indicadores = ModeloIndicadores::Jarra;
        }
        modelo.recogidos.insert(0, ultimo);
        if cabe(&modelo) {
            break;
        }
    }
    modelo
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
pub fn componer(
    lecturas: &[Lectura],
    preferencias: &Preferencias,
    ahora: u64,
) -> ModeloIndicadores {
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
                cargando: l.cargando,
                hace: None,
                texto: if l.cargando {
                    format!("{} · {nivel}\u{202F}% · cargando", l.nombre)
                } else {
                    format!("{} · {nivel}\u{202F}%", l.nombre)
                },
            }
        })
        .collect();
    let fijados_desconectados = preferencias
        .dispositivos
        .iter()
        .filter(|_| !preferencias.fijados_desconectados_ocultos)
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
            cargando: false,
            texto: format!(
                "{} · desconectado · {nivel}\u{202F}% {hace}",
                recuerdo.nombre
            ),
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
        ModeloIndicadores::Jarra
    } else {
        ModeloIndicadores::Indicadores(indicadores)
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
        Accion::AlternarSelector => alternar(&mut preferencias.selector_oculto),
        Accion::AlternarNombreSalida => alternar(&mut preferencias.nombre_salida_oculto),
        Accion::AlternarPorcentajes => alternar(&mut preferencias.porcentajes_ocultos),
        Accion::AlternarFijadosDesconectados => {
            alternar(&mut preferencias.fijados_desconectados_ocultos)
        }
        Accion::AlternarAjusteAutomatico => alternar(&mut preferencias.ajuste_automatico_apagado),
        Accion::MostrarSalida(id) => crate::selector::mostrar_salida(preferencias, id),
        // Ocultar una Salida necesita la instantánea de audio: ver `selector::ocultar_salida`.
        Accion::Refrescar
        | Accion::AlternarInicio
        | Accion::Salir
        | Accion::Volumen(_)
        | Accion::AlternarSilencio
        | Accion::ElegirSalida(_)
        | Accion::OcultarSalida(_)
        | Accion::AbrirFicha(_) => false,
    }
}

/// Cambia una preferencia de sí/no; siempre hay que guardarla.
fn alternar(valor: &mut bool) -> bool {
    *valor = !*valor;
    true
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
