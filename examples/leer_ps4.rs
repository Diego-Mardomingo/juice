//! Diagnóstico: imprime lo que lee el origen del mando de PS4 en este equipo.
//!
//! Uso: `cargo run --example leer_ps4`

fn main() {
    let mut fallos = Vec::new();
    let lecturas = juice::ps4::leer(&mut fallos);
    if lecturas.is_empty() && fallos.is_empty() {
        println!("no hay ningún mando de PS4 conectado");
    }
    for l in &lecturas {
        let cable = if l.cargando { "  cargando" } else { "" };
        println!("{:<16} {:>3} %{cable}  ({})", l.nombre, l.nivel, l.id);
    }
    for fallo in &fallos {
        println!("fallo: {fallo}");
    }
}
