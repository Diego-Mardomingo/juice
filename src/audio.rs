//! Audio: las Salidas de audio de Windows por Core Audio (COM), en el hilo de UI.
//!
//! - [`Audio::leer`] da la instantánea: Salidas activas, la actual, su Volumen y si está
//!   silenciada.
//! - [`Audio::fijar_volumen`] y [`Audio::fijar_silencio`] cambian la actual.
//! - [`Audio::cambiar_salida`] la cambia por otra con `IPolicyConfig`, una interfaz no
//!   documentada (la usan EarTrumpet y SoundSwitch): puede dejar de funcionar con una
//!   actualización de Windows, y entonces solo se registra el fallo.
//!
//! Windows avisa de los cambios (`IMMNotificationClient` para las Salidas,
//! `IAudioEndpointVolumeCallback` para el Volumen de la actual) desde sus propios hilos;
//! los avisos llegan al hilo de UI como [`WM_JUICE_AUDIO`], como mucho uno pendiente de
//! cada clase.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Devices::FunctionDiscovery::{
    PKEY_Device_ContainerId, PKEY_Device_FriendlyName,
};
use windows::Win32::Foundation::{HWND, LPARAM, PROPERTYKEY, WPARAM};
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, DEVICE_STATE_ACTIVE, EDataFlow, ERole, IMMDevice,
    IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator,
    PKEY_AudioEndpoint_FormFactor, eCommunications, eConsole, eMultimedia, eRender,
};
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PropVariantClear, PropVariantToGUID, PropVariantToStringAlloc, PropVariantToUInt32,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    STGM_READ,
};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
use windows_core::{GUID, HSTRING, PCWSTR, PWSTR, Result, implement};

use politica::IPolicyConfig;

use crate::selector::{InstantaneaAudio, SalidaAudio, TipoSalida, deducir_tipos};

/// Contenedor de Windows del propio PC (`{00000000-0000-0000-FFFF-FFFFFFFFFFFF}`).
const CONTENEDOR_DEL_PC: GUID = GUID::from_u128(0x00000000_0000_0000_ffff_ffffffffffff);

/// Mensaje que recibe el destino cuando algo ha cambiado en el audio. `wparam` lleva
/// [`AVISO_VOLUMEN`] o [`AVISO_SALIDAS`]; el destino llama a [`Audio::atendido`] al
/// atenderlo.
pub const WM_JUICE_AUDIO: u32 = WM_APP + 7;
/// Ha cambiado el Volumen o el silencio de la Salida actual.
pub const AVISO_VOLUMEN: usize = 0;
/// Ha cambiado la Salida actual o se ha conectado o desconectado alguna.
pub const AVISO_SALIDAS: usize = 1;

/// Envía los avisos al hilo de UI sin encolar más de uno de cada clase.
struct Avisador {
    /// HWND del destino, como número (se usa desde los hilos de Windows).
    destino: isize,
    pendientes: [AtomicBool; 2],
}

impl Avisador {
    fn avisar(&self, clase: usize) {
        if self.pendientes[clase].swap(true, Ordering::AcqRel) {
            return;
        }
        let enviado = unsafe {
            PostMessageW(
                Some(HWND(self.destino as *mut _)),
                WM_JUICE_AUDIO,
                WPARAM(clase),
                LPARAM(0),
            )
        };
        if enviado.is_err() {
            self.pendientes[clase].store(false, Ordering::Release);
        }
    }
}

#[implement(IMMNotificationClient)]
struct AvisosSalidas {
    avisador: Arc<Avisador>,
}

impl IMMNotificationClient_Impl for AvisosSalidas_Impl {
    fn OnDeviceStateChanged(&self, _id: &PCWSTR, _estado: DEVICE_STATE) -> Result<()> {
        self.avisador.avisar(AVISO_SALIDAS);
        Ok(())
    }

    fn OnDeviceAdded(&self, _id: &PCWSTR) -> Result<()> {
        self.avisador.avisar(AVISO_SALIDAS);
        Ok(())
    }

    fn OnDeviceRemoved(&self, _id: &PCWSTR) -> Result<()> {
        self.avisador.avisar(AVISO_SALIDAS);
        Ok(())
    }

    fn OnDefaultDeviceChanged(&self, flujo: EDataFlow, rol: ERole, _id: &PCWSTR) -> Result<()> {
        if flujo == eRender && rol == eMultimedia {
            self.avisador.avisar(AVISO_SALIDAS);
        }
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _id: &PCWSTR, clave: &PROPERTYKEY) -> Result<()> {
        // Windows avisa de muchas propiedades; solo interesa el nombre.
        if *clave == PKEY_Device_FriendlyName {
            self.avisador.avisar(AVISO_SALIDAS);
        }
        Ok(())
    }
}

#[implement(IAudioEndpointVolumeCallback)]
struct AvisosVolumen {
    avisador: Arc<Avisador>,
}

impl IAudioEndpointVolumeCallback_Impl for AvisosVolumen_Impl {
    fn OnNotify(&self, _datos: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        self.avisador.avisar(AVISO_VOLUMEN);
        Ok(())
    }
}

/// La Salida actual con su control de Volumen y el aviso registrado en él.
struct Actual {
    id: String,
    volumen: IAudioEndpointVolume,
    aviso: IAudioEndpointVolumeCallback,
}

impl Drop for Actual {
    fn drop(&mut self) {
        unsafe {
            let _ = self.volumen.UnregisterControlChangeNotify(&self.aviso);
        }
    }
}

/// Acceso a las Salidas de audio de Windows, con los avisos de cambio suscritos.
pub struct Audio {
    enumerador: IMMDeviceEnumerator,
    avisos_salidas: IMMNotificationClient,
    avisador: Arc<Avisador>,
    actual: Option<Actual>,
}

impl Audio {
    /// Prepara Core Audio en este hilo (que tiene que tener COM, como el de UI) y se
    /// suscribe a los cambios. `destino` recibe [`WM_JUICE_AUDIO`].
    pub fn iniciar(destino: HWND) -> Result<Self> {
        unsafe {
            // Puede devolver S_FALSE o RPC_E_CHANGED_MODE si el hilo ya tiene COM.
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let enumerador: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let avisador = Arc::new(Avisador {
                destino: destino.0 as isize,
                pendientes: [AtomicBool::new(false), AtomicBool::new(false)],
            });
            let avisos_salidas: IMMNotificationClient = AvisosSalidas {
                avisador: avisador.clone(),
            }
            .into();
            enumerador.RegisterEndpointNotificationCallback(&avisos_salidas)?;
            Ok(Self {
                enumerador,
                avisos_salidas,
                avisador,
                actual: None,
            })
        }
    }

    /// Marca como atendido el aviso de clase `clase` (el `wparam` de [`WM_JUICE_AUDIO`]):
    /// a partir de aquí se encola el siguiente.
    pub fn atendido(&self, clase: usize) {
        if let Some(pendiente) = self.avisador.pendientes.get(clase) {
            pendiente.store(false, Ordering::Release);
        }
    }

    /// Lee las Salidas activas, la actual y su Volumen. Si la actual ha cambiado, pasa a
    /// escuchar el Volumen de la nueva.
    pub fn leer(&mut self) -> Result<InstantaneaAudio> {
        let mut salidas = Vec::new();
        unsafe {
            let coleccion = self
                .enumerador
                .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            for i in 0..coleccion.GetCount()? {
                let endpoint = coleccion.Item(i)?;
                // Una Salida que no se deja leer (desconectándose) se salta.
                if let Ok(salida) = leer_salida(&endpoint) {
                    salidas.push(salida);
                }
            }
        }
        deducir_tipos(&mut salidas);
        let actual = unsafe {
            self.enumerador
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
        }
        .ok()
        .and_then(|d| Some((id_de(&d).ok()?, d)));
        let Some((id, endpoint)) = actual else {
            self.actual = None;
            return Ok(InstantaneaAudio {
                salidas,
                actual: None,
                volumen: 0,
                silenciado: false,
            });
        };
        if self.actual.as_ref().is_none_or(|a| a.id != id) {
            // La vieja se suelta (y deja de avisar) antes de escuchar la nueva.
            self.actual = None;
            self.actual = Some(self.escuchar(id.clone(), &endpoint)?);
        }
        let (volumen, silenciado) = self.leer_volumen().unwrap_or((0, false));
        Ok(InstantaneaAudio {
            salidas,
            actual: Some(id),
            volumen,
            silenciado,
        })
    }

    /// Volumen (0–100) y silencio de la Salida actual, sin volver a leer las Salidas.
    pub fn leer_volumen(&self) -> Option<(u8, bool)> {
        let actual = self.actual.as_ref()?;
        unsafe {
            let escalar = actual.volumen.GetMasterVolumeLevelScalar().ok()?;
            let silenciado = actual.volumen.GetMute().ok()?.as_bool();
            Some((
                (escalar * 100.0).round().clamp(0.0, 100.0) as u8,
                silenciado,
            ))
        }
    }

    /// Pone el Volumen (0–100) de la Salida actual.
    pub fn fijar_volumen(&self, volumen: u8) -> Result<()> {
        let Some(actual) = &self.actual else {
            return Ok(());
        };
        let escalar = f32::from(volumen.min(100)) / 100.0;
        unsafe {
            actual
                .volumen
                .SetMasterVolumeLevelScalar(escalar, std::ptr::null())
        }
    }

    /// Silencia la Salida actual o le quita el silencio.
    pub fn fijar_silencio(&self, silenciado: bool) -> Result<()> {
        let Some(actual) = &self.actual else {
            return Ok(());
        };
        unsafe { actual.volumen.SetMute(silenciado, std::ptr::null()) }
    }

    /// Hace predeterminada la Salida `id` para el sonido general (consola y multimedia) y
    /// para las comunicaciones.
    pub fn cambiar_salida(&self, id: &str) -> Result<()> {
        let id = HSTRING::from(id);
        unsafe {
            let politica: IPolicyConfig =
                CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)?;
            for rol in [eConsole, eMultimedia, eCommunications] {
                politica::predeterminar(&politica, PCWSTR(id.as_ptr()), rol)?;
            }
        }
        Ok(())
    }

    /// Escucha los cambios de Volumen de la Salida `endpoint`.
    fn escuchar(&self, id: String, endpoint: &IMMDevice) -> Result<Actual> {
        unsafe {
            let volumen: IAudioEndpointVolume = endpoint.Activate(CLSCTX_ALL, None)?;
            let aviso: IAudioEndpointVolumeCallback = AvisosVolumen {
                avisador: self.avisador.clone(),
            }
            .into();
            volumen.RegisterControlChangeNotify(&aviso)?;
            Ok(Actual { id, volumen, aviso })
        }
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.actual = None;
        unsafe {
            let _ = self
                .enumerador
                .UnregisterEndpointNotificationCallback(&self.avisos_salidas);
        }
    }
}

/// Identificador del endpoint de una Salida.
fn id_de(endpoint: &IMMDevice) -> Result<String> {
    unsafe {
        let id: PWSTR = endpoint.GetId()?;
        let texto = id.to_string();
        CoTaskMemFree(Some(id.0 as *const _));
        texto.map_err(|_| windows::core::Error::from(windows::Win32::Foundation::E_UNEXPECTED))
    }
}

fn leer_salida(endpoint: &IMMDevice) -> Result<SalidaAudio> {
    let id = id_de(endpoint)?;
    unsafe {
        let propiedades = endpoint.OpenPropertyStore(STGM_READ)?;
        let nombre = propiedad(&propiedades, &PKEY_Device_FriendlyName, |v| {
            let texto = PropVariantToStringAlloc(v)?;
            let nombre = texto.to_string().unwrap_or_default();
            CoTaskMemFree(Some(texto.0 as *const _));
            Ok(nombre)
        })?;
        // Sin factor de forma: genérico.
        let tipo = propiedad(&propiedades, &PKEY_AudioEndpoint_FormFactor, |v| {
            PropVariantToUInt32(v)
        })
        .map_or(TipoSalida::Generico, TipoSalida::de_forma);
        // El contenedor del propio PC lo comparten todas las Salidas internas: no cuenta.
        let aparato = propiedad(&propiedades, &PKEY_Device_ContainerId, |v| {
            PropVariantToGUID(v)
        })
        .ok()
        .filter(|g| *g != CONTENEDOR_DEL_PC)
        .map(|g| format!("{g:?}"));
        Ok(SalidaAudio {
            id,
            nombre,
            tipo,
            aparato,
        })
    }
}

/// Lee la propiedad `clave` y la convierte con `convertir`, liberando el PROPVARIANT.
fn propiedad<T>(
    propiedades: &IPropertyStore,
    clave: &PROPERTYKEY,
    convertir: impl FnOnce(&PROPVARIANT) -> Result<T>,
) -> Result<T> {
    unsafe {
        let mut valor = propiedades.GetValue(clave)?;
        let resultado = convertir(&valor);
        let _ = PropVariantClear(&mut valor);
        resultado
    }
}

// ---------- IPolicyConfig (no documentada) ----------

/// `CPolicyConfigClient`.
const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

/// `IPolicyConfig` de Windows 7 en adelante (la misma que usan EarTrumpet y SoundSwitch).
/// Solo se usa `SetDefaultEndpoint`; los métodos anteriores están para que el orden de la
/// tabla sea el bueno.
#[allow(non_snake_case)]
mod politica {
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::Media::Audio::ERole;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows_core::{HRESULT, IUnknown, IUnknown_Vtbl, PCWSTR, interface};

    /// Hace `id` predeterminada para el `rol`.
    pub unsafe fn predeterminar(
        politica: &IPolicyConfig,
        id: PCWSTR,
        rol: ERole,
    ) -> windows_core::Result<()> {
        unsafe { politica.SetDefaultEndpoint(id, rol).ok() }
    }

    #[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    pub unsafe trait IPolicyConfig: IUnknown {
        fn GetMixFormat(&self, id: PCWSTR, formato: *mut *mut core::ffi::c_void) -> HRESULT;
        fn GetDeviceFormat(
            &self,
            id: PCWSTR,
            por_defecto: i32,
            formato: *mut *mut core::ffi::c_void,
        ) -> HRESULT;
        fn ResetDeviceFormat(&self, id: PCWSTR) -> HRESULT;
        fn SetDeviceFormat(
            &self,
            id: PCWSTR,
            formato: *mut core::ffi::c_void,
            mezcla: *mut core::ffi::c_void,
        ) -> HRESULT;
        fn GetProcessingPeriod(
            &self,
            id: PCWSTR,
            por_defecto: i32,
            periodo: *mut i64,
            minimo: *mut i64,
        ) -> HRESULT;
        fn SetProcessingPeriod(&self, id: PCWSTR, periodo: *mut i64) -> HRESULT;
        fn GetShareMode(&self, id: PCWSTR, modo: *mut core::ffi::c_void) -> HRESULT;
        fn SetShareMode(&self, id: PCWSTR, modo: *mut core::ffi::c_void) -> HRESULT;
        fn GetPropertyValue(
            &self,
            id: PCWSTR,
            clave: *const PROPERTYKEY,
            valor: *mut PROPVARIANT,
        ) -> HRESULT;
        fn SetPropertyValue(
            &self,
            id: PCWSTR,
            clave: *const PROPERTYKEY,
            valor: *mut PROPVARIANT,
        ) -> HRESULT;
        fn SetDefaultEndpoint(&self, id: PCWSTR, rol: ERole) -> HRESULT;
        fn SetEndpointVisibility(&self, id: PCWSTR, visible: i32) -> HRESULT;
    }
}
