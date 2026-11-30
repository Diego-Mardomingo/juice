//! Costura 1 — Núcleo: lecturas → modelo del Widget.

use juice::nucleo::{ModeloWidget, componer};

#[test]
fn sin_lecturas_el_widget_muestra_la_jarra() {
    assert_eq!(componer(&[]), ModeloWidget::Jarra);
}
