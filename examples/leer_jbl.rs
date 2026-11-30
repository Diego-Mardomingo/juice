//! Diagnóstico: lo que dice el receptor de los cascos JBL Quantum 360 en este equipo.
//!
//! Uso: `cargo run --example leer_jbl`. Lista las colecciones del receptor, lee (solo lee)
//! los informes de enlace y batería de la que los guarda y muestra lo que leería el origen
//! JBL. Nunca envía nada al receptor.

use juice::hid::colecciones;
use juice::jbl::codec::{BATERIA, ENLACE, enlace, nivel};
use juice::jbl::hid::{RUTA_RECEPTOR, Receptor, coleccion};

fn main() {
    let lista = match colecciones(RUTA_RECEPTOR) {
        Ok(lista) => lista,
        Err(e) => return println!("fallo: {e}"),
    };
    if lista.is_empty() {
        println!("El receptor VID_0ECB&PID_2115 no está enchufado.");
    }
    for c in &lista {
        println!(
            "{}\n    página {:04X} uso {:04X} · entrada {} · salida {} · característica {}",
            c.ruta, c.pagina_de_uso, c.uso, c.largo_entrada, c.largo_salida, c.largo_caracteristica
        );
    }

    match coleccion() {
        Ok(Some(c)) => {
            println!("\nColección del enlace y la batería: {}", c.ruta);
            match Receptor::abrir_coleccion(&c) {
                Ok(receptor) => {
                    for id in [ENLACE, BATERIA] {
                        match receptor.leer(id) {
                            Ok(informe) => {
                                let interpretado = if id == ENLACE {
                                    format!("{:?}", enlace(&informe))
                                } else {
                                    format!("{:?}", nivel(&informe))
                                };
                                println!("  {id:02X} <- {}  {interpretado}", hex(&informe[..2]));
                            }
                            Err(e) => println!("  {id:02X} fallo: {e}"),
                        }
                    }
                }
                Err(e) => println!("  fallo: {e}"),
            }
        }
        Ok(None) => {
            println!("\nNinguna colección con página 0001, uso 0000 y característica de 64.")
        }
        Err(e) => println!("fallo: {e}"),
    }

    println!("\nconsultar(): {:?}", juice::jbl::consultar());
}

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}
