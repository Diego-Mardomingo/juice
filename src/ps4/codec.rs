//! Códec de los informes de entrada del mando de PS4 (DualShock 4): lógica pura, sin
//! Windows.
//!
//! El mando manda sin parar informes de entrada con los sticks, los botones… y, en dos
//! bytes de estado, la batería:
//! - **USB** (y el adaptador inalámbrico de Sony): informe `0x01` de 64 bytes, estado en
//!   los bytes 30 y 31.
//! - **Bluetooth**: al conectarse manda un informe `0x01` corto, sin batería. Tras pedirle
//!   el informe de característica [`ACTIVAR_COMPLETOS`] pasa a mandar los completos
//!   (`0x11`), con el estado dos bytes más atrás (32 y 33). Windows rellena con ceros
//!   todos los informes hasta el largo del mayor, así que el corto no se distingue por su
//!   largo: por Bluetooth, todo `0x01` es corto.
//!
//! Byte de estado 0: los 4 bits bajos son la batería en décimas (0 = 0–9 %, 1 = 10–19 %…,
//! 10 = llena; con el cable, 11 = cargada del todo) y el bit 4 dice si tiene el cable
//! puesto. Byte de estado 1: el bit 2 dice, en el adaptador, que no hay mando al otro lado.
//! Así lo interpreta el driver `hid-playstation` de Linux.

/// ID del informe de característica que, pedido por Bluetooth, hace que el mando pase a
/// mandar los informes completos (con batería). Es el de calibración: pedirlo no cambia
/// nada más.
pub const ACTIVAR_COMPLETOS: u8 = 0x02;

/// Lo que dice el mando de su batería.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bateria {
    /// Nivel 0–100 (el punto medio de su décima, como hace Linux).
    pub nivel: u8,
    /// Cargando con el cable (con el cable y ya cargado del todo, no).
    pub cargando: bool,
}

/// Lo que se saca de un informe de entrada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Informe {
    /// Un informe con la batería del mando.
    Bateria(Bateria),
    /// El informe corto de Bluetooth: hay que activar los completos.
    Corto,
    /// El adaptador inalámbrico de Sony sin mando al otro lado.
    SinMando,
}

/// Por qué un informe no se puede interpretar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InformeInvalido {
    /// Vacío.
    Vacio,
    /// Un ID de informe que no trae la batería.
    IdInforme(u8),
    /// Demasiado corto para su ID: trae el largo que medía.
    Corto(usize),
    /// El valor de la batería no está definido (14, 15…).
    FueraDeRango(u8),
}

/// Por dónde llega el mando.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conexion {
    /// Con el cable USB.
    Usb,
    /// Por el adaptador inalámbrico USB de Sony.
    Adaptador,
    Bluetooth,
}

/// Interpreta un informe de entrada (ID de informe incluido) de un mando que llega por
/// `conexion`.
pub fn interpretar(informe: &[u8], conexion: Conexion) -> Result<Informe, InformeInvalido> {
    let estado = match informe.first() {
        None => return Err(InformeInvalido::Vacio),
        Some(0x01) if conexion == Conexion::Bluetooth => return Ok(Informe::Corto),
        Some(0x01) => 30,
        Some(0x11..=0x19) => 32,
        Some(&otro) => return Err(InformeInvalido::IdInforme(otro)),
    };
    let (Some(&estado0), Some(&estado1)) = (informe.get(estado), informe.get(estado + 1)) else {
        return Err(InformeInvalido::Corto(informe.len()));
    };
    if conexion == Conexion::Adaptador && estado1 & 0x04 != 0 {
        return Ok(Informe::SinMando);
    }
    let decimas = estado0 & 0x0F;
    let cable = estado0 & 0x10 != 0;
    let bateria = match (decimas, cable) {
        (0..=9, _) => Bateria {
            nivel: decimas * 10 + 5,
            cargando: cable,
        },
        (10, _) => Bateria {
            nivel: 100,
            cargando: cable,
        },
        (11, true) => Bateria {
            nivel: 100,
            cargando: false,
        },
        (otro, _) => return Err(InformeInvalido::FueraDeRango(otro)),
    };
    Ok(Informe::Bateria(bateria))
}
