//! Diagnóstico: lo que dice el receptor del ratón VXE en este equipo.
//!
//! Uso:
//! - `cargo run --example leer_vxe`: colecciones del receptor (MI_01), bytes de las
//!   peticiones de enlace y batería y sus respuestas, y lo que leería el origen VXE.
//! - `cargo run --example leer_vxe -- escuchar 60`: imprime durante 60 s todos los informes
//!   de entrada que llegan (avisos `08 0A` incluidos).

use std::time::{Duration, Instant};

use juice::vxe::codec::{Comando, LARGO, interpretar, peticion};
use juice::vxe::hid::{Receptor, colecciones};

fn main() {
    let argumentos: Vec<String> = std::env::args().skip(1).collect();
    if argumentos.first().map(String::as_str) == Some("escuchar") {
        let segundos = argumentos.get(1).and_then(|s| s.parse().ok()).unwrap_or(60);
        escuchar(Duration::from_secs(segundos));
        return;
    }

    let lista = match colecciones() {
        Ok(lista) => lista,
        Err(e) => return println!("fallo: {e}"),
    };
    if lista.is_empty() {
        println!("El receptor VID_373B&PID_1085 no está enchufado.");
    }
    for c in &lista {
        println!(
            "{}\n    página {:04X} uso {:04X} · entrada {} · salida {} · característica {}",
            c.ruta, c.pagina_de_uso, c.uso, c.largo_entrada, c.largo_salida, c.largo_caracteristica
        );
    }

    for c in lista
        .iter()
        .filter(|c| usize::from(c.largo_salida) == LARGO)
    {
        println!("\nColección con salida de {LARGO} bytes: {}", c.ruta);
        let receptor = match Receptor::abrir_coleccion(c) {
            Ok(r) => r,
            Err(e) => {
                println!("  fallo: {e}");
                continue;
            }
        };
        for comando in [Comando::Enlace, Comando::Bateria] {
            let p = peticion(comando);
            println!("  -> {}", hex(&p));
            if let Err(e) = receptor.enviar(&p) {
                println!("     fallo: {e}");
                continue;
            }
            let inicio = Instant::now();
            while let Ok(Some(informe)) = receptor.recibir(Some(Duration::from_millis(300))) {
                println!(
                    "  <- {}  {:?}  ({} ms)",
                    hex(&informe),
                    interpretar(&informe),
                    inicio.elapsed().as_millis()
                );
            }
        }
    }

    println!("\nconsultar(): {:?}", juice::vxe::consultar());
    println!("leer():      {:?}", juice::vxe::leer());
}

fn escuchar(duracion: Duration) {
    let receptor = match Receptor::abrir(LARGO as u16) {
        Ok(Some(r)) => r,
        Ok(None) => return println!("El receptor no está enchufado."),
        Err(e) => return println!("fallo: {e}"),
    };
    println!("Escuchando {} s…", duracion.as_secs());
    let fin = Instant::now() + duracion;
    while let Some(resta) = fin.checked_duration_since(Instant::now()) {
        match receptor.recibir(Some(resta)) {
            Ok(Some(informe)) => println!("<- {}  {:?}", hex(&informe), interpretar(&informe)),
            Ok(None) => {}
            Err(e) => return println!("fallo: {e}"),
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}
