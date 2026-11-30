//! Instalación por usuario, sin permisos de administrador.
//!
//! - El instalador (`juice-setup.exe`) lleva `juice.exe` pegado al final ([`empaquetar`],
//!   [`extraer`]) y lo instala con [`Instalacion::instalar`].
//! - `juice.exe --desinstalar` (el comando que Windows lanza desde Configuración ▸
//!   Aplicaciones instaladas, tras su propia confirmación) lo quita todo con
//!   [`Instalacion::desinstalar`], datos incluidos.
//!
//! Qué deja una instalación:
//! - `%LOCALAPPDATA%\Programs\juice\juice.exe`;
//! - el acceso directo del menú Inicio;
//! - la entrada de Aplicaciones instaladas (`HKCU\…\Uninstall\juice`);
//! - el inicio con Windows apuntando al `.exe` instalado.
//!
//! Los datos (`%APPDATA%\juice\`) los crea juice al usarse; instalar encima los conserva.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, LPARAM, WIN32_ERROR, WPARAM};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IPersistFile,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_ANY,
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegGetValueW, RegSetValueExW,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_CLOSE};
use windows::core::{HSTRING, Interface, w};

use crate::inicio::Inicio;

/// Marca al final de un instalador que lleva `juice.exe` dentro.
const MARCA: &[u8; 8] = b"JUICEPKG";
/// Clave de Aplicaciones instaladas de juice (bajo `HKEY_CURRENT_USER`).
const CLAVE_DESINSTALAR: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\juice";
/// Argumento con el que Windows lanza la desinstalación.
pub const ARGUMENTO_DESINSTALAR: &str = "--desinstalar";

// ---------- Empaquetado ----------

/// Pega `programa` al final de `instalador`, seguido de su longitud (u64, little-endian)
/// y de [`MARCA`].
pub fn empaquetar(instalador: &[u8], programa: &[u8]) -> Vec<u8> {
    let mut paquete = Vec::with_capacity(instalador.len() + programa.len() + 16);
    paquete.extend_from_slice(instalador);
    paquete.extend_from_slice(programa);
    paquete.extend_from_slice(&(programa.len() as u64).to_le_bytes());
    paquete.extend_from_slice(MARCA);
    paquete
}

/// El programa que lleva dentro un instalador hecho con [`empaquetar`], o `None` si no
/// lleva ninguno o la cola no cuadra.
pub fn extraer(paquete: &[u8]) -> Option<&[u8]> {
    let resto = paquete.strip_suffix(MARCA)?;
    let (resto, largo) = resto.split_at_checked(resto.len().checked_sub(8)?)?;
    let largo = usize::try_from(u64::from_le_bytes(largo.try_into().ok()?)).ok()?;
    resto.get(resto.len().checked_sub(largo)?..)
}

// ---------- Entrada de Aplicaciones instaladas ----------

/// Un valor de la entrada de Aplicaciones instaladas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Valor {
    Texto(String),
    Numero(u32),
}

/// Los valores de la entrada de Aplicaciones instaladas para el `.exe` instalado en `exe`,
/// de versión `version`, que ocupa `tamano` bytes, instalado en la `fecha` `AAAAMMDD`.
pub fn valores_desinstalacion(
    exe: &Path,
    version: &str,
    tamano: u64,
    fecha: &str,
) -> Vec<(&'static str, Valor)> {
    let texto = |t: &str| Valor::Texto(t.to_owned());
    let carpeta = exe.parent().unwrap_or(exe);
    let desinstalar = format!("\"{}\" {ARGUMENTO_DESINSTALAR}", exe.display());
    vec![
        ("DisplayName", texto("juice")),
        ("DisplayVersion", texto(version)),
        ("Publisher", texto("Diego López Mardomingo")),
        ("DisplayIcon", Valor::Texto(format!("{},0", exe.display()))),
        (
            "InstallLocation",
            Valor::Texto(carpeta.display().to_string()),
        ),
        ("UninstallString", Valor::Texto(desinstalar.clone())),
        ("QuietUninstallString", Valor::Texto(desinstalar)),
        ("InstallDate", texto(fecha)),
        (
            "URLInfoAbout",
            texto("https://github.com/Diego-Mardomingo/juice"),
        ),
        (
            "HelpLink",
            texto("https://github.com/Diego-Mardomingo/juice/issues"),
        ),
        (
            "EstimatedSize",
            Valor::Numero(u32::try_from(tamano.div_ceil(1024)).unwrap_or(u32::MAX)),
        ),
        ("NoModify", Valor::Numero(1)),
        ("NoRepair", Valor::Numero(1)),
    ]
}

// ---------- Instalar y desinstalar ----------

/// Dónde vive cada pieza de una instalación de juice.
pub struct Instalacion {
    /// Carpeta del programa (`%LOCALAPPDATA%\Programs\juice`).
    pub carpeta_programa: PathBuf,
    /// Carpeta de datos (`%APPDATA%\juice`).
    pub carpeta_datos: PathBuf,
    /// Acceso directo del menú Inicio.
    pub acceso_directo: PathBuf,
    /// Clave de Aplicaciones instaladas, bajo `HKEY_CURRENT_USER`.
    pub clave_desinstalar: String,
    /// Entrada del inicio con Windows.
    pub inicio: Inicio,
}

impl Instalacion {
    /// La instalación real de juice para el usuario actual (`None` sin `%LOCALAPPDATA%` o
    /// `%APPDATA%`).
    pub fn de_juice() -> Option<Instalacion> {
        let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
        let roaming = PathBuf::from(std::env::var_os("APPDATA")?);
        Some(Instalacion {
            carpeta_programa: local.join("Programs").join("juice"),
            carpeta_datos: roaming.join("juice"),
            acceso_directo: roaming
                .join(r"Microsoft\Windows\Start Menu\Programs")
                .join("juice.lnk"),
            clave_desinstalar: CLAVE_DESINSTALAR.to_owned(),
            inicio: Inicio::de_juice(),
        })
    }

    /// Ruta del `.exe` instalado.
    pub fn exe(&self) -> PathBuf {
        self.carpeta_programa.join("juice.exe")
    }

    /// Si está la entrada de Aplicaciones instaladas.
    pub fn esta_instalado(&self) -> bool {
        unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                &HSTRING::from(self.clave_desinstalar.as_str()),
                w!("DisplayName"),
                RRF_RT_ANY,
                None,
                None,
                None,
            )
        }
        .is_ok()
    }

    /// Instala `programa` (los bytes de `juice.exe`): lo copia, crea el acceso directo y
    /// la entrada de Aplicaciones instaladas y lo apunta en el inicio con Windows. Encima
    /// de una instalación anterior, la actualiza y conserva los datos. El juice en marcha
    /// tiene que estar cerrado (ver [`cerrar_juice_en_marcha`]).
    pub fn instalar(&self, programa: &[u8]) -> io::Result<()> {
        std::fs::create_dir_all(&self.carpeta_programa)?;
        let exe = self.exe();
        escribir_con_reintentos(&exe, programa, Duration::from_secs(5))?;
        self.crear_acceso_directo(&exe)?;
        self.escribir_entrada(&exe, programa.len() as u64)?;
        self.inicio.activar_para(&exe)
    }

    /// Lo quita todo: inicio con Windows, entrada de Aplicaciones instaladas, acceso
    /// directo, datos y programa. Lo que ya no está no es un error.
    ///
    /// Devuelve `true` si el `.exe` instalado es el que está en marcha (el que desinstala):
    /// Windows no deja borrarlo hasta que termine, así que queda para
    /// [`borrar_al_terminar`].
    pub fn desinstalar(&self) -> io::Result<bool> {
        self.inicio.desactivar()?;
        let borrada = unsafe {
            RegDeleteTreeW(
                HKEY_CURRENT_USER,
                &HSTRING::from(self.clave_desinstalar.as_str()),
            )
        };
        if borrada != ERROR_FILE_NOT_FOUND {
            resultado(borrada)?;
        }
        si_existe(std::fs::remove_file(&self.acceso_directo))?;
        si_existe(std::fs::remove_dir_all(&self.carpeta_datos))?;

        let exe = self.exe();
        let en_marcha = std::env::current_exe()
            .and_then(|actual| Ok(actual.canonicalize()? == exe.canonicalize()?))
            .unwrap_or(false);
        if en_marcha {
            return Ok(true);
        }
        si_existe(std::fs::remove_file(&exe))?;
        // Solo si ha quedado vacía: nunca se borra nada que no sea de juice.
        si_existe(std::fs::remove_dir(&self.carpeta_programa))?;
        Ok(false)
    }

    fn crear_acceso_directo(&self, exe: &Path) -> io::Result<()> {
        if let Some(carpeta) = self.acceso_directo.parent() {
            std::fs::create_dir_all(carpeta)?;
        }
        unsafe {
            // Puede devolver S_FALSE o RPC_E_CHANGED_MODE si el hilo ya tiene COM.
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let enlace: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            enlace.SetPath(&HSTRING::from(exe.as_os_str()))?;
            if let Some(carpeta) = exe.parent() {
                enlace.SetWorkingDirectory(&HSTRING::from(carpeta.as_os_str()))?;
            }
            enlace.SetDescription(w!(
                "La batería de tus dispositivos inalámbricos en la barra de tareas"
            ))?;
            enlace.SetIconLocation(&HSTRING::from(exe.as_os_str()), 0)?;
            enlace
                .cast::<IPersistFile>()?
                .Save(&HSTRING::from(self.acceso_directo.as_os_str()), true)?;
        }
        Ok(())
    }

    fn escribir_entrada(&self, exe: &Path, tamano: u64) -> io::Result<()> {
        let valores = valores_desinstalacion(exe, env!("CARGO_PKG_VERSION"), tamano, &hoy());
        unsafe {
            let mut clave = HKEY::default();
            resultado(RegCreateKeyExW(
                HKEY_CURRENT_USER,
                &HSTRING::from(self.clave_desinstalar.as_str()),
                None,
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                None,
                &mut clave,
                None,
            ))?;
            let escritos = valores.iter().try_for_each(|(nombre, valor)| {
                let nombre = HSTRING::from(*nombre);
                resultado(match valor {
                    Valor::Texto(t) => {
                        let datos: Vec<u16> = t.encode_utf16().chain([0]).collect();
                        let bytes = std::slice::from_raw_parts(
                            datos.as_ptr().cast::<u8>(),
                            datos.len() * size_of::<u16>(),
                        );
                        RegSetValueExW(clave, &nombre, None, REG_SZ, Some(bytes))
                    }
                    Valor::Numero(n) => {
                        RegSetValueExW(clave, &nombre, None, REG_DWORD, Some(&n.to_le_bytes()))
                    }
                })
            });
            let _ = RegCloseKey(clave);
            escritos
        }
    }
}

/// Pide al juice en marcha que se cierre (como `juice.exe --salir`) y espera hasta
/// `espera` a que su ventana desaparezca. Devuelve si había uno en marcha.
pub fn cerrar_juice_en_marcha(espera: Duration) -> bool {
    let buscar = || unsafe { FindWindowW(w!("juice.control"), None) }.ok();
    let Some(ventana) = buscar() else {
        return false;
    };
    unsafe {
        let _ = PostMessageW(Some(ventana), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
    let limite = Instant::now() + espera;
    while buscar().is_some() && Instant::now() < limite {
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}

/// Borra `exe` y su carpeta (si queda vacía) cuando termine este proceso: un `cmd` oculto
/// espera un par de segundos y los borra.
pub fn borrar_al_terminar(exe: &Path) -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let carpeta = exe.parent().unwrap_or(exe);
    let orden = format!(
        "ping -n 3 127.0.0.1 >nul & del /f /q \"{}\" & rmdir \"{}\"",
        exe.display(),
        carpeta.display()
    );
    std::process::Command::new("cmd.exe")
        .raw_arg("/d /c")
        .raw_arg(format!("\"{orden}\""))
        .creation_flags(CREATE_NO_WINDOW)
        .current_dir(std::env::temp_dir())
        .spawn()
        .map(drop)
}

/// Escribe `datos` en `ruta`, reintentando mientras el archivo siga en uso (el juice que
/// se acaba de cerrar puede tardar un momento en soltarlo).
fn escribir_con_reintentos(ruta: &Path, datos: &[u8], espera: Duration) -> io::Result<()> {
    let limite = Instant::now() + espera;
    loop {
        match std::fs::write(ruta, datos) {
            Err(e) if Instant::now() < limite && e.kind() == io::ErrorKind::PermissionDenied => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) if Instant::now() < limite && e.raw_os_error() == Some(32) => {
                // ERROR_SHARING_VIOLATION
                std::thread::sleep(Duration::from_millis(100));
            }
            otro => return otro,
        }
    }
}

/// Fecha local de hoy como `AAAAMMDD`.
fn hoy() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{:04}{:02}{:02}", t.wYear, t.wMonth, t.wDay)
}

fn si_existe(r: io::Result<()>) -> io::Result<()> {
    match r {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        otro => otro,
    }
}

fn resultado(codigo: WIN32_ERROR) -> io::Result<()> {
    if codigo.is_ok() {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(codigo.0 as i32))
    }
}
