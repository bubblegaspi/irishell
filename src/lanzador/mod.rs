//! El lanzador: un hueco en el que escribir y, debajo, lo que casa: apps, ventanas abiertas, archivos, cuentas,
//! temporizadores, emojis y la web. Sin nada escrito, las apps que más se usan y los últimos archivos.

mod archivos;
mod buscar;
mod calculo;
mod pintar;
mod resultados;
mod uso;
mod vista;

use crate::campo::Campo;
use crate::entrada::{Entrada, Pulsada, Tecla};
use crate::entradas::{Entrada as App, Entradas};
use crate::escritorio::Escritorio;
use archivos::Archivo;
use buscar::Texto;
use egui::{Rect, Vec2};
use serde_json::{Value, json};
use uso::Uso;

pub use archivos::Respuesta;
pub use buscar::plano;
pub use calculo::calcular;
pub use vista::{Pide, Visto, leer as mirar};

/// Lo que tarda en aparecer.
const FUNDIDO: f64 = 0.2;
/// Lo que tarda en irse: algo menos que en venir.
const SALIDA: f64 = 0.15;
/// Las columnas de las apps cuando no se ha escrito nada.
const COLUMNAS: usize = 6;

/// La cuenta que se ha hecho en otro hilo: cuál era y cuánto da.
pub type Cuenta = (String, Option<String>);

/// Lo que hay que hacer fuera.
#[derive(Clone, PartialEq, Debug)]
pub enum Haz {
    /// Una orden, desde esa carpeta (o desde donde sea, si está vacía).
    Correr(Vec<String>, String),
    Enfocar(u64),
    Temporizador {
        segundos: u64,
        rotulo: String,
        pomodoro: bool,
    },
    /// Ponerla en la barra o quitarla.
    Fijar(String),
    Cerrar,
}

#[derive(Clone, PartialEq, Debug)]
enum Que {
    App(String),
    /// Una de las acciones de una app.
    Accion(String, usize),
    Ventana(u64),
    Archivo(String, bool),
    /// Lo que se copia: el resultado de una cuenta o un color. Vacío, aún no está.
    Copiar(String),
    Temporizador(u64, String, bool),
    Tarea(String),
    Hecha(String),
    Orden(String),
    Web(String),
    Emoji(String),
    /// Lo que hay que hacer directamente, en la lista de acciones de una fila.
    Haz(Vec<Haz>),
    Nada,
}

#[derive(Clone, PartialEq, Debug)]
enum Dibujo {
    /// El nombre del icono de una app, o su ruta.
    Foto(String),
    Letra(char),
    Emoji(String),
    Color([u8; 3]),
}

#[derive(Clone, PartialEq, Debug)]
struct Fila {
    que: Que,
    titulo: String,
    sub: String,
    dibujo: Dibujo,
    seccion: &'static str,
}

/// De dónde sale lo que se enseña.
pub struct Con<'a> {
    pub entradas: &'a Entradas,
    pub escritorio: &'a Escritorio,
    /// Los accesos de la barra.
    pub fijadas: &'a [String],
    pub quickshell: bool,
    pub ya: f64,
}

#[derive(Default)]
pub struct Lanzador {
    /// El monitor en el que ha salido. Sin él, no se ve.
    pub monitor: Option<String>,
    campo: Campo,
    filas: Vec<Fila>,
    elegida: usize,
    /// Cuántas de las primeras van en rejilla.
    rejilla: usize,
    /// De qué fila se están viendo las acciones.
    dentro: Option<Fila>,
    /// Lo que se escribía al entrar en ellas.
    antes: (String, usize),
    uso: Uso,
    archivos: Vec<Archivo>,
    /// De qué búsqueda son.
    archivos_de: String,
    recientes: Vec<Archivo>,
    cuenta: Option<Cuenta>,
    emojis: Vec<(String, String, Texto)>,
    manda: Option<archivos::Manda>,
    /// Cuántas veces se ha abierto.
    vez: u64,
    /// La cuenta que hay que mandar a calcular.
    pendiente: Option<String>,
    /// Lo que se ha abierto desde aquí y cuándo: su ventana no cuenta dos veces.
    abiertas: Vec<(String, f64)>,
    /// La ventana en la que se estaba es una terminal, que pega de otra manera.
    terminal: bool,
    /// Ha llegado algo de fuera: hay que rehacer la lista.
    pub rehacer: bool,
    pub pega: bool,
    haz: Vec<Haz>,
    /// Lo último que se habría hecho, en las pruebas.
    ultimo: String,
    desde: Option<f64>,
    /// Cerrado, pero aún yéndose: desde cuándo.
    saliendo: bool,
    hasta: Option<f64>,
    /// Cuánto se veía en el último cuadro.
    visto: f32,
    // ---- lo que necesita el dibujo
    desplaza: f32,
    ver: bool,
    zonas: Vec<(Rect, usize)>,
    tarjeta: Option<Rect>,
    raton: Vec2,
    an: crate::animar::Animar,
    pub fotos: Vec<String>,
    // ---- la vista previa
    /// Lo que se ha pedido leer, lo que aún hay que mandar y lo que ha llegado.
    pedido: Option<Pide>,
    pide_vista: Option<Pide>,
    visto_de: Option<Visto>,
    /// Las imágenes que enseña.
    pub fotos_grandes: Vec<String>,
    botones: Vec<(Rect, vista::Boton)>,
    /// Qué fila se está enseñando y desde cuándo, para que entre con un fundido.
    ensenada: (String, f64),
    sumas: vista::Sumas,
}

pub fn es_terminal(clase: &str) -> bool {
    let c = clase.to_ascii_lowercase();
    ["kitty", "foot", "alacritty", "wezterm", "ghostty", "konsole", "xterm", "tilix", "terminal", "ptyxis"]
        .iter()
        .any(|t| c.contains(t))
}

impl Lanzador {
    pub fn nuevo() -> Self {
        Self { uso: Uso::leer(), sumas: vista::Sumas::leer(), ..Self::default() }
    }

    pub fn abierto(&self) -> bool {
        self.monitor.is_some() && !self.saliendo
    }

    pub fn abrir(&mut self, monitor: String, ahora: f64, contesta: calloop::channel::Sender<Respuesta>, con: &Con) {
        let casa = std::env::var("HOME").unwrap_or_default();
        self.empezar(monitor, ahora, con);
        self.manda = Some(archivos::abrir(self.vez, casa.clone(), contesta));
        self.recientes = archivos::recientes(&casa, 4);
        self.rehacer(con);
    }

    fn empezar(&mut self, monitor: String, ahora: f64, con: &Con) {
        let uso = std::mem::take(&mut self.uso);
        let sumas = std::mem::take(&mut self.sumas);
        let emojis = std::mem::take(&mut self.emojis);
        let abiertas = std::mem::take(&mut self.abiertas);
        let ultimo = std::mem::take(&mut self.ultimo);
        let vez = self.vez + 1;
        *self = Self {
            monitor: Some(monitor),
            campo: Campo::nuevo(ahora),
            uso,
            sumas,
            emojis,
            abiertas,
            ultimo,
            vez,
            ..Self::default()
        };
        self.an.empezar(ahora);
        let delante = con.escritorio.enfocada();
        self.terminal = con.escritorio.ventanas.iter().any(|v| v.direccion == delante && es_terminal(&v.clase));
    }

    /// Deja de atender ya; la tarjeta se desvanece y entonces se quita.
    pub fn cerrar(&mut self) {
        self.saliendo = self.monitor.is_some();
    }

    /// Fuera del todo.
    pub fn soltar(&mut self) {
        (self.monitor, self.saliendo) = (None, false);
        // Se suelta la lista de archivos.
        self.manda = None;
        (self.filas, self.rejilla) = (Vec::new(), 0);
        self.archivos = Vec::new();
        self.dentro = None;
        (self.visto_de, self.pedido, self.pide_vista) = (None, None, None);
    }

    /// Cuánto se ve ya, de 0 a 1.
    pub fn fundido(&mut self, ahora: f64) -> f32 {
        if self.saliendo {
            let va = ((ahora - *self.hasta.get_or_insert(ahora)) / SALIDA) as f32;
            if va >= 1.0 {
                self.soltar();
                return 0.0;
            }
            // La entrada al revés: empieza despacio y acaba deprisa.
            return self.visto * (1.0 - va * va);
        }
        let desde = *self.desde.get_or_insert(ahora);
        self.visto = crate::animar::Curva::Salir.en(((ahora - desde) / FUNDIDO) as f32);
        self.visto
    }

    pub fn haz(&mut self) -> Vec<Haz> {
        std::mem::take(&mut self.haz)
    }

    /// La cuenta que hay que hacer en otro hilo.
    pub fn por_calcular(&mut self) -> Option<String> {
        self.pendiente.take()
    }

    pub fn llegan_archivos(&mut self, (vez, de, v): Respuesta) {
        if vez == self.vez && self.abierto() {
            (self.archivos_de, self.archivos, self.rehacer) = (de, v, true);
        }
    }

    pub fn llega_cuenta(&mut self, c: Cuenta) {
        (self.cuenta, self.rehacer) = (Some(c), true);
    }

    pub fn pegar(&mut self, s: &str) {
        self.campo.poner(s);
        self.cambiado();
        self.rehacer = true;
    }

    /// Ha salido una ventana: también cuenta lo que se abre por otro lado.
    pub fn ventana_nueva(&mut self, clase: &str, entradas: &Entradas, ya: f64) {
        self.abiertas.retain(|a| ya - a.1 < 20_000.0);
        let Some(e) = entradas.de_ventana(clase).filter(|e| !e.oculta) else { return };
        match self.abiertas.iter().position(|a| a.0 == e.id) {
            Some(i) => _ = self.abiertas.remove(i),
            None => self.uso.abierta(&e.id, ya),
        }
    }

    /// Las apps que salen al abrirlo, para tener sus iconos leídos de antes.
    pub fn primeras<'e>(&self, entradas: &'e Entradas, ya: f64) -> Vec<&'e App> {
        let mut v: Vec<(f64, &App)> = entradas.visibles().map(|e| (self.uso.orden(&e.id, ya), e)).collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.titulo().cmp(b.1.titulo())));
        v.into_iter().take(COLUMNAS * 2).map(|a| a.1).collect()
    }

    fn consulta(&self) -> String {
        buscar::plano(self.campo.texto.trim())
    }

    /// Ha cambiado lo escrito: lo que se pide fuera.
    fn cambiado(&mut self) {
        (self.elegida, self.desplaza, self.ver) = (0, 0.0, true);
        if self.dentro.is_some() {
            return;
        }
        let q = self.campo.texto.trim();
        let (cuenta, forzada) = match q.strip_prefix('=') {
            Some(c) => (c.trim(), true),
            None => (q, false),
        };
        if !cuenta.is_empty() && (forzada || calculo::es_cuenta(cuenta)) {
            self.pendiente = Some(cuenta.to_owned());
        }
        let archivos = match q.strip_prefix('/') {
            Some(r) => r.trim(),
            None if q.starts_with(['>', '=', ':', '?', '+']) || q.chars().count() < 2 => "",
            None => q,
        };
        if archivos.is_empty() {
            (self.archivos, self.archivos_de) = (Vec::new(), String::new());
        } else if let Some(m) = &self.manda {
            _ = m.send(archivos.to_owned());
        }
    }

    fn rehacer(&mut self, con: &Con) {
        self.rehacer = false;
        let elegida = self.filas.get(self.elegida).map(|f| f.que.clone()).filter(|_| self.elegida > 0);
        (self.filas, self.rejilla) = match &self.dentro {
            Some(f) => (self.acciones(&f.clone(), con), 0),
            None => self.resultados(con),
        };
        // Lo elegido a mano sigue elegido aunque lleguen cosas por encima.
        self.elegida = elegida.and_then(|q| self.filas.iter().position(|f| f.que == q)).unwrap_or(self.elegida);
        self.elegida = self.elegida.min(self.filas.len().saturating_sub(1));
    }

    fn mover(&mut self, dx: i32, dy: i32) {
        let n = self.filas.len();
        if n == 0 {
            return;
        }
        let (r, i) = (self.rejilla, self.elegida);
        let nueva = if i < r {
            match (dx, dy) {
                (0, -1) => i.checked_sub(COLUMNAS).unwrap_or(i),
                (0, 1) if i + COLUMNAS < r => i + COLUMNAS,
                (0, 1) if i / COLUMNAS < (r - 1) / COLUMNAS => r - 1,
                (0, 1) => r.min(n - 1),
                _ => (i as i32 + dx).clamp(0, r as i32 - 1) as usize,
            }
        } else if dy < 0 && i == r && r > 0 {
            (r - 1) / COLUMNAS * COLUMNAS
        } else {
            (i as i32 + dy).rem_euclid(n as i32) as usize
        };
        // Desde la primera, hacia arriba, a la última.
        (self.elegida, self.ver) = (nueva.min(n - 1), true);
    }

    /// `modo`: 0 es Enter, 1 con Control y 2 con Mayúsculas.
    fn activar(&mut self, i: usize, modo: u8, con: &Con) {
        let Some(f) = self.filas.get(i).cloned() else { return };
        self.activar_fila(&f, modo, con);
    }

    /// Lo que se escribe como cuenta, sin el `=` de delante.
    fn consulta_de_cuenta(&self) -> String {
        let q = self.campo.texto.trim();
        q.strip_prefix('=').unwrap_or(q).trim().to_owned()
    }

    fn activar_fila(&mut self, f: &Fila, modo: u8, con: &Con) {
        let consulta = self.consulta();
        let mut haz = Vec::new();
        match &f.que {
            Que::App(id) => {
                let Some(e) = con.entradas.de(id) else { return };
                let abierta = self.ventana_de(id, con);
                if let (0, Some(v)) = (modo, abierta) {
                    haz.push(Haz::Enfocar(v));
                } else {
                    let (orden, carpeta) = e.partes();
                    haz.push(lanzar(orden.to_vec(), carpeta, e.terminal, modo == 2));
                    self.abiertas.push((id.clone(), con.ya));
                    self.uso.abierta(id, con.ya);
                }
                self.uso.elegida(&consulta, id);
            }
            Que::Accion(id, n) => {
                let Some(e) = con.entradas.de(id) else { return };
                let Some(a) = e.acciones.get(*n) else { return };
                haz.push(lanzar(a.1.clone(), e.partes().1, e.terminal, false));
                self.abiertas.push((id.clone(), con.ya));
                self.uso.abierta(id, con.ya);
            }
            Que::Ventana(v) => haz.push(Haz::Enfocar(*v)),
            Que::Archivo(ruta, _) => {
                let abrir = |r: &str| Haz::Correr(vec!["xdg-open".into(), r.into()], String::new());
                haz.push(match modo {
                    1 => abrir(ruta.rsplit_once('/').map_or("/", |r| r.0)),
                    2 => copiar(ruta),
                    _ => abrir(ruta),
                });
            }
            Que::Copiar(t) if !t.is_empty() => {
                if f.dibujo == Dibujo::Letra('\u{f00ec}') {
                    let cuenta = self.consulta_de_cuenta();
                    self.sumas.apuntar(&cuenta, t);
                }
                haz.push(copiar(t));
            }
            Que::Copiar(_) | Que::Nada => return,
            Que::Temporizador(segundos, rotulo, pomodoro) => {
                haz.push(Haz::Temporizador { segundos: *segundos, rotulo: rotulo.clone(), pomodoro: *pomodoro });
            }
            Que::Tarea(t) => haz.push(qs_tarea("add", t)),
            Que::Hecha(id) => haz.push(qs_tarea("done", id)),
            Que::Orden(o) => haz.push(if modo == 0 {
                Haz::Correr(vec!["sh".into(), "-c".into(), o.clone()], String::new())
            } else {
                Haz::Correr(["kitty", "--hold", "sh", "-c", o].map(str::to_owned).to_vec(), String::new())
            }),
            Que::Web(url) => haz.push(Haz::Correr(vec!["xdg-open".into(), url.clone()], String::new())),
            Que::Emoji(e) => {
                if modo == 2 {
                    haz.push(copiar(e));
                } else {
                    haz.push(pegar(e, self.terminal));
                }
            }
            Que::Haz(v) => haz.extend(v.iter().cloned()),
        }
        self.haz.extend(haz);
        self.haz.push(Haz::Cerrar);
    }

    /// Entra en las acciones de la fila elegida.
    fn entrar(&mut self, con: &Con) {
        if self.dentro.is_some() {
            return;
        }
        let Some(f) = self.filas.get(self.elegida).cloned() else { return };
        if self.acciones(&f, con).len() < 2 {
            return;
        }
        self.antes = (self.campo.texto.clone(), self.elegida);
        self.campo.vaciar();
        self.dentro = Some(f);
        (self.elegida, self.desplaza) = (0, 0.0);
        self.rehacer(con);
    }

    fn salir(&mut self, con: &Con) -> bool {
        if self.dentro.take().is_none() {
            return false;
        }
        let (texto, elegida) = std::mem::take(&mut self.antes);
        self.campo.vaciar();
        self.campo.poner(&texto);
        (self.elegida, self.desplaza) = (0, 0.0);
        self.rehacer(con);
        (self.elegida, self.ver) = (elegida.min(self.filas.len().saturating_sub(1)), true);
        true
    }

    fn tecla(&mut self, t: &Pulsada, ahora: f64, con: &Con) {
        // Ctrl con una letra llega como un carácter de control.
        let control = |c: char| t.control && t.texto.starts_with(c);
        let numero = match t.cual {
            Tecla::Letra(c) if t.control => c.to_digit(10).map(|d| d as usize).filter(|d| *d > 0),
            _ => None,
        };
        match t.cual {
            Tecla::Escape => {
                if !self.salir(con) {
                    self.haz.push(Haz::Cerrar);
                }
            }
            Tecla::Arriba => self.mover(0, -1),
            Tecla::Abajo => self.mover(0, 1),
            _ if control('\u{10}') => self.mover(0, -1),
            _ if control('\u{e}') => self.mover(0, 1),
            _ if control('\u{6}') => {
                if let Some(Que::App(id)) = self.filas.get(self.elegida).map(|f| &f.que) {
                    self.haz.extend([Haz::Fijar(id.clone()), Haz::Cerrar]);
                }
            }
            _ if control('\u{16}') => {
                self.pega = true;
            }
            _ if t.texto == "\t" => self.entrar(con),
            _ if t.texto == "\r" => {
                if !t.repetida {
                    self.activar(
                        self.elegida,
                        if t.control {
                            1
                        } else if t.mayus {
                            2
                        } else {
                            0
                        },
                        con,
                    );
                }
            }
            _ if numero.is_some() => self.activar(numero.map_or(0, |n| n - 1), 0, con),
            Tecla::Izquierda | Tecla::Derecha if self.campo.texto.is_empty() && self.elegida < self.rejilla => {
                self.mover(if t.cual == Tecla::Izquierda { -1 } else { 1 }, 0);
            }
            Tecla::Borrar if self.campo.texto.is_empty() => _ = self.salir(con),
            // Mayús+Tab.
            Tecla::Izquierda if t.mayus => self.mover(0, -1),
            _ => {
                let antes = self.campo.texto.clone();
                self.campo.tecla(t, ahora);
                if antes != self.campo.texto {
                    self.cambiado();
                    self.rehacer(con);
                }
            }
        }
    }

    fn atender(&mut self, e: &Entrada, ahora: f64, con: &Con) {
        if self.rehacer {
            self.rehacer(con);
        }
        for t in &e.teclas {
            // Lo que venga después de haber elegido ya no es para aquí.
            if self.haz.contains(&Haz::Cerrar) {
                return;
            }
            self.tecla(t, ahora, con);
        }
        if e.rueda != 0.0 {
            (self.desplaza, self.ver) = (self.desplaza - e.rueda * 60.0, false);
        }
        let en = |p, zonas: &[(Rect, usize)]| zonas.iter().find(|z| z.0.contains(p)).map(|z| z.1);
        // Con el ratón quieto manda el teclado, aunque salga una fila justo debajo.
        if e.movido
            && let Some(p) = e.raton
        {
            if self.raton != Vec2::ZERO
                && (p.to_vec2() - self.raton).length() > 2.0
                && let Some(i) = en(p, &self.zonas)
            {
                self.elegida = i;
            }
            self.raton = p.to_vec2();
        }
        for p in &e.clics {
            if let Some(b) = self.botones.iter().find(|b| b.0.contains(*p)).map(|b| b.1.clone()) {
                self.pulsar(b, con);
                continue;
            }
            match en(*p, &self.zonas) {
                Some(i) => self.activar(i, 0, con),
                None if self.tarjeta.is_some_and(|t| !t.contains(*p)) => self.haz.push(Haz::Cerrar),
                None => {}
            }
        }
        for p in &e.derechos {
            if let Some(i) = en(*p, &self.zonas) {
                self.elegida = i;
                self.entrar(con);
            }
        }
    }

    pub fn hecho(&mut self, h: &Haz) {
        self.ultimo = format!("{h:?}");
    }

    pub fn estado(&self) -> Value {
        let filas: Vec<Value> = self.filas.iter().take(20).map(|f| json!([f.seccion, f.titulo, f.sub])).collect();
        json!({"open": self.abierto(), "monitor": self.monitor, "query": self.campo.texto, "selected": self.elegida,
            "rows": filas, "last": self.ultimo})
    }
}

fn copiar(t: &str) -> Haz {
    Haz::Correr(vec!["wl-copy".into(), "--".into(), t.into()], String::new())
}

/// Copia y, ya sin el lanzador delante, pega donde se estaba.
fn pegar(t: &str, terminal: bool) -> Haz {
    let teclas = if terminal { "-M ctrl -M shift v -m shift -m ctrl" } else { "-M ctrl v -m ctrl" };
    let guion = format!("wl-copy -- \"$1\"; sleep 0.15; exec wtype {teclas}");
    Haz::Correr(vec!["sh".into(), "-c".into(), guion, "sh".into(), t.into()], String::new())
}

fn qs_tarea(que: &str, con: &str) -> Haz {
    Haz::Correr(["qs", "ipc", "call", "tasks", que, con].map(str::to_owned).to_vec(), String::new())
}

/// `sin_foco`: que la ventana salga sin quitarle el teclado a la de ahora.
fn lanzar(mut orden: Vec<String>, carpeta: &str, terminal: bool, sin_foco: bool) -> Haz {
    if terminal {
        orden.insert(0, "kitty".into());
    }
    if sin_foco && !terminal {
        let una: Vec<String> = orden.iter().map(|a| format!("'{}'", a.replace('\'', "'\\''"))).collect();
        let lua = format!("hl.dsp.exec_cmd({}, {{ no_initial_focus = true }})", json!(una.join(" ")));
        orden = vec!["hyprctl".into(), "dispatch".into(), lua];
    }
    Haz::Correr(orden, carpeta.to_owned())
}

#[cfg(test)]
mod pruebas;
