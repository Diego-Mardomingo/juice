//! Costura 5 — Modelo del Selector (Núcleo): Salida de audio actual, Volumen y desplegable.

use juice::nucleo::{Indicador, ModeloIndicadores, ModeloWidget, TipoDispositivo, Tramo, Zona};
use juice::preferencias::Preferencias;
use juice::selector::{
    EntradaSalida, InstantaneaAudio, ModeloSelector, SalidaAudio, TipoSalida, componer_selector,
    deducir_tipos, desplegable, entradas, mostrar_salida, nombre_corto, ocultar_salida,
    volumen_con_rueda, volumen_en,
};

#[test]
fn el_nombre_corto_es_el_de_la_interfaz_entre_parentesis() {
    assert_eq!(nombre_corto("Auriculares (Pixel Buds)"), "Pixel Buds");
    assert_eq!(nombre_corto("Auriculares (1MORE SonoFlow)"), "1MORE SonoF…");
}

#[test]
fn sin_parentesis_el_nombre_corto_es_el_nombre_entero() {
    assert_eq!(nombre_corto("Altavoces"), "Altavoces");
}

#[test]
fn con_un_controlador_generico_el_nombre_corto_es_la_descripcion() {
    let casos = [
        ("Altavoces (Realtek(R) Audio)", "Altavoces"),
        ("Altavoces (2- High Definition Audio Device)", "Altavoces"),
        (
            "MAG 273Q X24 (NVIDIA High Definition Audio)",
            "MAG 273Q X24",
        ),
        ("Monitor (AMD HD Audio)", "Monitor"),
        ("Altavoces (Intel(R) Display Audio)", "Altavoces"),
        ("Auriculares (USB Audio Device)", "Auriculares"),
    ];
    for (nombre, corto) in casos {
        assert_eq!(nombre_corto(nombre), corto, "{nombre}");
    }
}

#[test]
fn el_nombre_corto_se_recorta_a_12_caracteres_con_puntos_suspensivos() {
    assert_eq!(nombre_corto("Auriculares (123456789012)"), "123456789012");
    assert_eq!(nombre_corto("Auriculares (1234567890123)"), "12345678901…");
    // Sin espacio colgando antes de los puntos.
    assert_eq!(
        nombre_corto("Auriculares (Logitech G Pro X)"),
        "Logitech G…"
    );
    // Cuenta caracteres, no bytes.
    assert_eq!(
        nombre_corto("Auriculares (Cascos ágiles ñandú)"),
        "Cascos ágil…"
    );
}

// ---------- Tipo de Salida ----------

#[test]
fn el_tipo_de_salida_sale_del_factor_de_forma_del_endpoint() {
    // Valores de EndpointFormFactor (mmdeviceapi.h).
    let casos = [
        (0, TipoSalida::Generico),    // RemoteNetworkDevice
        (1, TipoSalida::Altavoz),     // Speakers
        (2, TipoSalida::Generico),    // LineLevel
        (3, TipoSalida::Cascos),      // Headphones
        (5, TipoSalida::CascosMicro), // Headset
        (8, TipoSalida::Generico),    // SPDIF
        (9, TipoSalida::Monitor),     // DigitalAudioDisplayDevice (HDMI, DisplayPort)
        (10, TipoSalida::Generico),   // UnknownFormFactor
        (99, TipoSalida::Generico),
    ];
    for (forma, tipo) in casos {
        assert_eq!(TipoSalida::de_forma(forma), tipo, "forma {forma}");
    }
}

// ---------- Modelo del Selector ----------

fn salida(id: &str, nombre: &str, tipo: TipoSalida) -> SalidaAudio {
    SalidaAudio {
        id: id.into(),
        nombre: nombre.into(),
        tipo,
        aparato: None,
    }
}

/// Altavoces, monitor y cascos, con los cascos como actuales.
fn audio(volumen: u8, silenciado: bool) -> InstantaneaAudio {
    InstantaneaAudio {
        salidas: vec![
            salida(
                "{altavoces}",
                "Altavoces (Realtek(R) Audio)",
                TipoSalida::Altavoz,
            ),
            salida(
                "{monitor}",
                "MAG 273Q X24 (NVIDIA High Definition Audio)",
                TipoSalida::Monitor,
            ),
            salida("{cascos}", "Auriculares (Pixel Buds)", TipoSalida::Cascos),
        ],
        actual: Some("{cascos}".into()),
        volumen,
        silenciado,
    }
}

fn selector(audio: &InstantaneaAudio) -> ModeloSelector {
    componer_selector(Some(audio), &Preferencias::default()).expect("sin Selector")
}

#[test]
fn el_selector_muestra_la_salida_actual() {
    let s = selector(&audio(40, false));
    assert_eq!(s.id, "{cascos}");
    assert_eq!(s.tipo, TipoSalida::Cascos);
    assert_eq!(s.nombre, "Auriculares (Pixel Buds)");
    assert_eq!(s.nombre_corto, "Pixel Buds");
    assert_eq!(s.volumen, 40);
    assert!(!s.silenciado);
}

#[test]
fn la_linea_de_volumen_se_llena_con_el_volumen() {
    assert_eq!(selector(&audio(0, false)).fraccion(), 0.0);
    assert_eq!(selector(&audio(15, false)).fraccion(), 0.15);
    assert_eq!(selector(&audio(100, false)).fraccion(), 1.0);
}

#[test]
fn silenciado_la_linea_queda_vacia() {
    let s = selector(&audio(60, true));
    assert!(s.silenciado);
    assert_eq!(s.fraccion(), 0.0);
}

#[test]
fn la_ficha_dice_salida_de_audio_el_nombre_completo_y_el_volumen() {
    let s = selector(&audio(40, false));
    assert_eq!(s.titulo, "Salida de audio · Auriculares (Pixel Buds)");
    assert_eq!(s.texto_volumen, "40 %");
    assert_eq!(selector(&audio(40, true)).texto_volumen, "Silenciado");
}

#[test]
fn el_selector_no_se_ve_si_el_usuario_lo_oculta() {
    let preferencias = Preferencias {
        selector_oculto: true,
        ..Preferencias::default()
    };
    assert_eq!(
        componer_selector(Some(&audio(40, false)), &preferencias),
        None
    );
}

#[test]
fn el_selector_no_se_ve_sin_salidas_activas() {
    let sin_salidas = InstantaneaAudio {
        salidas: vec![],
        actual: None,
        volumen: 0,
        silenciado: false,
    };
    let p = Preferencias::default();
    assert_eq!(componer_selector(Some(&sin_salidas), &p), None);
    // Ni si no se ha podido leer el audio.
    assert_eq!(componer_selector(None, &p), None);
    // Ni si la actual no está entre las activas.
    let mut huerfana = audio(40, false);
    huerfana.actual = Some("{otra}".into());
    assert_eq!(componer_selector(Some(&huerfana), &p), None);
}

// ---------- Rueda y deslizador ----------

#[test]
fn cada_paso_de_rueda_cambia_el_volumen_de_2_en_2() {
    assert_eq!(volumen_con_rueda(40, 1), 42);
    assert_eq!(volumen_con_rueda(40, -1), 38);
    assert_eq!(volumen_con_rueda(40, 3), 46);
}

#[test]
fn la_rueda_no_pasa_de_0_ni_de_100() {
    assert_eq!(volumen_con_rueda(99, 1), 100);
    assert_eq!(volumen_con_rueda(100, 5), 100);
    assert_eq!(volumen_con_rueda(1, -1), 0);
    assert_eq!(volumen_con_rueda(0, -40), 0);
}

#[test]
fn el_deslizador_vale_lo_que_marca_el_raton_sobre_la_pista() {
    let pista = 100..300;
    assert_eq!(volumen_en(100, pista.clone()), 0);
    assert_eq!(volumen_en(200, pista.clone()), 50);
    assert_eq!(volumen_en(130, pista.clone()), 15);
    assert_eq!(volumen_en(300, pista.clone()), 100);
    // Fuera de la pista (arrastrando), se queda en el extremo.
    assert_eq!(volumen_en(20, pista.clone()), 0);
    assert_eq!(volumen_en(900, pista.clone()), 100);
    // Una pista sin ancho no divide por cero.
    assert_eq!(volumen_en(5, 5..5), 0);
}

// ---------- Desplegable ----------

#[test]
fn el_desplegable_lista_todas_las_salidas_por_nombre_con_la_actual_marcada() {
    assert_eq!(
        entradas(&audio(40, false)),
        [
            EntradaSalida {
                id: "{altavoces}".into(),
                nombre: "Altavoces (Realtek(R) Audio)".into(),
                tipo: TipoSalida::Altavoz,
                actual: false,
            },
            EntradaSalida {
                id: "{cascos}".into(),
                nombre: "Auriculares (Pixel Buds)".into(),
                tipo: TipoSalida::Cascos,
                actual: true,
            },
            EntradaSalida {
                id: "{monitor}".into(),
                nombre: "MAG 273Q X24 (NVIDIA High Definition Audio)".into(),
                tipo: TipoSalida::Monitor,
                actual: false,
            },
        ]
    );
}

#[test]
fn el_orden_del_desplegable_no_depende_del_orden_de_windows_ni_de_la_actual() {
    let mut a = audio(40, false);
    let antes = entradas(&a);
    a.salidas.reverse();
    a.actual = Some("{monitor}".into());
    let despues = entradas(&a);
    let ids = |e: &[EntradaSalida]| e.iter().map(|e| e.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&antes), ids(&despues));
    let marcadas: Vec<&str> = despues
        .iter()
        .filter(|e| e.actual)
        .map(|e| e.id.as_str())
        .collect();
    assert_eq!(marcadas, ["{monitor}"]);
}

// ---------- Selector, Indicadores y jarra ----------

fn indicador() -> Indicador {
    Indicador {
        id: "vxe:1".into(),
        nombre: "Ratón VXE".into(),
        tipo: TipoDispositivo::Raton,
        nivel: 80,
        tramo: Tramo::Esmeralda,
        atenuado: false,
        hace: None,
        texto: "Ratón VXE · 80 %".into(),
    }
}

fn barra(selector: Option<ModeloSelector>, indicadores: ModeloIndicadores) -> ModeloWidget {
    ModeloWidget {
        selector,
        indicadores,
    }
}

#[test]
fn la_jarra_solo_aparece_sin_indicadores_ni_selector() {
    let s = selector(&audio(40, false));
    let con_uno = || ModeloIndicadores::Indicadores(vec![indicador()]);
    assert!(barra(None, ModeloIndicadores::Jarra).muestra_jarra());
    assert!(!barra(Some(s.clone()), ModeloIndicadores::Jarra).muestra_jarra());
    assert!(!barra(None, con_uno()).muestra_jarra());
    assert!(!barra(Some(s), con_uno()).muestra_jarra());
}

#[test]
fn las_zonas_van_de_izquierda_a_derecha_selector_e_indicadores() {
    let s = selector(&audio(40, false));
    let i = indicador();
    let con_uno = || ModeloIndicadores::Indicadores(vec![i.clone()]);

    let ambos = barra(Some(s.clone()), con_uno());
    assert_eq!(ambos.zona(0), Some(Zona::Selector(&s)));
    assert_eq!(ambos.zona(1), Some(Zona::Indicador(&i)));
    assert_eq!(ambos.zona(2), None);

    let solo_selector = barra(Some(s.clone()), ModeloIndicadores::Jarra);
    assert_eq!(solo_selector.zona(0), Some(Zona::Selector(&s)));
    assert_eq!(solo_selector.zona(1), None);

    let jarra = barra(None, ModeloIndicadores::Jarra);
    assert_eq!(jarra.zona(0), Some(Zona::Jarra));
    assert_eq!(jarra.zona(1), None);

    let solo_indicadores = barra(None, con_uno());
    assert_eq!(solo_indicadores.zona(0), Some(Zona::Indicador(&i)));
}

// ---------- Tipo de las Salidas de un mismo aparato ----------

fn de_aparato(id: &str, tipo: TipoSalida, aparato: Option<&str>) -> SalidaAudio {
    SalidaAudio {
        aparato: aparato.map(String::from),
        ..salida(id, id, tipo)
    }
}

fn tipos(salidas: &[SalidaAudio]) -> Vec<TipoSalida> {
    salidas.iter().map(|s| s.tipo).collect()
}

#[test]
fn los_altavoces_de_unos_cascos_son_cascos() {
    // Los JBL Quantum 360 dan dos Salidas del mismo aparato: «Game», que Windows marca como
    // altavoces, y «Chat», como cascos con micro.
    let mut salidas = vec![
        de_aparato("game", TipoSalida::Altavoz, Some("jbl")),
        de_aparato("chat", TipoSalida::CascosMicro, Some("jbl")),
    ];
    deducir_tipos(&mut salidas);
    assert_eq!(
        tipos(&salidas),
        [TipoSalida::Cascos, TipoSalida::CascosMicro]
    );
}

#[test]
fn una_salida_generica_de_unos_cascos_tambien_es_cascos() {
    let mut salidas = vec![
        de_aparato("a", TipoSalida::Cascos, Some("x")),
        de_aparato("b", TipoSalida::Generico, Some("x")),
    ];
    deducir_tipos(&mut salidas);
    assert_eq!(tipos(&salidas), [TipoSalida::Cascos, TipoSalida::Cascos]);
}

#[test]
fn los_altavoces_de_otro_aparato_o_sin_aparato_siguen_siendo_altavoces() {
    let mut salidas = vec![
        de_aparato("cascos", TipoSalida::Cascos, Some("x")),
        de_aparato("otro", TipoSalida::Altavoz, Some("y")),
        de_aparato("suelto", TipoSalida::Altavoz, None),
        de_aparato("monitor", TipoSalida::Monitor, Some("x")),
    ];
    deducir_tipos(&mut salidas);
    assert_eq!(
        tipos(&salidas),
        [
            TipoSalida::Cascos,
            TipoSalida::Altavoz,
            TipoSalida::Altavoz,
            TipoSalida::Monitor
        ]
    );
}

// ---------- Salidas ocultas ----------

fn ids_del_desplegable(audio: &InstantaneaAudio, p: &Preferencias) -> Vec<String> {
    desplegable(audio, p)
        .entradas
        .into_iter()
        .map(|e| e.id)
        .collect()
}

#[test]
fn ocultar_una_salida_la_quita_del_desplegable_y_la_recuerda() {
    let a = audio(40, false);
    let mut p = Preferencias::default();
    assert!(ocultar_salida(&mut p, &a, "{monitor}"));
    assert_eq!(ids_del_desplegable(&a, &p), ["{altavoces}", "{cascos}"]);
    let oculta = &p.salidas_ocultas["{monitor}"];
    assert_eq!(oculta.nombre, "MAG 273Q X24 (NVIDIA High Definition Audio)");
    assert_eq!(oculta.tipo, TipoSalida::Monitor);
    // Ocultarla otra vez no cambia nada.
    assert!(!ocultar_salida(&mut p, &a, "{monitor}"));
}

#[test]
fn la_salida_actual_sigue_en_el_desplegable_aunque_este_oculta() {
    let mut a = audio(40, false);
    let mut p = Preferencias::default();
    ocultar_salida(&mut p, &a, "{monitor}");
    // Windows pasa a sonar por el monitor oculto: se ve, con su ✓, y el Selector también.
    a.actual = Some("{monitor}".into());
    let d = desplegable(&a, &p);
    assert!(d.entradas.iter().any(|e| e.id == "{monitor}" && e.actual));
    assert!(componer_selector(Some(&a), &p).is_some());
}

#[test]
fn la_salida_actual_no_se_puede_ocultar() {
    let a = audio(40, false);
    let mut p = Preferencias::default();
    assert!(!ocultar_salida(&mut p, &a, "{cascos}"));
    assert!(p.salidas_ocultas.is_empty());
}

#[test]
fn mostrar_una_salida_oculta_la_devuelve_al_desplegable() {
    let a = audio(40, false);
    let mut p = Preferencias::default();
    ocultar_salida(&mut p, &a, "{monitor}");
    assert!(mostrar_salida(&mut p, "{monitor}"));
    assert!(p.salidas_ocultas.is_empty());
    assert_eq!(ids_del_desplegable(&a, &p).len(), 3);
    assert!(!mostrar_salida(&mut p, "{monitor}"));
}
