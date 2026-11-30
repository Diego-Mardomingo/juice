//! Genera los iconos de la jarra (16–256 px) con el propio Dibujo de juice:
//!
//! - `assets/juice.ico`: contorno claro (`#F5F5F5`), para fondos oscuros. Es el icono
//!   principal del `.exe` (el usuario usa Windows en tema oscuro).
//! - `assets/juice-contorno-oscuro.ico`: contorno oscuro (`#1A1A1A`), para fondos claros.
//!
//! Uso: `cargo run --example generar_icono`

use juice::dibujo::{Pintor, Tema, codificar_png};

const LADOS: [u32; 8] = [16, 20, 24, 32, 40, 48, 64, 256];

fn main() -> windows::core::Result<()> {
    let pintor = Pintor::nuevo()?;
    for (tema, archivo) in [
        (Tema::Oscuro, "juice.ico"),
        (Tema::Claro, "juice-contorno-oscuro.ico"),
    ] {
        let mut pngs = Vec::new();
        for lado in LADOS {
            pngs.push(codificar_png(&pintor.dibujar_icono(lado, tema)?)?);
        }
        let ico = empaquetar_ico(&pngs);
        let ruta = format!("{}/assets/{archivo}", env!("CARGO_MANIFEST_DIR"));
        std::fs::write(&ruta, &ico).expect("escribir el icono");
        println!("{ruta}: {} bytes, {} tamaños", ico.len(), LADOS.len());
    }
    Ok(())
}

/// Formato ICO con imágenes PNG embebidas (admitido desde Windows Vista), una por lado de `LADOS`.
fn empaquetar_ico(pngs: &[Vec<u8>]) -> Vec<u8> {
    let mut ico = Vec::new();
    ico.extend_from_slice(&[0, 0, 1, 0]);
    ico.extend_from_slice(&(LADOS.len() as u16).to_le_bytes());
    let mut desplazamiento = 6 + 16 * LADOS.len() as u32;
    for (lado, png) in LADOS.iter().zip(pngs) {
        let byte_lado = if *lado >= 256 { 0 } else { *lado as u8 };
        ico.extend_from_slice(&[byte_lado, byte_lado, 0, 0]);
        ico.extend_from_slice(&1u16.to_le_bytes()); // planos
        ico.extend_from_slice(&32u16.to_le_bytes()); // bits por píxel
        ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
        ico.extend_from_slice(&desplazamiento.to_le_bytes());
        desplazamiento += png.len() as u32;
    }
    for png in pngs {
        ico.extend_from_slice(png);
    }
    ico
}
