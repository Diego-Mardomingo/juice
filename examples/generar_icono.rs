//! Genera `assets/juice.ico` (jarra B1, 16–256 px) con el propio Dibujo de juice.
//!
//! Uso: `cargo run --example generar_icono`
//!
//! El contorno usa el color del tema oscuro (`#F5F5F5`): el usuario usa Windows en
//! tema oscuro, así que el Explorador y el Administrador de tareas lo muestran sobre fondo oscuro.

use juice::dibujo::{Pintor, Tema, codificar_png};

const LADOS: [u32; 8] = [16, 20, 24, 32, 40, 48, 64, 256];

fn main() -> windows::core::Result<()> {
    let pintor = Pintor::nuevo()?;
    let mut pngs = Vec::new();
    for lado in LADOS {
        pngs.push(codificar_png(&pintor.dibujar_icono(lado, Tema::Oscuro)?)?);
    }

    // Formato ICO con imágenes PNG embebidas (admitido desde Windows Vista).
    let mut ico = Vec::new();
    ico.extend_from_slice(&[0, 0, 1, 0]);
    ico.extend_from_slice(&(LADOS.len() as u16).to_le_bytes());
    let mut desplazamiento = 6 + 16 * LADOS.len() as u32;
    for (lado, png) in LADOS.iter().zip(&pngs) {
        let byte_lado = if *lado >= 256 { 0 } else { *lado as u8 };
        ico.extend_from_slice(&[byte_lado, byte_lado, 0, 0]);
        ico.extend_from_slice(&1u16.to_le_bytes()); // planos
        ico.extend_from_slice(&32u16.to_le_bytes()); // bits por píxel
        ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
        ico.extend_from_slice(&desplazamiento.to_le_bytes());
        desplazamiento += png.len() as u32;
    }
    for png in &pngs {
        ico.extend_from_slice(png);
    }

    let ruta = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/juice.ico");
    std::fs::write(ruta, &ico).expect("escribir assets/juice.ico");
    println!("{ruta}: {} bytes, {} tamaños", ico.len(), LADOS.len());
    Ok(())
}
