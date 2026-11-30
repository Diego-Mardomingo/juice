fn main() {
    // Icono de la jarra y manifiesto (DPI per-monitor v2, Windows 10/11) embebidos en el .exe.
    // Los `.ico` se generan con `cargo run --example generar_icono` y están versionados.
    embed_resource::compile("assets/juice.rc", embed_resource::NONE)
        .manifest_required()
        .unwrap();
    for f in [
        "assets/juice.rc",
        "assets/juice.ico",
        "assets/juice-contorno-oscuro.ico",
        "assets/juice.manifest",
    ] {
        println!("cargo:rerun-if-changed={f}");
    }
}
