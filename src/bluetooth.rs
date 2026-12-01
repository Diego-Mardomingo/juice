//! Origen Bluetooth Classic: los Dispositivos emparejados que comunican su Nivel a Windows.
//!
//! - El Nivel es la propiedad `DEVPKEY_Bluetooth_Battery` del nodo de manos libres
//!   (`BTHENUM\{0000111E-…}_…_<dirección>_…`). Windows la conserva aunque el Dispositivo
//!   se desconecte, así que por sí sola no dice si está Conectado.
//! - Conectado, clase de dispositivo y nombre salen de `BluetoothFindFirstDevice`.
//!
//! Solo se devuelven los Dispositivos que exponen Nivel.

use std::collections::HashMap;

use windows::Win32::Devices::Bluetooth::{
    BLUETOOTH_DEVICE_INFO, BLUETOOTH_DEVICE_SEARCH_PARAMS, BluetoothFindDeviceClose,
    BluetoothFindFirstDevice, BluetoothFindNextDevice,
};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GETIDLIST_FILTER_ENUMERATOR, CM_GETIDLIST_FILTER_PRESENT, CM_Get_DevNode_PropertyW,
    CM_Get_Device_ID_List_SizeW, CM_Get_Device_ID_ListW, CM_LOCATE_DEVNODE_NORMAL,
    CM_Locate_DevNodeW, CR_BUFFER_SMALL, CR_NO_SUCH_VALUE, CR_SUCCESS,
};
use windows::Win32::Devices::Properties::{DEVPROP_TYPE_BYTE, DEVPROPTYPE};
use windows::Win32::Foundation::{DEVPROPKEY, ERROR_NO_MORE_ITEMS};
use windows::core::{GUID, PCWSTR, w};

use crate::nucleo::{Lectura, TipoDispositivo};

/// `DEVPKEY_Bluetooth_Battery`: Nivel (byte 0–100) que el Dispositivo comunica por HFP.
const DEVPKEY_BLUETOOTH_BATTERY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5),
    pid: 2,
};

/// Prefijo de los nodos de manos libres (perfil HFP, lado pasarela de audio).
const PREFIJO_HFP: &str = r"BTHENUM\{0000111E-0000-1000-8000-00805F9B34FB}";

/// Resultado de un ciclo de lectura: las lecturas y los fallos que hubo por el camino.
#[derive(Debug, Default)]
pub struct Ciclo {
    pub lecturas: Vec<Lectura>,
    pub fallos: Vec<String>,
}

/// Lee todos los Dispositivos Bluetooth que exponen Nivel. Nunca falla: lo que no se puede
/// leer se anota en [`Ciclo::fallos`] y ese Dispositivo no aparece en este ciclo.
pub fn leer() -> Ciclo {
    let mut ciclo = Ciclo::default();
    let niveles = niveles_por_direccion(&mut ciclo.fallos);
    if niveles.is_empty() {
        return ciclo;
    }
    for d in emparejados(&mut ciclo.fallos) {
        if let Some(&nivel) = niveles.get(&d.direccion) {
            ciclo.lecturas.push(Lectura {
                id: format!("bt:{:012X}", d.direccion),
                nombre: d.nombre,
                tipo: tipo_por_clase(d.clase),
                nivel,
                conectado: d.conectado,
                dormido: false,
                bateria: None,
            });
        }
    }
    ciclo
}

struct Emparejado {
    direccion: u64,
    nombre: String,
    clase: u32,
    conectado: bool,
}

/// Dispositivos Bluetooth Classic emparejados, sin buscar nuevos (no hay espera).
fn emparejados(fallos: &mut Vec<String>) -> Vec<Emparejado> {
    let parametros = BLUETOOTH_DEVICE_SEARCH_PARAMS {
        dwSize: size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
        fReturnAuthenticated: true.into(),
        fReturnRemembered: true.into(),
        fReturnUnknown: false.into(),
        fReturnConnected: true.into(),
        fIssueInquiry: false.into(),
        cTimeoutMultiplier: 0,
        hRadio: Default::default(),
    };
    let mut info = BLUETOOTH_DEVICE_INFO {
        dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
        ..Default::default()
    };
    let mut lista = Vec::new();
    unsafe {
        let busqueda = match BluetoothFindFirstDevice(&parametros, &mut info) {
            Ok(b) => b,
            Err(e) => {
                // Sin Dispositivos emparejados no es un fallo.
                if e.code() != ERROR_NO_MORE_ITEMS.to_hresult() {
                    fallos.push(format!("bluetooth: no se pudieron enumerar: {e}"));
                }
                return lista;
            }
        };
        loop {
            let largo = info
                .szName
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(info.szName.len());
            let nombre = String::from_utf16_lossy(&info.szName[..largo]);
            lista.push(Emparejado {
                direccion: info.Address.Anonymous.ullLong & 0xFFFF_FFFF_FFFF,
                nombre: if nombre.trim().is_empty() {
                    "Dispositivo Bluetooth".into()
                } else {
                    nombre
                },
                clase: info.ulClassofDevice,
                conectado: info.fConnected.as_bool(),
            });
            if let Err(e) = BluetoothFindNextDevice(busqueda, &mut info) {
                if e.code() != ERROR_NO_MORE_ITEMS.to_hresult() {
                    fallos.push(format!("bluetooth: la enumeración se cortó: {e}"));
                }
                break;
            }
        }
        let _ = BluetoothFindDeviceClose(busqueda);
    }
    lista
}

/// Nivel de cada nodo de manos libres presente, por dirección Bluetooth.
fn niveles_por_direccion(fallos: &mut Vec<String>) -> HashMap<u64, u8> {
    let mut niveles = HashMap::new();
    for id in nodos_bthenum(fallos) {
        if !id.to_ascii_uppercase().starts_with(PREFIJO_HFP) {
            continue;
        }
        let Some(direccion) = direccion_de_instancia(&id) else {
            continue;
        };
        match nivel_del_nodo(&id) {
            Ok(Some(nivel)) => {
                niveles.insert(direccion, nivel);
            }
            Ok(None) => {} // Este Dispositivo no comunica su Nivel.
            Err(e) => fallos.push(format!("bluetooth: no se pudo leer el Nivel de {id}: {e}")),
        }
    }
    niveles
}

/// Identificadores de instancia de los nodos presentes del enumerador `BTHENUM`.
fn nodos_bthenum(fallos: &mut Vec<String>) -> Vec<String> {
    let filtro = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
    // La lista puede crecer entre medir y pedir: se reintenta un par de veces.
    for _ in 0..3 {
        unsafe {
            let mut largo = 0u32;
            let r = CM_Get_Device_ID_List_SizeW(&mut largo, w!("BTHENUM"), filtro);
            if r != CR_SUCCESS {
                fallos.push(format!("bluetooth: CM_Get_Device_ID_List_Size = {}", r.0));
                return Vec::new();
            }
            let mut buffer = vec![0u16; largo as usize];
            let r = CM_Get_Device_ID_ListW(w!("BTHENUM"), &mut buffer, filtro);
            if r == CR_BUFFER_SMALL {
                continue;
            }
            if r != CR_SUCCESS {
                fallos.push(format!("bluetooth: CM_Get_Device_ID_List = {}", r.0));
                return Vec::new();
            }
            return buffer
                .split(|&c| c == 0)
                .filter(|id| !id.is_empty())
                .map(String::from_utf16_lossy)
                .collect();
        }
    }
    fallos.push("bluetooth: la lista de nodos cambia sin parar".into());
    Vec::new()
}

/// Lee `DEVPKEY_Bluetooth_Battery` de un nodo. `None` si el nodo no la tiene.
fn nivel_del_nodo(id: &str) -> Result<Option<u8>, String> {
    let id_ancho: Vec<u16> = id.encode_utf16().chain([0]).collect();
    unsafe {
        let mut nodo = 0u32;
        let r = CM_Locate_DevNodeW(
            &mut nodo,
            PCWSTR(id_ancho.as_ptr()),
            CM_LOCATE_DEVNODE_NORMAL,
        );
        if r != CR_SUCCESS {
            return Err(format!("CM_Locate_DevNode = {}", r.0));
        }
        let mut tipo = DEVPROPTYPE::default();
        // Holgura para poder ver qué tipo trae si no es el byte esperado.
        let mut valor = [0u8; 8];
        let mut tamano = valor.len() as u32;
        let r = CM_Get_DevNode_PropertyW(
            nodo,
            &DEVPKEY_BLUETOOTH_BATTERY,
            &mut tipo,
            Some(valor.as_mut_ptr()),
            &mut tamano,
            0,
        );
        if r == CR_NO_SUCH_VALUE {
            // El Dispositivo no comunica su Nivel.
            return Ok(None);
        }
        if r != CR_SUCCESS {
            return Err(format!("CM_Get_DevNode_Property = {}", r.0));
        }
        if tipo != DEVPROP_TYPE_BYTE || tamano != 1 {
            return Err(format!(
                "propiedad de tipo {} y {tamano} bytes (se esperaba un byte)",
                tipo.0
            ));
        }
        Ok(Some(valor[0]))
    }
}

/// Dirección Bluetooth al final del identificador de instancia de un nodo `BTHENUM`:
/// `BTHENUM\{…}_LOCALMFG&0046\B&1A2B3C4&0&AABBCCDDEEFF_C00000000` → `0xAABBCCDDEEFF`.
fn direccion_de_instancia(id: &str) -> Option<u64> {
    let ultimo = id.rsplit('&').next()?;
    let hex = ultimo.split('_').next()?;
    if hex.len() != 12 {
        return None;
    }
    u64::from_str_radix(hex, 16).ok().filter(|&d| d != 0)
}

/// Tipo de Dispositivo según su clase de dispositivo Bluetooth (Class of Device):
/// clase mayor en los bits 8–12, clase menor en los bits 2–7.
fn tipo_por_clase(clase: u32) -> TipoDispositivo {
    let mayor = (clase >> 8) & 0x1F;
    let menor = (clase >> 2) & 0x3F;
    match mayor {
        // Audio/vídeo: auriculares con micro, manos libres, cascos.
        0x04 => match menor {
            0x01 | 0x02 | 0x06 => TipoDispositivo::Cascos,
            _ => TipoDispositivo::Generico,
        },
        // Periférico: los dos bits altos dicen teclado / apuntador; los cuatro bajos, el subtipo.
        0x05 => match menor >> 4 {
            0b10 => TipoDispositivo::Raton,
            0b01 | 0b11 => TipoDispositivo::Teclado,
            _ => match menor & 0x0F {
                0x01 | 0x02 => TipoDispositivo::Mando,
                _ => TipoDispositivo::Generico,
            },
        },
        _ => TipoDispositivo::Generico,
    }
}
