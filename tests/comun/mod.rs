//! Ayudas compartidas por los tests de dibujo.

use std::path::PathBuf;

use juice::dibujo::{Imagen, codificar_png, decodificar_png};

/// Compara `img` con la referencia `tests/referencias/<nombre>.png`, o la reescribe si
/// está definida la variable de entorno `JUICE_REGENERAR`.
///
/// Tolerancia pequeña: diferencias de antialiasing de hasta 8 niveles por canal, y como
/// mucho un 0,5 % de píxeles por encima de eso.
pub fn comprobar_instantanea(nombre: &str, img: &Imagen) {
    let ruta: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "tests",
        "referencias",
        &format!("{nombre}.png"),
    ]
    .iter()
    .collect();
    if std::env::var_os("JUICE_REGENERAR").is_some() {
        std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
        std::fs::write(&ruta, codificar_png(img).unwrap()).unwrap();
        return;
    }
    let bytes = std::fs::read(&ruta)
        .unwrap_or_else(|_| panic!("falta {}; genérala con JUICE_REGENERAR=1", ruta.display()));
    let referencia = decodificar_png(&bytes).unwrap();
    assert_eq!(
        (img.ancho, img.alto),
        (referencia.ancho, referencia.alto),
        "{nombre}: tamaño distinto"
    );
    let distintos = img
        .pixeles
        .as_chunks::<4>()
        .0
        .iter()
        .zip(referencia.pixeles.as_chunks::<4>().0)
        .filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| x.abs_diff(*y) > 8))
        .count();
    let total = (img.ancho * img.alto) as usize;
    assert!(
        distintos * 200 <= total,
        "{nombre}: {distintos} de {total} píxeles difieren de la referencia"
    );
}
