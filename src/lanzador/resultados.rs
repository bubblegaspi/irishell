//! Qué filas salen con lo que se ha escrito, y en qué orden.

use super::buscar::{Texto, plano};
use super::calculo;
use super::{Archivo, COLUMNAS, Con, Dibujo, Fila, Haz, Lanzador, Que, lanzar};
use crate::entradas::Entrada;
use serde_json::Value;

const APPS: usize = 6;
/// A partir de qué nota una app casa bien, y por debajo de cuál solo se parece.
const BIEN: i32 = 700;
const PARECIDO: i32 = 360;
const VENTANAS: usize = 3;
const EMOJIS: usize = 60;

const LUPA: char = '\u{f0349}';
const ARCHIVO: char = '\u{f0214}';
const CARPETA: char = '\u{f024b}';
const WEB: char = '\u{f059f}';
const CUENTA: char = '\u{f00ec}';
const ORDEN: char = '\u{f018d}';
const RELOJ: char = '\u{f051b}';
const POMODORO: char = '\u{f09d1}';
const TAREA: char = '\u{f0415}';
const PENDIENTE: char = '\u{f0130}';
const ABRIR: char = '\u{f03cc}';
const VENTANA: char = '\u{f05af}';
const SIN_FOCO: char = '\u{f0209}';
const FIJAR: char = '\u{f0403}';
const SOLTAR: char = '\u{f0404}';
const COPIAR: char = '\u{f018f}';
const PEGAR: char = '\u{f0192}';
const AYUDA: char = '\u{f02d6}';

fn fila(que: Que, titulo: impl Into<String>, sub: impl Into<String>, dibujo: Dibujo, seccion: &'static str) -> Fila {
    Fila { que, titulo: titulo.into(), sub: sub.into(), dibujo, seccion }
}

fn con_letra(que: Que, titulo: impl Into<String>, sub: impl Into<String>, c: char, seccion: &'static str) -> Fila {
    fila(que, titulo, sub, Dibujo::Letra(c), seccion)
}

/// La carpeta en la que está, con `~` en vez de la personal.
fn donde(ruta: &str, casa: &str) -> String {
    let carpeta = ruta.rsplit_once('/').map_or("", |r| r.0);
    match carpeta.strip_prefix(casa) {
        Some(r) => format!("~{r}"),
        None => carpeta.to_owned(),
    }
}

fn de_archivo(a: &Archivo, casa: &str, seccion: &'static str) -> Fila {
    let nombre = a.ruta.rsplit('/').next().unwrap_or(&a.ruta);
    let imagen = !a.carpeta
        && ["png", "jpg", "jpeg", "webp", "svg"]
            .iter()
            .any(|e| nombre.rsplit_once('.').is_some_and(|n| n.1.eq_ignore_ascii_case(e)));
    let dibujo =
        if imagen { Dibujo::Foto(a.ruta.clone()) } else { Dibujo::Letra(if a.carpeta { CARPETA } else { ARCHIVO }) };
    fila(Que::Archivo(a.ruta.clone(), a.carpeta), nombre, donde(&a.ruta, casa), dibujo, seccion)
}

/// Lo bien que casa una app, mirando también cómo se la conoce.
fn nota_de_app(e: &Entrada, q: &str) -> Option<i32> {
    let nombre = Texto::de(e.titulo()).nota(q);
    let ingles = Texto::de(&e.nombre).nota(q);
    let orden = e.partes().0.first().map_or("", |o| o.rsplit('/').next().unwrap_or(o));
    let parte = |s: &str, peso: i32| {
        if s.is_empty() { None } else { Texto::de(s).nota(q).map(|n| n * peso / 100) }
    };
    let id = e.id.rsplit('.').next().unwrap_or(&e.id);
    let claves = e.claves.split(';').filter_map(|c| parte(c, 50)).max();
    let comentario = (q.len() >= 4 && plano(&e.comentario).contains(q)).then_some(150);
    [nombre, ingles, parte(orden, 75), parte(id, 75), parte(&e.generico, 65), claves, comentario]
        .into_iter()
        .flatten()
        .max()
}

/// El color escrito como en la web: `#5865f2`, `#fff` o `rgb(1, 2, 3)`.
pub(super) fn color(q: &str) -> Option<[u8; 3]> {
    if let Some(h) = q.strip_prefix('#') {
        if !matches!(h.len(), 3 | 6) || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let h: String = if h.len() == 3 { h.chars().flat_map(|c| [c, c]).collect() } else { h.into() };
        let n = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
        return Some([n(0)?, n(2)?, n(4)?]);
    }
    let dentro = q.strip_prefix("rgb(")?.strip_suffix(')')?;
    let v: Vec<u8> = dentro.split(',').map(|n| n.trim().parse().ok()).collect::<Option<_>>()?;
    v.try_into().ok()
}

/// Lo que va en una dirección.
fn codificar(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// `?` es Google; `?yt`, `?w` y `?gh`, los demás.
pub(super) fn web(resto: &str) -> (&'static str, &str, String) {
    let resto = resto.trim_start();
    let (primera, demas) = resto.split_once(' ').unwrap_or((resto, ""));
    let (nombre, url, texto) = match primera {
        "yt" => ("YouTube", "https://www.youtube.com/results?search_query=", demas),
        "w" => ("Wikipedia", "https://es.wikipedia.org/w/index.php?search=", demas),
        "gh" => ("GitHub", "https://github.com/search?q=", demas),
        _ => ("Google", "https://www.google.com/search?q=", resto),
    };
    let texto = texto.trim();
    (nombre, texto, format!("{url}{}", codificar(texto)))
}

impl Lanzador {
    /// La última que se miró de las de una app.
    pub(super) fn ventana_de(&self, id: &str, con: &Con) -> Option<u64> {
        let e = con.escritorio;
        let suya = |v: &&crate::escritorio::Ventana| con.entradas.de_ventana(&v.clase).is_some_and(|a| a.id == id);
        let delante = e.enfocada();
        // Si ya se está en una, a la siguiente.
        let todas: Vec<u64> = e.ventanas.iter().filter(suya).map(|v| v.direccion).collect();
        let i = todas.iter().position(|v| *v == delante);
        i.map_or(todas.first().copied(), |i| todas.get((i + 1) % todas.len()).copied())
    }

    fn de_app(&self, e: &Entrada, con: &Con, seccion: &'static str) -> Fila {
        let abierta = self.ventana_de(&e.id, con).is_some();
        let sub = match () {
            _ if abierta => "Abierta".to_owned(),
            _ if !e.generico.is_empty() && e.generico != e.titulo() => e.generico.clone(),
            _ => String::new(),
        };
        fila(Que::App(e.id.clone()), e.titulo(), sub, Dibujo::Foto(e.icono.clone()), seccion)
    }

    /// Las filas, y cuántas de las primeras van en rejilla.
    pub(super) fn resultados(&mut self, con: &Con) -> (Vec<Fila>, usize) {
        let casa = std::env::var("HOME").unwrap_or_default();
        let q = self.campo.texto.trim().to_owned();
        let mut v = Vec::new();
        if q.is_empty() {
            let apps = self.primeras(con.entradas, con.ya);
            v.extend(apps.into_iter().map(|e| self.de_app(e, con, "")));
            let rejilla = v.len();
            v.extend(self.recientes.iter().map(|a| de_archivo(a, &casa, "Recientes")));
            return (v, rejilla);
        }
        if let Some(r) = q.strip_prefix('>') {
            let r = r.trim();
            let que = if r.is_empty() { Que::Nada } else { Que::Orden(r.to_owned()) };
            let titulo = if r.is_empty() { "Escribe una orden" } else { r };
            v.push(con_letra(que, titulo, "Enter la ejecuta · Mayús+Enter, en una terminal", ORDEN, "Orden"));
        } else if let Some(r) = q.strip_prefix('=') {
            v.push(self.fila_de_cuenta(r.trim()));
        } else if let Some(r) = q.strip_prefix(':') {
            v = self.de_emojis(r.trim());
        } else if let Some(r) = q.strip_prefix('?') {
            let (nombre, texto, url) = web(r);
            let que = if texto.is_empty() { Que::Nada } else { Que::Web(url) };
            let titulo = if texto.is_empty() {
                format!("Escribe qué buscar en {nombre}")
            } else {
                format!("Buscar «{texto}» en {nombre}")
            };
            v.push(con_letra(que, titulo, "?yt · ?w · ?gh", WEB, "Web"));
        } else if let Some(r) = q.strip_prefix('+') {
            v = self.de_tareas(r.trim(), con);
        } else if let Some(r) = q.strip_prefix('/') {
            if r.trim().is_empty() {
                v.push(con_letra(Que::Nada, "Escribe el nombre de un archivo o carpeta", "", ARCHIVO, "Archivos"));
            } else {
                v.extend(self.archivos.iter().map(|a| de_archivo(a, &casa, "Archivos")));
            }
        } else {
            v = self.de_todo(&q, &casa, con);
        }
        (v, 0)
    }

    fn fila_de_cuenta(&self, cuenta: &str) -> Fila {
        let resultado = self.cuenta.as_ref().filter(|c| c.0 == cuenta).map(|c| c.1.clone());
        let (titulo, copia) = match resultado {
            Some(Some(r)) => (r.clone(), r),
            Some(None) => ("No se entiende".to_owned(), String::new()),
            None => ("…".to_owned(), String::new()),
        };
        let sub = if cuenta.is_empty() { "Escribe una cuenta" } else { "Enter la copia" };
        con_letra(Que::Copiar(copia), titulo, sub, CUENTA, "Resultado")
    }

    /// Sin prefijo: un poco de todo, con la sección de lo que mejor casa delante.
    fn de_todo(&self, q: &str, casa: &str, con: &Con) -> Vec<Fila> {
        let mut v = Vec::new();
        let plana = plano(q);
        if let Some(c) = color(q) {
            let [r, g, b] = c;
            for t in [format!("#{r:02x}{g:02x}{b:02x}"), format!("rgb({r}, {g}, {b})")] {
                v.push(fila(Que::Copiar(t.clone()), t, "Color · Enter lo copia", Dibujo::Color(c), "Resultado"));
            }
            return v;
        }
        if calculo::es_cuenta(q) {
            v.push(self.fila_de_cuenta(q));
        }
        if let Some((segundos, rotulo)) = calculo::temporizador(q) {
            let titulo = format!("Temporizador de {}", duracion(segundos));
            v.push(con_letra(Que::Temporizador(segundos, rotulo.clone(), false), titulo, rotulo, RELOJ, "Resultado"));
        } else if plana.len() >= 4 && "pomodoro".starts_with(&plana) {
            let que = Que::Temporizador(25 * 60, "Concentración".into(), true);
            v.push(con_letra(que, "Empezar un pomodoro", "25 min de trabajo, 5 de descanso", POMODORO, "Resultado"));
        }

        let mut apps: Vec<(i32, Fila)> = Vec::new();
        for e in con.entradas.visibles() {
            if let Some(n) = nota_de_app(e, &plana) {
                apps.push((n + self.uso.premio(&e.id, &plana, con.ya), self.de_app(e, con, "Apps")));
            }
            // Sus acciones («ventana privada»), solo si se pide por su nombre.
            for (i, a) in e.acciones.iter().enumerate() {
                let juntas = format!("{} {}", e.titulo(), a.0);
                let n = Texto::de(&a.0)
                    .nota(&plana)
                    .or_else(|| plana.contains(' ').then(|| Texto::de(&juntas).nota(&plana)).flatten());
                if let Some(n) = n.filter(|n| *n >= 590 && plana.len() >= 3) {
                    let que = Que::Accion(e.id.clone(), i);
                    let f = fila(que, a.0.clone(), e.titulo(), Dibujo::Foto(e.icono.clone()), "Apps");
                    apps.push((n * 7 / 10, f));
                }
            }
        }
        apps.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.titulo.cmp(&b.1.titulo)));
        // Habiendo algo que casa bien, lo que solo se parece sobra.
        if apps.first().is_some_and(|a| a.0 >= BIEN) {
            apps.retain(|a| a.0 >= PARECIDO);
        }
        apps.truncate(APPS);

        let mut ventanas: Vec<(i32, Fila)> = Vec::new();
        if plana.len() >= 2 {
            for w in &con.escritorio.ventanas {
                let Some(n) = Texto::de(&w.titulo).nota(&plana).filter(|n| *n >= 560) else { continue };
                let app = con.entradas.de_ventana(&w.clase);
                let icono = app.map_or_else(|| w.clase.to_lowercase(), |a| a.icono.clone());
                let sub =
                    format!("{}  ·  escritorio {}", app.map_or(w.clase.as_str(), |a| a.titulo()), w.nombre_espacio);
                let f = fila(Que::Ventana(w.direccion), w.titulo.clone(), sub, Dibujo::Foto(icono), "Ventanas");
                ventanas.push((n * 7 / 10, f));
            }
            ventanas.sort_by_key(|a| -a.0);
            ventanas.truncate(VENTANAS);
        }

        // De una búsqueda anterior mientras llega la de ahora, solo lo que aún casa.
        let palabras: Vec<&str> = plana.split_whitespace().collect();
        let casan: Vec<&Archivo> = self
            .archivos
            .iter()
            .filter(|a| self.archivos_de == q || palabras.iter().all(|p| plano(&a.ruta).contains(p)))
            .collect();
        let nota_archivos = casan.first().and_then(|a| Texto::de_ruta(&a.ruta).nota(&plana)).map_or(0, |n| n * 8 / 10);
        let mut ficheros: Vec<(i32, Fila)> =
            casan.iter().map(|a| (nota_archivos, de_archivo(a, casa, "Archivos"))).collect();
        // Con apps o ventanas que enseñar, los archivos no se llevan toda la lista.
        if !apps.is_empty() || !ventanas.is_empty() {
            ficheros.truncate(5);
        }

        let mut secciones = [apps, ventanas, ficheros];
        secciones.sort_by_key(|s| -s.first().map_or(0, |f| f.0));
        v.extend(secciones.into_iter().flatten().map(|f| f.1));

        let url = format!("https://www.google.com/search?q={}", codificar(q));
        v.push(con_letra(Que::Web(url), format!("Buscar «{q}» en Google"), "", LUPA, "Web"));
        v
    }

    fn de_emojis(&mut self, q: &str) -> Vec<Fila> {
        if self.emojis.is_empty() {
            let lista: Value = serde_json::from_str(include_str!("../../assets/emoji-es.json")).unwrap_or_default();
            let texto = |v: &Value| v.as_str().unwrap_or("").to_owned();
            self.emojis = lista
                .as_array()
                .into_iter()
                .flatten()
                .map(|e| (texto(&e[0]), texto(&e[1]), Texto::de(&format!("{} {}", texto(&e[1]), texto(&e[2])))))
                .collect();
        }
        let plana = plano(q);
        let mut v: Vec<(i32, usize)> = self
            .emojis
            .iter()
            .enumerate()
            .filter_map(|(i, e)| {
                if plana.is_empty() {
                    return Some((0, i));
                }
                // Por el nombre antes que por las palabras sueltas.
                let nombre = Texto::de(&e.1).nota(&plana);
                nombre.map(|n| n + 1000).or_else(|| e.2.nota(&plana).filter(|n| *n >= 560)).map(|n| (n, i))
            })
            .collect();
        v.sort_by_key(|a| (-a.0, a.1));
        let filas: Vec<Fila> = v
            .iter()
            .take(EMOJIS)
            .map(|(_, i)| {
                let e = &self.emojis[*i];
                fila(Que::Emoji(e.0.clone()), e.1.clone(), "", Dibujo::Emoji(e.0.clone()), "Emojis")
            })
            .collect();
        if filas.is_empty() {
            return vec![con_letra(Que::Nada, "Ningún emoji coincide", "", AYUDA, "Emojis")];
        }
        filas
    }

    fn de_tareas(&self, texto: &str, con: &Con) -> Vec<Fila> {
        if !con.quickshell {
            let sub = "Las lleva Quickshell, que no está en marcha";
            return vec![con_letra(Que::Nada, "No se pueden apuntar tareas", sub, AYUDA, "Tareas")];
        }
        let mut v = Vec::new();
        if !texto.is_empty() {
            v.push(con_letra(Que::Tarea(texto.to_owned()), texto, "Tarea nueva", TAREA, "Tareas"));
        }
        let donde = crate::saber::casa().join(".local/share/quickshell-tasks.json");
        let lista: Value =
            std::fs::read_to_string(donde).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let plana = plano(texto);
        for t in lista.as_array().into_iter().flatten().filter(|t| t["done"].as_f64().unwrap_or(0.0) == 0.0) {
            let (Some(id), Some(que)) = (t["id"].as_i64(), t["text"].as_str()) else { continue };
            if plana.is_empty() || plano(que).contains(&plana) {
                v.push(con_letra(Que::Hecha(id.to_string()), que, "Enter la da por hecha", PENDIENTE, "Tareas"));
            }
        }
        if v.is_empty() {
            v.push(con_letra(Que::Nada, "Escribe una tarea", "comprar pan mañana 18:00", TAREA, "Tareas"));
        }
        v
    }

    /// Todo lo que se puede hacer con una fila: la primera es lo mismo que Enter.
    pub(super) fn acciones(&self, f: &Fila, con: &Con) -> Vec<Fila> {
        let accion =
            |haz: Haz, titulo: &str, sub: &str, c: char| con_letra(Que::Haz(vec![haz]), titulo, sub, c, "Acciones");
        let mut v = Vec::new();
        match &f.que {
            Que::App(id) => {
                let Some(e) = con.entradas.de(id) else { return v };
                let (orden, carpeta) = e.partes();
                let abrir = |sin_foco| lanzar(orden.to_vec(), carpeta, e.terminal, sin_foco);
                if let Some(w) = self.ventana_de(id, con) {
                    v.push(accion(Haz::Enfocar(w), "Ir a la ventana", "Enter", VENTANA));
                    v.push(accion(abrir(false), "Abrir otra", "Ctrl+Enter", ABRIR));
                } else {
                    v.push(accion(abrir(false), "Abrir", "Enter", ABRIR));
                }
                for (i, a) in e.acciones.iter().enumerate() {
                    v.push(con_letra(Que::Accion(id.clone(), i), a.0.clone(), "", ABRIR, "Acciones"));
                }
                v.push(accion(abrir(true), "Abrir sin foco", "Mayús+Enter", SIN_FOCO));
                let fijada = con.fijadas.iter().any(|a| a == id);
                let (titulo, c) = if fijada { ("Quitar de la barra", SOLTAR) } else { ("Fijar en la barra", FIJAR) };
                v.push(accion(Haz::Fijar(id.clone()), titulo, "Ctrl+F", c));
                for w in &con.escritorio.ventanas {
                    if con.entradas.de_ventana(&w.clase).is_some_and(|a| a.id == *id) {
                        let sub = format!("escritorio {}", w.nombre_espacio);
                        v.push(fila(
                            Que::Ventana(w.direccion),
                            w.titulo.clone(),
                            sub,
                            Dibujo::Letra(VENTANA),
                            "Ventanas",
                        ));
                    }
                }
            }
            Que::Archivo(ruta, carpeta) => {
                let abrir = |r: &str| Haz::Correr(vec!["xdg-open".into(), r.into()], String::new());
                v.push(accion(abrir(ruta), "Abrir", "Enter", ABRIR));
                let arriba = ruta.rsplit_once('/').map_or("/", |r| r.0);
                v.push(accion(abrir(arriba), "Abrir su carpeta", "Ctrl+Enter", CARPETA));
                v.push(accion(super::copiar(ruta), "Copiar la ruta", "Mayús+Enter", COPIAR));
                let terminal = if *carpeta { ruta.as_str() } else { arriba };
                let kitty = Haz::Correr(vec!["kitty".into()], terminal.to_owned());
                v.push(accion(kitty, "Abrir una terminal ahí", "", ORDEN));
            }
            Que::Emoji(e) => {
                v.push(accion(super::pegar(e, self.terminal), "Pegar", "Enter", PEGAR));
                v.push(accion(super::copiar(e), "Copiar", "Mayús+Enter", COPIAR));
            }
            _ => {}
        }
        v
    }

    pub(super) fn columnas(&self) -> usize {
        COLUMNAS
    }
}

fn duracion(segundos: u64) -> String {
    let (h, m, s) = (segundos / 3600, segundos / 60 % 60, segundos % 60);
    let v: Vec<String> =
        [(h, "h"), (m, "min"), (s, "s")].iter().filter(|p| p.0 > 0).map(|p| format!("{} {}", p.0, p.1)).collect();
    v.join(" ")
}
