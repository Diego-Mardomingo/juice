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
    /// Enseñar u ocultar el nombre de la Salida en el Selector.
    AlternarNombreSalida,
    /// Enseñar u ocultar el Nivel en número de los Indicadores.
    AlternarPorcentajes,
    /// Enseñar u ocultar los Fijados desconectados (atenuados).
    AlternarFijadosDesconectados,
    /// Encender o apagar el ajuste automático (compactar el Widget si no cabe).
    AlternarAjusteAutomatico,
    /// Abrir la Ficha del Dispositivo con esta identidad (uno de los recogidos en «+N»).
    AbrirFicha(String),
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
    /// Deslizadores (Opciones).
    Opciones,
    /// Letra (nombre de la Salida).
    Texto,
    /// Signo de porcentaje.
    Porcentaje,
    /// Flechas que encajan en un hueco (ajuste automático).
    Ajuste,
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
    /// Título de un grupo de opciones, pequeño y atenuado; no se puede elegir.
    Titulo(String),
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

/// Una opción con interruptor (no cierra el menú al elegirla).
fn interruptor(texto: &str, icono: IconoMenu, accion: Accion, encendido: bool) -> Elemento {
    Elemento::Opcion(Opcion {
        interruptor: Some(encendido),
        ..Opcion::nueva(texto, icono, accion)
    })
}

/// Una opción que abre `submenu`. `vacia` es lo que se lee a la derecha si no tiene
/// opciones ("Ninguno"); con `vacia`, si las tiene, se ve cuántas.
fn con_submenu(texto: &str, icono: IconoMenu, vacia: &'static str, submenu: Menu) -> Elemento {
    let tiene = submenu
        .elementos
        .iter()
        .any(|e| matches!(e, Elemento::Opcion(_)));
    Elemento::Opcion(Opcion {
        accion: None,
        vacia,
        habilitada: tiene,
        submenu: Some(submenu),
        ..Opcion::nueva(texto, icono, Accion::Refrescar)
    })
}

/// Submenú "Ocultos": los Dispositivos Ocultos y las Salidas ocultas, cada grupo con su
/// título y por nombre. Elegir uno lo vuelve a mostrar.
fn submenu_ocultos(preferencias: &Preferencias) -> Menu {
    let dispositivos: Vec<Elemento> = preferencias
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
    let salidas: Vec<Elemento> = salidas
        .into_iter()
        .map(|(id, s)| {
            Elemento::Opcion(Opcion::nueva(
                &s.nombre,
                IconoMenu::Salida(s.tipo),
                Accion::MostrarSalida(id.clone()),
            ))
        })
        .collect();
    let mut elementos = Vec::new();
    if !dispositivos.is_empty() {
        elementos.push(Elemento::Titulo("Dispositivos".into()));
        elementos.extend(dispositivos);
    }
    if !salidas.is_empty() {
        if !elementos.is_empty() {
            elementos.push(Elemento::Separador);
        }
        elementos.push(Elemento::Titulo("Salidas de audio".into()));
        elementos.extend(salidas);
    }
    Menu {
        cabecera: None,
        elementos,
    }
}

/// Submenú "Opciones": cómo se ve el Widget en la barra, iniciar con Windows y, al pie,
/// la versión de juice.
fn submenu_opciones(preferencias: &Preferencias, inicio_activo: bool) -> Menu {
    Menu {
        cabecera: None,
        elementos: vec![
            Elemento::Titulo("En la barra".into()),
            interruptor(
                "Salida de audio",
                IconoMenu::Altavoz,
                Accion::AlternarSelector,
                !preferencias.selector_oculto,
            ),
            interruptor(
                "Nombre de la salida",
                IconoMenu::Texto,
                Accion::AlternarNombreSalida,
                !preferencias.nombre_salida_oculto,
            ),
            interruptor(
                "Porcentajes",
                IconoMenu::Porcentaje,
                Accion::AlternarPorcentajes,
                !preferencias.porcentajes_ocultos,
            ),
            interruptor(
                "Fijados desconectados",
                IconoMenu::Fijar,
                Accion::AlternarFijadosDesconectados,
                !preferencias.fijados_desconectados_ocultos,
            ),
            interruptor(
                "Ajuste automático",
                IconoMenu::Ajuste,
                Accion::AlternarAjusteAutomatico,
                !preferencias.ajuste_automatico_apagado,
            ),
            Elemento::Separador,
            interruptor(
                "Iniciar con Windows",
                IconoMenu::Cohete,
                Accion::AlternarInicio,
                inicio_activo,
            ),
            Elemento::Separador,
            Elemento::Titulo(texto_version()),
        ],
    }
}

/// Lo que se lee al pie de Opciones: la versión de juice que está en marcha.
pub fn texto_version() -> String {
    format!("Versión {}", env!("CARGO_PKG_VERSION"))
}

/// Menú general de juice, la parte común de todos los menús: Refrescar, Ocultos ▸,
/// Opciones ▸ y Salir. `inicio_activo` dice si juice se inicia con Windows (el interruptor
/// de su opción). Sin nada oculto, "Ocultos" está deshabilitado.
pub fn menu_general(preferencias: &Preferencias, inicio_activo: bool) -> Menu {
    Menu {
        cabecera: None,
        elementos: vec![
            Elemento::Opcion(Opcion::nueva(
                "Refrescar ahora",
                IconoMenu::Refrescar,
                Accion::Refrescar,
            )),
            con_submenu(
                "Ocultos",
                IconoMenu::Ojo,
                "Ninguno",
                submenu_ocultos(preferencias),
            ),
            con_submenu(
                "Opciones",
                IconoMenu::Opciones,
                "",
                submenu_opciones(preferencias, inicio_activo),
            ),
            Elemento::Separador,
            Elemento::Opcion(Opcion::nueva("Salir", IconoMenu::Salir, Accion::Salir)),
        ],
    }
}

/// `propias` delante del menú general, separadas por una línea.
fn con_general(
    cabecera: Option<Cabecera>,
    propias: Vec<Elemento>,
    preferencias: &Preferencias,
    inicio_activo: bool,
) -> Menu {
    let mut elementos = propias;
    elementos.push(Elemento::Separador);
    elementos.extend(menu_general(preferencias, inicio_activo).elementos);
    Menu {
        cabecera,
        elementos,
    }
}

/// Menú del Selector de audio: quitarlo de la barra y el menú general.
pub fn menu_de_selector(preferencias: &Preferencias, inicio_activo: bool) -> Menu {
    con_general(
        None,
        vec![Elemento::Opcion(Opcion::nueva(
            "Ocultar la salida de audio",
            IconoMenu::Ocultar,
            Accion::AlternarSelector,
        ))],
        preferencias,
        inicio_activo,
    )
}

/// Menú de la píldora «+N»: los Dispositivos que no caben en la barra (elegir uno abre su
/// Ficha) y el menú general.
pub fn menu_de_recogidos(
    recogidos: &[Indicador],
    preferencias: &Preferencias,
    inicio_activo: bool,
) -> Menu {
    let mut propias = vec![Elemento::Titulo("No caben en la barra".into())];
    propias.extend(recogidos.iter().map(|i| {
        Elemento::Opcion(Opcion::nueva(
            &format!("{} · {}\u{202F}%", i.nombre, i.nivel),
            IconoMenu::Dispositivo(i.tipo),
            Accion::AbrirFicha(i.id.clone()),
        ))
    }));
    con_general(None, propias, preferencias, inicio_activo)
}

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
    con_general(
        Some(Cabecera::de(indicador)),
        vec![
            Elemento::Opcion(fijar),
            Elemento::Opcion(Opcion::nueva(
                "Ocultar",
                IconoMenu::Ocultar,
                Accion::Ocultar(indicador.id.clone()),
            )),
        ],
        preferencias,
        inicio_activo,
    )
}
