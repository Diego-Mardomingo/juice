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
        cargando: false,
        hace: None,
        texto: String::new(),
    }
}

fn modelo(indicadores: Vec<Indicador>) -> ModeloWidget {
    ModeloWidget {
        selector: None,
        indicadores: ModeloIndicadores::Indicadores(indicadores),
        ..ModeloWidget::default()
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

#[test]
fn al_enchufarlo_el_rayo_entra_con_un_fundido_y_el_brillo_pasa_y_descansa() {
    use juice::movimiento::{BARRIDO, PERIODO_BARRIDO};
    let t0 = Instant::now();
    let mut m = MovimientoWidget::nuevo();
    m.seguir(
        &modelo(vec![indicador("a", 70, false)]),
        Raton::default(),
        t0,
    );
    assert_eq!(m.proximo_barrido(t0), None);

    let t1 = t0 + MS(1000);
    let cargando = modelo(vec![Indicador {
        cargando: true,
        ..indicador("a", 70, false)
    }]);
    m.seguir(&cargando, Raton::default(), t1);
    let carga = |t| m.aspecto(&cargando, t).indicadores[0].carga;
    assert!(carga(t1 + MS(100)).opacidad > 0.0 && carga(t1 + MS(100)).opacidad < 1.0);
    assert_eq!(carga(t1 + MS(300)).opacidad, 1.0);

    // Pasa el brillo, de izquierda a derecha, pidiendo fotogramas.
    let a = carga(t1 + BARRIDO / 4).barrido.unwrap();
    let b = carga(t1 + BARRIDO * 3 / 4).barrido.unwrap();
    assert!(a < b);
    assert!(m.en_marcha(t1 + BARRIDO / 2));

    // Descansa sin pedir fotogramas, y dice cuándo vuelve.
    let descanso = t1 + BARRIDO + MS(100);
    assert_eq!(carga(descanso).barrido, None);
    assert!(!m.en_marcha(descanso));
    assert_eq!(
        m.proximo_barrido(descanso),
        Some(PERIODO_BARRIDO - BARRIDO - MS(100))
    );
    assert!(carga(t1 + PERIODO_BARRIDO + MS(10)).barrido.is_some());
}

#[test]
fn al_desenchufarlo_el_rayo_se_va_y_no_vuelve_el_brillo() {
    let t0 = Instant::now();
    let mut m = MovimientoWidget::nuevo();
    let cargando = modelo(vec![Indicador {
        cargando: true,
        ..indicador("a", 70, false)
    }]);
    m.seguir(&cargando, Raton::default(), t0);
    let sin_cable = modelo(vec![indicador("a", 70, false)]);
    let t1 = t0 + MS(5000);
    m.seguir(&sin_cable, Raton::default(), t1);
    let fin = t1 + MS(300);
    assert_eq!(
        m.aspecto(&sin_cable, fin).indicadores[0].carga.opacidad,
        0.0
    );
    assert_eq!(
        m.aspecto(&sin_cable, fin).indicadores[0].carga.barrido,
        None
    );
    assert!(!m.en_marcha(fin));
    assert_eq!(m.proximo_barrido(fin), None);
}

// ---------- Compactar ----------

use juice::dibujo::{Pintor, Tema};
use juice::nucleo::Vista;
use juice::selector::{ModeloSelector, TipoSalida};

fn salida() -> ModeloSelector {
    ModeloSelector {
        id: "{jbl}".into(),
        tipo: TipoSalida::Cascos,
        nombre: "JBL Quantum 360".into(),
        nombre_corto: "JBL Quantum 360".into(),
        volumen: 80,
        silenciado: false,
        titulo: String::new(),
        texto_volumen: String::new(),
    }
}

fn con_vista(sin_porcentajes: bool, sin_nombre_salida: bool) -> ModeloWidget {
    ModeloWidget {
        selector: Some(salida()),
        vista: Vista {
            sin_porcentajes,
            sin_nombre_salida,
        },
        ..modelo(vec![indicador("a", 80, false), indicador("b", 40, false)])
    }
}

/// Ancho del Widget dibujado con el aspecto de `m` en `t`.
fn ancho_en(p: &Pintor, m: &MovimientoWidget, w: &ModeloWidget, t: Instant) -> u32 {
    p.dibujar_widget_con(w, &m.aspecto(w, t), Tema::Oscuro, 1.0, 48)
        .unwrap()
        .imagen
        .ancho
}

/// Pasa de `antes` a `despues` y comprueba que el ancho va de uno a otro sin saltos ni
/// rebotes: empieza donde estaba, se mueve poco a poco siempre en el mismo sentido y acaba
/// en el de `despues` quieto.
fn transicion_suave(antes: &ModeloWidget, despues: &ModeloWidget) {
    let p = Pintor::nuevo().unwrap();
    let t0 = Instant::now();
    let mut m = MovimientoWidget::nuevo();
    m.seguir(antes, Raton::default(), t0);
    let desde = ancho_en(&p, &m, antes, t0);
    m.seguir(despues, Raton::default(), t0);
    assert!(m.en_marcha(t0));
    let hasta = p.ancho_widget(despues, 1.0).unwrap();
    let anchos: Vec<u32> = (0..=20)
        .map(|i| ancho_en(&p, &m, despues, t0 + MS(i * 20)))
        .collect();
    assert_eq!(anchos[0], desde, "empieza donde estaba: {anchos:?}");
    assert_eq!(*anchos.last().unwrap(), hasta, "{anchos:?}");
    assert!(!m.en_marcha(t0 + MS(400)));
    let crece = hasta >= desde;
    assert!(
        // Un píxel de vaivén por redondeo no se ve.
        anchos.windows(2).all(|par| if crece {
            par[1] + 1 >= par[0]
        } else {
            par[1] <= par[0] + 1
        }),
        "{anchos:?}"
    );
    // Al menos un fotograma intermedio, si hay distancia que recorrer.
    if desde.abs_diff(hasta) > 4 {
        assert!(
            anchos.iter().any(|&a| a != desde && a != hasta),
            "{anchos:?}"
        );
    }
}

#[test]
fn quitar_y_poner_los_porcentajes_es_suave() {
    transicion_suave(&con_vista(false, false), &con_vista(true, false));
    transicion_suave(&con_vista(true, false), &con_vista(false, false));
}

#[test]
fn quitar_y_poner_el_nombre_de_la_salida_es_suave() {
    transicion_suave(&con_vista(false, false), &con_vista(false, true));
    transicion_suave(&con_vista(false, true), &con_vista(false, false));
}

#[test]
fn quitar_y_poner_el_selector_es_suave() {
    let sin = ModeloWidget {
        selector: None,
        ..con_vista(false, false)
    };
    transicion_suave(&con_vista(false, false), &sin);
    transicion_suave(&sin, &con_vista(false, false));
}

#[test]
fn recoger_en_la_pildora_y_devolverlos_es_suave() {
    let todos = con_vista(true, true);
    let recogido = ModeloWidget {
        indicadores: ModeloIndicadores::Indicadores(vec![indicador("a", 80, false)]),
        recogidos: vec![indicador("b", 40, false)],
        ..con_vista(true, true)
    };
    transicion_suave(&todos, &recogido);
    transicion_suave(&recogido, &todos);
}

#[test]
fn la_pildora_da_un_saltito_al_cambiar_el_numero() {
    let t0 = Instant::now();
    let mut m = MovimientoWidget::nuevo();
    let uno = ModeloWidget {
        recogidos: vec![indicador("b", 40, false)],
        ..modelo(vec![indicador("a", 80, false)])
    };
    m.seguir(&uno, Raton::default(), t0);
    let dos = ModeloWidget {
        recogidos: vec![indicador("a", 80, false), indicador("b", 40, false)],
        ..ModeloWidget::default()
    };
    m.seguir(&dos, Raton::default(), t0);
    let a = m.aspecto(&dos, t0).pildora.unwrap();
    assert_eq!((a.aparicion, a.cuantos), (1.0, 2));
    assert!(a.rebote < 1.0);
    assert_eq!(m.aspecto(&dos, t0 + MS(300)).pildora.unwrap().rebote, 1.0);
}

#[test]
fn al_arrancar_compactado_nada_se_anima() {
    let t0 = Instant::now();
    let mut m = MovimientoWidget::nuevo();
    let w = ModeloWidget {
        recogidos: vec![indicador("b", 40, false)],
        ..con_vista(true, true)
    };
    m.seguir(&w, Raton::default(), t0);
    assert!(!m.en_marcha(t0));
    let a = m.aspecto(&w, t0);
    assert_eq!((a.porcentajes, a.nombre_salida), (0.0, 0.0));
    assert_eq!(a.pildora.unwrap().aparicion, 1.0);
}
