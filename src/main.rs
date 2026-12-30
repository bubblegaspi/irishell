//! La shell del escritorio. Sin nada detrás se queda en marcha; con una orden, se la dice a la que ya lo está.

mod ajustes;
mod animar;
mod apps;
mod aviso;
mod bandeja;
mod barra;
mod bus;
mod campana;
mod campo;
mod carta;
mod chips;
mod color;
mod energia;
mod entrada;
mod entradas;
mod escritorio;
mod espacios;
mod espectro;
mod estilos;
mod fotos;
mod fuentes;
mod gl;
mod globo;
mod hypr;
mod iconos;
mod lanzador;
mod lista;
mod mandos;
mod marcas;
mod miniaturas;
mod musica;
mod nota;
mod notas;
mod novedades;
mod orden;
mod plan;
mod portapapeles;
mod reloj;
mod reproductor;
mod rueda;
mod saber;
mod shell;
mod tarjeta;
mod tema;
mod temas;
mod trabajos;
mod zona;

use std::process::ExitCode;

const AYUDA: &str = "\
irishell                       la shell, hasta que se cierre la sesión
irishell power [open|close]    el menú de energía; sin decir nada más, lo abre o lo cierra
irishell notifications [open|close]
irishell tray [open|close]     los paneles de la campana y de la bandeja del sistema
irishell launcher [open|close]  el lanzador
irishell clipboard [open|close]  el portapapeles
irishell settings [open|close|sección]  los ajustes; sección: bar, osd, notifications, dock o themes
irishell capture [modo|close]  las capturas, con irishot: shot, video, text, qr, lens o color
irishell theme next|prev       pone el tema siguiente o el anterior
irishell osd '<json>'           enseña un aviso
irishell notify '<json>'       enseña una notificación
irishell status                cómo está, en JSON
irishell quit                  cerrarla

  --dry    para probar: las acciones del menú de energía se apuntan, pero no se hacen";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let palabras: Vec<&str> = args.iter().map(String::as_str).collect();
    match palabras[..] {
        [] | ["--dry"] => {
            poca_memoria();
            match orden::turno() {
                Ok(Some(turno)) => match shell::correr(turno, !palabras.is_empty()) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(e) => error(&e),
                },
                Ok(None) => error("ya hay una en marcha"),
                Err(e) => error(&e.to_string()),
            }
        }
        ["-h" | "--help"] => {
            println!("{AYUDA}");
            ExitCode::SUCCESS
        }
        // En una sola línea, venga como venga.
        [que @ ("osd" | "notify"), ev] => match serde_json::from_str::<serde_json::Value>(ev) {
            Ok(v) => decir(&format!("{que} {v}")),
            Err(e) => error(&format!("ese JSON no vale: {e}")),
        },
        _ if orden::Orden::leer(&palabras.join(" ")).is_none() => error(&format!("no entiendo eso\n\n{AYUDA}")),
        _ => decir(&palabras.join(" ")),
    }
}

/// Lo grande (una imagen entera) se pide aparte y se devuelve al soltarlo; y los hilos comparten una sola reserva, que
/// hacen poco y casi nunca a la vez.
fn poca_memoria() {
    // SAFETY: antes de crear ningún hilo.
    unsafe {
        libc::mallopt(libc::M_MMAP_THRESHOLD, 256 << 10);
        libc::mallopt(libc::M_ARENA_MAX, 1);
    }
}

fn decir(linea: &str) -> ExitCode {
    match orden::decir(linea) {
        Some(r) if r == "ok\n" => ExitCode::SUCCESS,
        Some(r) => {
            print!("{r}");
            if r.starts_with('{') { ExitCode::SUCCESS } else { ExitCode::FAILURE }
        }
        None => error("no está en marcha"),
    }
}

fn error(e: &str) -> ExitCode {
    eprintln!("irishell: {e}");
    ExitCode::FAILURE
}
