//! Monta el instalador: pega `target/release/juice.exe` al final de
//! `target/release/juice-setup.exe` y deja el resultado en
//! `target/release/instalador/juice-setup.exe`.
//!
//! `cargo build --release && cargo run --release --example empaquetar`

use std::path::Path;

use juice::instalacion::{empaquetar, extraer};

fn main() -> std::io::Result<()> {
    let release = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("release");
    let instalador = std::fs::read(release.join("juice-setup.exe"))?;
    let programa = std::fs::read(release.join("juice.exe"))?;
    let paquete = empaquetar(&instalador, &programa);
    assert_eq!(extraer(&paquete), Some(programa.as_slice()));
    let destino = release.join("instalador");
    std::fs::create_dir_all(&destino)?;
    let ruta = destino.join("juice-setup.exe");
    std::fs::write(&ruta, &paquete)?;
    println!("{} ({} KB)", ruta.display(), paquete.len().div_ceil(1024));
    Ok(())
}
