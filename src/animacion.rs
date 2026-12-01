//! Animación: valores que van de uno a otro en un tiempo y con una curva (ver la sección
//! **Movimiento** de `design/DESIGN.md`).
//!
//! - [`Animado`] es puro: dado un instante, dice cuánto vale. Cambiar de destino a mitad de
//!   camino sigue desde el valor actual, sin saltos.
//! - Si Windows tiene apagados los "Efectos de animación", [`duracion`] devuelve cero y todo
//!   salta al estado final.
//! - [`Reloj`] avisa a una ventana en cada refresco de pantalla mientras algo se anima, y se
//!   duerme cuando no queda nada (en reposo no gasta).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

/// Curva de suavizado: cómo se reparte el avance a lo largo del tiempo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Curva {
    Lineal,
    /// `cubic-bezier(.2,.8,.2,1)`: arranca rápido y llega con suavidad. Para lo que aparece.
    SalidaSuave,
    /// `cubic-bezier(.42,0,1,1)`: arranca suave y acaba rápido. Para lo que se va.
    EntradaSuave,
    /// `cubic-bezier(.65,0,.35,1)`: suave en los dos extremos. Para cambios de Nivel.
    SuaveAmbos,
}

impl Curva {
    /// Avance (0–1) de la curva cuando ha pasado la fracción `t` (0–1) del tiempo.
    pub fn aplicar(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Curva::Lineal => t,
            Curva::SalidaSuave => bezier(0.2, 0.8, 0.2, 1.0, t),
            Curva::EntradaSuave => bezier(0.42, 0.0, 1.0, 1.0, t),
            Curva::SuaveAmbos => bezier(0.65, 0.0, 0.35, 1.0, t),
        }
    }
}

/// Curva de Bézier cúbica de (0,0) a (1,1) con puntos de control (x1,y1) y (x2,y2), como
/// `cubic-bezier` de CSS: busca el parámetro cuya x es `t` y devuelve su y.
fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let coord = |a: f32, b: f32, s: f32| {
        let u = 1.0 - s;
        3.0 * u * u * s * a + 3.0 * u * s * s * b + s * s * s
    };
    let derivada = |a: f32, b: f32, s: f32| {
        let u = 1.0 - s;
        3.0 * u * u * a + 6.0 * u * s * (b - a) + 3.0 * s * s * (1.0 - b)
    };
    // Newton desde t; si la pendiente es casi nula, bisección.
    let mut s = t;
    for _ in 0..8 {
        let error = coord(x1, x2, s) - t;
        if error.abs() < 1e-5 {
            return coord(y1, y2, s);
        }
        let d = derivada(x1, x2, s);
        if d.abs() < 1e-6 {
            break;
        }
        s = (s - error / d).clamp(0.0, 1.0);
    }
    let (mut bajo, mut alto) = (0.0f32, 1.0f32);
    s = t;
    for _ in 0..30 {
        let x = coord(x1, x2, s);
        if (x - t).abs() < 1e-5 {
            break;
        }
        if x < t {
            bajo = s;
        } else {
            alto = s;
        }
        s = (bajo + alto) / 2.0;
    }
    coord(y1, y2, s)
}

/// Un número que se anima de `desde` a `hasta`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Animado {
    desde: f32,
    hasta: f32,
    inicio: Instant,
    duracion: Duration,
    curva: Curva,
}

impl Animado {
    /// Un valor quieto en `valor`.
    pub fn quieto(valor: f32) -> Self {
        Self {
            desde: valor,
            hasta: valor,
            inicio: Instant::now(),
            duracion: Duration::ZERO,
            curva: Curva::Lineal,
        }
    }

    /// Cuánto vale en `ahora`.
    pub fn valor(&self, ahora: Instant) -> f32 {
        if self.duracion.is_zero() {
            return self.hasta;
        }
        let t = ahora.saturating_duration_since(self.inicio).as_secs_f32()
            / self.duracion.as_secs_f32();
        if t >= 1.0 {
            return self.hasta;
        }
        self.desde + (self.hasta - self.desde) * self.curva.aplicar(t)
    }

    /// Lo que se ha avanzado del camino actual (0–1, ya con la curva): 1 si está quieto.
    pub fn progreso(&self, ahora: Instant) -> f32 {
        if self.hasta == self.desde {
            return 1.0;
        }
        ((self.valor(ahora) - self.desde) / (self.hasta - self.desde)).clamp(0.0, 1.0)
    }

    /// De dónde salió el camino actual.
    pub fn origen(&self) -> f32 {
        self.desde
    }

    /// Adónde va (o dónde está, si está quieto).
    pub fn destino(&self) -> f32 {
        self.hasta
    }

    /// Sigue moviéndose en `ahora`.
    pub fn en_marcha(&self, ahora: Instant) -> bool {
        !self.duracion.is_zero() && ahora.saturating_duration_since(self.inicio) < self.duracion
    }

    /// Empieza a ir hacia `hasta` desde donde esté en `ahora`. Si ya iba hacia ahí, no
    /// cambia nada (no se reinicia). Con duración cero salta directamente.
    pub fn ir_a(&mut self, hasta: f32, ahora: Instant, duracion: Duration, curva: Curva) {
        if hasta == self.hasta {
            return;
        }
        *self = Self {
            desde: self.valor(ahora),
            hasta,
            inicio: ahora,
            duracion,
            curva,
        };
    }

    /// Salta a `valor` sin animar.
    pub fn saltar(&mut self, valor: f32) {
        *self = Self::quieto(valor);
    }
}

static EFECTOS: AtomicBool = AtomicBool::new(true);

/// Apunta si Windows tiene encendidos los "Efectos de animación".
pub fn fijar_efectos(activos: bool) {
    EFECTOS.store(activos, Ordering::Relaxed);
}

/// Los "Efectos de animación" de Windows están encendidos.
pub fn efectos_activos() -> bool {
    EFECTOS.load(Ordering::Relaxed)
}

/// `ms` milisegundos, o cero si Windows tiene las animaciones apagadas.
pub fn duracion(ms: u64) -> Duration {
    if efectos_activos() {
        Duration::from_millis(ms)
    } else {
        Duration::ZERO
    }
}

/// Lee de Windows si los "Efectos de animación" están encendidos
/// (`SPI_GETCLIENTAREAANIMATION`). Si no se puede leer, cuenta como encendidos.
pub fn leer_efectos_de_windows() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    use windows::core::BOOL;
    let mut activos = BOOL(1);
    let leido = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut activos).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    leido.is_err() || activos.as_bool()
}

static RELOJ: OnceLock<Reloj> = OnceLock::new();

/// Deja `reloj` como el reloj de la aplicación (solo cuenta la primera vez).
pub fn instalar_reloj(reloj: Reloj) {
    let _ = RELOJ.set(reloj);
}

/// El reloj de la aplicación, si se instaló.
pub fn reloj() -> Option<&'static Reloj> {
    RELOJ.get()
}

/// Algo ha empezado a animarse: pide fotogramas hasta que todo esté quieto.
pub fn pedir_fotogramas() {
    if let Some(reloj) = RELOJ.get() {
        reloj.arrancar();
    }
}

/// Reloj de fotogramas: mientras está en marcha llama a `tic` una vez por refresco de
/// pantalla (espera a la composición con `DwmFlush`), y no vuelve a llamar hasta que se
/// atiende el anterior con [`Reloj::atendido`]. Parado, el hilo duerme.
pub struct Reloj {
    compartido: Arc<Compartido>,
}

struct Compartido {
    estado: Mutex<EstadoReloj>,
    despertar: Condvar,
}

#[derive(Default)]
struct EstadoReloj {
    en_marcha: bool,
    pendiente: bool,
    terminar: bool,
}

impl Reloj {
    /// Arranca el hilo del reloj, parado. `tic` se llama desde ese hilo: debe limitarse a
    /// avisar (p. ej. `PostMessageW`).
    pub fn nuevo(tic: impl Fn() + Send + 'static) -> std::io::Result<Self> {
        let compartido = Arc::new(Compartido {
            estado: Mutex::new(EstadoReloj::default()),
            despertar: Condvar::new(),
        });
        let hilo = Arc::clone(&compartido);
        thread::Builder::new()
            .name("reloj".into())
            .spawn(move || bucle_reloj(&hilo, &tic))?;
        Ok(Self { compartido })
    }

    /// Pide fotogramas hasta que se llame a [`Reloj::parar`].
    pub fn arrancar(&self) {
        let mut e = self
            .compartido
            .estado
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if !e.en_marcha {
            e.en_marcha = true;
            self.compartido.despertar.notify_one();
        }
    }

    /// Deja de pedir fotogramas.
    pub fn parar(&self) {
        self.compartido
            .estado
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .en_marcha = false;
    }

    /// El último fotograma ya se atendió: se puede avisar del siguiente.
    pub fn atendido(&self) {
        let mut e = self
            .compartido
            .estado
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        e.pendiente = false;
        self.compartido.despertar.notify_one();
    }
}

impl Drop for Reloj {
    fn drop(&mut self) {
        let mut e = self
            .compartido
            .estado
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        e.terminar = true;
        self.compartido.despertar.notify_one();
    }
}

fn bucle_reloj(compartido: &Compartido, tic: &dyn Fn()) {
    loop {
        {
            let mut e = compartido.estado.lock().unwrap_or_else(|e| e.into_inner());
            while !e.terminar && (!e.en_marcha || e.pendiente) {
                e = compartido
                    .despertar
                    .wait(e)
                    .unwrap_or_else(|e| e.into_inner());
            }
            if e.terminar {
                return;
            }
        }
        // Espera al siguiente refresco; si no hay composición, unos 16 ms.
        if unsafe { windows::Win32::Graphics::Dwm::DwmFlush() }.is_err() {
            thread::sleep(Duration::from_millis(16));
        }
        let mut e = compartido.estado.lock().unwrap_or_else(|e| e.into_inner());
        if e.terminar {
            return;
        }
        if e.en_marcha && !e.pendiente {
            e.pendiente = true;
            drop(e);
            tic();
        }
    }
}
