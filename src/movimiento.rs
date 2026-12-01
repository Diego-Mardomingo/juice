//! Movimiento del Widget: recuerda cómo se veía la barra y, cada vez que cambia el
//! modelo, el ratón o una pulsación, decide hacia dónde se anima cada cosa (ver
//! **Movimiento** en `design/DESIGN.md`). Lógica pura: dibujar es cosa del Dibujo.
//!
//! - M6 fondo al pasar el ratón; M7 y E6 pulsación.
//! - M8 cambio de Nivel (número que cuenta, relleno y color del Tramo).
//! - M9 conectar y desconectar (atenuado).
//! - M10 Indicadores que aparecen o se van (los que se van siguen pintándose un rato).
//! - M11 Volumen, M12 silencio y M13 cambio de Salida en el Selector.

use std::collections::HashMap;
use std::time::Instant;

use crate::animacion::{Animado, Curva, duracion};
use crate::dibujo::{
    AspectoIndicador, AspectoSelector, AspectoWidget, AspectoZona, IndicadorQueSeVa,
};
use crate::nucleo::{Indicador, ModeloWidget, Tramo, Zona};

/// Lo que se recuerda de un Indicador.
#[derive(Debug, Clone)]
struct MovIndicador {
    nivel: Animado,
    /// Tramo del que viene el color mientras el Nivel cuenta hacia el nuevo.
    tramo_desde: Option<Tramo>,
    atenuado: Animado,
    aparicion: Animado,
}

impl MovIndicador {
    fn quieto(indicador: &Indicador) -> Self {
        Self {
            nivel: Animado::quieto(f32::from(indicador.nivel)),
            tramo_desde: None,
            atenuado: Animado::quieto(atenuado(indicador)),
            aparicion: Animado::quieto(1.0),
        }
    }

    fn en_marcha(&self, ahora: Instant) -> bool {
        self.nivel.en_marcha(ahora)
            || self.atenuado.en_marcha(ahora)
            || self.aparicion.en_marcha(ahora)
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
    }
}

fn atenuado(indicador: &Indicador) -> f32 {
    if indicador.atenuado { 1.0 } else { 0.0 }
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
    })
}

/// Cuántas zonas tiene el modelo.
fn cuantas_zonas(modelo: &ModeloWidget) -> usize {
    (0..).take_while(|&i| modelo.zona(i).is_some()).count()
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

    fn seguir_selector(&mut self, modelo: &ModeloWidget, ahora: Instant) {
        let Some(s) = &modelo.selector else {
            self.selector = None;
            return;
        };
        let silencio = if s.silenciado { 1.0 } else { 0.0 };
        let Some(m) = &mut self.selector else {
            self.selector = Some(MovSelector {
                id: s.id.clone(),
                silenciado: s.silenciado,
                fraccion: Animado::quieto(s.fraccion()),
                silencio: Animado::quieto(silencio),
                nombre: Animado::quieto(1.0),
                rebote: Animado::quieto(1.0),
            });
            return;
        };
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
        let selector = modelo.selector.as_ref().map(|s| match &self.selector {
            Some(m) => AspectoSelector {
                fraccion: m.fraccion.valor(ahora),
                silencio: m.silencio.valor(ahora),
                nombre: m.nombre.valor(ahora),
                rebote: m.rebote.valor(ahora),
            },
            None => AspectoSelector::de(s),
        });
        AspectoWidget {
            zonas,
            indicadores,
            fantasmas,
            selector,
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
    }

    /// Olvida los Indicadores que ya acabaron de irse.
    pub fn limpiar(&mut self, ahora: Instant) {
        self.saliendo.retain(|s| s.mov.aparicion.en_marcha(ahora));
    }
}
