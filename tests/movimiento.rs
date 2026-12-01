//! Movimiento del Widget: hacia dónde se anima cada cosa.

use std::time::{Duration, Instant};

use juice::movimiento::{MovimientoWidget, Raton};
use juice::nucleo::{Indicador, ModeloIndicadores, ModeloWidget, TipoDispositivo, Tramo};

const MS: fn(u64) -> Duration = Duration::from_millis;

fn indicador(id: &str, nivel: u8, atenuado: bool) -> Indicador {
    Indicador {
        id: id.into(),
        nombre: id.into(),
        tipo: TipoDispositivo::Cascos,
        nivel,
        tramo: Tramo::de(nivel),
        atenuado,
        hace: None,
        texto: String::new(),
    }
}

fn modelo(indicadores: Vec<Indicador>) -> ModeloWidget {
    ModeloWidget {
        selector: None,
        indicadores: ModeloIndicadores::Indicadores(indicadores),
    }
}

#[test]
fn al_arrancar_nada_se_anima() {
    let t0 = Instant::now();
    let mut m = MovimientoWidget::nuevo();
    let w = modelo(vec![indicador("a", 80, false)]);
    m.seguir(&w, Raton::default(), t0);
    assert!(!m.en_marcha(t0));
    let a = m.aspecto(&w, t0);
    assert_eq!(a.indicadores[0].aparicion, 1.0);
    assert_eq!(a.indicadores[0].nivel, 80.0);
}

#[test]
fn un_indicador_nuevo_aparece_poco_a_poco() {
    let t0 = Instant::now();
    let mut m = MovimientoWidget::nuevo();
    m.seguir(
        &modelo(vec![indicador("a", 80, false)]),
        Raton::default(),
        t0,
    );
    let w = modelo(vec![indicador("a", 80, false), indicador("b", 50, false)]);
    m.seguir(&w, Raton::default(), t0);
    assert!(m.en_marcha(t0));
    assert_eq!(m.aspecto(&w, t0).indicadores[1].aparicion, 0.0);
    let medio = m.aspecto(&w, t0 + MS(130)).indicadores[1].aparicion;
    assert!(medio > 0.0 && medio < 1.0, "{medio}");
    assert_eq!(m.aspecto(&w, t0 + MS(300)).indicadores[1].aparicion, 1.0);
    assert!(!m.en_marcha(t0 + MS(300)));
}

#[test]
fn uno_que_se_va_se_sigue_pintando_en_su_sitio_hasta_desaparecer() {
    let t0 = Instant::now();
    let mut m = MovimientoWidget::nuevo();
    let antes = modelo(vec![
        indicador("a", 80, false),
        indicador("b", 50, false),
        indicador("c", 30, false),
    ]);
    m.seguir(&antes, Raton::default(), t0);
    let despues = modelo(vec![indicador("a", 80, false), indicador("c", 30, false)]);
    m.seguir(&despues, Raton::default(), t0);
    let a = m.aspecto(&despues, t0 + MS(50));
    assert_eq!(a.fantasmas.len(), 1);
    assert_eq!(a.fantasmas[0].indicador.id, "b");
    // Entre "a" y "c": antes del segundo de la lista nueva.
    assert_eq!(a.fantasmas[0].antes_de, 1);
    assert!(a.fantasmas[0].aspecto.aparicion < 1.0);
    m.limpiar(t0 + MS(300));
    assert!(m.aspecto(&despues, t0 + MS(300)).fantasmas.is_empty());
}

#[test]
fn el_nivel_cuenta_hacia_el_nuevo_y_el_color_se_funde_de_tramo() {
    let t0 = Instant::now();
    let mut m = MovimientoWidget::nuevo();
    m.seguir(
        &modelo(vec![indicador("a", 92, false)]),
        Raton::default(),
        t0,
    );
    let w = modelo(vec![indicador("a", 47, false)]);
    m.seguir(&w, Raton::default(), t0);
    let medio = m.aspecto(&w, t0 + MS(325)).indicadores[0];
    assert!(medio.nivel < 92.0 && medio.nivel > 47.0, "{}", medio.nivel);
    let (desde, progreso) = medio.color_desde.expect("fundiendo el color");
    assert_eq!(desde, Tramo::Esmeralda);
    assert!(progreso > 0.0 && progreso < 1.0);
    let fin = m.aspecto(&w, t0 + MS(700)).indicadores[0];
    assert_eq!(fin.nivel, 47.0);
    assert_eq!(fin.color_desde, None);
}

#[test]
fn desconectarse_atenua_con_un_fundido() {
    let t0 = Instant::now();
    let mut m = MovimientoWidget::nuevo();
    m.seguir(
        &modelo(vec![indicador("a", 60, false)]),
        Raton::default(),
        t0,
    );
    let w = modelo(vec![indicador("a", 60, true)]);
    m.seguir(&w, Raton::default(), t0);
    let medio = m.aspecto(&w, t0 + MS(150)).indicadores[0].atenuado;
    assert!(medio > 0.0 && medio < 1.0);
    assert_eq!(m.aspecto(&w, t0 + MS(400)).indicadores[0].atenuado, 1.0);
}

#[test]
fn el_fondo_aparece_rapido_y_se_va_despacio() {
    let t0 = Instant::now();
    let mut m = MovimientoWidget::nuevo();
    let w = modelo(vec![indicador("a", 60, false)]);
    m.seguir(&w, Raton::default(), t0);
    let encima = Raton {
        encima: Some(0),
        ..Raton::default()
    };
    m.seguir(&w, encima, t0);
    assert_eq!(m.aspecto(&w, t0 + MS(120)).zonas[0].fondo, 1.0);
    let t1 = t0 + MS(500);
    m.seguir(&w, Raton::default(), t1);
    let saliendo = m.aspecto(&w, t1 + MS(120)).zonas[0].fondo;
    assert!(saliendo > 0.0, "a los 120 ms aún se ve: {saliendo}");
    assert_eq!(m.aspecto(&w, t1 + MS(220)).zonas[0].fondo, 0.0);
}

#[test]
fn pulsar_hunde_la_zona() {
    let t0 = Instant::now();
    let mut m = MovimientoWidget::nuevo();
    let w = modelo(vec![indicador("a", 60, false)]);
    m.seguir(&w, Raton::default(), t0);
    let pulsada = Raton {
        encima: Some(0),
        pulsada: Some(0),
        ..Raton::default()
    };
    m.seguir(&w, pulsada, t0);
    assert_eq!(m.aspecto(&w, t0 + MS(80)).zonas[0].pulsado, 1.0);
}
