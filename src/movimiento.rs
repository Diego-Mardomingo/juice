//! Movimiento del Widget: recuerda cómo se veía la barra y, cada vez que cambia el
//! modelo, el ratón o una pulsación, decide hacia dónde se anima cada cosa (ver
//! **Movimiento** en `design/DESIGN.md`). Lógica pura: dibujar es cosa del Dibujo.
//!
//! - M6 fondo al pasar el ratón; M7 y E6 pulsación.
//! - M8 cambio de Nivel (número que cuenta, relleno y color del Tramo).
//! - M9 conectar y desconectar (atenuado).
//! - M10 Indicadores que aparecen o se van (los que se van siguen pintándose un rato).
//! - M11 Volumen, M12 silencio y M13 cambio de Salida en el Selector.
//! - Compactar (Opciones o ajuste automático): los porcentajes y el nombre de la Salida se
//!   recogen y se despliegan, el Selector entra y sale como un Indicador y la píldora «+N»
//!   crece desde su centro (y da un saltito si cambia el número).
//! - Carga: el rayo de la Pila entra y sale con un fundido de 200 ms y, mientras carga, un
//!   brillo la recorre en [`BARRIDO`] cada [`PERIODO_BARRIDO`]. Entre pasada y pasada no se
//!   pide ningún fotograma: [`MovimientoWidget::proximo_barrido`] dice cuándo despertar.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::animacion::{Animado, Curva, duracion, efectos_activos};
use crate::dibujo::{
    AspectoIndicador, AspectoPildora, AspectoSelector, AspectoWidget, AspectoZona, Carga,
    IndicadorQueSeVa,
};
use crate::nucleo::{Indicador, ModeloWidget, Tramo, Zona};
use crate::selector::ModeloSelector;

/// Lo que tarda en recogerse o desplegarse una parte del Widget al compactarlo.
const MS_COMPACTAR: u64 = 260;

/// Lo que se recuerda de un Indicador.
#[derive(Debug, Clone)]
struct MovIndicador {
    nivel: Animado,
    /// Tramo del que viene el color mientras el Nivel cuenta hacia el nuevo.
    tramo_desde: Option<Tramo>,
    atenuado: Animado,
    aparicion: Animado,
    /// Opacidad del rayo y el brillo: 1 cargando, 0 no.
    carga: Animado,
    /// Desde cuándo carga: las pasadas del brillo cuentan desde aquí.
    carga_desde: Instant,
}

/// Lo que tarda el brillo en cruzar la Pila.
pub const BARRIDO: Duration = Duration::from_millis(1800);

/// Cada cuánto empieza una pasada del brillo (la pasada y el descanso hasta la siguiente).
pub const PERIODO_BARRIDO: Duration = Duration::from_millis(3200);

impl MovIndicador {
    fn quieto(indicador: &Indicador) -> Self {
        Self {
            nivel: Animado::quieto(f32::from(indicador.nivel)),
            tramo_desde: None,
            atenuado: Animado::quieto(atenuado(indicador)),
            aparicion: Animado::quieto(1.0),
            carga: Animado::quieto(cargando(indicador)),
            carga_desde: Instant::now(),
        }
    }

    fn en_marcha(&self, ahora: Instant) -> bool {
        self.nivel.en_marcha(ahora)
            || self.atenuado.en_marcha(ahora)
            || self.aparicion.en_marcha(ahora)
            || self.carga.en_marcha(ahora)
            || self.barrido(ahora).is_some()
    }

    /// Lo que ha pasado de la pasada actual del brillo, o `None` si no carga, si está
    /// descansando entre pasadas o si Windows tiene las animaciones apagadas.
    fn tiempo_de_pasada(&self, ahora: Instant) -> Option<Duration> {
        if !efectos_activos() || (self.carga.destino() <= 0.0 && !self.carga.en_marcha(ahora)) {
            return None;
        }
        let periodo = PERIODO_BARRIDO.as_nanos();
        let pasado = ahora.saturating_duration_since(self.carga_desde).as_nanos() % periodo;
        Some(Duration::from_nanos(pasado as u64))
    }

    /// Dónde va el brillo (0–1), si ahora pasa.
    fn barrido(&self, ahora: Instant) -> Option<f32> {
        let pasado = self.tiempo_de_pasada(ahora)?;
        (pasado < BARRIDO)
            .then(|| Curva::SuaveAmbos.aplicar(pasado.as_secs_f32() / BARRIDO.as_secs_f32()))
    }

    /// Cuánto falta para la siguiente pasada del brillo, si está descansando.
    fn hasta_la_pasada(&self, ahora: Instant) -> Option<Duration> {
        let pasado = self.tiempo_de_pasada(ahora)?;
        (pasado >= BARRIDO).then(|| PERIODO_BARRIDO - pasado)
    }

    fn aspecto(&self, ahora: Instant) -> AspectoIndicador {
        let cambiando = self.nivel.en_marcha(ahora);
        AspectoIndicador {
            nivel: self.nivel.valor(ahora),
            color_desde: self
                .tramo_desde
                .filter(|_| cambiando)
                .map(|t| (t, self.nivel.progreso(ahora))),
            atenuado: self.atenuado.valor(ahora),
            aparicion: self.aparicion.valor(ahora),
            carga: Carga {
                opacidad: self.carga.valor(ahora),
                barrido: self.barrido(ahora),
            },
        }
    }

    /// Lleva el Indicador hacia lo que dice el modelo.
    fn seguir(&mut self, indicador: &Indicador, ahora: Instant) {
        let nivel = f32::from(indicador.nivel);
        if self.nivel.destino() != nivel {
            let mostrado = self.nivel.valor(ahora).round().clamp(0.0, 100.0) as u8;
            let desde = Tramo::de(mostrado);
            self.tramo_desde = (desde != indicador.tramo).then_some(desde);
            self.nivel
                .ir_a(nivel, ahora, duracion(650), Curva::SuaveAmbos);
        }
        self.atenuado
            .ir_a(atenuado(indicador), ahora, duracion(300), Curva::SuaveAmbos);
        let carga = cargando(indicador);
        if carga != self.carga.destino() {
            if carga > 0.0 {
                // El brillo empieza a pasar en cuanto se enchufa.
                self.carga_desde = ahora;
                self.carga
                    .ir_a(carga, ahora, duracion(200), Curva::SalidaSuave);
            } else {
                self.carga
                    .ir_a(carga, ahora, duracion(200), Curva::EntradaSuave);
            }
        }
    }
}

fn atenuado(indicador: &Indicador) -> f32 {
    if indicador.atenuado { 1.0 } else { 0.0 }
}

fn cargando(indicador: &Indicador) -> f32 {
    if indicador.cargando { 1.0 } else { 0.0 }
}

/// Un Indicador que ya no está y se está yendo.
#[derive(Debug, Clone)]
struct Saliendo {
    indicador: Indicador,
    mov: MovIndicador,
    /// El Indicador que tenía a su derecha (para pintarlo en su sitio), si sigue.
    antes_de: Option<String>,
}

/// Lo que se recuerda del Selector.
#[derive(Debug, Clone)]
struct MovSelector {
    id: String,
    /// El último modelo: se sigue pintando mientras se va.
    modelo: ModeloSelector,
    aparicion: Animado,
    silenciado: bool,
    fraccion: Animado,
    silencio: Animado,
    nombre: Animado,
    rebote: Animado,
}

impl MovSelector {
    fn en_marcha(&self, ahora: Instant) -> bool {
        self.fraccion.en_marcha(ahora)
            || self.silencio.en_marcha(ahora)
            || self.nombre.en_marcha(ahora)
            || self.rebote.en_marcha(ahora)
            || self.aparicion.en_marcha(ahora)
    }

    fn aspecto(&self, ahora: Instant) -> AspectoSelector {
        AspectoSelector {
            fraccion: self.fraccion.valor(ahora),
            silencio: self.silencio.valor(ahora),
            nombre: self.nombre.valor(ahora),
            rebote: self.rebote.valor(ahora),
            aparicion: self.aparicion.valor(ahora),
        }
    }
}

/// Fondo y pulsación de una zona.
#[derive(Debug, Clone, Copy)]
struct MovZona {
    fondo: Animado,
    pulsado: Animado,
}

/// El Widget en movimiento.
#[derive(Debug, Default)]
pub struct MovimientoWidget {
    ya_pintado: bool,
    zonas: HashMap<String, MovZona>,
    indicadores: HashMap<String, MovIndicador>,
    anteriores: Vec<Indicador>,
    saliendo: Vec<Saliendo>,
    selector: Option<MovSelector>,
    /// Cuánto se ven los porcentajes y el nombre de la Salida (1 se ven).
    porcentajes: Option<Animado>,
    nombre_salida: Option<Animado>,
    /// La píldora «+N»: aparición, último número y saltito al cambiarlo.
    pildora: Option<Animado>,
    pildora_cuantos: usize,
    pildora_rebote: Option<Animado>,
}

/// Sigue una parte que se ve (1) o no (0); la primera vez, quieta.
fn seguir_parte(parte: &mut Option<Animado>, se_ve: bool, ahora: Instant) {
    let destino = if se_ve { 1.0 } else { 0.0 };
    match parte {
        Some(a) => a.ir_a(destino, ahora, duracion(MS_COMPACTAR), Curva::SuaveAmbos),
        None => *parte = Some(Animado::quieto(destino)),
    }
}

fn en_marcha(parte: &Option<Animado>, ahora: Instant) -> bool {
    parte.as_ref().is_some_and(|a| a.en_marcha(ahora))
}

/// Qué zona del Widget está bajo el ratón, con un menú abierto o pulsada (índices de
/// [`ModeloWidget::zona`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Raton {
    pub encima: Option<usize>,
    pub abierta: Option<usize>,
    pub pulsada: Option<usize>,
}

/// Identidad estable de la zona `i` (los índices cambian cuando aparece un Indicador).
fn clave_zona(modelo: &ModeloWidget, i: usize) -> Option<String> {
    Some(match modelo.zona(i)? {
        Zona::Jarra => "jarra".into(),
        Zona::Selector(_) => "selector".into(),
        Zona::Indicador(indicador) => indicador.id.clone(),
        Zona::Recogidos(_) => "recogidos".into(),
    })
}

/// Cuántas zonas tiene el modelo.
fn cuantas_zonas(modelo: &ModeloWidget) -> usize {
    modelo.cuantas_zonas()
}

impl MovimientoWidget {
    pub fn nuevo() -> Self {
        Self::default()
    }

    /// Apunta hacia dónde va cada cosa con el `modelo` y el `raton` de ahora. La primera
    /// vez todo empieza quieto (al arrancar no aparece nada animado).
    pub fn seguir(&mut self, modelo: &ModeloWidget, raton: Raton, ahora: Instant) {
        self.seguir_zonas(modelo, raton, ahora);
        self.seguir_indicadores(modelo, ahora);
        self.seguir_selector(modelo, ahora);
        self.seguir_compacto(modelo, ahora);
        self.ya_pintado = true;
    }

    fn seguir_zonas(&mut self, modelo: &ModeloWidget, raton: Raton, ahora: Instant) {
        let mut vistas = Vec::new();
        for i in 0..cuantas_zonas(modelo) {
            let Some(clave) = clave_zona(modelo, i) else {
                continue;
            };
            let fondo = if raton.encima == Some(i) || raton.abierta == Some(i) {
                1.0
            } else {
                0.0
            };
            let pulsado = if raton.pulsada == Some(i) { 1.0 } else { 0.0 };
            let zona = self.zonas.entry(clave.clone()).or_insert(MovZona {
                fondo: Animado::quieto(fondo),
                pulsado: Animado::quieto(pulsado),
            });
            // Aparece rápido y se va despacio (M6); se hunde rápido y vuelve algo más lento.
            let (ms_fondo, curva_fondo) = if fondo > 0.0 {
                (120, Curva::SalidaSuave)
            } else {
                (220, Curva::SuaveAmbos)
            };
            zona.fondo
                .ir_a(fondo, ahora, duracion(ms_fondo), curva_fondo);
            let ms_pulsado = if pulsado > 0.0 { 80 } else { 140 };
            zona.pulsado
                .ir_a(pulsado, ahora, duracion(ms_pulsado), Curva::SalidaSuave);
            vistas.push(clave);
        }
        self.zonas.retain(|clave, _| vistas.contains(clave));
    }

    fn seguir_indicadores(&mut self, modelo: &ModeloWidget, ahora: Instant) {
        let lista = modelo.lista_indicadores();
        // Los que estaban y ya no: se van desde donde estuvieran.
        for (i, antes) in self.anteriores.iter().enumerate() {
            if lista.iter().any(|l| l.id == antes.id) {
                continue;
            }
            if let Some(mut mov) = self.indicadores.remove(&antes.id) {
                mov.aparicion
                    .ir_a(0.0, ahora, duracion(220), Curva::EntradaSuave);
                let antes_de = self.anteriores[i + 1..]
                    .iter()
                    .find(|siguiente| lista.iter().any(|l| l.id == siguiente.id))
                    .map(|siguiente| siguiente.id.clone());
                self.saliendo.push(Saliendo {
                    indicador: antes.clone(),
                    mov,
                    antes_de,
                });
            }
        }
        for indicador in lista {
            match self.indicadores.get_mut(&indicador.id) {
                Some(mov) => mov.seguir(indicador, ahora),
                None => {
                    // Uno que vuelve mientras se iba sigue desde donde estaba.
                    let vuelve = self
                        .saliendo
                        .iter()
                        .position(|s| s.indicador.id == indicador.id)
                        .map(|i| self.saliendo.remove(i).mov);
                    let mut mov = vuelve.unwrap_or_else(|| {
                        let mut mov = MovIndicador::quieto(indicador);
                        if self.ya_pintado {
                            mov.aparicion = Animado::quieto(0.0);
                        }
                        mov
                    });
                    mov.aparicion
                        .ir_a(1.0, ahora, duracion(260), Curva::SalidaSuave);
                    mov.seguir(indicador, ahora);
                    self.indicadores.insert(indicador.id.clone(), mov);
                }
            }
        }
        self.saliendo
            .retain(|s| s.mov.aparicion.en_marcha(ahora) || s.mov.aparicion.destino() > 0.0);
        self.anteriores = lista.to_vec();
    }

    fn seguir_compacto(&mut self, modelo: &ModeloWidget, ahora: Instant) {
        seguir_parte(&mut self.porcentajes, !modelo.vista.sin_porcentajes, ahora);
        seguir_parte(
            &mut self.nombre_salida,
            !modelo.vista.sin_nombre_salida,
            ahora,
        );
        let cuantos = modelo.recogidos.len();
        let se_ve = self.pildora.as_ref().is_some_and(|p| p.valor(ahora) > 0.5);
        if cuantos > 0 && cuantos != self.pildora_cuantos && self.pildora_cuantos > 0 && se_ve {
            let mut rebote = Animado::quieto(0.85);
            rebote.ir_a(1.0, ahora, duracion(180), Curva::SalidaSuave);
            self.pildora_rebote = Some(rebote);
        }
        if cuantos > 0 {
            self.pildora_cuantos = cuantos;
        }
        // Al mismo ritmo que los Indicadores que se recogen en ella (o que salen de ella):
        // uno se convierte en la otra y el ancho va de un lado a otro sin hincharse.
        match &mut self.pildora {
            Some(p) if cuantos > 0 => p.ir_a(1.0, ahora, duracion(220), Curva::EntradaSuave),
            Some(p) => p.ir_a(0.0, ahora, duracion(260), Curva::SalidaSuave),
            None => {
                let mut p = Animado::quieto(0.0);
                if cuantos > 0 {
                    if self.ya_pintado {
                        p.ir_a(1.0, ahora, duracion(220), Curva::EntradaSuave);
                    } else {
                        p.saltar(1.0);
                    }
                }
                self.pildora = Some(p);
            }
        }
    }

    fn seguir_selector(&mut self, modelo: &ModeloWidget, ahora: Instant) {
        let Some(s) = &modelo.selector else {
            // Se va como un Indicador; al acabar se olvida.
            if let Some(m) = &mut self.selector {
                m.aparicion
                    .ir_a(0.0, ahora, duracion(220), Curva::EntradaSuave);
                if !m.aparicion.en_marcha(ahora) {
                    self.selector = None;
                }
            }
            return;
        };
        let silencio = if s.silenciado { 1.0 } else { 0.0 };
        let Some(m) = &mut self.selector else {
            let mut aparicion = Animado::quieto(if self.ya_pintado { 0.0 } else { 1.0 });
            aparicion.ir_a(1.0, ahora, duracion(MS_COMPACTAR), Curva::SalidaSuave);
            self.selector = Some(MovSelector {
                id: s.id.clone(),
                modelo: s.clone(),
                aparicion,
                silenciado: s.silenciado,
                fraccion: Animado::quieto(s.fraccion()),
                silencio: Animado::quieto(silencio),
                nombre: Animado::quieto(1.0),
                rebote: Animado::quieto(1.0),
            });
            return;
        };
        m.modelo = s.clone();
        m.aparicion
            .ir_a(1.0, ahora, duracion(MS_COMPACTAR), Curva::SalidaSuave);
        if m.silenciado != s.silenciado {
            m.silenciado = s.silenciado;
            m.silencio
                .ir_a(silencio, ahora, duracion(160), Curva::SalidaSuave);
            m.fraccion
                .ir_a(s.fraccion(), ahora, duracion(160), Curva::SalidaSuave);
            // Pequeño rebote del icono.
            m.rebote = Animado::quieto(0.85);
            m.rebote.ir_a(1.0, ahora, duracion(180), Curva::SalidaSuave);
        } else {
            m.fraccion
                .ir_a(s.fraccion(), ahora, duracion(110), Curva::SalidaSuave);
        }
        if m.id != s.id {
            m.id = s.id.clone();
            m.nombre = Animado::quieto(0.0);
            m.nombre.ir_a(1.0, ahora, duracion(180), Curva::SalidaSuave);
        }
    }

    /// Cómo se ve el `modelo` en `ahora`.
    pub fn aspecto(&self, modelo: &ModeloWidget, ahora: Instant) -> AspectoWidget {
        let lista = modelo.lista_indicadores();
        let zonas = (0..cuantas_zonas(modelo))
            .map(|i| {
                clave_zona(modelo, i)
                    .and_then(|clave| self.zonas.get(&clave))
                    .map_or_else(AspectoZona::default, |z| AspectoZona {
                        fondo: z.fondo.valor(ahora),
                        pulsado: z.pulsado.valor(ahora),
                    })
            })
            .collect();
        let indicadores = lista
            .iter()
            .map(|indicador| {
                self.indicadores
                    .get(&indicador.id)
                    .map_or_else(|| AspectoIndicador::de(indicador), |m| m.aspecto(ahora))
            })
            .collect();
        let fantasmas = self
            .saliendo
            .iter()
            .filter(|s| s.mov.aparicion.valor(ahora) > 0.0)
            .map(|s| IndicadorQueSeVa {
                antes_de: s
                    .antes_de
                    .as_ref()
                    .and_then(|id| lista.iter().position(|l| &l.id == id))
                    .unwrap_or(lista.len()),
                indicador: s.indicador.clone(),
                aspecto: s.mov.aspecto(ahora),
            })
            .collect();
        let (selector, selector_fantasma) = match (&modelo.selector, &self.selector) {
            (Some(_), Some(m)) => (Some(m.aspecto(ahora)), None),
            (Some(s), None) => (Some(AspectoSelector::de(s)), None),
            (None, Some(m)) if m.aparicion.valor(ahora) > 0.0 => {
                (Some(m.aspecto(ahora)), Some(m.modelo.clone()))
            }
            (None, _) => (None, None),
        };
        let parte = |a: &Option<Animado>, quitada: bool| {
            a.as_ref()
                .map_or(if quitada { 0.0 } else { 1.0 }, |a| a.valor(ahora))
        };
        let pildora = self.pildora.as_ref().map(|p| AspectoPildora {
            aparicion: p.valor(ahora),
            cuantos: match modelo.recogidos.len() {
                0 => self.pildora_cuantos,
                n => n,
            },
            rebote: self.pildora_rebote.as_ref().map_or(1.0, |r| r.valor(ahora)),
        });
        AspectoWidget {
            zonas,
            indicadores,
            fantasmas,
            selector,
            selector_fantasma,
            porcentajes: parte(&self.porcentajes, modelo.vista.sin_porcentajes),
            nombre_salida: parte(&self.nombre_salida, modelo.vista.sin_nombre_salida),
            pildora,
        }
    }

    /// Algo sigue moviéndose en `ahora`.
    pub fn en_marcha(&self, ahora: Instant) -> bool {
        self.zonas
            .values()
            .any(|z| z.fondo.en_marcha(ahora) || z.pulsado.en_marcha(ahora))
            || self.indicadores.values().any(|m| m.en_marcha(ahora))
            || self.saliendo.iter().any(|s| s.mov.en_marcha(ahora))
            || self.selector.as_ref().is_some_and(|s| s.en_marcha(ahora))
            || en_marcha(&self.porcentajes, ahora)
            || en_marcha(&self.nombre_salida, ahora)
            || en_marcha(&self.pildora, ahora)
            || en_marcha(&self.pildora_rebote, ahora)
    }

    /// Cuánto falta para que el brillo vuelva a pasar por la Pila de algún Indicador que
    /// carga, si todos están descansando. Mientras pasa, [`Self::en_marcha`] ya pide
    /// fotogramas.
    pub fn proximo_barrido(&self, ahora: Instant) -> Option<Duration> {
        self.indicadores
            .values()
            .filter_map(|m| m.hasta_la_pasada(ahora))
            .min()
    }

    /// Olvida los Indicadores que ya acabaron de irse.
    pub fn limpiar(&mut self, ahora: Instant) {
        self.saliendo.retain(|s| s.mov.aparicion.en_marcha(ahora));
    }
}
