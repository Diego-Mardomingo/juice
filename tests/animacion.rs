use std::time::{Duration, Instant};

use juice::animacion::{Animado, Curva};

const MS: fn(u64) -> Duration = Duration::from_millis;

fn cerca(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

#[test]
fn las_curvas_empiezan_en_cero_y_acaban_en_uno() {
    for curva in [
        Curva::Lineal,
        Curva::SalidaSuave,
        Curva::EntradaSuave,
        Curva::SuaveAmbos,
    ] {
        assert!(cerca(curva.aplicar(0.0), 0.0), "{curva:?}");
        assert!(cerca(curva.aplicar(1.0), 1.0), "{curva:?}");
        assert!(cerca(curva.aplicar(-1.0), 0.0), "{curva:?}");
        assert!(cerca(curva.aplicar(2.0), 1.0), "{curva:?}");
    }
}

#[test]
fn las_curvas_nunca_retroceden() {
    for curva in [Curva::SalidaSuave, Curva::EntradaSuave, Curva::SuaveAmbos] {
        let mut anterior = 0.0;
        for i in 1..=100 {
            let v = curva.aplicar(i as f32 / 100.0);
            assert!(v + 1e-4 >= anterior, "{curva:?} retrocede en {i}");
            anterior = v;
        }
    }
}

#[test]
fn cada_curva_tiene_su_forma() {
    // La salida suave va muy adelantada a mitad de camino; la entrada suave, retrasada;
    // la suave en los dos extremos pasa por la mitad.
    assert!(Curva::SalidaSuave.aplicar(0.5) > 0.8);
    assert!(Curva::EntradaSuave.aplicar(0.5) < 0.35);
    assert!(cerca(Curva::SuaveAmbos.aplicar(0.5), 0.5));
    assert!(Curva::SuaveAmbos.aplicar(0.1) < 0.05);
}

#[test]
fn un_valor_quieto_no_se_mueve() {
    let v = Animado::quieto(3.0);
    let t = Instant::now();
    assert_eq!(v.valor(t), 3.0);
    assert!(!v.en_marcha(t));
}

#[test]
fn va_de_un_valor_a_otro_en_su_tiempo() {
    let t0 = Instant::now();
    let mut v = Animado::quieto(0.0);
    v.ir_a(100.0, t0, MS(200), Curva::Lineal);
    assert_eq!(v.valor(t0), 0.0);
    assert!(cerca(v.valor(t0 + MS(100)), 50.0));
    assert!(v.en_marcha(t0 + MS(199)));
    assert_eq!(v.valor(t0 + MS(200)), 100.0);
    assert!(!v.en_marcha(t0 + MS(200)));
    assert_eq!(v.valor(t0 + MS(5000)), 100.0);
}

#[test]
fn cambiar_de_destino_a_mitad_sigue_desde_donde_iba() {
    let t0 = Instant::now();
    let mut v = Animado::quieto(0.0);
    v.ir_a(100.0, t0, MS(200), Curva::Lineal);
    let mitad = t0 + MS(100);
    v.ir_a(0.0, mitad, MS(200), Curva::Lineal);
    assert!(cerca(v.valor(mitad), 50.0), "sin salto al cambiar");
    assert!(cerca(v.valor(mitad + MS(100)), 25.0));
    assert_eq!(v.valor(mitad + MS(200)), 0.0);
}

#[test]
fn pedir_el_mismo_destino_no_reinicia() {
    let t0 = Instant::now();
    let mut v = Animado::quieto(0.0);
    v.ir_a(100.0, t0, MS(200), Curva::Lineal);
    v.ir_a(100.0, t0 + MS(150), MS(200), Curva::Lineal);
    assert_eq!(v.valor(t0 + MS(200)), 100.0);
}

#[test]
fn sin_duracion_salta_al_final() {
    let t0 = Instant::now();
    let mut v = Animado::quieto(0.0);
    v.ir_a(1.0, t0, Duration::ZERO, Curva::SalidaSuave);
    assert_eq!(v.valor(t0), 1.0);
    assert!(!v.en_marcha(t0));
}

#[test]
fn saltar_corta_la_animacion() {
    let t0 = Instant::now();
    let mut v = Animado::quieto(0.0);
    v.ir_a(10.0, t0, MS(200), Curva::Lineal);
    v.saltar(4.0);
    assert_eq!(v.valor(t0 + MS(50)), 4.0);
    assert_eq!(v.destino(), 4.0);
}
