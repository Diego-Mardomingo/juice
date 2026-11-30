//! Menús de juice (parte del Núcleo, lógica pura): qué opciones tiene cada menú y cómo se
//! mueve por ellas el teclado. Dibujarlos y mostrarlos es cosa del Dibujo y de las
//! ventanas emergentes.

use crate::nucleo::{TipoDispositivo, Tramo};

/// Lo que hace juice al elegir una opción.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Accion {
    Refrescar,
    /// Activar o desactivar "Iniciar con Windows".
    AlternarInicio,
    Salir,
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
    /// El icono del tipo de Dispositivo (el de su Indicador).
    Dispositivo(TipoDispositivo),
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Menu {
    pub cabecera: Option<Cabecera>,
    pub elementos: Vec<Elemento>,
}

/// Menú general de juice. `inicio_activo` dice si juice se inicia con Windows (la marca
/// de su opción).
pub fn menu_general(inicio_activo: bool) -> Menu {
    Menu {
        cabecera: None,
        elementos: vec![
            Elemento::Opcion(Opcion::nueva(
                "Refrescar ahora",
                IconoMenu::Refrescar,
                Accion::Refrescar,
            )),
            Elemento::Opcion(Opcion {
                marcada: inicio_activo,
                ..Opcion::nueva(
                    "Iniciar con Windows",
                    IconoMenu::Ninguno,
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
        }
    }
}
