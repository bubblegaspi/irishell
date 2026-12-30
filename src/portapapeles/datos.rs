//! Lo que sabe el portapapeles: el historial de `cliphist`, los textos fijados, de qué app vino cada cosa y lo que se
//! hace con ello. Los archivos son los mismos que usa Quickshell.

use crate::campana::escribir;
use crate::saber::casa;
use calloop::channel::Sender;
use egui::Color32;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime};

/// Lo que se lee del historial, como mucho, y las imágenes que se descifran de antemano.
const TOPE: usize = 300;
const IMAGENES: usize = 80;
/// Lo que se enseña del texto entero de la elegida, y lo más que se puede fijar.
const ENTERO: u64 = 6000;
const FIJABLE: u64 = 100_000;

/// Una cosa copiada.
#[derive(Clone, PartialEq, Debug)]
pub struct Cosa {
    pub id: u64,
    /// En una línea. Vacío en las imágenes.
    pub texto: String,
    /// En las imágenes: lo que mide y pesa, y su proporción.
    pub imagen: Option<(String, f32)>,
}

/// Lo que mandan los hilos.
pub enum Recado {
    Historial(u64, Vec<Cosa>),
    /// Ya está en disco la imagen de esa.
    Imagen(u64, u64),
    /// El texto de la elegida, con sus saltos de línea.
    Entero(u64, u64, String),
    /// El que se iba a fijar, entero.
    Fijar(String),
    /// Ha cambiado el historial: desde qué app, y los primeros que hay ahora.
    Nuevas(String, Vec<u64>),
}

pub fn carpeta_de_imagenes() -> PathBuf {
    casa().join(".cache/osd-clipboard")
}

pub fn imagen(id: u64) -> PathBuf {
    carpeta_de_imagenes().join(id.to_string())
}

/// Donde guarda `cliphist` su base.
pub fn carpeta_del_historial() -> PathBuf {
    casa().join(".cache/cliphist")
}

fn cliphist(args: &[&str]) -> Command {
    let mut c = Command::new("cliphist");
    c.args(args).stdin(Stdio::null()).stderr(Stdio::null());
    c
}

/// Las líneas de `cliphist list`: el número, un tabulador y el principio, o qué imagen es.
pub fn leer_lista(s: &str) -> Vec<Cosa> {
    s.lines()
        .filter_map(|l| {
            let (id, resto) = l.split_once('\t')?;
            let id = id.parse().ok()?;
            let binario = resto.strip_prefix("[[ binary data ").and_then(|r| r.strip_suffix(" ]]"));
            let Some(binario) = binario else {
                let texto = resto.split_whitespace().collect::<Vec<_>>().join(" ");
                return Some(Cosa { id, texto, imagen: None });
            };
            // "12 KiB png 800x600"
            let p: Vec<&str> = binario.split(' ').collect();
            let mide = p.get(3).and_then(|s| s.split_once('x'));
            let proporcion = mide
                .and_then(|(a, b)| Some((a.parse::<f32>().ok()?, b.parse::<f32>().ok()?)))
                .filter(|m| m.1 > 0.0)
                .map_or(1.0, |(a, b)| a / b);
            let pesa = format!(
                "{} {}",
                p.first().copied().unwrap_or(""),
                p.get(1).copied().unwrap_or("").replace("KiB", "KB").replace("MiB", "MB")
            );
            let info = match mide {
                Some((a, b)) => format!("{a} × {b}  ·  {pesa}"),
                None => pesa,
            };
            Some(Cosa { id, texto: String::new(), imagen: Some((info, proporcion)) })
        })
        .collect()
}

fn listar(tope: usize, ancho: &str) -> Vec<Cosa> {
    let o = cliphist(&["-preview-width", ancho, "list"]).output();
    let mut v = o.map_or_else(|_| Vec::new(), |o| leer_lista(&String::from_utf8_lossy(&o.stdout)));
    v.truncate(tope);
    v
}

/// En otro hilo: el historial y, después, las imágenes que aún no estén en disco.
pub fn cargar(vez: u64, manda: Sender<Recado>) {
    std::thread::spawn(move || {
        let v = listar(TOPE, "400");
        let imagenes: Vec<u64> = v.iter().filter(|c| c.imagen.is_some()).take(IMAGENES).map(|c| c.id).collect();
        _ = manda.send(Recado::Historial(vez, v));
        let carpeta = carpeta_de_imagenes();
        // Solo para quien lo copió.
        _ = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&carpeta);
        _ = std::fs::set_permissions(&carpeta, std::fs::Permissions::from_mode(0o700));
        olvidar_viejas();
        for id in imagenes {
            if descifrar_a(id) {
                _ = manda.send(Recado::Imagen(vez, id));
            }
        }
    });
}

/// Las imágenes de hace más de una semana.
fn olvidar_viejas() {
    let semana = Duration::from_secs(7 * 24 * 3600);
    let Ok(v) = std::fs::read_dir(carpeta_de_imagenes()) else { return };
    for f in v.flatten() {
        let vieja = f.metadata().and_then(|m| m.modified()).ok().and_then(|m| SystemTime::now().duration_since(m).ok());
        if vieja.is_some_and(|v| v > semana) {
            _ = std::fs::remove_file(f.path());
        }
    }
}

/// Si la imagen ya está en disco, o se ha podido poner.
fn descifrar_a(id: u64) -> bool {
    let donde = imagen(id);
    let lleno = |d: &PathBuf| std::fs::metadata(d).is_ok_and(|m| m.len() > 0);
    if lleno(&donde) {
        return true;
    }
    let parte = donde.with_extension("parte");
    let bien = File::create(&parte)
        .is_ok_and(|f| cliphist(&["decode", &id.to_string()]).stdout(f).status().is_ok_and(|s| s.success()));
    let bien = bien && lleno(&parte) && std::fs::rename(&parte, &donde).is_ok();
    if !bien {
        _ = std::fs::remove_file(&parte);
    }
    bien
}

/// Lo primero que se copió, sin pasar de `tope` bytes.
fn descifrar(id: u64, tope: u64) -> Option<String> {
    let mut h = cliphist(&["decode", &id.to_string()]).stdout(Stdio::piped()).spawn().ok()?;
    let mut b = Vec::new();
    let leido = h.stdout.take()?.take(tope).read_to_end(&mut b);
    _ = h.kill();
    _ = h.wait();
    leido.ok()?;
    Some(String::from_utf8_lossy(&b).into_owned())
}

pub fn pedir_entero(vez: u64, id: u64, manda: Sender<Recado>) {
    std::thread::spawn(move || {
        let texto = descifrar(id, ENTERO).unwrap_or_default();
        _ = manda.send(Recado::Entero(vez, id, texto));
    });
}

pub fn pedir_para_fijar(id: u64, manda: Sender<Recado>) {
    std::thread::spawn(move || {
        // Uno de más, para saber si era demasiado largo.
        if let Some(t) = descifrar(id, FIJABLE + 1) {
            _ = manda.send(Recado::Fijar(t));
        }
    });
}

/// Después de una copia: qué hay ahora arriba del historial.
pub fn mirar_lo_nuevo(clase: String, manda: Sender<Recado>) {
    std::thread::spawn(move || {
        let ids = listar(20, "1").iter().map(|c| c.id).collect();
        _ = manda.send(Recado::Nuevas(clase, ids));
    });
}

// ---- lo que se hace

/// Lo que hay que hacer fuera.
#[derive(Clone, PartialEq, Debug)]
pub enum Haz {
    /// Copiar lo del historial y, si se pide, pegarlo donde se estaba.
    Copiar(u64, bool),
    /// Lo mismo con un texto fijado.
    CopiarTexto(String, bool),
    Borrar(u64),
    Vaciar,
    /// Abrir el enlace que es.
    Abrir(u64),
    AbrirTexto(String),
}

impl Haz {
    /// Para las pruebas y `status`: qué es, sin lo que lleva dentro.
    pub fn nombre(&self) -> &'static str {
        match self {
            Self::Copiar(_, true) | Self::CopiarTexto(_, true) => "paste",
            Self::Copiar(..) | Self::CopiarTexto(..) => "copy",
            Self::Borrar(_) => "delete",
            Self::Vaciar => "wipe",
            Self::Abrir(_) | Self::AbrirTexto(_) => "open",
        }
    }
}

/// `wl-copy` se queda sirviendo lo copiado: en su propio grupo, para que siga si se cierra la shell.
fn suelto(c: &mut Command) -> &mut Command {
    crate::gl::sin_heredar(c).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0)
}

fn esperar(h: std::io::Result<Child>) -> bool {
    h.and_then(|mut h| h.wait()).is_ok_and(|s| s.success())
}

fn copiar_texto(t: &str) -> bool {
    let h = suelto(Command::new("wl-copy").stdin(Stdio::piped())).spawn();
    h.and_then(|mut h| {
        h.stdin.take().map_or(Ok(()), |mut s| s.write_all(t.as_bytes()))?;
        h.wait()
    })
    .is_ok_and(|s| s.success())
}

fn copiar_del_historial(id: u64) -> bool {
    let Ok(mut de) = cliphist(&["decode", &id.to_string()]).stdout(Stdio::piped()).spawn() else { return false };
    let Some(sale) = de.stdout.take() else { return false };
    let copiado = esperar(suelto(Command::new("wl-copy").stdin(sale)).spawn());
    _ = de.wait();
    copiado
}

/// Ya sin el portapapeles delante. En una terminal se pega con Mayús.
fn pegar(terminal: bool) {
    std::thread::sleep(Duration::from_millis(150));
    let teclas: &[&str] = match terminal {
        true => &["-M", "ctrl", "-M", "shift", "v", "-m", "shift", "-m", "ctrl"],
        false => &["-M", "ctrl", "v", "-m", "ctrl"],
    };
    esperar(suelto(Command::new("wtype").args(teclas).stdin(Stdio::null())).spawn());
}

pub fn hacer(h: Haz, terminal: bool) {
    std::thread::spawn(move || match h {
        Haz::Copiar(id, y_pegar) => {
            if copiar_del_historial(id) && y_pegar {
                pegar(terminal);
            }
        }
        Haz::CopiarTexto(t, y_pegar) => {
            if copiar_texto(&t) && y_pegar {
                pegar(terminal);
            }
        }
        Haz::Borrar(id) => {
            let h = cliphist(&["delete"]).stdin(Stdio::piped()).spawn();
            _ = h.and_then(|mut h| {
                h.stdin.take().map_or(Ok(()), |mut s| writeln!(s, "{id}\t"))?;
                h.wait()
            });
            _ = std::fs::remove_file(imagen(id));
        }
        Haz::Vaciar => {
            if esperar(cliphist(&["wipe"]).spawn()) {
                _ = std::fs::remove_dir_all(carpeta_de_imagenes());
            }
        }
        Haz::Abrir(id) => {
            if let Some(t) = descifrar(id, FIJABLE) {
                abrir(t.trim());
            }
        }
        Haz::AbrirTexto(t) => abrir(t.trim()),
    });
}

fn abrir(enlace: &str) {
    if es_enlace(enlace) {
        esperar(suelto(Command::new("xdg-open").arg(enlace).stdin(Stdio::null())).spawn());
    }
}

// ---- lo que es cada texto

pub fn es_enlace(t: &str) -> bool {
    let resto = ["http://", "https://"]
        .iter()
        .find_map(|p| t.get(..p.len()).filter(|i| i.eq_ignore_ascii_case(p)).map(|_| &t[p.len()..]));
    let Some(resto) = resto else { return false };
    let sitio = resto.split('/').next().unwrap_or("");
    !resto.contains(char::is_whitespace) && sitio.len() > 2 && sitio[1..sitio.len() - 1].contains('.')
}

/// El sitio de un enlace, sin `www.`, y lo que va detrás.
pub fn partes(t: &str) -> (String, &str) {
    let resto = t.split_once("://").map_or(t, |p| p.1);
    let corte = resto.find(['/', '?', '#']).unwrap_or(resto.len());
    let (sitio, detras) = resto.split_at(corte);
    let sitio = sitio.split(':').next().unwrap_or("").to_lowercase();
    let sitio = sitio.strip_prefix("www.").map(str::to_owned).unwrap_or(sitio);
    (sitio, if detras == "/" { "" } else { detras })
}

/// `#5865f2`, `#fff`, `rgb(1, 2, 3)`, `rgba(…)` o `hsl(…)`.
pub fn color_de(t: &str) -> Option<Color32> {
    let byte = |n: f32| (n.clamp(0.0, 1.0) * 255.0).round() as u8;
    if let Some(h) = t.strip_prefix('#') {
        if ![3, 4, 6, 8].contains(&h.len()) || !h.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let h: String = if h.len() < 6 { h.chars().flat_map(|c| [c, c]).collect() } else { h.to_owned() };
        let n = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0);
        // El orden de la web: la opacidad al final.
        return Some(Color32::from_rgba_unmultiplied(n(0), n(2), n(4), if h.len() == 8 { n(6) } else { 255 }));
    }
    let t = t.to_ascii_lowercase();
    let (que, dentro) = t.strip_suffix(')')?.split_once('(')?;
    let tono = matches!(que, "hsl" | "hsla");
    if !tono && !matches!(que, "rgb" | "rgba") {
        return None;
    }
    let v: Vec<&str> =
        dentro.split(|c: char| c.is_whitespace() || c == ',' || c == '/').filter(|s| !s.is_empty()).collect();
    if !(3..=4).contains(&v.len()) {
        return None;
    }
    let n = |s: &str| s.trim_end_matches("deg").trim_end_matches('%').parse::<f32>().ok().filter(|n| n.is_finite());
    let [a, b, c] = [n(v[0])?, n(v[1])?, n(v[2])?];
    let alfa = match v.get(3) {
        Some(s) => n(s)? / if s.ends_with('%') { 100.0 } else { 1.0 },
        None => 1.0,
    };
    let [r, g, b] = if tono {
        let (h, s, l) = (a.rem_euclid(360.0), (b / 100.0).clamp(0.0, 1.0), (c / 100.0).clamp(0.0, 1.0));
        let canal = |n: f32| {
            let k = (n + h / 30.0) % 12.0;
            l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
        };
        [canal(0.0), canal(8.0), canal(4.0)]
    } else {
        [a / 255.0, b / 255.0, c / 255.0]
    };
    Some(Color32::from_rgba_unmultiplied(byte(r), byte(g), byte(b), byte(alfa)))
}

// ---- los fijados: ["texto", …], el último delante

#[derive(Default)]
pub struct Fijados {
    pub textos: Vec<String>,
    /// El archivo no se entiende: no se pisa.
    roto: bool,
}

fn archivo_de_fijados() -> PathBuf {
    casa().join(".local/share/quickshell-pins.json")
}

impl Fijados {
    pub fn leer() -> Self {
        let Ok(s) = std::fs::read_to_string(archivo_de_fijados()) else { return Self::default() };
        match serde_json::from_str::<Vec<Value>>(&s) {
            Ok(v) => {
                let textos = v.iter().filter_map(Value::as_str).filter(|t| !t.is_empty()).map(str::to_owned).collect();
                Self { textos, roto: false }
            }
            Err(_) => Self { textos: Vec::new(), roto: !s.trim().is_empty() },
        }
    }

    /// `false`: no se puede.
    pub fn poner(&mut self, texto: &str) -> bool {
        if self.roto || texto.trim().is_empty() || texto.len() as u64 > FIJABLE {
            return false;
        }
        self.textos.retain(|t| t != texto);
        self.textos.insert(0, texto.to_owned());
        self.guardar();
        true
    }

    pub fn quitar(&mut self, i: usize) {
        if !self.roto && i < self.textos.len() {
            self.textos.remove(i);
            self.guardar();
        }
    }

    fn guardar(&self) {
        let donde = archivo_de_fijados();
        if let Some(c) = donde.parent().filter(|_| !cfg!(test)) {
            _ = std::fs::create_dir_all(c);
        }
        escribir(&donde, &format!("{:#}\n", json!(self.textos)));
    }
}

// ---- de qué app vino cada cosa y cuándo: `cliphist` no lo guarda. Nunca lo que se copió.

#[derive(Clone, PartialEq, Debug)]
pub struct Origen {
    pub clase: String,
    pub cuando: f64,
}

fn archivo_de_origenes() -> PathBuf {
    casa().join(".cache/osd-clipboard-meta.json")
}

pub fn leer_origenes() -> HashMap<u64, Origen> {
    let v: Map<String, Value> = std::fs::read_to_string(archivo_de_origenes())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    v.iter()
        .filter_map(|(id, m)| {
            Some((id.parse().ok()?, Origen { clase: m["c"].as_str()?.to_owned(), cuando: m["t"].as_f64()? }))
        })
        .collect()
}

/// Apunta las que han salido después de `ultima`, y olvida las más viejas.
pub fn apuntar(v: &mut HashMap<u64, Origen>, ids: &[u64], ultima: u64, clase: &str, ya: f64) {
    v.retain(|id, _| *id <= ultima);
    let mut viejas: Vec<u64> = v.keys().copied().collect();
    viejas.sort_unstable_by(|a, b| b.cmp(a));
    for id in viejas.into_iter().skip(400) {
        v.remove(&id);
    }
    for id in ids.iter().filter(|id| **id > ultima) {
        v.insert(*id, Origen { clase: clase.to_owned(), cuando: ya });
    }
}

pub fn guardar_origenes(v: &HashMap<u64, Origen>) {
    let m: Map<String, Value> =
        v.iter().map(|(id, o)| (id.to_string(), json!({"c": o.clase, "t": o.cuando as u64}))).collect();
    escribir(&archivo_de_origenes(), &format!("{}\n", Value::Object(m)));
}
