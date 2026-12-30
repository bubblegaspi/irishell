//! Los archivos y carpetas de la carpeta personal. Al abrir el lanzador se hace la lista entera con `fd` y se busca en
//! ella, en otro hilo: cada tecla se contesta sin volver a mirar el disco. Al cerrarlo se suelta.

use super::buscar::{Texto, plano};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;

/// Los que se enseñan.
const CUANTOS: usize = 8;
const SOLO_RUTA: i32 = -1000;

#[derive(Clone, PartialEq, Debug)]
pub struct Archivo {
    pub ruta: String,
    pub carpeta: bool,
}

/// Lo que se le pide al hilo, y lo que contesta.
pub type Manda = mpsc::Sender<String>;
pub type Respuesta = (u64, String, Vec<Archivo>);

/// El hilo vive mientras no se suelte lo que devuelve. `vez` distingue una apertura de otra.
pub fn abrir(vez: u64, casa: String, contesta: calloop::channel::Sender<Respuesta>) -> Manda {
    let (manda, recibe) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        let lista = Lista::de(&listar(&casa), casa.len() + 1);
        while let Ok(mut consulta) = recibe.recv() {
            // Solo interesa lo último que se haya escrito.
            while let Ok(c) = recibe.try_recv() {
                consulta = c;
            }
            let v = lista.buscar(&consulta);
            if contesta.send((vez, consulta, v)).is_err() {
                break;
            }
        }
    });
    manda
}

fn listar(casa: &str) -> String {
    let o = Command::new("fd")
        .args(["--type", "d", "--type", "f", "--one-file-system", "--absolute-path", "--exclude", "go/pkg"])
        // Lo que ponen ahí las herramientas, que no se abre a mano.
        .args(["--exclude", "node_modules", "--exclude", "target", "--exclude", "__pycache__"])
        .args([".", casa])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    o.map_or_else(
        |e| {
            eprintln!("irishell: fd: {e}");
            String::new()
        },
        |o| String::from_utf8_lossy(&o.stdout).into_owned(),
    )
}

struct Uno {
    /// Dónde acaba su ruta en `rutas` y en `planas`.
    fin: (u32, u32),
    carpeta: bool,
}

/// Todas las rutas seguidas, tal cual y en plano, para no hacer una reserva por cada una.
#[derive(Default)]
pub struct Lista {
    rutas: String,
    planas: String,
    todos: Vec<Uno>,
}

impl Lista {
    fn de(salida: &str, desde: usize) -> Self {
        let mut l = Self::default();
        for linea in salida.lines() {
            // `fd` acaba las carpetas en `/`.
            let ruta = linea.strip_suffix('/').unwrap_or(linea);
            if ruta.len() <= desde {
                continue;
            }
            l.rutas.push_str(ruta);
            l.planas.push_str(&plano(&ruta[desde..]));
            l.todos.push(Uno { fin: (l.rutas.len() as u32, l.planas.len() as u32), carpeta: ruta != linea });
        }
        l.rutas.shrink_to_fit();
        l.planas.shrink_to_fit();
        l
    }

    fn buscar(&self, consulta: &str) -> Vec<Archivo> {
        let q = plano(consulta.trim());
        let palabras: Vec<&str> = q.split_whitespace().collect();
        if palabras.is_empty() {
            return Vec::new();
        }
        let mut mejores: Vec<(i32, usize, usize, bool, bool)> = Vec::new();
        let (mut r, mut p) = (0, 0);
        for u in &self.todos {
            let (ri, pi) = (r, p);
            (r, p) = (u.fin.0 as usize, u.fin.1 as usize);
            let plana = &self.planas[pi..p];
            if !palabras.iter().all(|w| plana.contains(w)) {
                continue;
            }
            let nombre = &plana[plana.rfind('/').map_or(0, |i| i + 1)..];
            let primera = palabras[0];
            let mut nota = if nombre == q {
                1000
            } else if nombre.starts_with(&q) {
                800
            } else if let Some(i) = nombre.find(primera) {
                let en_palabra = i == 0 || !nombre.as_bytes()[i - 1].is_ascii_alphanumeric();
                if en_palabra { 600 } else { 400 }
            } else if palabras.iter().any(|w| nombre.contains(w)) {
                300
            } else {
                // Solo casa la carpeta en la que está.
                SOLO_RUTA
            };
            // Lo de los juegos son miles de archivos: solo si empieza como lo escrito.
            if nota < 800 && plana.starts_with("games/") {
                continue;
            }
            let por_nombre = nota > SOLO_RUTA;
            // Cuanto más escondido, menos probable; y lo de los juegos son miles de archivos que no se abren a mano.
            nota -= plana.matches('/').count() as i32 * 25 + (nombre.len() as i32).min(80);
            nota += u.carpeta as i32 * 15;
            let entra = mejores.len() < CUANTOS || mejores.last().is_some_and(|m| nota > m.0);
            if entra {
                let i = mejores.partition_point(|m| m.0 >= nota);
                mejores.insert(i, (nota, ri, r, u.carpeta, por_nombre));
                mejores.truncate(CUANTOS);
            }
        }
        // Con alguno que se llama así, lo que hay dentro de una carpeta que casa sobra.
        if mejores.iter().any(|m| m.4) {
            mejores.retain(|m| m.4);
        }
        mejores
            .into_iter()
            .map(|(_, a, b, carpeta, _)| Archivo { ruta: self.rutas[a..b].to_owned(), carpeta })
            .collect()
    }
}

/// Lo último que se ha abierto en cualquier programa que lo apunte, y que siga existiendo.
pub fn recientes(casa: &str, cuantos: usize) -> Vec<Archivo> {
    let s = std::fs::read_to_string(Path::new(casa).join(".local/share/recently-used.xbel")).unwrap_or_default();
    apuntados(&s, casa, cuantos, |r| std::fs::metadata(r).ok().map(|m| m.is_dir()))
}

/// `es`: si existe, y si es una carpeta.
fn apuntados(xbel: &str, casa: &str, cuantos: usize, es: impl Fn(&str) -> Option<bool>) -> Vec<Archivo> {
    let atributo = |t: &str, que: &str| {
        let desde = t.find(que)? + que.len();
        Some(t[desde..].split('"').next()?.to_owned())
    };
    let mut todos: Vec<(String, String)> = xbel
        .split("<bookmark ")
        .skip(1)
        .filter_map(|t| {
            let t = t.split('>').next()?;
            let ruta = atributo(t, "href=\"file://")?;
            let cuando = atributo(t, "visited=\"").max(atributo(t, "modified=\""))?;
            let ruta = crate::fotos::descifrar(&ruta.replace("&apos;", "'").replace("&amp;", "&"));
            Some((cuando, ruta.trim_end_matches('/').to_owned()))
        })
        .collect();
    todos.sort_by(|a, b| b.cmp(a));
    let escondido = format!("{casa}/.");
    let mut v: Vec<Archivo> = Vec::new();
    for (_, ruta) in todos {
        if ruta == casa || ruta.starts_with("/tmp/") || ruta.starts_with(&escondido) || v.iter().any(|a| a.ruta == ruta)
        {
            continue;
        }
        let Some(carpeta) = es(&ruta) else { continue };
        v.push(Archivo { ruta, carpeta });
        if v.len() == cuantos {
            break;
        }
    }
    v
}

impl Texto {
    /// El nombre de un archivo, sin la carpeta.
    pub fn de_ruta(ruta: &str) -> Self {
        Self::de(ruta.rsplit('/').next().unwrap_or(ruta))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn lista() -> Lista {
        let v = [
            "/home/x/Games/a/b/fondo.png",
            "/home/x/Fondos/",
            "/home/x/Documentos/Mi Canción.mp3",
            "/home/x/Proyectos/p/src/fondo.rs",
            "/home/x/Fondos/uno.png",
        ];
        Lista::de(&v.join("\n"), "/home/x/".len())
    }

    fn rutas(q: &str) -> Vec<String> {
        lista().buscar(q).into_iter().map(|a| a.ruta.replace("/home/x/", "")).collect()
    }

    #[test]
    fn primero_lo_que_se_llama_asi_y_esta_a_mano() {
        assert_eq!(rutas("fondo"), ["Fondos", "Proyectos/p/src/fondo.rs", "Games/a/b/fondo.png"]);
        assert_eq!(rutas("cancion"), ["Documentos/Mi Canción.mp3"]);
        assert_eq!(rutas("fondos uno"), ["Fondos/uno.png"]);
        // La carpeta personal no cuenta.
        assert!(rutas("home").is_empty() && rutas("").is_empty());
        assert!(lista().buscar("fondos")[0].carpeta);
    }

    #[test]
    fn lee_los_recientes() {
        let x = r#"<bookmark href="file:///home/x/a%20b.txt" added="1" modified="2026-01-02" visited="2026-01-01">
            <bookmark href="file:///home/x/c" modified="2026-03-01" visited="2026-01-01">
            <bookmark href="file:///home/x/.oculto" modified="2026-04-01">
            <bookmark href="file:///home/x/no" modified="2026-05-01">"#;
        let v = apuntados(x, "/home/x", 5, |r| (!r.ends_with("/no")).then(|| r.ends_with("/c")));
        let v: Vec<(&str, bool)> = v.iter().map(|a| (a.ruta.as_str(), a.carpeta)).collect();
        assert_eq!(v, [("/home/x/c", true), ("/home/x/a b.txt", false)]);
    }
}
