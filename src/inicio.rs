//! Inicio con Windows: valor `juice` en `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
//! con la ruta entre comillas del `.exe` en ejecución. Es del usuario actual: no hacen falta
//! permisos de administrador.
//!
//! El estado se lee del registro cada vez (nunca se guarda en memoria): el usuario puede
//! cambiarlo por fuera, desde Configuración ▸ Aplicaciones ▸ Inicio o el Administrador de
//! tareas. Windows no borra el valor al apagar ahí el interruptor: lo anota en
//! `...\Explorer\StartupApproved\Run`, y eso también se tiene en cuenta.
//!
//! El primer arranque de juice lo activa ([`al_arrancar`]); después solo lo cambia el
//! usuario.

use std::io;

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_ANY, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW,
    RegGetValueW, RegSetKeyValueW,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::preferencias::Preferencias;

/// Programas que Windows lanza al iniciar sesión el usuario actual.
const CLAVE_RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Interruptores de Configuración ▸ Aplicaciones ▸ Inicio para los programas de [`CLAVE_RUN`].
const CLAVE_APROBADOS: PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");

/// Entrada de juice en el inicio de Windows.
pub struct Inicio {
    /// Nombre del valor en la clave Run (`juice`; otro en los tests).
    nombre_valor: HSTRING,
}

impl Inicio {
    /// La entrada real de juice (valor `juice`).
    pub fn de_juice() -> Inicio {
        Inicio::con_nombre("juice")
    }

    /// Una entrada con otro nombre de valor (para probar sin tocar la de juice).
    pub fn con_nombre(nombre_valor: &str) -> Inicio {
        Inicio {
            nombre_valor: HSTRING::from(nombre_valor),
        }
    }

    /// Si Windows lanzará juice al iniciar sesión: el valor existe en la clave Run y el
    /// usuario no lo ha apagado en Configuración ▸ Aplicaciones ▸ Inicio.
    ///
    /// No se exige que apunte a este `.exe`: si apunta a otra copia de juice, la marca del
    /// menú sigue diciendo la verdad (juice se iniciará con Windows) y desactivarlo la
    /// quita. Activarlo de nuevo sí lo hace apuntar a este `.exe`.
    pub fn esta_activo(&self) -> bool {
        let existe = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                CLAVE_RUN,
                &self.nombre_valor,
                RRF_RT_ANY,
                None,
                None,
                None,
            )
        }
        .is_ok();
        existe && !self.apagado_en_configuracion()
    }

    /// Comando registrado en la clave Run (`None` si no hay valor).
    pub fn comando_registrado(&self) -> Option<String> {
        let mut tamano = 0u32;
        let consulta = |datos: Option<*mut core::ffi::c_void>, tamano: &mut u32| unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                CLAVE_RUN,
                &self.nombre_valor,
                RRF_RT_REG_SZ,
                None,
                datos,
                Some(tamano),
            )
        };
        consulta(None, &mut tamano).ok().ok()?;
        let mut texto = vec![0u16; (tamano as usize).div_ceil(2)];
        consulta(Some(texto.as_mut_ptr().cast()), &mut tamano)
            .ok()
            .ok()?;
        let largo = texto.iter().position(|&c| c == 0).unwrap_or(texto.len());
        Some(String::from_utf16_lossy(&texto[..largo]))
    }

    /// Registra este `.exe` (con su ruta entre comillas) para iniciarse con Windows y
    /// vuelve a encender el interruptor de Configuración si el usuario lo había apagado.
    pub fn activar(&self) -> io::Result<()> {
        self.activar_para(&std::env::current_exe()?)
    }

    /// Como [`Inicio::activar`], pero para el `.exe` de la ruta `exe` (lo usa el
    /// instalador, que no es juice).
    pub fn activar_para(&self, exe: &std::path::Path) -> io::Result<()> {
        let comando: Vec<u16> = format!("\"{}\"", exe.display())
            .encode_utf16()
            .chain([0])
            .collect();
        resultado(unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                CLAVE_RUN,
                &self.nombre_valor,
                REG_SZ.0,
                Some(comando.as_ptr().cast()),
                (comando.len() * size_of::<u16>()) as u32,
            )
        })?;
        self.borrar(CLAVE_APROBADOS)
    }

    /// Quita juice del inicio de Windows. Si no estaba, no es un error.
    pub fn desactivar(&self) -> io::Result<()> {
        self.borrar(CLAVE_RUN)?;
        self.borrar(CLAVE_APROBADOS)
    }

    /// El usuario apagó el interruptor en Configuración ▸ Aplicaciones ▸ Inicio: Windows lo
    /// anota con el bit bajo del primer byte del valor binario a 1 (02 encendido,
    /// 03 apagado).
    fn apagado_en_configuracion(&self) -> bool {
        let mut datos = [0u8; 64];
        let mut tamano = datos.len() as u32;
        let leido = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                CLAVE_APROBADOS,
                &self.nombre_valor,
                RRF_RT_REG_BINARY,
                None,
                Some(datos.as_mut_ptr().cast()),
                Some(&mut tamano),
            )
        };
        leido.is_ok() && tamano > 0 && datos[0] & 1 == 1
    }

    /// Borra el valor de esta entrada en `clave`; si no existe, no es un error.
    fn borrar(&self, clave: PCWSTR) -> io::Result<()> {
        let borrado = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, clave, &self.nombre_valor) };
        if borrado == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        resultado(borrado)
    }
}

/// Al arrancar juice: dice si toca activar el inicio con Windows (solo en el primer
/// arranque) y deja anotado en las preferencias que el primer arranque ya se hizo, para
/// no volver a activarlo nunca por su cuenta aunque el usuario lo desactive.
pub fn al_arrancar(preferencias: &mut Preferencias) -> bool {
    !std::mem::replace(&mut preferencias.primer_arranque_hecho, true)
}

fn resultado(codigo: WIN32_ERROR) -> io::Result<()> {
    if codigo.is_ok() {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(codigo.0 as i32))
    }
}
