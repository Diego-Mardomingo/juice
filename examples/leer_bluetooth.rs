//! Diagnóstico: imprime lo que lee el origen Bluetooth en este equipo.
//!
//! Uso: `cargo run --example leer_bluetooth`

fn main() {
    let ciclo = juice::bluetooth::leer();
    for l in &ciclo.lecturas {
        let estado = if l.conectado {
            "conectado"
        } else {
            "desconectado"
        };
        println!("{:<32} {:>3} %  {:?}  {estado}", l.nombre, l.nivel, l.tipo);
    }
    for fallo in &ciclo.fallos {
        println!("fallo: {fallo}");
    }
}
