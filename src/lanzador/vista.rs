//! La vista previa, a la derecha de los resultados: qué es la fila elegida y todo lo que se puede hacer con ella. Lo
//! que hay que leer del disco se lee en otro hilo.

use super::{Con, Dibujo, Fila, Haz, Lanzador, Que};
use crate::fotos::Fotos;
use crate::marcas::Tramo;
use crate::tema::Tinta;
use crate::zona::{Rico, Zona, caja, cubrir, letra};
use egui::{Align, Color32, Rect, pos2, vec2};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const PAD: f32 = 18.0;
const BOTON: f32 = 36.0;
const ENTRE: f32 = 7.0;
/// Los botones que caben; los demás están con Tab.
const BOTONES: usize = 6;
/// Las cuentas que se recuerdan.
const SUMAS: usize = 12;

const IMAGENES: [&str; 7] = ["png", "jpg", "jpeg", "webp", "gif", "bmp", "svg"];
const TEXTOS: [&str; 27] = [
    "txt", "md", "log", "csv", "json", "toml", "ini", "conf", "yaml", "yml", "xml", "html", "css", "js", "ts", "py",
    "qml", "sh", "lua", "c", "h", "cpp", "rs", "go", "java", "swift", "tex",
];

/// Lo que hay que ir a leer.
#[derive(Clone, PartialEq, Debug)]
pub enum Pide {
    Archivo(String),
    /// Cuánto se han usado las apps y, si es una tienda de juegos, sus últimos juegos.
    App(Option<&'static str>),
}

#[derive(Default, Debug, PartialEq)]
pub struct DeArchivo {
    carpeta: bool,
    bytes: u64,
    /// Cuándo cambió, en milisegundos.
    cambiado: f64,
    medida: Option<(u32, u32)>,
    /// La imagen que se enseña: él mismo, o la miniatura que haya hecho el gestor de archivos.
    imagen: Option<String>,
    texto: String,
    dentro: Vec<(String, bool)>,
    cuantos: usize,
}

#[derive(Debug, PartialEq)]
pub struct Juego {
    caratula: String,
    orden: Vec<String>,
}

#[derive(Debug, PartialEq)]
pub enum Datos {
    Archivo(Option<DeArchivo>),
    App {
        /// Segundos en los últimos 7 días, por clase de ventana.
        usos: Option<HashMap<String, u64>>,
        juegos: Vec<Juego>,
    },
}

pub type Visto = (Pide, Datos);

/// Lo que se puede pulsar en la vista.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Boton {
    /// Una fila, como si fuera de la lista.
    Fila(Box<Fila>),
    /// Seguir escribiendo con esto.
    Escribir(String),
    Hacer(Haz),
}

/// Las cuentas que se han copiado, las últimas delante. El mismo archivo que las de Quickshell.
#[derive(Default)]
pub struct Sumas {
    pub lista: Vec<(String, String)>,
    archivo: Option<PathBuf>,
}

impl Sumas {
    pub fn leer() -> Self {
        let archivo = crate::saber::cache().join("osd-launcher-sums.json");
        let v: Value =
            std::fs::read_to_string(&archivo).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let lista = v
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| Some((s["e"].as_str()?.to_owned(), s["r"].as_str()?.to_owned())))
            .collect();
        Self { lista, archivo: Some(archivo) }
    }

    pub fn apuntar(&mut self, cuenta: &str, resultado: &str) {
        self.lista.retain(|s| s.0 != cuenta);
        self.lista.insert(0, (cuenta.to_owned(), resultado.to_owned()));
        self.lista.truncate(SUMAS);
        if let Some(a) = &self.archivo {
            let v: Vec<Value> = self.lista.iter().map(|s| json!({"e": s.0, "r": s.1})).collect();
            crate::campana::escribir(a, &format!("{}\n", Value::Array(v)));
        }
    }
}

fn extension(ruta: &str) -> String {
    ruta.rsplit('/').next().and_then(|n| n.rsplit_once('.')).map_or(String::new(), |e| e.1.to_ascii_lowercase())
}

/// Como la escribe el gestor de archivos para nombrar sus miniaturas.
fn direccion(ruta: &str) -> String {
    let mut s = String::from("file://");
    for b in ruta.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => s.push(b as char),
            _ => s.push_str(&format!("%{b:02X}")),
        }
    }
    s
}

fn miniatura(ruta: &str, casa: &str) -> Option<String> {
    let mut m = Command::new("md5sum").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().ok()?;
    m.stdin.take()?.write_all(direccion(ruta).as_bytes()).ok()?;
    let salida = m.wait_with_output().ok()?;
    let md5 = String::from_utf8_lossy(&salida.stdout).split_whitespace().next()?.to_owned();
    ["xx-large", "x-large", "large", "normal"]
        .iter()
        .map(|t| format!("{casa}/.cache/thumbnails/{t}/{md5}.png"))
        .find(|p| Path::new(p).exists())
}

fn de_archivo(ruta: &str, casa: &str) -> Option<DeArchivo> {
    let m = std::fs::metadata(ruta).ok()?;
    let cambiado = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    let mut d = DeArchivo {
        carpeta: m.is_dir(),
        bytes: m.len(),
        cambiado: cambiado.map_or(0.0, |d| d.as_secs_f64() * 1000.0),
        ..DeArchivo::default()
    };
    if d.carpeta {
        let mut dentro: Vec<(String, bool)> = std::fs::read_dir(ruta)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| (e.file_name().to_string_lossy().into_owned(), e.file_type().is_ok_and(|t| t.is_dir())))
            .filter(|e| !e.0.starts_with('.'))
            .collect();
        dentro.sort_by_cached_key(|e| (!e.1, e.0.to_lowercase()));
        d.cuantos = dentro.len();
        dentro.truncate(7);
        d.dentro = dentro;
        return Some(d);
    }
    let ext = extension(ruta);
    // Que sea un archivo de verdad: leer de una tubería no acabaría nunca.
    if !m.is_file() {
    } else if IMAGENES.contains(&ext.as_str()) {
        d.imagen = Some(ruta.to_owned());
        d.medida = image::image_dimensions(ruta).ok();
    } else if TEXTOS.contains(&ext.as_str()) {
        let mut b = Vec::new();
        _ = std::fs::File::open(ruta).and_then(|f| f.take(6000).read_to_end(&mut b));
        let lineas: Vec<String> = String::from_utf8_lossy(&b)
            .lines()
            .take(16)
            .map(|l| l.replace('\t', "    ").chars().take(120).collect())
            .collect();
        d.texto = lineas.join("\n");
    } else {
        d.imagen = miniatura(ruta, casa);
    }
    Some(d)
}

/// El día de hace `n`, como lo apunta Quickshell.
fn dia(ya: f64, n: u32) -> String {
    let t = crate::reloj::local(ya - f64::from(n) * 86_400_000.0);
    format!("{:04}-{:02}-{:02}", t.tm_year + 1900, t.tm_mon + 1, t.tm_mday)
}

/// Lo que ha estado delante cada clase de ventana en los últimos 7 días.
fn sumar(v: &Value, dias: &[String]) -> HashMap<String, u64> {
    let mut suma = HashMap::new();
    for d in dias {
        for (clase, horas) in v[d].as_object().into_iter().flatten() {
            let s: f64 = horas.as_object().into_iter().flatten().filter_map(|h| h.1.as_f64()).sum();
            *suma.entry(clase.clone()).or_insert(0) += s as u64;
        }
    }
    suma
}

fn juegos(tienda: &str, casa: &str) -> Vec<Juego> {
    let guion = format!("{casa}/.config/quickshell/bin/games");
    let salida = Command::new(guion).arg("list").stderr(Stdio::null()).output();
    let v: Value = salida.ok().and_then(|o| serde_json::from_slice(&o.stdout).ok()).unwrap_or_default();
    v["games"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|g| g["source"] == tienda)
        .filter_map(|g| {
            let caratula = g["cover"].as_str().filter(|c| !c.is_empty())?.to_owned();
            let orden = g["launch"].as_array()?.iter().filter_map(|a| Some(a.as_str()?.to_owned())).collect();
            Some(Juego { caratula, orden })
        })
        .take(4)
        .collect()
}

pub fn leer(pide: Pide) -> Visto {
    let casa = std::env::var("HOME").unwrap_or_default();
    let datos = match &pide {
        Pide::Archivo(ruta) => Datos::Archivo(de_archivo(ruta, &casa)),
        Pide::App(tienda) => {
            let usos = std::fs::read_to_string(format!("{casa}/.local/share/quickshell-apptime.json"))
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .map(|v| {
                    let ya = crate::reloj::ms();
                    sumar(&v, &(0..7).map(|n| dia(ya, n)).collect::<Vec<_>>())
                });
            Datos::App { usos, juegos: tienda.map_or_else(Vec::new, |t| juegos(t, &casa)) }
        }
    };
    (pide, datos)
}

fn tienda(id: &str) -> Option<&'static str> {
    match id {
        "steam" => Some("Steam"),
        "com.heroicgameslauncher.hgl" => Some("Epic"),
        "org.prismlauncher.PrismLauncher" => Some("Minecraft"),
        _ => None,
    }
}

fn tamano(n: u64) -> String {
    let n = n as f64;
    match () {
        _ if n < 1e3 => format!("{n} B"),
        _ if n < 1e6 => format!("{} kB", (n / 1e3).round()),
        _ if n < 1e9 => format!("{:.1} MB", n / 1e6).replace('.', ","),
        _ => format!("{:.1} GB", n / 1e9).replace('.', ","),
    }
}

fn fecha(ms: f64) -> String {
    const MESES: [&str; 12] = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic"];
    let (t, hoy) = (crate::reloj::local(ms), crate::reloj::local(crate::reloj::ms()));
    let mes = MESES[t.tm_mon.clamp(0, 11) as usize];
    if t.tm_year == hoy.tm_year {
        format!("{} {mes}", t.tm_mday)
    } else {
        format!("{} {mes} {}", t.tm_mday, t.tm_year + 1900)
    }
}

fn rato(segundos: u64) -> String {
    let m = (segundos + 30) / 60;
    match (m / 60, m % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// Dónde está abierta una app.
fn sitios(id: &str, con: &Con) -> (String, bool) {
    let suyas: Vec<_> = con
        .escritorio
        .ventanas
        .iter()
        .filter(|w| con.entradas.de_ventana(&w.clase).is_some_and(|a| a.id == id))
        .collect();
    if suyas.is_empty() {
        return ("No está abierta".to_owned(), false);
    }
    let mut nombres: Vec<String> = suyas
        .iter()
        .map(
            |w| if w.nombre_espacio.starts_with("special") { "escondido".to_owned() } else { w.nombre_espacio.clone() },
        )
        .collect();
    nombres.sort_by_key(|n| (n.len(), n.clone()));
    nombres.dedup();
    let cuantas = if suyas.len() > 1 { format!("{} ventanas en ", suyas.len()) } else { "Abierta en ".to_owned() };
    let donde = match nombres.split_last() {
        Some((u, antes)) if !antes.is_empty() => format!("los escritorios {} y {u}", antes.join(", ")),
        _ => format!("el escritorio {}", nombres.join("")),
    };
    (cuantas + &donde, true)
}

/// El mismo color, más oscuro y más claro.
fn matices([r, g, b]: [u8; 3]) -> [[u8; 3]; 5] {
    [0.45, 0.72, 1.0, 1.25, 1.55].map(|k: f32| {
        [r, g, b].map(|c| {
            let c = f32::from(c);
            let v = if k <= 1.0 { c * k } else { c + (255.0 - c) * (k - 1.0) };
            v.round().clamp(0.0, 255.0) as u8
        })
    })
}

/// Varias líneas seguidas. Devuelve lo que ocupan de alto.
fn parrafo(z: &Zona, t: &Tinta, donde: Rect, s: &str, l: crate::zona::Letra, filas: usize) -> f32 {
    let como = Rico { l, enlace: t.acento, mencion: t.acento, tenue: t.tenue, fondo: t.sutil(), tapado: None };
    z.rico(donde.min, &[Tramo { texto: s.to_owned(), ..Tramo::default() }], &como, donde.width(), filas, true).y
}

/// Lo que hace falta para pintarla.
pub(super) struct Para<'a> {
    pub t: &'a Tinta,
    pub con: &'a Con<'a>,
    /// Los iconos de las apps.
    pub sellos: &'a Fotos,
    /// Las imágenes y las carátulas.
    pub grandes: &'a Fotos,
    pub raton: Option<egui::Pos2>,
}

impl Lanzador {
    /// Los botones de una fila: icono, qué hace, con qué tecla y qué pasa al pulsarlo.
    pub(super) fn botones_de(&self, f: &Fila, con: &Con) -> Vec<(char, String, String, Boton)> {
        let uno = |c: char, t: &str, k: &str| vec![(c, t.to_owned(), k.to_owned(), Boton::Fila(Box::new(f.clone())))];
        match &f.que {
            Que::App(_) | Que::Archivo(..) | Que::Emoji(_) => self
                .acciones(f, con)
                .into_iter()
                // Las propias de cada app están con Tab, que aquí no caben con lo demás.
                .filter(|a| a.seccion == "Acciones" && !matches!(a.que, Que::Accion(..)))
                .take(BOTONES)
                .map(|a| {
                    let c = match a.dibujo {
                        Dibujo::Letra(c) => c,
                        _ => '\u{f03cc}',
                    };
                    (c, a.titulo.clone(), a.sub.clone(), Boton::Fila(Box::new(a)))
                })
                .collect(),
            Que::Copiar(r) if !r.is_empty() => {
                let mut v = uno('\u{f018f}', "Copiar", "Enter");
                if f.dibujo == Dibujo::Letra('\u{f00ec}') {
                    let sigue = Boton::Escribir(format!("= {r} "));
                    v.push(('\u{f0415}', "Seguir con este número".to_owned(), String::new(), sigue));
                }
                v
            }
            Que::Ventana(_) => uno('\u{f05af}', "Ir a la ventana", "Enter"),
            Que::Accion(..) => uno('\u{f03cc}', "Abrir", "Enter"),
            Que::Web(_) => uno('\u{f03cc}', "Abrir en el navegador", "Enter"),
            Que::Orden(_) => uno('\u{f040a}', "Ejecutar", "Enter"),
            Que::Temporizador(..) => uno('\u{f040a}', "Empezar", "Enter"),
            Que::Tarea(_) => uno('\u{f0415}', "Guardar", "Enter"),
            Que::Hecha(_) => uno('\u{f012c}', "Hecha", "Enter"),
            _ => Vec::new(),
        }
    }

    /// Lo que hay que leer para enseñar esa fila, si es que hay algo.
    fn hace_falta(f: &Fila) -> Option<Pide> {
        match &f.que {
            Que::Archivo(ruta, _) => Some(Pide::Archivo(ruta.clone())),
            Que::App(id) => Some(Pide::App(tienda(id))),
            _ => None,
        }
    }

    pub fn por_ver(&mut self) -> Option<Pide> {
        std::mem::take(&mut self.pide_vista)
    }

    pub fn llega_vista(&mut self, (pide, datos): Visto) {
        if self.pedido.as_ref() == Some(&pide) {
            self.visto_de = Some((pide, datos));
        }
    }

    pub(super) fn vista(&mut self, z: &Zona, marco: Rect, p: &Para, opacidad: f32) {
        let t = p.t;
        let Some(f) = self.dentro.clone().or_else(|| self.filas.get(self.elegida).cloned()) else { return };
        let z = z.recortada(marco).opaca(opacidad);
        z.rect(marco, 16.0, t.sutil().gamma_multiply(0.6));
        z.borde(marco, 16.0, 1.0, t.filo().gamma_multiply(0.6));

        let pide = Self::hace_falta(&f);
        if pide.is_some() && pide != self.pedido {
            self.pedido.clone_from(&pide);
            self.pide_vista = pide.clone();
        }
        let datos = self.visto_de.as_ref().filter(|v| Some(&v.0) == pide.as_ref()).map(|v| &v.1);

        // Abajo, lo que se puede hacer. Con las acciones ya en la lista, no se repiten.
        let botones = if self.dentro.is_some() { Vec::new() } else { self.botones_de(&f, p.con) };
        let n = botones.len() as f32;
        let mut y = marco.bottom() - PAD - (n * BOTON + (n - 1.0).max(0.0) * ENTRE);
        let arriba_de_los_botones = y - 8.0;
        for (i, (c, titulo, tecla, hace)) in botones.into_iter().enumerate() {
            let r = caja(marco.left() + PAD, y, marco.width() - 2.0 * PAD, BOTON);
            y += BOTON + ENTRE;
            let encima = p.raton.is_some_and(|m| r.contains(m));
            let (fondo, texto) = match i {
                0 => (t.acento.gamma_multiply(if encima { 0.9 } else { 1.0 }), t.en_acento),
                _ => (if encima { t.encima() } else { t.sutil() }, t.texto),
            };
            z.rect(r, 12.0, fondo);
            z.icono(caja(r.left() + 13.0, r.top(), 20.0, BOTON), c, 16.0, texto);
            let k = z.mide(&tecla, letra(11.0, texto));
            let hueco = caja(r.left() + 42.0, r.top(), r.width() - 42.0 - k - 24.0, BOTON);
            z.texto(hueco, Align::Min, &titulo, letra(13.0, texto).fuerte());
            let k_en = caja(r.right() - 13.0 - k, r.top(), k, BOTON);
            z.texto(k_en, Align::Max, &tecla, letra(11.0, texto.gamma_multiply(0.7)));
            self.botones.push((r, hace));
        }

        let x = marco.left() + PAD;
        let ancho = marco.width() - 2.0 * PAD;
        let z = z.recortada(Rect::from_min_max(marco.min, pos2(marco.right(), arriba_de_los_botones)));
        let mut y = marco.top() + PAD;

        match &f.que {
            Que::App(id) => {
                let icono = caja(x, y, 72.0, 72.0);
                if let Dibujo::Foto(nombre) = &f.dibujo {
                    let ruta =
                        if nombre.starts_with('/') { Some(nombre.clone()) } else { p.con.entradas.icono(nombre) };
                    match ruta.as_deref().and_then(|r| p.sellos.ver(r)) {
                        Some(foto) => z.imagen(icono, 8.0, foto.nitida.id(), cubrir(1.0, 1.0), 1.0),
                        None => z.icono(icono, '\u{f08c6}', 56.0, t.acento),
                    }
                    self.fotos.extend(ruta);
                }
                let nombre = caja(x + 88.0, y + 12.0, ancho - 88.0, 28.0);
                z.texto(nombre, Align::Min, &f.titulo, letra(21.0, t.texto).fuerte());
                let generico = p.con.entradas.de(id).map_or("", |e| e.generico.as_str());
                z.texto(caja(x + 88.0, y + 42.0, ancho - 88.0, 18.0), Align::Min, generico, letra(13.0, t.tenue));
                y += 88.0;

                let (donde, abierta) = sitios(id, p.con);
                let usos = match datos {
                    Some(Datos::App { usos: Some(u), .. }) => Some(
                        u.iter()
                            .filter(|u| p.con.entradas.de_ventana(u.0).is_some_and(|a| a.id == *id))
                            .map(|u| *u.1)
                            .sum::<u64>(),
                    ),
                    _ => None,
                };
                let alto = if usos.is_some() { 62.0 } else { 38.0 };
                z.rect(caja(x, y, ancho, alto), 12.0, t.sutil());
                let marca = if abierta { t.acento } else { t.tenue };
                let texto = if abierta { t.texto } else { t.tenue };
                z.icono(caja(x + 14.0, y + 10.0, 18.0, 18.0), '\u{f0379}', 15.0, marca);
                z.texto(caja(x + 42.0, y + 10.0, ancho - 56.0, 18.0), Align::Min, &donde, letra(13.0, texto));
                if let Some(s) = usos {
                    let dicho = if s >= 60 {
                        format!("Últimos 7 días: {}", rato(s))
                    } else {
                        "Sin usar en los últimos 7 días".to_owned()
                    };
                    z.icono(caja(x + 14.0, y + 34.0, 18.0, 18.0), '\u{f0954}', 15.0, t.tenue);
                    z.texto(caja(x + 42.0, y + 34.0, ancho - 56.0, 18.0), Align::Min, &dicho, letra(13.0, t.tenue));
                }
                y += alto + 16.0;

                if let Some(Datos::App { juegos, .. }) = datos
                    && !juegos.is_empty()
                {
                    z.texto(caja(x, y, ancho, 16.0), Align::Min, "Seguir jugando", letra(12.0, t.tenue).fuerte());
                    y += 24.0;
                    let w = (ancho - 27.0) / 4.0;
                    // Más bajas si los botones no dejan sitio.
                    let h = (w * 1.45).min(arriba_de_los_botones - y);
                    for (i, j) in juegos.iter().enumerate() {
                        let r = caja(x + i as f32 * (w + 9.0), y, w, h);
                        if let Some(foto) = p.grandes.ver(&j.caratula) {
                            let [a, b] = foto.nitida.resolution();
                            z.imagen(r, 8.0, foto.nitida.id(), cubrir(a as f32 / b.max(1) as f32, w / h.max(1.0)), 1.0);
                        }
                        self.fotos_grandes.push(j.caratula.clone());
                        if p.raton.is_some_and(|m| r.contains(m)) {
                            z.borde(r, 8.0, 2.0, t.acento);
                        }
                        let orden = Haz::Correr(j.orden.clone(), String::new());
                        self.botones.push((r, Boton::Hacer(orden)));
                    }
                }
            }
            Que::Archivo(_, carpeta) => {
                let d = match datos {
                    Some(Datos::Archivo(Some(d))) => Some(d),
                    _ => None,
                };
                let mut enseña = false;
                if let Some(ruta) = d.and_then(|d| d.imagen.as_ref()) {
                    self.fotos_grandes.push(ruta.clone());
                    if let Some(foto) = p.grandes.ver(ruta) {
                        let [a, b] = foto.nitida.resolution();
                        let proporcion = a as f32 / b.max(1) as f32;
                        let h = (ancho / proporcion).clamp(120.0, 230.0).min(arriba_de_los_botones - y - 90.0);
                        z.imagen(caja(x, y, ancho, h), 12.0, foto.nitida.id(), cubrir(proporcion, ancho / h), 1.0);
                        y += h + 14.0;
                        enseña = true;
                    }
                }
                if let Some(d) = d.filter(|d| !d.dentro.is_empty()) {
                    let alto = d.dentro.len() as f32 * 22.0 + 18.0;
                    z.rect(caja(x, y, ancho, alto), 12.0, t.sutil());
                    for (i, (nombre, es)) in d.dentro.iter().enumerate() {
                        let fila = y + 9.0 + i as f32 * 22.0;
                        let c = if *es { '\u{f024b}' } else { '\u{f0214}' };
                        z.icono(caja(x + 14.0, fila, 18.0, 22.0), c, 14.0, t.acento);
                        z.texto(caja(x + 42.0, fila, ancho - 56.0, 22.0), Align::Min, nombre, letra(12.5, t.texto));
                    }
                    y += alto + 14.0;
                    enseña = true;
                }
                if let Some(d) = d.filter(|d| !d.texto.is_empty()) {
                    let cabe = (arriba_de_los_botones - y - 110.0).clamp(40.0, 224.0);
                    let marco = caja(x, y, ancho, cabe);
                    z.rect(marco, 12.0, t.sutil());
                    let dentro = z.recortada(marco.shrink2(vec2(14.0, 10.0)));
                    for (i, l) in d.texto.lines().enumerate() {
                        let fila = caja(x + 14.0, y + 10.0 + i as f32 * 14.0, ancho - 28.0, 14.0);
                        dentro.texto(fila, Align::Min, l, letra(11.0, t.medio()));
                    }
                    y += cabe + 14.0;
                    enseña = true;
                }
                if !enseña {
                    z.rect(caja(x, y, 72.0, 72.0), 20.0, t.sutil());
                    let c = if *carpeta { '\u{f024b}' } else { '\u{f0214}' };
                    z.icono(caja(x, y, 72.0, 72.0), c, 36.0, t.acento);
                    y += 86.0;
                }
                y += parrafo(&z, t, caja(x, y, ancho, 50.0), &f.titulo, letra(17.0, t.texto).fuerte(), 3) + 6.0;
                let mut partes = Vec::new();
                if let Some(d) = d {
                    if d.carpeta {
                        partes.push(match d.cuantos {
                            0 => "Vacía".to_owned(),
                            1 => "1 elemento".to_owned(),
                            n => format!("{n} elementos"),
                        });
                    }
                    if let Some((w, h)) = d.medida {
                        partes.push(format!("{w} × {h}"));
                    }
                    if !d.carpeta {
                        partes.push(tamano(d.bytes));
                    }
                    partes.push(fecha(d.cambiado));
                }
                z.texto(caja(x, y, ancho, 18.0), Align::Min, &partes.join(" · "), letra(12.5, t.tenue));
                parrafo(&z, t, caja(x, y + 22.0, ancho, 36.0), &f.sub, letra(12.0, t.tenue), 2);
            }
            Que::Copiar(r) if f.dibujo == Dibujo::Letra('\u{f00ec}') => {
                let pedida = self.consulta_de_cuenta();
                z.texto(caja(x, y, ancho, 18.0), Align::Min, &pedida, letra(14.0, t.tenue));
                y += 26.0;
                let grande = if r.is_empty() { &f.titulo } else { r };
                let mide = (50.0 * ancho / z.mide(grande, letra(50.0, t.texto).fuerte()).max(1.0)).clamp(18.0, 50.0);
                z.texto(caja(x, y, ancho, 60.0), Align::Min, grande, letra(mide, t.texto).fuerte());
                y += 76.0;
                if !self.sumas.lista.is_empty() {
                    let ultimas: Vec<(String, String)> = self.sumas.lista.iter().take(5).cloned().collect();
                    let alto = ultimas.len() as f32 * 24.0 + 36.0;
                    z.rect(caja(x, y, ancho, alto), 12.0, t.sutil());
                    z.texto(caja(x + 14.0, y + 8.0, ancho, 18.0), Align::Min, "Últimos", letra(12.0, t.tenue).fuerte());
                    for (i, (e, r)) in ultimas.into_iter().enumerate() {
                        let fila = caja(x + 14.0, y + 30.0 + i as f32 * 24.0, ancho - 28.0, 24.0);
                        let encima = p.raton.is_some_and(|m| fila.contains(m));
                        let color = if encima { t.texto } else { t.tenue };
                        let izquierda = caja(fila.left(), fila.top(), fila.width() * 0.55, 24.0);
                        z.texto(izquierda, Align::Min, &e, letra(13.0, color));
                        let ancho_r = fila.width() * 0.42;
                        let derecha = caja(fila.right() - ancho_r, fila.top(), ancho_r, 24.0);
                        z.texto(derecha, Align::Max, &r, letra(13.0, t.texto).fuerte());
                        self.botones.push((fila, Boton::Escribir(format!("= {e}"))));
                    }
                }
            }
            _ => {
                match &f.dibujo {
                    Dibujo::Color(c) => {
                        let color = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
                        z.rect(caja(x, y, ancho, 150.0), 12.0, color(*c));
                        z.borde(caja(x, y, ancho, 150.0), 12.0, 1.0, t.filo());
                        y += 162.0;
                        let w = (ancho - 24.0) / 5.0;
                        for (i, m) in matices(*c).into_iter().enumerate() {
                            let r = caja(x + i as f32 * (w + 6.0), y, w, 34.0);
                            z.rect(r, 8.0, color(m));
                            let encima = p.raton.is_some_and(|p| r.contains(p));
                            z.borde(r, 8.0, if encima { 2.0 } else { 1.0 }, if encima { t.texto } else { t.filo() });
                            let hex = format!("#{:02x}{:02x}{:02x}", m[0], m[1], m[2]);
                            self.botones.push((r, Boton::Hacer(super::copiar(&hex))));
                        }
                        y += 48.0;
                    }
                    Dibujo::Emoji(e) => {
                        z.emoji(caja(x, y, ancho, 160.0), e, 110.0);
                        y += 174.0;
                    }
                    Dibujo::Letra(c) => {
                        z.rect(caja(x, y, 72.0, 72.0), 20.0, t.sutil());
                        z.icono(caja(x, y, 72.0, 72.0), *c, 36.0, t.acento);
                        y += 86.0;
                    }
                    Dibujo::Foto(_) => {}
                }
                y += parrafo(&z, t, caja(x, y, ancho, 80.0), &f.titulo, letra(18.0, t.texto).fuerte(), 4) + 6.0;
                parrafo(&z, t, caja(x, y, ancho, 70.0), &f.sub, letra(13.0, t.tenue), 4);
            }
        }
    }

    pub(super) fn pulsar(&mut self, b: Boton, con: &Con) {
        match b {
            Boton::Fila(f) => self.activar_fila(&f, 0, con),
            Boton::Escribir(s) => {
                self.campo.vaciar();
                self.campo.poner(&s);
                self.cambiado();
                self.rehacer(con);
            }
            Boton::Hacer(h) => self.haz.extend([h, Haz::Cerrar]),
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn suma_los_ratos_de_esos_dias() {
        let v = json!({"2026-12-29": {"kitty": {"9": 60, "10": 30}}, "2026-12-28": {"kitty": {"1": 10}},
            "2026-12-01": {"kitty": {"1": 999}}});
        let dias = ["2026-12-29".to_owned(), "2026-12-28".to_owned()];
        assert_eq!(sumar(&v, &dias)["kitty"], 100);
        assert_eq!((rato(100), rato(3600), rato(5400)), ("2 min".into(), "1 h".into(), "1 h 30 min".into()));
    }

    #[test]
    fn mira_lo_que_hay_en_un_archivo() {
        let d = std::env::temp_dir().join(format!("irishell-vista-{}", std::process::id()));
        std::fs::create_dir_all(d.join("sub")).unwrap();
        std::fs::write(d.join("a.txt"), "uno\n\tdos\n").unwrap();
        let carpeta = de_archivo(d.to_str().unwrap(), "/no").unwrap();
        assert_eq!((carpeta.cuantos, carpeta.dentro[0].clone()), (2, ("sub".to_owned(), true)));
        let texto = de_archivo(d.join("a.txt").to_str().unwrap(), "/no").unwrap();
        assert_eq!(texto.texto, "uno\n    dos");
        assert!(de_archivo("/no/existe", "/no").is_none());
        assert_eq!(direccion("/a b/ñ.png"), "file:///a%20b/%C3%B1.png");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn los_matices_van_de_oscuro_a_claro() {
        let m = matices([100, 100, 100]);
        assert_eq!((m[0][0], m[2][0]), (45, 100));
        assert!(m[4][0] > m[3][0] && m[3][0] > 100);
    }

    #[test]
    fn apunta_la_ultima_cuenta_delante() {
        let mut s = Sumas::default();
        for c in ["1+1", "2+2", "1+1"] {
            s.apuntar(c, "x");
        }
        assert_eq!(s.lista.iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["1+1", "2+2"]);
    }
}
