//! Origen Bluetooth: los Dispositivos emparejados que comunican su Nivel a Windows.
//!
//! - **Classic** (cascos): el Nivel es la propiedad `DEVPKEY_Bluetooth_Battery` del nodo
//!   de manos libres (`BTHENUM\{0000111E-…}_…_<dirección>_…`). Windows la conserva aunque
//!   el Dispositivo se desconecte, así que por sí sola no dice si está Conectado.
//!   Conectado, clase de dispositivo y nombre salen de `BluetoothFindFirstDevice`.
//! - **Low Energy** (mando de Xbox, ratones y teclados BLE): Windows lee el servicio de
//!   batería GATT (`0x180F`) y deja el Nivel en la misma propiedad, pero del nodo del
//!   Dispositivo (`BTHLE\DEV_<dirección>\…`). Conectado, nombre y categoría salen de
//!   ese mismo nodo. Los teléfonos no son periféricos: no se devuelven.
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
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_FriendlyName, DEVPKEY_DeviceContainer_Category, DEVPROP_TYPE_BOOLEAN,
    DEVPROP_TYPE_BYTE, DEVPROP_TYPE_STRING, DEVPROP_TYPE_STRING_LIST, DEVPROPTYPE,
};
use windows::Win32::Foundation::{DEVPROPKEY, ERROR_NO_MORE_ITEMS};
use windows::core::{GUID, PCWSTR};

use crate::nucleo::{Lectura, TipoDispositivo};

/// `DEVPKEY_Bluetooth_Battery`: Nivel (byte 0–100) que el Dispositivo comunica por HFP.
const DEVPKEY_BLUETOOTH_BATTERY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5),
    pid: 2,
};

/// Si el Dispositivo está conectado ahora mismo (booleano del nodo del Dispositivo).
const DEVPKEY_DEVICE_CONECTADO: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x83da6326_97a6_4088_9453_a1923f573b29),
    pid: 15,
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
    leer_classic(&mut ciclo);
    leer_low_energy(&mut ciclo);
    ciclo
}

/// Identidad de un Dispositivo Bluetooth (Classic o LE) por su dirección.
fn id_de(direccion: u64) -> String {
    format!("bt:{direccion:012X}")
}

fn leer_classic(ciclo: &mut Ciclo) {
    let niveles = niveles_por_direccion(&mut ciclo.fallos);
    if niveles.is_empty() {
        return;
    }
    for d in emparejados(&mut ciclo.fallos) {
        if let Some(&nivel) = niveles.get(&d.direccion) {
            ciclo.lecturas.push(Lectura {
                id: id_de(d.direccion),
                tipo: tipo_por_clase(d.clase).precisar_mando(&d.nombre),
                nombre: d.nombre,
                nivel,
                conectado: d.conectado,
                dormido: false,
                cargando: false,
                bateria: None,
            });
        }
    }
}

/// Los Dispositivos Bluetooth LE con Nivel. Si uno ya salió por Classic (misma dirección),
/// no se repite.
fn leer_low_energy(ciclo: &mut Ciclo) {
    for id in nodos("BTHLE", &mut ciclo.fallos) {
        let Some(direccion) = direccion_de_nodo_le(&id) else {
            continue;
        };
        let id_dispositivo = id_de(direccion);
        if ciclo.lecturas.iter().any(|l| l.id == id_dispositivo) {
            continue;
        }
        let nodo = match localizar(&id) {
            Ok(n) => n,
            Err(e) => {
                ciclo.fallos.push(format!("bluetooth: {id}: {e}"));
                continue;
            }
        };
        let nivel = match nivel_de(nodo) {
            Ok(Some(nivel)) => nivel,
            Ok(None) => continue, // Este Dispositivo no comunica su Nivel.
            Err(e) => {
                ciclo
                    .fallos
                    .push(format!("bluetooth: no se pudo leer el Nivel de {id}: {e}"));
                continue;
            }
        };
        let categorias = lista_de_cadenas(nodo, &DEVPKEY_DeviceContainer_Category);
        if es_telefono(&categorias) {
            continue;
        }
        let nombre = cadena(nodo, &DEVPKEY_Device_FriendlyName)
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| "Dispositivo Bluetooth".into());
        ciclo.lecturas.push(Lectura {
            id: id_dispositivo,
            tipo: tipo_por_categoria(&categorias).precisar_mando(&nombre),
            nombre,
            nivel,
            conectado: booleano(nodo, &DEVPKEY_DEVICE_CONECTADO).unwrap_or(false),
            dormido: false,
            cargando: false,
            bateria: None,
        });
    }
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
    for id in nodos("BTHENUM", fallos) {
        if !id.to_ascii_uppercase().starts_with(PREFIJO_HFP) {
            continue;
        }
        let Some(direccion) = direccion_de_instancia(&id) else {
            continue;
        };
        match localizar(&id).and_then(nivel_de) {
            Ok(Some(nivel)) => {
                niveles.insert(direccion, nivel);
            }
            Ok(None) => {} // Este Dispositivo no comunica su Nivel.
            Err(e) => fallos.push(format!("bluetooth: no se pudo leer el Nivel de {id}: {e}")),
        }
    }
    niveles
}

/// Identificadores de instancia de los nodos presentes de un enumerador (`BTHENUM`, `BTHLE`).
fn nodos(enumerador: &str, fallos: &mut Vec<String>) -> Vec<String> {
    let enumerador_ancho: Vec<u16> = enumerador.encode_utf16().chain([0]).collect();
    let enumerador_ancho = PCWSTR(enumerador_ancho.as_ptr());
    let filtro = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
    // La lista puede crecer entre medir y pedir: se reintenta un par de veces.
    for _ in 0..3 {
        unsafe {
            let mut largo = 0u32;
            let r = CM_Get_Device_ID_List_SizeW(&mut largo, enumerador_ancho, filtro);
            if r != CR_SUCCESS {
                fallos.push(format!("bluetooth: CM_Get_Device_ID_List_Size = {}", r.0));
                return Vec::new();
            }
            let mut buffer = vec![0u16; largo as usize];
            let r = CM_Get_Device_ID_ListW(enumerador_ancho, &mut buffer, filtro);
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

/// Localiza el nodo de un identificador de instancia.
fn localizar(id: &str) -> Result<u32, String> {
    let id_ancho: Vec<u16> = id.encode_utf16().chain([0]).collect();
    let mut nodo = 0u32;
    let r = unsafe {
        CM_Locate_DevNodeW(
            &mut nodo,
            PCWSTR(id_ancho.as_ptr()),
            CM_LOCATE_DEVNODE_NORMAL,
        )
    };
    if r != CR_SUCCESS {
        return Err(format!("CM_Locate_DevNode = {}", r.0));
    }
    Ok(nodo)
}

/// Valor en bruto y tipo de una propiedad de un nodo. `Ok(None)` si el nodo no la tiene.
fn propiedad(nodo: u32, clave: &DEVPROPKEY) -> Result<Option<(DEVPROPTYPE, Vec<u8>)>, String> {
    let mut valor = vec![0u8; 64];
    // Si no cabe, se mide y se vuelve a pedir (una vez basta: el valor no crece solo).
    for _ in 0..2 {
        let mut tipo = DEVPROPTYPE::default();
        let mut tamano = valor.len() as u32;
        let r = unsafe {
            CM_Get_DevNode_PropertyW(
                nodo,
                clave,
                &mut tipo,
                Some(valor.as_mut_ptr()),
                &mut tamano,
                0,
            )
        };
        match r {
            CR_SUCCESS => {
                valor.truncate(tamano as usize);
                return Ok(Some((tipo, valor)));
            }
            CR_NO_SUCH_VALUE => return Ok(None),
            CR_BUFFER_SMALL => valor.resize(tamano as usize, 0),
            otro => return Err(format!("CM_Get_DevNode_Property = {}", otro.0)),
        }
    }
    Err("CM_Get_DevNode_Property: el valor no cabe".into())
}

/// Lee `DEVPKEY_Bluetooth_Battery` de un nodo. `None` si el nodo no la tiene.
fn nivel_de(nodo: u32) -> Result<Option<u8>, String> {
    match propiedad(nodo, &DEVPKEY_BLUETOOTH_BATTERY)? {
        None => Ok(None),
        Some((tipo, valor)) if tipo == DEVPROP_TYPE_BYTE && valor.len() == 1 => Ok(Some(valor[0])),
        Some((tipo, valor)) => Err(format!(
            "propiedad de tipo {} y {} bytes (se esperaba un byte)",
            tipo.0,
            valor.len()
        )),
    }
}

/// Un booleano de un nodo; `None` si no lo tiene o no es booleano.
fn booleano(nodo: u32, clave: &DEVPROPKEY) -> Option<bool> {
    match propiedad(nodo, clave) {
        Ok(Some((tipo, valor))) if tipo == DEVPROP_TYPE_BOOLEAN && valor.len() == 1 => {
            Some(valor[0] != 0)
        }
        _ => None,
    }
}

/// Las cadenas UTF-16 terminadas en cero de un valor en bruto.
fn cadenas_de(valor: &[u8]) -> Vec<String> {
    let anchos: Vec<u16> = valor
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&par| u16::from_le_bytes(par))
        .collect();
    anchos
        .split(|&c| c == 0)
        .filter(|c| !c.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

/// Una cadena de un nodo; `None` si no la tiene.
fn cadena(nodo: u32, clave: &DEVPROPKEY) -> Option<String> {
    match propiedad(nodo, clave) {
        Ok(Some((tipo, valor))) if tipo == DEVPROP_TYPE_STRING => {
            cadenas_de(&valor).into_iter().next()
        }
        _ => None,
    }
}

/// Una lista de cadenas de un nodo; vacía si no la tiene.
fn lista_de_cadenas(nodo: u32, clave: &DEVPROPKEY) -> Vec<String> {
    match propiedad(nodo, clave) {
        Ok(Some((tipo, valor))) if tipo == DEVPROP_TYPE_STRING_LIST => cadenas_de(&valor),
        _ => Vec::new(),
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

/// Dirección Bluetooth del nodo de un Dispositivo LE:
/// `BTHLE\DEV_AABBCCDDEEFF\B&1A2B3C4&0&AABBCCDDEEFF` → `0xAABBCCDDEEFF`. `None` si el
/// identificador no es de ese tipo.
pub fn direccion_de_nodo_le(id: &str) -> Option<u64> {
    let mut partes = id.split('\\');
    if !partes.next()?.eq_ignore_ascii_case("BTHLE") {
        return None;
    }
    let dispositivo = partes.next()?;
    let hex = dispositivo
        .get(..4)
        .filter(|p| p.eq_ignore_ascii_case("DEV_"))
        .and(dispositivo.get(4..))?;
    if hex.len() != 12 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u64::from_str_radix(hex, 16).ok().filter(|&d| d != 0)
}

/// Si las categorías de Windows de un Dispositivo (`DEVPKEY_DeviceContainer_Category`,
/// como `Communication.Phone`) dicen que es un teléfono.
pub fn es_telefono(categorias: &[String]) -> bool {
    categorias
        .iter()
        .any(|c| c.starts_with("Communication.Phone"))
}

/// Tipo de Dispositivo según sus categorías de Windows (`Input.Gaming.Gamepad`,
/// `Input.Mouse`…).
pub fn tipo_por_categoria(categorias: &[String]) -> TipoDispositivo {
    for c in categorias {
        if c.starts_with("Input.Gaming") {
            return TipoDispositivo::Mando;
        }
        if c.starts_with("Input.Mouse") {
            return TipoDispositivo::Raton;
        }
        if c.starts_with("Input.Keyboard") {
            return TipoDispositivo::Teclado;
        }
        if c.starts_with("Audio.Head") || c.starts_with("Communication.Headset") {
            return TipoDispositivo::Cascos;
        }
    }
    TipoDispositivo::Generico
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
