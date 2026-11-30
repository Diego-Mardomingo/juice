//! Preferencias: se guardan en un archivo TOML legible y se vuelven a leer; si el archivo
//! falta o está corrupto se empieza de cero sin fallar.
//!
//! Cada test trabaja en su propia carpeta temporal, nunca en `%APPDATA%\juice`.

use std::fs;
use std::path::{Path, PathBuf};

use juice::nucleo::TipoDispositivo;
use juice::preferencias::{Preferencias, Recuerdo, UltimoNivel};

/// Carpeta temporal propia de un test; se borra al soltarla.
struct CarpetaTemporal(PathBuf);

impl CarpetaTemporal {
    fn nueva(nombre: &str) -> Self {
        let ruta = std::env::temp_dir().join(format!(
            "juice-test-preferencias-{nombre}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&ruta);
        fs::create_dir_all(&ruta).unwrap();
        CarpetaTemporal(ruta)
    }

    fn archivo(&self) -> PathBuf {
        self.0.join("preferencias.toml")
    }

    fn ruta(&self) -> &Path {
        &self.0
    }
}

impl Drop for CarpetaTemporal {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn lo_guardado_se_vuelve_a_leer_igual() {
    let carpeta = CarpetaTemporal::nueva("ida-y-vuelta");
    let mut preferencias = Preferencias {
        primer_arranque_hecho: true,
        ..Default::default()
    };
    preferencias.dispositivos.insert(
        "bt:0123456789AB".into(),
        Recuerdo {
            nombre: "Cascos de prueba".into(),
            tipo: TipoDispositivo::Cascos,
            oculto: true,
            fijado: true,
            ultimo: Some(UltimoNivel {
                nivel: 72,
                momento: 1_800_000_000,
            }),
        },
    );

    preferencias.guardar_en(&carpeta.archivo()).unwrap();

    assert_eq!(Preferencias::cargar_de(&carpeta.archivo()), preferencias);
}

#[test]
fn el_archivo_es_texto_legible() {
    let carpeta = CarpetaTemporal::nueva("legible");
    let preferencias = Preferencias {
        primer_arranque_hecho: true,
        ..Default::default()
    };

    preferencias.guardar_en(&carpeta.archivo()).unwrap();

    let texto = fs::read_to_string(carpeta.archivo()).unwrap();
    assert!(texto.contains("primer_arranque_hecho = true"), "{texto}");
}

#[test]
fn guardar_crea_la_carpeta_si_no_existe() {
    let carpeta = CarpetaTemporal::nueva("sin-carpeta");
    let archivo = carpeta.ruta().join("juice").join("preferencias.toml");
    let preferencias = Preferencias {
        primer_arranque_hecho: true,
        ..Default::default()
    };

    preferencias.guardar_en(&archivo).unwrap();

    assert_eq!(Preferencias::cargar_de(&archivo), preferencias);
}

#[test]
fn guardar_sustituye_el_archivo_entero_sin_dejar_temporales() {
    let carpeta = CarpetaTemporal::nueva("sustituye");
    // Un archivo anterior más largo que el nuevo: no puede quedar ni rastro de él.
    fs::write(
        carpeta.archivo(),
        format!("primer_arranque_hecho = true\n# {}\n", "x".repeat(4096)),
    )
    .unwrap();
    let preferencias = Preferencias {
        primer_arranque_hecho: false,
        ..Default::default()
    };

    preferencias.guardar_en(&carpeta.archivo()).unwrap();

    assert_eq!(Preferencias::cargar_de(&carpeta.archivo()), preferencias);
    assert!(!fs::read_to_string(carpeta.archivo()).unwrap().contains('x'));
    let archivos: Vec<_> = fs::read_dir(carpeta.ruta())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(archivos, ["preferencias.toml"]);
}

#[test]
fn sin_archivo_se_empieza_de_cero() {
    let carpeta = CarpetaTemporal::nueva("ausente");

    assert_eq!(
        Preferencias::cargar_de(&carpeta.archivo()),
        Preferencias::default()
    );
    assert!(!Preferencias::default().primer_arranque_hecho);
}

#[test]
fn un_archivo_con_campos_desconocidos_se_sigue_leyendo() {
    let carpeta = CarpetaTemporal::nueva("desconocidos");
    fs::write(
        carpeta.archivo(),
        "primer_arranque_hecho = true\n\
         campo_de_otra_version = 3\n\
         \n\
         [seccion_de_otra_version]\n\
         algo = \"valor\"\n",
    )
    .unwrap();

    assert!(Preferencias::cargar_de(&carpeta.archivo()).primer_arranque_hecho);
}

#[test]
fn con_un_archivo_corrupto_se_empieza_de_cero() {
    let carpeta = CarpetaTemporal::nueva("corrupto");
    fs::write(
        carpeta.archivo(),
        "primer_arranque_hecho = [esto no es TOML",
    )
    .unwrap();

    assert_eq!(
        Preferencias::cargar_de(&carpeta.archivo()),
        Preferencias::default()
    );
}

#[test]
fn un_archivo_de_una_version_anterior_se_lee_sin_dispositivos() {
    let carpeta = CarpetaTemporal::nueva("anterior");
    fs::write(
        carpeta.archivo(),
        "primer_arranque_hecho = true
",
    )
    .unwrap();

    let preferencias = Preferencias::cargar_de(&carpeta.archivo());

    assert!(preferencias.primer_arranque_hecho);
    assert!(preferencias.dispositivos.is_empty());
}

#[test]
fn un_tipo_de_dispositivo_desconocido_se_lee_como_generico() {
    let carpeta = CarpetaTemporal::nueva("tipo-desconocido");
    fs::write(
        carpeta.archivo(),
        "[dispositivos.\"bt:1\"]
nombre = \"Algo\"
tipo = \"tostadora\"
oculto = true
",
    )
    .unwrap();

    let preferencias = Preferencias::cargar_de(&carpeta.archivo());

    assert_eq!(
        preferencias.dispositivos["bt:1"].tipo,
        TipoDispositivo::Generico
    );
    assert!(preferencias.es_oculto("bt:1"));
}

#[test]
fn el_selector_se_ve_por_defecto_y_se_recuerda_si_se_quita() {
    let carpeta = CarpetaTemporal::nueva("selector");
    // Un archivo de antes del Selector: se ve.
    fs::write(carpeta.archivo(), "primer_arranque_hecho = true\n").unwrap();
    assert!(!Preferencias::cargar_de(&carpeta.archivo()).selector_oculto);

    let preferencias = Preferencias {
        selector_oculto: true,
        ..Preferencias::default()
    };
    preferencias.guardar_en(&carpeta.archivo()).unwrap();
    assert!(Preferencias::cargar_de(&carpeta.archivo()).selector_oculto);
}
