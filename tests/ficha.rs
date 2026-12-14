//! Modelo de la ficha de un Dispositivo (clic izquierdo sobre su Indicador): los textos
//! y la gráfica que se enseñan, a partir de su Indicador, su lectura y su historial.

use juice::ficha::{Conexion, ModeloFicha, Vista, componer_ficha};
use juice::historial::Historial;
use juice::nucleo::{DetalleBateria, Indicador, Lectura, TipoDispositivo, Tramo};

const MIN: u64 = 60;
const HORA: u64 = 60 * MIN;
const DIA: u64 = 24 * HORA;
const T0: u64 = 1_800_000_000;

fn indicador(id: &str, nombre: &str, nivel: u8, atenuado: bool) -> Indicador {
    Indicador {
        id: id.into(),
        nombre: nombre.into(),
        tipo: TipoDispositivo::Raton,
        nivel,
        tramo: Tramo::de(nivel),
        atenuado,
        cargando: false,
        hace: atenuado.then(|| "hace 2 h".into()),
        texto: String::new(),
    }
}

fn lectura(id: &str, nivel: u8, dormido: bool, bateria: Option<DetalleBateria>) -> Lectura {
    Lectura {
        id: id.into(),
        nombre: "Ratón VXE".into(),
        tipo: TipoDispositivo::Raton,
        nivel,
        conectado: true,
        dormido,
        cargando: false,
        bateria,
    }
}

/// Anota una bajada lineal, una lectura por minuto.
fn bajada(h: &mut Historial, inicio: u64, fin: u64, desde: u8, hasta: u8) {
    let mut t = inicio;
    while t <= fin {
        let hecho = (t - inicio) as f64 / (fin - inicio) as f64;
        let nivel = f64::from(desde) - hecho * (f64::from(desde) - f64::from(hasta));
        h.anotar(nivel.round() as u8, t);
        t += MIN;
    }
}

/// Un ratón que se cargó hace 8 h (de 58 % a 100 %) y desde entonces gasta 1 %/h.
fn raton_en_uso() -> (Historial, u64) {
    let mut h = Historial::default();
    bajada(&mut h, T0, T0 + 3 * HORA, 61, 58);
    let carga = T0 + 10 * HORA;
    h.anotar(100, carga);
    let ahora = carga + 8 * HORA;
    bajada(&mut h, carga, ahora, 100, 92);
    (h, ahora)
}

fn dato<'a>(f: &'a ModeloFicha, titulo: &str) -> (&'a str, &'a str) {
    let d = f
        .datos
        .iter()
        .find(|d| d.titulo == titulo)
        .unwrap_or_else(|| panic!("falta el dato {titulo}"));
    (d.valor.as_str(), d.nota.as_str())
}

#[test]
fn un_raton_conectado_ensena_su_ritmo_lo_que_le_queda_y_su_ultima_carga() {
    let (h, ahora) = raton_en_uso();
    let id = "vxe:373B:1085";
    let bateria = DetalleBateria { milivoltios: 3912 };
    let f = componer_ficha(
        &indicador(id, "Ratón VXE", 92, false),
        Some(&lectura(id, 92, false, Some(bateria))),
        Some(&h),
        ahora,
    );
    assert_eq!(f.nombre, "Ratón VXE");
    assert_eq!(f.nivel, 92);
    assert_eq!(f.conexion, Conexion::Despierto);
    assert_eq!(f.estado, "Conectado · desde hace 8 h");
    assert_eq!(f.restante, "quedan unas 92 h de uso");
    assert_eq!(dato(&f, "Ritmo de descarga"), ("1\u{202F}%/h", "en uso"));
    assert_eq!(
        dato(&f, "Tiempo restante"),
        ("unas 92 h", "de uso, a este ritmo")
    );
    assert_eq!(
        dato(&f, "Última carga"),
        ("hace 8 h", "de 58\u{202F}% a 100\u{202F}%")
    );
    assert_eq!(f.extra.as_deref(), Some("3,91 V · sin cable"));
}

#[test]
fn sin_historial_los_datos_esperan_a_medir() {
    let id = "bt:0123456789AB";
    let f = componer_ficha(
        &indicador(id, "1MORE SonoFlow", 64, false),
        Some(&lectura(id, 64, false, None)),
        None,
        T0,
    );
    assert_eq!(f.estado, "Conectado");
    assert_eq!(f.restante, "midiendo el gasto…");
    assert_eq!(dato(&f, "Ritmo de descarga"), ("—", "midiendo…"));
    assert_eq!(dato(&f, "Tiempo restante"), ("—", "midiendo…"));
    assert_eq!(dato(&f, "Autonomía"), ("—", "falta ver una carga entera"));
    assert_eq!(dato(&f, "Última carga"), ("—", "aún no se ha visto"));
    assert_eq!(f.extra, None);
}

#[test]
fn un_fijado_desconectado_dice_desde_cuando_y_lo_que_le_quedara() {
    let (h, ahora) = raton_en_uso();
    let f = componer_ficha(
        &indicador("vxe:373B:1085", "Ratón VXE", 92, true),
        None,
        Some(&h),
        ahora + 2 * HORA,
    );
    assert_eq!(f.conexion, Conexion::Desconectado);
    assert_eq!(f.estado, "Desconectado · hace 2 h");
    assert_eq!(f.restante, "último Nivel leído hace 2 h");
    assert_eq!(dato(&f, "Tiempo restante").1, "cuando vuelva a conectarse");
    assert_eq!(f.extra, None);
}

#[test]
fn un_raton_dormido_y_con_el_cable_lo_dice() {
    let (h, ahora) = raton_en_uso();
    let id = "vxe:373B:1085";
    let bateria = DetalleBateria { milivoltios: 4105 };
    let f = componer_ficha(
        &indicador(id, "Ratón VXE", 92, false),
        Some(&Lectura {
            cargando: true,
            ..lectura(id, 92, true, Some(bateria))
        }),
        Some(&h),
        ahora + 5 * MIN,
    );
    assert_eq!(f.conexion, Conexion::Dormido);
    assert_eq!(f.estado, "Dormido · desde hace 5 min");
    assert_eq!(f.restante, "cargando con el cable");
    assert_eq!(f.extra.as_deref(), Some("4,11 V · cargando"));
}

#[test]
fn la_autonomia_se_cuenta_en_horas_o_en_dias() {
    use juice::ficha::{decimal, duracion_aproximada, duracion_larga};
    assert_eq!(duracion_aproximada(40 * MIN), "unos 40 min");
    assert_eq!(duracion_aproximada(HORA), "una hora");
    assert_eq!(duracion_aproximada(21 * HORA), "unas 21 h");
    assert_eq!(duracion_aproximada(120 * HORA), "unos 5 días");
    assert_eq!(duracion_larga(26 * HORA), "unas 26 h");
    assert_eq!(duracion_larga(4 * DIA + 5 * HORA), "4,2 días");
    assert_eq!(decimal(0.46), "0,5");
    assert_eq!(decimal(3.0), "3");
    assert_eq!(decimal(12.4), "12");
}

fn cerca(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

#[test]
fn la_grafica_de_24_h_tiene_un_hueco_donde_estuvo_desconectado_y_marca_la_carga() {
    let (h, ahora) = raton_en_uso(); // ahora = T0 + 18 h: la gráfica empieza en T0 − 6 h.
    let id = "vxe:373B:1085";
    let f = componer_ficha(
        &indicador(id, "Ratón VXE", 92, false),
        Some(&lectura(id, 92, false, None)),
        Some(&h),
        ahora,
    );
    let g = f.grafica(Vista::Dia);
    assert_eq!(g.periodos.len(), 2);
    let (primero, segundo) = (&g.periodos[0], &g.periodos[1]);
    assert!(
        cerca(primero[0].0, 0.25) && primero[0].1 == 61.0,
        "{primero:?}"
    );
    assert!(cerca(primero.last().unwrap().0, 0.375));
    assert!(cerca(segundo[0].0, 16.0 / 24.0) && segundo[0].1 == 100.0);
    assert!(cerca(segundo.last().unwrap().0, 1.0));
    assert_eq!(g.huecos.len(), 2);
    assert!(cerca(g.huecos[0].0, 0.0) && cerca(g.huecos[0].1, 0.25));
    assert!(cerca(g.huecos[1].0, 0.375) && cerca(g.huecos[1].1, 16.0 / 24.0));
    assert_eq!(g.cargas.len(), 1);
    assert!(cerca(g.cargas[0].0, 16.0 / 24.0) && g.cargas[0].1 == 100.0);
}

#[test]
fn la_grafica_de_7_dias_pone_lo_mismo_en_su_sitio_de_la_semana() {
    let (h, ahora) = raton_en_uso();
    let id = "vxe:373B:1085";
    let f = componer_ficha(
        &indicador(id, "Ratón VXE", 92, false),
        Some(&lectura(id, 92, false, None)),
        Some(&h),
        ahora,
    );
    let g = f.grafica(Vista::Semana);
    let semana = 7.0 * 24.0;
    assert!(cerca(g.periodos[0][0].0, 1.0 - 18.0 / semana));
    assert!(cerca(g.cargas[0].0, 1.0 - 8.0 / semana));
    // Antes de la primera muestra no hay datos: también es hueco.
    assert!(cerca(g.huecos[0].0, 0.0) && cerca(g.huecos[0].1, 1.0 - 18.0 / semana));
}

#[test]
fn desconectado_la_grafica_acaba_en_la_ultima_vez_que_se_le_vio() {
    let (h, ahora) = raton_en_uso();
    let f = componer_ficha(
        &indicador("vxe:373B:1085", "Ratón VXE", 92, true),
        None,
        Some(&h),
        ahora + 6 * HORA,
    );
    let g = f.grafica(Vista::Dia);
    let fin = g.periodos.last().unwrap().last().unwrap().0;
    assert!(cerca(fin, 18.0 / 24.0), "{fin}");
    let ultimo_hueco = *g.huecos.last().unwrap();
    assert!(cerca(ultimo_hueco.0, 18.0 / 24.0) && cerca(ultimo_hueco.1, 1.0));
}
