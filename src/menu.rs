//! Menús de juice (parte del Núcleo, lógica pura): qué opciones tiene cada menú y cómo se
//! mueve por ellas el teclado. Dibujarlos y mostrarlos es cosa del Dibujo y de las
//! ventanas emergentes.

use crate::nucleo::{Indicador, TipoDispositivo, Tramo};
use crate::preferencias::Preferencias;
use crate::selector::TipoSalida;

/// Lo que hace juice al elegir una opción.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Accion {
    Refrescar,
    /// Activar o desactivar "Iniciar con Windows".
    AlternarInicio,
    /// Mostrar u ocultar el Selector de audio.
    AlternarSelector,
    /// Poner el Volumen de la Salida actual (0–100).
    Volumen(u8),
    /// Silenciar o quitar el silencio de la Salida actual.
    AlternarSilencio,
    /// Hacer predeterminada la Salida con este identificador.
    ElegirSalida(String),
    /// Quitar del desplegable la Salida con este identificador.
    OcultarSalida(String),
    /// Volver a mostrar en el desplegable la Salida oculta con este identificador.
    MostrarSalida(String),
    Salir,
    /// Fijar el Dispositivo con esta identidad.
    Fijar(String),
    /// Dejar de fijarlo.
    NoFijar(String),
    /// Ocultar el Dispositivo con esta identidad.
    Ocultar(String),
    /// Volver a mostrar el Dispositivo Oculto con esta identidad.
    Mostrar(String),
}

/// Icono fino de trazo que acompaña a una opción.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconoMenu {
    /// Hueco vacío (se ve la marca ✓ si la opción está marcada).
    Ninguno,
    /// Chincheta.
    Fijar,
    /// Ojo tachado.
    Ocultar,
    /// Ojo.
    Ojo,
    /// Flechas en círculo.
    Refrescar,
    /// Encendido.
    Salir,
    /// Altavoz con ondas (mostrar el Selector de audio).
    Altavoz,
    /// Cohete (iniciar con Windows).
    Cohete,
    /// El icono del tipo de Dispositivo (el de su Indicador).
    Dispositivo(TipoDispositivo),
    /// El icono del tipo de Salida de audio.
    Salida(TipoSalida),
}

/// Una opción elegible del menú.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opcion {
    pub texto: String,
    pub icono: IconoMenu,
    /// Lo que pasa al elegirla (`None` si abre un submenú).
    pub accion: Option<Accion>,
    /// Marca ✓ en el hueco del icono.
    pub marcada: bool,
    /// Interruptor a la derecha, encendido o apagado: la opción activa o desactiva algo y
    /// elegirla no cierra el menú.
    pub interruptor: Option<bool>,
    /// Con un submenú vacío, lo que se lee a la derecha en vez del contador ("Ninguno").
    pub vacia: &'static str,
    /// Una opción deshabilitada se ve atenuada y no se puede elegir.
    pub habilitada: bool,
    /// Submenú que abre la opción (con flecha ▸).
    pub submenu: Option<Menu>,
}

impl Opcion {
    fn nueva(texto: &str, icono: IconoMenu, accion: Accion) -> Self {
        Self {
            texto: texto.to_string(),
            icono,
            accion: Some(accion),
            marcada: false,
            interruptor: None,
            vacia: "",
            habilitada: true,
            submenu: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Elemento {
    Opcion(Opcion),
    Separador,
}

/// Cabecera del menú de un Indicador: el Dispositivo y su Nivel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cabecera {
    pub tipo: TipoDispositivo,
    pub nombre: String,
    pub nivel: u8,
    pub tramo: Tramo,
    /// Fijado desconectado: la Pila va en gris.
    pub atenuado: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Menu {
    pub cabecera: Option<Cabecera>,
    pub elementos: Vec<Elemento>,
}

/// Menú general de juice. `inicio_activo` dice si juice se inicia con Windows (el
/// interruptor de su opción). El submenú "Dispositivos ocultos" lista los Ocultos de las
/// `preferencias`; sin ninguno, está deshabilitado.
pub fn menu_general(preferencias: &Preferencias, inicio_activo: bool) -> Menu {
    let ocultos: Vec<Elemento> = preferencias
        .ocultos()
        .into_iter()
        .map(|(id, recuerdo)| {
            Elemento::Opcion(Opcion::nueva(
                &recuerdo.nombre,
                IconoMenu::Dispositivo(recuerdo.tipo),
                Accion::Mostrar(id.to_string()),
            ))
        })
        .collect();
    let mut salidas: Vec<_> = preferencias.salidas_ocultas.iter().collect();
    salidas.sort_by_cached_key(|(id, s)| (s.nombre.to_lowercase(), id.to_string()));
    let salidas_ocultas: Vec<Elemento> = salidas
        .into_iter()
        .map(|(id, s)| {
            Elemento::Opcion(Opcion::nueva(
                &s.nombre,
                IconoMenu::Salida(s.tipo),
                Accion::MostrarSalida(id.clone()),
            ))
        })
        .collect();
    Menu {
        cabecera: None,
        elementos: vec![
            Elemento::Opcion(Opcion::nueva(
                "Refrescar ahora",
                IconoMenu::Refrescar,
                Accion::Refrescar,
            )),
            Elemento::Opcion(Opcion {
                texto: "Dispositivos ocultos".into(),
                icono: IconoMenu::Ojo,
                accion: None,
                marcada: false,
                interruptor: None,
                vacia: "Ninguno",
                habilitada: !ocultos.is_empty(),
                submenu: Some(Menu {
                    cabecera: None,
                    elementos: ocultos,
                }),
            }),
            Elemento::Opcion(Opcion {
                texto: "Salidas ocultas".into(),
                icono: IconoMenu::Ojo,
                accion: None,
                marcada: false,
                interruptor: None,
                vacia: "Ninguna",
                habilitada: !salidas_ocultas.is_empty(),
                submenu: Some(Menu {
                    cabecera: None,
                    elementos: salidas_ocultas,
                }),
            }),
            Elemento::Opcion(Opcion {
                interruptor: Some(!preferencias.selector_oculto),
                ..Opcion::nueva(
                    "Salida de audio",
                    IconoMenu::Altavoz,
                    Accion::AlternarSelector,
                )
            }),
            Elemento::Opcion(Opcion {
                interruptor: Some(inicio_activo),
                ..Opcion::nueva(
                    "Iniciar con Windows",
                    IconoMenu::Cohete,
                    Accion::AlternarInicio,
                )
            }),
            Elemento::Separador,
            Elemento::Opcion(Opcion::nueva("Salir", IconoMenu::Salir, Accion::Salir)),
        ],
    }
}

/// Sentido de las flechas del teclado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direccion {
    Arriba,
    Abajo,
}

impl Menu {
    /// La opción elegible `i` (habilitada), si lo es.
    pub fn opcion_elegible(&self, i: usize) -> Option<&Opcion> {
        match self.elementos.get(i)? {
            Elemento::Opcion(o) if o.habilitada => Some(o),
            _ => None,
        }
    }

    /// Opción a resaltar al pulsar una flecha estando en `desde` (`None`: nada resaltado):
    /// la siguiente opción habilitada en esa dirección, dando la vuelta al llegar al final.
    /// `None` si no hay ninguna opción elegible.
    pub fn siguiente(&self, desde: Option<usize>, direccion: Direccion) -> Option<usize> {
        let n = self.elementos.len();
        if n == 0 {
            return None;
        }
        // Posición de partida "virtual": justo antes de la primera o después de la última.
        let inicio = match (desde, direccion) {
            (Some(i), _) => i,
            (None, Direccion::Abajo) => n - 1,
            (None, Direccion::Arriba) => 0,
        };
        (1..=n)
            .map(|paso| match direccion {
                Direccion::Abajo => (inicio + paso) % n,
                Direccion::Arriba => (inicio + n * paso - paso) % n,
            })
            .find(|&i| self.opcion_elegible(i).is_some())
    }
}

impl Cabecera {
    /// Cabecera del menú de un Indicador.
    pub fn de(indicador: &crate::nucleo::Indicador) -> Self {
        Self {
            tipo: indicador.tipo,
            nombre: indicador.nombre.clone(),
            nivel: indicador.nivel,
            tramo: indicador.tramo,
            atenuado: indicador.atenuado,
        }
    }
}

/// Menú de un Indicador: su Dispositivo en la cabecera, sus opciones y después el menú
/// general.
pub fn menu_de_indicador(
    indicador: &Indicador,
    preferencias: &Preferencias,
    inicio_activo: bool,
) -> Menu {
    let general = menu_general(preferencias, inicio_activo);
    let fijar = if preferencias.es_fijado(&indicador.id) {
        Opcion::nueva(
            "No fijar",
            IconoMenu::Fijar,
            Accion::NoFijar(indicador.id.clone()),
        )
    } else {
        Opcion::nueva(
            "Fijar",
            IconoMenu::Fijar,
            Accion::Fijar(indicador.id.clone()),
        )
    };
    let mut elementos = vec![
        Elemento::Opcion(fijar),
        Elemento::Opcion(Opcion::nueva(
            "Ocultar",
            IconoMenu::Ocultar,
            Accion::Ocultar(indicador.id.clone()),
        )),
        Elemento::Separador,
    ];
    elementos.extend(general.elementos);
    Menu {
        cabecera: Some(Cabecera::de(indicador)),
        elementos,
    }
}
