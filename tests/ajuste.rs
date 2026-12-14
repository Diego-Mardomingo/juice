//! Costura 1 y 3 — Ajuste automático y vistas compactas: qué se quita cuando el Widget no
//! cabe entre las apps y la bandeja, en qué orden, y cómo se dibuja (sin porcentajes, sin
//! nombre de la Salida y con la píldora «+N»).
//!
//! Instantáneas en `tests/referencias/`; para regenerarlas a propósito:
//! `JUICE_REGENERAR=1 cargo test --test ajuste`.

mod comun;

use comun::comprobar_instantanea;
use juice::apps::espacio_libre;
use juice::dibujo::{Ficha, Pintor, Tema};
use juice::nucleo::{
    Indicador, Lectura, ModeloIndicadores, ModeloWidget, TipoDispositivo, Tramo, Vista, Zona,
    ajustar, componer,
};
use juice::preferencias::Preferencias;
use juice::selector::{ModeloSelector, TipoSalida};

fn indicador(id: &str, nombre: &str, nivel: u8, atenuado: bool) -> Indicador {
    Indicador {
        id: id.into(),
        nombre: nombre.into(),
        tipo: TipoDispositivo::Mando,
        nivel,
        tramo: Tramo::de(nivel),
        atenuado,
        cargando: false,
        hace: None,
        texto: String::new(),
    }
}

fn selector() -> ModeloSelector {
    ModeloSelector {
        id: "{jbl}".into(),
        tipo: TipoSalida::Cascos,
        nombre: "JBL Quantum 360".into(),
        nombre_corto: "JBL Quantum 360".into(),
        volumen: 80,
        silenciado: false,
        titulo: "Salida de audio · JBL Quantum 360".into(),
        texto_volumen: "80\u{202F}%".into(),
    }
}

/// Selector y cinco Indicadores; el tercero, un Fijado desconectado.
fn completo() -> ModeloWidget {
    ModeloWidget {
        selector: Some(selector()),
        indicadores: ModeloIndicadores::Indicadores(vec![
            indicador("vxe:1", "Ratón", 70, false),
            indicador("jbl:1", "Cascos", 35, false),
            indicador("bt:1", "Pixel Buds", 60, true),
            indicador("bt:2", "Xbox", 74, false),
            indicador("ps4:1", "PS4", 75, false),
        ]),
        ..ModeloWidget::default()
    }
}

fn ids(modelo: &ModeloWidget) -> Vec<&str> {
    modelo
        .lista_indicadores()
        .iter()
        .map(|i| i.id.as_str())
        .collect()
}

fn ids_recogidos(modelo: &ModeloWidget) -> Vec<&str> {
    modelo.recogidos.iter().map(|i| i.id.as_str()).collect()
}

/// Ajusta contando los pasos: `cabe` deja pasar el modelo al llegar al paso `n` (0 = tal
/// cual).
fn ajustado_en_el_paso(n: usize) -> (ModeloWidget, usize) {
    let mut intentos = 0;
    let modelo = ajustar(completo(), |_| {
        intentos += 1;
        intentos > n
    });
    (modelo, intentos - 1)
}

#[test]
fn si_cabe_no_se_toca_nada() {
    let (modelo, pasos) = ajustado_en_el_paso(0);
    assert_eq!(pasos, 0);
    assert_eq!(modelo, completo());
}

#[test]
fn lo_primero_que_se_va_son_los_porcentajes() {
    let (modelo, _) = ajustado_en_el_paso(1);
    assert_eq!(
        modelo.vista,
        Vista {
            sin_porcentajes: true,
            sin_nombre_salida: false
        }
    );
    assert_eq!(ids(&modelo).len(), 5);
}

#[test]
fn despues_se_van_los_fijados_desconectados() {
    let (modelo, _) = ajustado_en_el_paso(2);
    assert!(modelo.vista.sin_porcentajes);
    assert!(!modelo.vista.sin_nombre_salida);
    assert_eq!(ids(&modelo), ["vxe:1", "jbl:1", "bt:2", "ps4:1"]);
}

#[test]
fn despues_se_va_el_nombre_de_la_salida() {
    let (modelo, _) = ajustado_en_el_paso(3);
    assert_eq!(
        modelo.vista,
        Vista {
            sin_porcentajes: true,
            sin_nombre_salida: true
        }
    );
    assert_eq!(ids(&modelo).len(), 4);
    assert!(modelo.recogidos.is_empty());
}

#[test]
fn por_ultimo_los_ultimos_se_recogen_de_uno_en_uno_en_la_pildora() {
    let (modelo, _) = ajustado_en_el_paso(4);
    assert_eq!(ids(&modelo), ["vxe:1", "jbl:1", "bt:2"]);
    assert_eq!(ids_recogidos(&modelo), ["ps4:1"]);
    let (modelo, _) = ajustado_en_el_paso(5);
    assert_eq!(ids(&modelo), ["vxe:1", "jbl:1"]);
    assert_eq!(ids_recogidos(&modelo), ["bt:2", "ps4:1"]);
}

#[test]
fn si_ni_recogiendolos_todos_cabe_quedan_todos_en_la_pildora() {
    let modelo = ajustar(completo(), |_| false);
    assert!(ids(&modelo).is_empty());
    assert_eq!(ids_recogidos(&modelo), ["vxe:1", "jbl:1", "bt:2", "ps4:1"]);
    assert!(!modelo.muestra_jarra());
    assert!(matches!(modelo.zona(1), Some(Zona::Recogidos(r)) if r.len() == 4));
}

#[test]
fn un_paso_que_no_cambia_nada_no_cuenta() {
    // Sin Selector ni Fijados desconectados: tras quitar los porcentajes se pasa a recoger.
    let base = ModeloWidget {
        indicadores: ModeloIndicadores::Indicadores(vec![
            indicador("a", "A", 50, false),
            indicador("b", "B", 50, false),
        ]),
        ..ModeloWidget::default()
    };
    let mut vistos = Vec::new();
    ajustar(base, |m| {
        vistos.push((m.vista, m.recogidos.len()));
        false
    });
    let sin = Vista {
        sin_porcentajes: true,
        sin_nombre_salida: false,
    };
    assert_eq!(
        vistos,
        [(Vista::default(), 0), (sin, 0), (sin, 1), (sin, 2)]
    );
}

#[test]
fn la_pildora_es_la_ultima_zona() {
    let (modelo, _) = ajustado_en_el_paso(5);
    // Selector, dos Indicadores y la píldora.
    assert_eq!(modelo.cuantas_zonas(), 4);
    assert!(matches!(modelo.zona(0), Some(Zona::Selector(_))));
    assert!(matches!(modelo.zona(2), Some(Zona::Indicador(i)) if i.id == "jbl:1"));
    assert!(matches!(modelo.zona(3), Some(Zona::Recogidos(r)) if r.len() == 2));
    assert_eq!(modelo.zona(4), None);
    assert_eq!(modelo.indicador("ps4:1").map(|i| i.nivel), Some(75));
}

#[test]
fn quitar_los_fijados_desconectados_en_opciones_los_saca_del_widget() {
    let lectura = Lectura {
        id: "bt:9".into(),
        nombre: "Pixel Buds".into(),
        tipo: TipoDispositivo::Cascos,
        nivel: 60,
        conectado: true,
        dormido: false,
        cargando: false,
        bateria: None,
    };
    let mut preferencias = Preferencias::default();
    juice::nucleo::recordar_lecturas(&mut preferencias, std::slice::from_ref(&lectura), 0);
    preferencias.dispositivos.get_mut("bt:9").unwrap().fijado = true;
    let desconectado = componer(&[], &preferencias, 60);
    assert!(matches!(desconectado, ModeloIndicadores::Indicadores(ref l) if l.len() == 1));
    preferencias.fijados_desconectados_ocultos = true;
    assert_eq!(componer(&[], &preferencias, 60), ModeloIndicadores::Jarra);
    // Conectado se sigue viendo.
    let conectado = componer(&[lectura], &preferencias, 60);
    assert!(matches!(conectado, ModeloIndicadores::Indicadores(ref l) if l.len() == 1));
}

#[test]
fn el_espacio_libre_deja_un_hueco_tras_las_apps() {
    assert_eq!(espacio_libre(1500, 900, 1.0), 592);
    assert_eq!(espacio_libre(1500, 900, 1.5), 588);
    assert_eq!(espacio_libre(900, 950, 1.0), 0);
}

// ---------- Dibujo ----------

fn pintor() -> Pintor {
    Pintor::nuevo().expect("crear el Pintor")
}

fn ancho(p: &Pintor, modelo: &ModeloWidget, escala: f32) -> u32 {
    p.dibujar_widget(modelo, Tema::Oscuro, escala, (48.0 * escala) as u32, None)
        .unwrap()
        .imagen
        .ancho
}

#[test]
fn medir_da_el_mismo_ancho_que_dibujar() {
    let p = pintor();
    for n in 0..=6 {
        let (modelo, _) = ajustado_en_el_paso(n);
        for escala in [1.0, 1.25, 1.5] {
            assert_eq!(
                p.ancho_widget(&modelo, escala).unwrap(),
                ancho(&p, &modelo, escala),
                "paso {n}, escala {escala}"
            );
        }
    }
}

#[test]
fn cada_paso_ocupa_menos_que_el_anterior() {
    let p = pintor();
    let anchos: Vec<u32> = (0..=6)
        .map(|n| ancho(&p, &ajustado_en_el_paso(n).0, 1.0))
        .collect();
    for par in anchos.windows(2) {
        assert!(par[1] < par[0], "{anchos:?}");
    }
}

#[test]
fn las_zonas_del_dibujo_cubren_la_pildora() {
    let p = pintor();
    let (modelo, _) = ajustado_en_el_paso(5);
    let d = p
        .dibujar_widget(&modelo, Tema::Oscuro, 1.0, 48, None)
        .unwrap();
    assert_eq!(d.zonas.len(), modelo.cuantas_zonas());
    assert_eq!(d.zonas.last().unwrap().end, d.imagen.ancho);
}

#[test]
fn instantaneas_de_los_pasos_del_ajuste() {
    let p = pintor();
    for (tema, nombre_tema) in [(Tema::Claro, "claro"), (Tema::Oscuro, "oscuro")] {
        for (escala, nombre_escala) in [(1.0, "100"), (1.5, "150")] {
            for n in [1, 3, 5] {
                let (modelo, _) = ajustado_en_el_paso(n);
                let img = p
                    .dibujar_widget(&modelo, tema, escala, (48.0 * escala) as u32, None)
                    .unwrap()
                    .imagen;
                comprobar_instantanea(&format!("ajuste-{n}-{nombre_tema}-{nombre_escala}"), &img);
            }
        }
    }
}

#[test]
fn instantaneas_de_la_ficha_de_los_recogidos() {
    let p = pintor();
    let (modelo, _) = ajustado_en_el_paso(5);
    for (tema, nombre_tema) in [(Tema::Claro, "claro"), (Tema::Oscuro, "oscuro")] {
        let img = p
            .dibujar_ficha(&Ficha::Recogidos(&modelo.recogidos), tema, 1.5)
            .unwrap()
            .imagen;
        comprobar_instantanea(&format!("ficha-recogidos-{nombre_tema}-150"), &img);
    }
}

// ---------- Mandos de Xbox y de PlayStation ----------

#[test]
fn un_mando_se_reconoce_por_su_nombre() {
    let mando = TipoDispositivo::Mando;
    assert_eq!(
        mando.precisar_mando("Xbox Wireless Controller"),
        TipoDispositivo::MandoXbox
    );
    assert_eq!(
        mando.precisar_mando("DualSense Wireless Controller"),
        TipoDispositivo::MandoPs
    );
    assert_eq!(
        mando.precisar_mando("Mando de PS4"),
        TipoDispositivo::MandoPs
    );
    assert_eq!(mando.precisar_mando("8BitDo Pro 2"), TipoDispositivo::Mando);
    // Otros tipos no cambian aunque el nombre lo diga.
    assert_eq!(
        TipoDispositivo::Cascos.precisar_mando("Xbox Wireless Headset"),
        TipoDispositivo::Cascos
    );
}

#[test]
fn instantaneas_de_los_mandos() {
    let p = pintor();
    let mando = |id: &str, tipo, nivel| Indicador {
        tipo,
        ..indicador(id, id, nivel, false)
    };
    let modelo = ModeloWidget {
        indicadores: ModeloIndicadores::Indicadores(vec![
            mando("xbox", TipoDispositivo::MandoXbox, 74),
            mando("ps", TipoDispositivo::MandoPs, 75),
            mando("otro", TipoDispositivo::Mando, 50),
        ]),
        ..ModeloWidget::default()
    };
    for (tema, nombre_tema) in [(Tema::Claro, "claro"), (Tema::Oscuro, "oscuro")] {
        for (escala, nombre_escala) in [(1.0, "100"), (1.5, "150")] {
            let img = p
                .dibujar_widget(&modelo, tema, escala, (48.0 * escala) as u32, None)
                .unwrap()
                .imagen;
            comprobar_instantanea(&format!("mandos-{nombre_tema}-{nombre_escala}"), &img);
        }
    }
}
