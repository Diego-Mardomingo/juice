//! Ficha de un Dispositivo: lo que se enseña al hacer clic izquierdo sobre su Indicador
//! (variante B "Completa" de los mockups del 01/12/2026). Lógica pura, sin Windows: compone
//! los textos y la gráfica a partir del Indicador, su lectura y su historial.

use crate::historial::Historial;
use crate::nucleo::{DetalleBateria, Indicador, Lectura, TipoDispositivo, Tramo, hace};

/// Espacio fino entre el número y el "%" (E1).
const FINO: char = '\u{202F}';

/// Cómo está el Dispositivo ahora.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conexion {
    /// Conectado y despierto: se lee su Nivel ahora mismo.
    Despierto,
    /// Conectado, pero Dormido (ratón quieto): con su último Nivel.
    Dormido,
    Desconectado,
}

/// Periodo de la gráfica del Nivel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Vista {
    /// Últimas 24 h.
    #[default]
    Dia,
    /// Últimos 7 días.
    Semana,
}

/// Uno de los cuatro datos en tarjetas: título, valor en grande y una nota debajo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dato {
    pub titulo: &'static str,
    pub valor: String,
    pub nota: String,
}

/// Lo que enseña la ficha de un Dispositivo.
#[derive(Debug, Clone, PartialEq)]
pub struct ModeloFicha {
    pub id: String,
    pub nombre: String,
    pub tipo: TipoDispositivo,
    pub nivel: u8,
    pub tramo: Tramo,
    /// Fijado desconectado: Pila y gráfica en gris.
    pub atenuado: bool,
    pub conexion: Conexion,
    /// "Conectado · desde hace 3 h", "Dormido", "Desconectado · hace 2 h".
    pub estado: String,
    /// Línea bajo el Nivel: "quedan unas 21 h de uso", "cargando con el cable"…
    pub restante: String,
    /// Ritmo de descarga, tiempo restante, autonomía y última carga.
    pub datos: Vec<Dato>,
    /// Lo que el origen sabe de más ("3,91 V · sin cable"), si sabe algo.
    pub extra: Option<String>,
    /// Gráficas del Nivel de las últimas 24 h y de los últimos 7 días.
    pub dia: Grafica,
    pub semana: Grafica,
}

impl ModeloFicha {
    /// La gráfica de la `vista` elegida.
    pub fn grafica(&self, vista: Vista) -> &Grafica {
        match vista {
            Vista::Dia => &self.dia,
            Vista::Semana => &self.semana,
        }
    }
}

/// Gráfica del Nivel en un periodo. Las `x` van de 0 (principio del periodo) a 1 (ahora)
/// y los Niveles de 0 a 100.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Grafica {
    /// Periodos Conectados: puntos (x, Nivel) unidos por una línea.
    pub periodos: Vec<Vec<(f32, f32)>>,
    /// Desconectado o sin datos: de una x a otra.
    pub huecos: Vec<(f32, f32)>,
    /// Final de cada carga vista: (x, Nivel al que llegó).
    pub cargas: Vec<(f32, f32)>,
}

/// Valor de un dato que aún no se puede calcular.
const SIN_DATO: &str = "—";

/// Compone la ficha del Dispositivo de `indicador`. `lectura` es la del último ciclo (no la
/// hay si está desconectado) y `historial` el suyo (no lo hay si nunca se anotó nada).
pub fn componer_ficha(
    indicador: &Indicador,
    lectura: Option<&Lectura>,
    historial: Option<&Historial>,
    ahora: u64,
) -> ModeloFicha {
    let vacio = Historial::default();
    let h = historial.unwrap_or(&vacio);
    let lectura = lectura.filter(|l| l.conectado && !indicador.atenuado);
    let conexion = match lectura {
        None => Conexion::Desconectado,
        Some(l) if l.dormido => Conexion::Dormido,
        Some(_) => Conexion::Despierto,
    };
    let cargando = lectura.is_some_and(|l| l.cargando);

    let estado = match conexion {
        Conexion::Despierto => match h.conectado_desde(ahora) {
            Some(desde) => format!("Conectado · desde {}", hace(ahora.saturating_sub(desde))),
            None => "Conectado".into(),
        },
        // Se duerme después de la última vez que se le leyó despierto.
        Conexion::Dormido if h.visto > 0 => {
            format!("Dormido · desde {}", hace(ahora.saturating_sub(h.visto)))
        }
        Conexion::Dormido => "Dormido".into(),
        Conexion::Desconectado => match &indicador.hace {
            Some(cuando) => format!("Desconectado · {cuando}"),
            None => "Desconectado".into(),
        },
    };

    let ritmo = h.ritmo(ahora);
    let restante_h = ritmo
        .filter(|r| *r > 0.0)
        .map(|r| f32::from(indicador.nivel) / r);
    let restante = if cargando {
        "cargando con el cable".into()
    } else if conexion == Conexion::Desconectado {
        match &indicador.hace {
            Some(cuando) => format!("último Nivel leído {cuando}"),
            None => "desconectado".into(),
        }
    } else {
        match restante_h {
            Some(horas) => format!(
                "quedan {} de uso",
                duracion_aproximada((horas * 3600.0) as u64)
            ),
            None => "midiendo el gasto…".into(),
        }
    };

    let ritmo_dato = match ritmo {
        Some(r) => Dato {
            titulo: "Ritmo de descarga",
            valor: format!("{}{FINO}%/h", decimal(r)),
            nota: "en uso".into(),
        },
        None => midiendo("Ritmo de descarga"),
    };
    let restante_dato = match restante_h {
        Some(horas) => Dato {
            titulo: "Tiempo restante",
            valor: duracion_aproximada((horas * 3600.0) as u64),
            nota: if conexion == Conexion::Desconectado {
                "cuando vuelva a conectarse".into()
            } else {
                "de uso, a este ritmo".into()
            },
        },
        None => midiendo("Tiempo restante"),
    };
    let autonomia = match h.autonomia() {
        Some(a) => Dato {
            titulo: "Autonomía",
            valor: duracion_larga(a.segundos),
            nota: if a.cargas == 1 {
                "de llena a vacía".into()
            } else {
                format!("de llena a vacía ({} cargas)", a.cargas)
            },
        },
        None => Dato {
            titulo: "Autonomía",
            valor: SIN_DATO.into(),
            nota: "falta ver una carga entera".into(),
        },
    };
    let ultima = match h.ultima_carga() {
        Some(c) => Dato {
            titulo: "Última carga",
            valor: hace(ahora.saturating_sub(c.fin)),
            nota: format!("de {}{FINO}% a {}{FINO}%", c.desde, c.hasta),
        },
        None => Dato {
            titulo: "Última carga",
            valor: SIN_DATO.into(),
            nota: "aún no se ha visto".into(),
        },
    };

    ModeloFicha {
        id: indicador.id.clone(),
        nombre: indicador.nombre.clone(),
        tipo: indicador.tipo,
        nivel: indicador.nivel,
        tramo: indicador.tramo,
        atenuado: indicador.atenuado,
        conexion,
        estado,
        restante,
        datos: vec![ritmo_dato, restante_dato, autonomia, ultima],
        extra: lectura.and_then(|l| l.bateria.map(|b| texto_bateria(b, l.cargando))),
        dia: grafica(h, ahora, 24 * 3600),
        semana: grafica(h, ahora, 7 * 24 * 3600),
    }
}

/// La gráfica del historial en las últimas `periodo` segundos hasta `ahora`.
fn grafica(h: &Historial, ahora: u64, periodo: u64) -> Grafica {
    /// Huecos más estrechos que esto no se ven: no se apuntan.
    const MINIMO: f32 = 0.002;
    let desde = ahora.saturating_sub(periodo);
    let x = |t: u64| ((t as f64 - desde as f64) / periodo as f64).clamp(0.0, 1.0) as f32;
    let mut g = Grafica::default();
    for periodo in h.periodos() {
        if periodo.last().is_none_or(|m| m.momento < desde) {
            continue;
        }
        // La muestra anterior al periodo (si la hay) se queda en el borde izquierdo.
        let primera = periodo
            .partition_point(|m| m.momento < desde)
            .saturating_sub(1);
        g.periodos.push(
            periodo[primera..]
                .iter()
                .map(|m| (x(m.momento), f32::from(m.nivel)))
                .collect(),
        );
    }
    let mut cursor = 0.0;
    for periodo in &g.periodos {
        let (inicio, fin) = (periodo[0].0, periodo[periodo.len() - 1].0);
        if inicio > cursor + MINIMO {
            g.huecos.push((cursor, inicio));
        }
        cursor = fin;
    }
    if cursor < 1.0 - MINIMO {
        g.huecos.push((cursor, 1.0));
    }
    g.cargas = h
        .cargas
        .iter()
        .filter(|c| c.fin >= desde)
        .map(|c| (x(c.fin), f32::from(c.hasta)))
        .collect();
    g
}

/// Un dato que aún no se puede calcular.
fn midiendo(titulo: &'static str) -> Dato {
    Dato {
        titulo,
        valor: SIN_DATO.into(),
        nota: "midiendo…".into(),
    }
}

/// "3,91 V · sin cable" o "4,10 V · cargando".
fn texto_bateria(b: DetalleBateria, cargando: bool) -> String {
    let voltios = f32::from(b.milivoltios) / 1000.0;
    let cable = if cargando { "cargando" } else { "sin cable" };
    format!("{} V · {cable}", format!("{voltios:.2}").replace('.', ","))
}

/// Número con una cifra decimal como mucho y coma: "1", "0,5", "12".
pub fn decimal(valor: f32) -> String {
    if valor >= 10.0 {
        return format!("{}", valor.round() as u32);
    }
    let redondeado = (valor * 10.0).round() / 10.0;
    if redondeado.fract() == 0.0 {
        format!("{}", redondeado as u32)
    } else {
        format!("{redondeado:.1}").replace('.', ",")
    }
}

/// Una duración aproximada, en horas hasta 99 h: "unos 40 min", "unas 21 h", "unos 5 días".
pub fn duracion_aproximada(segundos: u64) -> String {
    const HORA: u64 = 3600;
    match segundos {
        s if s < HORA => format!("unos {} min", (s / 60).max(1)),
        s if s < 100 * HORA => {
            let horas = (s as f64 / HORA as f64).round() as u64;
            if horas == 1 {
                "una hora".into()
            } else {
                format!("unas {horas} h")
            }
        }
        s => format!(
            "unos {} días",
            (s as f64 / (24 * HORA) as f64).round() as u64
        ),
    }
}

/// Duración de una carga entera: en horas hasta 48 h y después en días con un decimal
/// ("unas 26 h", "4,2 días").
pub fn duracion_larga(segundos: u64) -> String {
    const HORA: u64 = 3600;
    if segundos < 48 * HORA {
        duracion_aproximada(segundos)
    } else {
        format!("{} días", decimal(segundos as f32 / (24 * HORA) as f32))
    }
}
