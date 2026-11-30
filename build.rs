fn main() {
    // Icono de la jarra y manifiesto (DPI per-monitor v2, Windows 10/11) embebidos en el .exe,
    // Los `.ico` se generan con `cargo run --example generar_icono` y están versionados.
    // y la versión del paquete en el recurso VERSIONINFO.
    let version = env!("CARGO_PKG_VERSION");
    let macros = [
        format!("JUICE_MAYOR={}", env!("CARGO_PKG_VERSION_MAJOR")),
        format!("JUICE_MENOR={}", env!("CARGO_PKG_VERSION_MINOR")),
        format!("JUICE_PARCHE={}", env!("CARGO_PKG_VERSION_PATCH")),
        format!("JUICE_VERSION=\"{version}\""),
    ];
    embed_resource::compile("assets/juice.rc", &macros)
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
