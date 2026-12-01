//! Historial: lo que juice recuerda del Nivel de cada Dispositivo para su ficha (gráfica,
//! ritmo de descarga, tiempo restante, autonomía y última carga).
//!
//! Lógica pura, sin Windows. Se guarda una muestra cuando cambia el Nivel (como mucho una
//! por minuto) o cada [`MUESTREO`] mientras está Conectado; un hueco de más de [`HUECO`]
//! entre muestras es un rato desconectado (o con juice cerrado).

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::preferencias::escribir_atomico;
use crate::registro::{carpeta_de_datos, registrar};

/// Nombre del archivo del historial dentro de la carpeta de datos.
const ARCHIVO: &str = "historial.toml";

/// Cada cuánto se anota el Nivel aunque no cambie, mientras el Dispositivo está Conectado.
pub const MUESTREO: u64 = 10 * 60;

/// Tiempo mínimo entre dos muestras con Niveles distintos: el Nivel de algunos cascos
/// baila un punto arriba y abajo, y no hace falta anotar cada vaivén.
const ESPERA_CAMBIO: u64 = 60;

/// Un rato sin lecturas Conectadas de más de esto es un hueco: desconectado o con juice
/// cerrado. Algo más que dos muestreos, para no confundir una lectura perdida con un hueco.
pub const HUECO: u64 = 25 * 60;

/// Lo que tiene que subir el Nivel para contar como una carga (y no como un baile).
const SUBIDA_CARGA: u8 = 10;

/// Una subida que empieza tan poco después de acabar una carga, y desde casi el mismo
/// Nivel, la continúa: el Nivel tropieza un punto a mitad de carga.
const JUNTAR_CARGA: u64 = 30 * 60;
const TROPIEZO: u8 = 5;

/// Una subida de esto o más corta un trozo al medir el ritmo (es carga, no gasto).
const SUBIDA_CORTA_RITMO: u8 = 3;

/// El ritmo mira las últimas horas; si no bastan, todo lo guardado.
const VENTANA_RITMO: u64 = 24 * 60 * 60;
/// Lo mínimo para dar un ritmo: una hora Conectado y dos puntos de bajada.
const USO_MINIMO_RITMO: u64 = 60 * 60;
const BAJADA_MINIMA_RITMO: u32 = 2;

/// Para medir la autonomía entre dos cargas, el Nivel tiene que haber bajado al menos esto
/// (con menos, extrapolar a una carga entera se equivoca mucho).
const BAJADA_MINIMA_AUTONOMIA: u8 = 30;
/// La autonomía es la media de los últimos ciclos entre cargas, hasta estos.
const CICLOS_AUTONOMIA: usize = 5;

/// Cuánto dura una carga entera (de llena a vacía), en tiempo de reloj.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Autonomia {
    pub segundos: u64,
    /// Cuántos ciclos entre cargas se han medido.
    pub cargas: usize,
}

/// Cuántos días de muestras se guardan (los de la gráfica de 7 días).
pub const DIAS_DETALLE: u64 = 7;

/// Cuántas cargas se recuerdan (más allá de los días de muestras, para la autonomía).
pub const CARGAS_GUARDADAS: usize = 12;

/// Una carga vista: el Nivel subió de `desde` (en `inicio`) a `hasta` (en `fin`), con el
/// cable o mientras estuvo desconectado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Carga {
    pub inicio: u64,
    pub fin: u64,
    pub desde: u8,
    pub hasta: u8,
}

/// Un Nivel leído y cuándo (segundos Unix).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "(u64, u8)", into = "(u64, u8)")]
pub struct Muestra {
    pub momento: u64,
    pub nivel: u8,
}

impl From<(u64, u8)> for Muestra {
    fn from((momento, nivel): (u64, u8)) -> Self {
        Self { momento, nivel }
    }
}

impl From<Muestra> for (u64, u8) {
    fn from(m: Muestra) -> Self {
        (m.momento, m.nivel)
    }
}

/// Historial de un Dispositivo.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Historial {
    /// Muestras de los últimos días, de la más antigua a la más reciente.
    pub muestras: Vec<Muestra>,
    /// Última vez que se leyó Conectado (segundos Unix), aunque no se anotara muestra.
    pub visto: u64,
    /// Cargas vistas, de la más antigua a la más reciente.
    pub cargas: Vec<Carga>,
}

impl Historial {
    /// Anota el Nivel leído en `momento` con el Dispositivo Conectado.
    pub fn anotar(&mut self, nivel: u8, momento: u64) {
        let nivel = nivel.min(100);
        if let Some(&ultima) = self.muestras.last() {
            let pasado = match momento.checked_sub(ultima.momento) {
                Some(pasado) => pasado,
                // El reloj ha ido hacia atrás: no se mezcla con lo ya anotado.
                None => return,
            };
            // Tras un hueco, el periodo anterior se cierra cuando se le vio por última vez.
            if momento.saturating_sub(self.visto) > HUECO && self.visto > ultima.momento {
                self.muestras.push(Muestra {
                    momento: self.visto,
                    nivel: ultima.nivel,
                });
            }
            self.visto = momento;
            let toca = if nivel == ultima.nivel {
                pasado >= MUESTREO
            } else {
                pasado >= ESPERA_CAMBIO
            };
            if !toca {
                return;
            }
        }
        self.muestras.push(Muestra { momento, nivel });
        self.visto = momento;
        self.detectar_carga();
    }

    /// Periodos Conectados: las muestras partidas por los huecos de más de [`HUECO`], con
    /// el último alargado hasta la última vez que se le vio.
    pub fn periodos(&self) -> Vec<Vec<Muestra>> {
        partir(&self.hasta_visto(), |a, b| b.momento - a.momento > HUECO)
            .into_iter()
            .map(<[Muestra]>::to_vec)
            .collect()
    }

    /// Las muestras con una más al final, con el último Nivel, en la última vez que se le
    /// vio (si es posterior a la última muestra, que puede ser de hace hasta un muestreo).
    fn hasta_visto(&self) -> Vec<Muestra> {
        let mut muestras = self.muestras.clone();
        if let Some(&ultima) = muestras.last()
            && self.visto > ultima.momento
        {
            muestras.push(Muestra {
                momento: self.visto,
                nivel: ultima.nivel,
            });
        }
        muestras
    }

    /// Desde cuándo está Conectado: el principio del periodo actual, si la última vez que
    /// se le vio fue hace menos de [`HUECO`].
    pub fn conectado_desde(&self, ahora: u64) -> Option<u64> {
        let periodos = self.periodos();
        let actual = periodos.last()?;
        let ultima = actual.last()?;
        (ahora.saturating_sub(ultima.momento) <= HUECO).then_some(actual[0].momento)
    }

    /// Ritmo de descarga en uso, en puntos de Nivel por hora: lo que baja el Nivel por
    /// hora Conectado, sin contar los huecos ni las subidas (cargas). Mira las últimas
    /// 24 h y, si no bastan, todo lo guardado. `None` si aún no hay datos suficientes.
    pub fn ritmo(&self, ahora: u64) -> Option<f32> {
        // El periodo actual llega hasta la última vez que se le vio.
        let muestras = self.hasta_visto();
        let desde = ahora.saturating_sub(VENTANA_RITMO);
        let recientes = &muestras[muestras.partition_point(|m| m.momento < desde)..];
        ritmo_de(recientes).or_else(|| ritmo_de(&muestras))
    }

    /// Cuánto dura una carga entera: media de los últimos ciclos entre dos cargas,
    /// llevando cada uno a una bajada del 100 %. `None` hasta ver un ciclo que gaste al
    /// menos un 30 %.
    pub fn autonomia(&self) -> Option<Autonomia> {
        let ciclos: Vec<u64> = self
            .cargas
            .windows(2)
            .filter_map(|par| {
                let (antes, despues) = (par[0], par[1]);
                let bajada = antes.hasta.saturating_sub(despues.desde);
                (bajada >= BAJADA_MINIMA_AUTONOMIA)
                    .then(|| despues.inicio.saturating_sub(antes.fin) * 100 / u64::from(bajada))
            })
            .collect();
        let ultimos = &ciclos[ciclos.len().saturating_sub(CICLOS_AUTONOMIA)..];
        (!ultimos.is_empty()).then(|| Autonomia {
            segundos: ultimos.iter().sum::<u64>() / ultimos.len() as u64,
            cargas: ultimos.len(),
        })
    }

    /// Olvida lo que ya no hace falta: las muestras de hace más de [`DIAS_DETALLE`] días
    /// y las cargas más allá de las últimas [`CARGAS_GUARDADAS`]. Así no crece sin fin.
    pub fn condensar(&mut self, ahora: u64) {
        let desde = ahora.saturating_sub(DIAS_DETALLE * 24 * 60 * 60);
        let viejas = self.muestras.partition_point(|m| m.momento < desde);
        self.muestras.drain(..viejas);
        let sobran = self.cargas.len().saturating_sub(CARGAS_GUARDADAS);
        self.cargas.drain(..sobran);
    }

    /// La última carga vista.
    pub fn ultima_carga(&self) -> Option<Carga> {
        self.cargas.last().copied()
    }

    /// Si la última muestra sube, mira la subida entera (las muestras que no bajan hasta
    /// ella) y la apunta como carga o alarga la última.
    fn detectar_carga(&mut self) {
        let m = &self.muestras;
        let n = m.len();
        if n < 2 || m[n - 1].nivel <= m[n - 2].nivel {
            return;
        }
        let mut s = n - 1;
        while s > 0 && m[s - 1].nivel <= m[s].nivel {
            s -= 1;
        }
        // La subida empieza al final del rato en el mismo Nivel.
        while m[s + 1].nivel == m[s].nivel {
            s += 1;
        }
        let subida = Carga {
            inicio: m[s].momento,
            fin: m[n - 1].momento,
            desde: m[s].nivel,
            hasta: m[n - 1].nivel,
        };
        if let Some(c) = self.cargas.last_mut() {
            let sigue = subida.inicio >= c.inicio && subida.inicio <= c.fin;
            let tropiezo = subida.inicio > c.fin
                && subida.inicio - c.fin <= JUNTAR_CARGA
                && subida.desde + TROPIEZO >= c.hasta
                && subida.hasta > c.hasta;
            if sigue || tropiezo {
                c.fin = subida.fin;
                c.hasta = c.hasta.max(subida.hasta);
                return;
            }
        }
        if subida.hasta - subida.desde >= SUBIDA_CARGA {
            self.cargas.push(subida);
        }
    }
}

/// Los historiales de todos los Dispositivos, por su identidad estable, guardados en
/// `%APPDATA%\juice\historial.toml`. Como las preferencias, nunca impiden arrancar: si el
/// archivo falta o está corrupto se empieza de cero.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Historiales {
    pub dispositivos: BTreeMap<String, Historial>,
}

impl Historiales {
    /// El historial del Dispositivo `id`, si hay alguno.
    pub fn get(&self, id: &str) -> Option<&Historial> {
        self.dispositivos.get(id)
    }

    /// El historial del Dispositivo `id`, creándolo vacío si no lo hay.
    pub fn de(&mut self, id: &str) -> &mut Historial {
        self.dispositivos.entry(id.to_owned()).or_default()
    }

    /// Condensa todos los historiales (ver [`Historial::condensar`]) y olvida los que se
    /// quedan vacíos.
    pub fn condensar(&mut self, ahora: u64) {
        for historial in self.dispositivos.values_mut() {
            historial.condensar(ahora);
        }
        self.dispositivos
            .retain(|_, h| !h.muestras.is_empty() || !h.cargas.is_empty());
    }

    /// Lee los historiales de `%APPDATA%\juice\historial.toml`.
    pub fn cargar() -> Historiales {
        ruta().map_or_else(Historiales::default, |ruta| Historiales::cargar_de(&ruta))
    }

    /// Guarda los historiales en `%APPDATA%\juice\historial.toml`.
    pub fn guardar(&self) -> io::Result<()> {
        let ruta = ruta().ok_or_else(|| io::Error::other("no hay %APPDATA%"))?;
        self.guardar_en(&ruta)
    }

    /// Lee los historiales de `ruta`. Si el archivo no existe, no se puede leer o está
    /// corrupto, empieza de cero (los dos últimos casos se anotan en el registro).
    pub fn cargar_de(ruta: &Path) -> Historiales {
        let texto = match fs::read_to_string(ruta) {
            Ok(texto) => texto,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Historiales::default(),
            Err(e) => {
                registrar(format!(
                    "historial: no se pudo leer {}, se empieza de cero: {e}",
                    ruta.display()
                ));
                return Historiales::default();
            }
        };
        toml::from_str(&texto).unwrap_or_else(|e| {
            registrar(format!(
                "historial: {} está corrupto, se empieza de cero: {}",
                ruta.display(),
                e.message()
            ));
            Historiales::default()
        })
    }

    /// Guarda los historiales en `ruta` de forma atómica, creando su carpeta si hace falta.
    pub fn guardar_en(&self, ruta: &Path) -> io::Result<()> {
        let texto = toml::to_string(self).map_err(io::Error::other)?;
        escribir_atomico(ruta, &texto)
    }
}

/// Ruta del archivo del historial (`%APPDATA%\juice\historial.toml`).
pub fn ruta() -> Option<PathBuf> {
    carpeta_de_datos().map(|carpeta| carpeta.join(ARCHIVO))
}

/// Parte `muestras` entre cada dos seguidas para las que `corta` diga que sí.
fn partir(muestras: &[Muestra], corta: impl Fn(&Muestra, &Muestra) -> bool) -> Vec<&[Muestra]> {
    let mut trozos = Vec::new();
    let mut inicio = 0;
    for i in 1..muestras.len() {
        if corta(&muestras[i - 1], &muestras[i]) {
            trozos.push(&muestras[inicio..i]);
            inicio = i;
        }
    }
    if inicio < muestras.len() {
        trozos.push(&muestras[inicio..]);
    }
    trozos
}

/// Ritmo de descarga (puntos por hora) de unas muestras, o `None` si no bastan.
///
/// Se parten en trozos de uso por los huecos y por las subidas: un trozo acaba cuando el
/// Nivel sube [`SUBIDA_CORTA_RITMO`] puntos sobre el mínimo del trozo (una carga, de golpe o
/// poco a poco con el cable). Cada trozo cuenta lo que bajó hasta su mínimo y el tiempo que
/// tardó en bajarlo.
fn ritmo_de(muestras: &[Muestra]) -> Option<f32> {
    let (mut bajada, mut uso) = (0u32, 0u64);
    // Cada trozo cuenta hasta su mínimo (la última muestra con el Nivel más bajo): lo que
    // sube después es carga, no uso.
    let mut cuenta = |trozo: &[Muestra]| {
        let primera = trozo[0];
        let minima = trozo
            .iter()
            .rev()
            .min_by_key(|m| m.nivel)
            .copied()
            .unwrap_or(primera);
        bajada += u32::from(primera.nivel - minima.nivel);
        uso += minima.momento - primera.momento;
    };
    let mut inicio = 0;
    let mut minimo = u8::MAX;
    for (i, m) in muestras.iter().enumerate() {
        let hueco = i > 0 && m.momento - muestras[i - 1].momento > HUECO;
        if i > inicio && (hueco || m.nivel >= minimo.saturating_add(SUBIDA_CORTA_RITMO)) {
            cuenta(&muestras[inicio..i]);
            inicio = i;
            minimo = u8::MAX;
        }
        minimo = minimo.min(m.nivel);
    }
    if inicio < muestras.len() {
        cuenta(&muestras[inicio..]);
    }
    (uso >= USO_MINIMO_RITMO && bajada >= BAJADA_MINIMA_RITMO)
        .then(|| bajada as f32 / (uso as f32 / 3600.0))
}
