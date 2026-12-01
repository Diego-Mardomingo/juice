//! Historial en disco: se guarda y se vuelve a leer igual; si el archivo falta o está
//! corrupto, se empieza de cero sin fallar.
//!
//! Cada test trabaja en su propia carpeta temporal, nunca en `%APPDATA%\juice`.

use std::fs;
use std::path::PathBuf;

use juice::historial::{Historial, Historiales};

/// Carpeta temporal propia de un test; se borra al soltarla.
struct CarpetaTemporal(PathBuf);

impl CarpetaTemporal {
    fn nueva(nombre: &str) -> Self {
        let ruta = std::env::temp_dir().join(format!(
            "juice-test-historial-{nombre}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&ruta);
        fs::create_dir_all(&ruta).unwrap();
        CarpetaTemporal(ruta)
    }

    fn archivo(&self) -> PathBuf {
        self.0.join("historial.toml")
    }
}

impl Drop for CarpetaTemporal {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const T0: u64 = 1_800_000_000;

#[test]
fn lo_guardado_se_vuelve_a_leer_igual_tras_reiniciar() {
    let carpeta = CarpetaTemporal::nueva("ida-y-vuelta");
    let mut historiales = Historiales::default();
    let raton = historiales.de("vxe:373B:1085");
    raton.anotar(40, T0);
    raton.anotar(100, T0 + 3600);
    raton.anotar(99, T0 + 7200);
    historiales.de("bt:0123456789AB").anotar(64, T0);
    historiales.guardar_en(&carpeta.archivo()).unwrap();

    let leidos = Historiales::cargar_de(&carpeta.archivo());
    assert_eq!(leidos, historiales);
    assert!(
        leidos
            .get("vxe:373B:1085")
            .unwrap()
            .ultima_carga()
            .is_some()
    );
}

#[test]
fn sin_archivo_se_empieza_de_cero() {
    let carpeta = CarpetaTemporal::nueva("sin-archivo");
    let leidos = Historiales::cargar_de(&carpeta.archivo());
    assert_eq!(leidos, Historiales::default());
    assert_eq!(leidos.get("vxe:373B:1085"), None::<&Historial>);
}

#[test]
fn con_el_archivo_corrupto_se_empieza_de_cero() {
    let carpeta = CarpetaTemporal::nueva("corrupto");
    fs::write(carpeta.archivo(), "esto no es [[[ toml").unwrap();
    assert_eq!(
        Historiales::cargar_de(&carpeta.archivo()),
        Historiales::default()
    );
}

#[test]
fn guardar_crea_la_carpeta_si_falta() {
    let carpeta = CarpetaTemporal::nueva("sin-carpeta");
    let archivo = carpeta.0.join("juice").join("historial.toml");
    let mut historiales = Historiales::default();
    historiales.de("jbl:0ECB:203A").anotar(30, T0);
    historiales.guardar_en(&archivo).unwrap();
    assert_eq!(Historiales::cargar_de(&archivo), historiales);
}
