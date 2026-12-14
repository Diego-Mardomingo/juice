//! Diagnóstico: dónde acaban las apps de la barra y cuánto sitio libre queda.

use juice::apps::{espacio_libre, fin_de_las_apps};
use juice::barra::medir_entorno;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};

fn main() -> windows::core::Result<()> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let uia: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)? };
    let inicio = std::time::Instant::now();
    let fin = fin_de_las_apps(&uia)?;
    let tarda = inicio.elapsed();
    let entorno = medir_entorno();
    println!("fin de las apps: {fin:?} (en {tarda:?})");
    if let (Some(fin), Some(e)) = (fin, entorno) {
        println!(
            "bandeja en x={}, escala {} %: {} px libres",
            e.borde_bandeja,
            e.dpi * 100 / 96,
            espacio_libre(e.borde_bandeja, fin, e.escala())
        );
    }
    Ok(())
}
