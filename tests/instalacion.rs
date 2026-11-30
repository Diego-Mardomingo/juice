//! Instalador: empaquetado de juice.exe dentro del instalador, entrada de Aplicaciones
//! instaladas, e instalar y desinstalar.
//!
//! Los tests de instalar usan carpetas temporales, una clave de registro propia
//! (`HKCU\Software\juice-test\…`, nunca la de Aplicaciones instaladas) y un valor propio en
//! el inicio con Windows; lo borran todo al terminar.

use std::path::{Path, PathBuf};

use juice::inicio::Inicio;
use juice::instalacion::{Instalacion, Valor, empaquetar, extraer, valores_desinstalacion};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteKeyW, RegDeleteTreeW};
use windows::core::HSTRING;

// ---------- Empaquetado ----------

#[test]
fn lo_empaquetado_se_extrae_igual() {
    let instalador = b"MZ instalador de juice".repeat(10);
    let programa = b"MZ juice".repeat(100);
    let paquete = empaquetar(&instalador, &programa);
    assert!(paquete.starts_with(&instalador));
    assert_eq!(extraer(&paquete), Some(programa.as_slice()));
}

#[test]
fn un_instalador_sin_programa_dentro_no_da_nada() {
    assert_eq!(extraer(b"MZ solo el instalador, sin cola"), None);
    assert_eq!(extraer(b""), None);
}

#[test]
fn una_cola_que_no_cuadra_no_da_nada() {
    let paquete = empaquetar(b"MZ instalador", b"MZ juice");
    // Truncado: falta parte del programa y la cola ya no cuadra.
    assert_eq!(extraer(&paquete[3..]), Some(&b"MZ juice"[..]));
    assert_eq!(extraer(&paquete[..paquete.len() - 1]), None);
    // Longitud mayor que el archivo.
    let mut mentira = paquete.clone();
    let largo = mentira.len();
    mentira[largo - 16..largo - 8].copy_from_slice(&u64::MAX.to_le_bytes());
    assert_eq!(extraer(&mentira), None);
}

// ---------- Entrada de Aplicaciones instaladas ----------

fn texto<'a>(valores: &'a [(&str, Valor)], nombre: &str) -> &'a str {
    match valores.iter().find(|(n, _)| *n == nombre) {
        Some((_, Valor::Texto(t))) => t,
        otro => panic!("{nombre}: {otro:?}"),
    }
}

fn numero(valores: &[(&str, Valor)], nombre: &str) -> u32 {
    match valores.iter().find(|(n, _)| *n == nombre) {
        Some((_, Valor::Numero(n))) => *n,
        otro => panic!("{nombre}: {otro:?}"),
    }
}

#[test]
fn la_entrada_de_aplicaciones_instaladas_describe_juice() {
    let exe = Path::new(r"C:\Users\alguien\AppData\Local\Programs\juice\juice.exe");
    let valores = valores_desinstalacion(exe, "0.2.0", 600 * 1024, "20261201");
    assert_eq!(texto(&valores, "DisplayName"), "juice");
    assert_eq!(texto(&valores, "DisplayVersion"), "0.2.0");
    assert_eq!(texto(&valores, "Publisher"), "Diego López Mardomingo");
    assert_eq!(
        texto(&valores, "DisplayIcon"),
        r"C:\Users\alguien\AppData\Local\Programs\juice\juice.exe,0"
    );
    assert_eq!(
        texto(&valores, "InstallLocation"),
        r"C:\Users\alguien\AppData\Local\Programs\juice"
    );
    assert_eq!(
        texto(&valores, "UninstallString"),
        r#""C:\Users\alguien\AppData\Local\Programs\juice\juice.exe" --desinstalar"#
    );
    assert_eq!(
        texto(&valores, "QuietUninstallString"),
        texto(&valores, "UninstallString")
    );
    assert_eq!(texto(&valores, "InstallDate"), "20261201");
    assert!(texto(&valores, "URLInfoAbout").starts_with("https://github.com/"));
    assert_eq!(numero(&valores, "EstimatedSize"), 600, "en KB");
    assert_eq!(numero(&valores, "NoModify"), 1);
    assert_eq!(numero(&valores, "NoRepair"), 1);
}

#[test]
fn el_tamano_estimado_redondea_hacia_arriba() {
    let exe = Path::new(r"C:\juice\juice.exe");
    let valores = valores_desinstalacion(exe, "1.0.0", 1025, "20260101");
    assert_eq!(numero(&valores, "EstimatedSize"), 2);
}

// ---------- Instalar y desinstalar ----------

/// Una instalación entera en carpetas temporales y claves propias del test.
struct InstalacionDePrueba {
    instalacion: Instalacion,
    raiz: PathBuf,
    clave: String,
}

impl InstalacionDePrueba {
    fn nueva(test: &str) -> Self {
        let nombre = format!("juice-test-instalacion-{test}-{}", std::process::id());
        let raiz = std::env::temp_dir().join(&nombre);
        let _ = std::fs::remove_dir_all(&raiz);
        let clave = format!(r"Software\juice-test\{nombre}");
        let instalacion = Instalacion {
            carpeta_programa: raiz.join("Programs").join("juice"),
            carpeta_datos: raiz.join("AppData").join("juice"),
            acceso_directo: raiz.join("Start Menu").join("juice.lnk"),
            clave_desinstalar: clave.clone(),
            inicio: Inicio::con_nombre(&nombre),
        };
        InstalacionDePrueba {
            instalacion,
            raiz,
            clave,
        }
    }
}

impl Drop for InstalacionDePrueba {
    fn drop(&mut self) {
        let _ = self.instalacion.inicio.desactivar();
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(self.clave.as_str()));
            // La clave madre solo se va cuando ya no queda ningún test dentro.
            let _ = RegDeleteKeyW(HKEY_CURRENT_USER, windows::core::w!(r"Software\juice-test"));
        }
        let _ = std::fs::remove_dir_all(&self.raiz);
    }
}

#[test]
fn instalar_deja_el_programa_el_acceso_directo_el_inicio_y_la_entrada() {
    let prueba = InstalacionDePrueba::nueva("instalar");
    let i = &prueba.instalacion;
    assert!(!i.esta_instalado());

    i.instalar(b"MZ juice de prueba").unwrap();

    assert_eq!(std::fs::read(i.exe()).unwrap(), b"MZ juice de prueba");
    assert!(i.acceso_directo.is_file(), "falta el acceso directo");
    assert!(i.esta_instalado());
    assert_eq!(
        i.inicio.comando_registrado().as_deref(),
        Some(format!("\"{}\"", i.exe().display()).as_str()),
        "el inicio con Windows apunta al .exe instalado"
    );
}

#[test]
fn instalar_encima_actualiza_el_programa_y_conserva_los_datos() {
    let prueba = InstalacionDePrueba::nueva("actualizar");
    let i = &prueba.instalacion;
    i.instalar(b"MZ version 1").unwrap();
    std::fs::create_dir_all(&i.carpeta_datos).unwrap();
    std::fs::write(i.carpeta_datos.join("preferencias.toml"), "fijado = true").unwrap();

    i.instalar(b"MZ version 2").unwrap();

    assert_eq!(std::fs::read(i.exe()).unwrap(), b"MZ version 2");
    assert_eq!(
        std::fs::read_to_string(i.carpeta_datos.join("preferencias.toml")).unwrap(),
        "fijado = true"
    );
}

#[test]
fn desinstalar_lo_quita_todo_incluidos_los_datos() {
    let prueba = InstalacionDePrueba::nueva("desinstalar");
    let i = &prueba.instalacion;
    i.instalar(b"MZ juice").unwrap();
    std::fs::create_dir_all(&i.carpeta_datos).unwrap();
    std::fs::write(i.carpeta_datos.join("juice.log"), "registro").unwrap();

    let queda_el_exe = i.desinstalar().unwrap();

    assert!(!queda_el_exe, "el test no corre desde el .exe instalado");
    assert!(
        !i.carpeta_programa.exists(),
        "queda la carpeta del programa"
    );
    assert!(!i.carpeta_datos.exists(), "quedan los datos");
    assert!(!i.acceso_directo.exists(), "queda el acceso directo");
    assert!(
        !i.esta_instalado(),
        "queda la entrada de Aplicaciones instaladas"
    );
    assert_eq!(
        i.inicio.comando_registrado(),
        None,
        "queda el inicio con Windows"
    );
}

#[test]
fn desinstalar_sin_haber_instalado_no_es_un_error() {
    let prueba = InstalacionDePrueba::nueva("nada");
    assert_eq!(prueba.instalacion.desinstalar().unwrap(), false);
}
