//! El portapapeles (SUPER+V): una tira abajo con una tarjeta por cosa copiada, dibujada como lo que es. Se escribe para
//! buscar, Tab cambia de tipo y Enter la pega donde se estaba. Es `ClipboardView.qml`, pero aparece con un fundido.

mod datos;
mod pintar;
#[cfg(test)]
mod pruebas;

use crate::animar::{Animar, Curva};
use crate::campo::Campo;
use crate::entrada::{Entrada, Pulsada, Tecla};
use crate::lanzador::plano;
use calloop::channel::Sender;
use datos::{Cosa, Fijados, Origen};
use egui::{Color32, Rect};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

use datos::Haz;
pub use datos::{Recado, carpeta_del_historial, hacer, mirar_lo_nuevo, pedir_entero, pedir_para_fijar};
pub use pintar::Con;

/// Lo que tarda en aparecer, como el lanzador.
const FUNDIDO: f64 = 0.2;
/// Lo que tarda en irse: algo menos que en venir.
const SALIDA: f64 = 0.15;
/// Lo que espera «Limpiar todo» a la segunda pulsación, y lo que se ve un recado.
const ARMADO: f64 = 3.0;
const DICE: f64 = 1.5;

#[derive(Clone, Copy, PartialEq, Default, Debug)]
enum Filtro {
    #[default]
    Todo,
    Texto,
    Imagenes,
    Enlaces,
    Colores,
    Fijados,
}

/// El nombre, su icono y cómo se llama en `status`.
const FILTROS: [(Filtro, &str, Option<char>, &str); 6] = [
    (Filtro::Todo, "Todo", None, ""),
    (Filtro::Texto, "Texto", Some('\u{f09a8}'), "text"),
    (Filtro::Imagenes, "Imágenes", Some('\u{f02e9}'), "image"),
    (Filtro::Enlaces, "Enlaces", Some('\u{f0337}'), "link"),
    (Filtro::Colores, "Colores", Some('\u{f03d8}'), "color"),
    (Filtro::Fijados, "Fijados", Some('\u{f0403}'), "pin"),
];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Clase {
    Texto,
    Imagen,
    Enlace,
    Color(Color32),
}

fn clase_de(texto: &str) -> Clase {
    if datos::es_enlace(texto) {
        return Clase::Enlace;
    }
    datos::color_de(texto).map_or(Clase::Texto, Clase::Color)
}

/// De dónde sale una tarjeta.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum De {
    Fijada(usize),
    Historial(u64),
}

#[derive(Clone, PartialEq, Debug)]
struct Fila {
    de: De,
    /// En una línea y sin pasarse de largo.
    texto: String,
    clase: Clase,
    info: String,
    proporcion: f32,
}

fn en_una_linea(t: &str) -> String {
    t.split_whitespace().flat_map(|p| [p, " "]).collect::<String>().trim_end().chars().take(400).collect()
}

/// Lo que pasa la búsqueda y el filtro: primero lo fijado.
fn filas(cosas: &[Cosa], fijados: &[String], busca: &str, filtro: Filtro) -> Vec<Fila> {
    let q = plano(busca.trim());
    let pasa = |clase: Clase, fijada: bool| match filtro {
        Filtro::Todo => true,
        Filtro::Texto => clase == Clase::Texto,
        Filtro::Imagenes => clase == Clase::Imagen,
        Filtro::Enlaces => clase == Clase::Enlace,
        Filtro::Colores => matches!(clase, Clase::Color(_)),
        Filtro::Fijados => fijada,
    };
    let arriba: Vec<String> = fijados.iter().map(|t| en_una_linea(t)).collect();
    let mut v = Vec::new();
    for (i, (entero, linea)) in fijados.iter().zip(&arriba).enumerate() {
        let clase = clase_de(linea);
        if (q.is_empty() || plano(entero).contains(&q)) && pasa(clase, true) {
            v.push(Fila { de: De::Fijada(i), texto: linea.clone(), clase, info: String::new(), proporcion: 1.0 });
        }
    }
    for c in cosas {
        let (clase, info, proporcion) = match &c.imagen {
            Some((info, p)) => (Clase::Imagen, info.clone(), *p),
            None => (clase_de(&c.texto), String::new(), 1.0),
        };
        // Lo fijado ya está arriba. Lo muy largo llega cortado.
        let repetida = c.imagen.is_none()
            && arriba.iter().any(|a| {
                *a == c.texto || (c.texto.chars().count() >= 400 && a.starts_with(c.texto.trim_end_matches('…')))
            });
        let casa = q.is_empty()
            || match c.imagen {
                Some(_) => "imagen image".contains(&q) || plano(&info).contains(&q),
                None => plano(&c.texto).contains(&q),
            };
        if !repetida && casa && pasa(clase, false) {
            v.push(Fila { de: De::Historial(c.id), texto: c.texto.clone(), clase, info, proporcion });
        }
    }
    v
}

#[derive(Default)]
pub struct Portapapeles {
    /// El monitor en el que ha salido. Sin él, no se ve.
    pub monitor: Option<String>,
    campo: Campo,
    filtro: Filtro,
    cosas: Vec<Cosa>,
    fijados: Fijados,
    filas: Vec<Fila>,
    elegida: usize,
    origenes: HashMap<u64, Origen>,
    /// Ya ha llegado el historial.
    leido: bool,
    /// Las imágenes que ya están en disco.
    en_disco: HashSet<u64>,
    /// El texto entero de una, y la que se ha pedido.
    entero: Option<(u64, String)>,
    pedido: Option<u64>,
    /// La que hay que descifrar para fijarla.
    por_fijar: Option<u64>,
    /// Cuántas veces se ha abierto.
    vez: u64,
    /// La ventana en la que se estaba es una terminal, que pega de otra manera.
    pub terminal: bool,
    armado: Option<f64>,
    dice: Option<(&'static str, f64)>,
    haz: Vec<Haz>,
    /// Lo último que se habría hecho, en las pruebas.
    ultimo: &'static str,
    pub pega: bool,
    desde: Option<f64>,
    /// Cerrado, pero aún yéndose.
    saliendo: bool,
    hasta: Option<f64>,
    visto: f32,
    /// La entrada más nueva que se ha visto en el historial.
    ultima: Option<u64>,
    // ---- lo que necesita el dibujo
    rueda: f32,
    zonas: Vec<(Rect, usize)>,
    botones: Vec<(Rect, Option<Filtro>)>,
    panel: Option<Rect>,
    an: Animar,
    /// Las imágenes y los iconos que hay que leer.
    pub miniaturas: Vec<String>,
    pub iconos: Vec<String>,
}

impl Portapapeles {
    pub fn abierto(&self) -> bool {
        self.monitor.is_some() && !self.saliendo
    }

    pub fn abrir(&mut self, monitor: String, ahora: f64, terminal: bool, manda: Sender<Recado>) {
        let (vez, ultima, ultimo) = (self.vez + 1, self.ultima, self.ultimo);
        *self = Self {
            monitor: Some(monitor),
            campo: Campo::nuevo(ahora),
            fijados: Fijados::leer(),
            origenes: datos::leer_origenes(),
            vez,
            ultima,
            ultimo,
            terminal,
            ..Self::default()
        };
        self.an.empezar(ahora);
        self.rehacer();
        datos::cargar(vez, manda);
    }

    /// Deja de atender ya; se desvanece y entonces se quita.
    pub fn cerrar(&mut self) {
        self.saliendo = self.monitor.is_some();
    }

    /// Fuera del todo, sin quedarse con nada de lo copiado.
    pub fn soltar(&mut self) {
        (self.monitor, self.saliendo) = (None, false);
        (self.cosas, self.filas) = (Vec::new(), Vec::new());
        self.fijados = Fijados::default();
        (self.entero, self.pedido) = (None, None);
        self.campo.vaciar();
    }

    /// Cuánto se ve, de 0 a 1.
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
        self.visto = Curva::Salir.en(((ahora - desde) / FUNDIDO) as f32);
        self.visto
    }

    pub fn haz(&mut self) -> Vec<Haz> {
        std::mem::take(&mut self.haz)
    }

    pub fn hecho(&mut self, h: &Haz) {
        self.ultimo = h.nombre();
    }

    /// Ha cambiado la base de `cliphist` con `clase` delante. `apunta`: nadie más lo está apuntando.
    pub fn nuevas(&mut self, clase: &str, ids: &[u64], apunta: bool, ya: f64) {
        let arriba = ids.first().copied().unwrap_or(0);
        if let Some(ultima) = self.ultima
            && arriba > ultima
            && apunta
        {
            let mut v = datos::leer_origenes();
            datos::apuntar(&mut v, ids, ultima, clase, ya);
            datos::guardar_origenes(&v);
        }
        self.ultima = Some(arriba);
    }

    pub fn llega(&mut self, r: Recado) {
        match r {
            Recado::Historial(vez, v) if vez == self.vez && self.abierto() => {
                (self.cosas, self.leido) = (v, true);
                self.rehacer();
            }
            Recado::Imagen(vez, id) if vez == self.vez => _ = self.en_disco.insert(id),
            Recado::Entero(vez, id, texto) if vez == self.vez && self.abierto() => {
                self.entero = Some((id, texto));
                self.pedido = None;
            }
            Recado::Fijar(texto) if self.abierto() => {
                let bien = self.fijados.poner(&texto);
                self.decir(if bien { "Fijado" } else { "No se puede fijar" });
                self.rehacer();
            }
            _ => {}
        }
    }

    /// La que hay que descifrar entera para enseñarla: la elegida, si es un texto y no se tiene ya.
    pub fn por_leer(&mut self) -> Option<(u64, u64)> {
        let f = self.filas.get(self.elegida).filter(|_| self.abierto() && self.pedido.is_none())?;
        let De::Historial(id) = f.de else { return None };
        if f.clase != Clase::Texto || self.entero.as_ref().is_some_and(|e| e.0 == id) {
            return None;
        }
        self.pedido = Some(id);
        Some((self.vez, id))
    }

    pub fn por_fijar(&mut self) -> Option<u64> {
        self.por_fijar.take()
    }

    pub fn pegar(&mut self, s: &str) {
        self.campo.poner(s);
        self.elegida = 0;
        self.rehacer();
    }

    fn decir(&mut self, que: &'static str) {
        // La hora se pone al pintarlo.
        self.dice = Some((que, f64::NAN));
    }

    fn rehacer(&mut self) {
        self.filas = filas(&self.cosas, &self.fijados.textos, &self.campo.texto, self.filtro);
        self.elegida = self.elegida.min(self.filas.len().saturating_sub(1));
    }

    fn filtrar(&mut self, filtro: Filtro) {
        (self.filtro, self.elegida) = (filtro, 0);
        self.rehacer();
    }

    fn mover(&mut self, d: i32) {
        let n = self.filas.len() as i32;
        self.elegida = (self.elegida as i32 + d).clamp(0, (n - 1).max(0)) as usize;
    }

    /// Lo elegido se copia, se cierra y, si se pide, se pega.
    fn elegir(&mut self, pega: bool) {
        let Some(f) = self.filas.get(self.elegida) else { return };
        let haz = match f.de {
            De::Historial(id) => Haz::Copiar(id, pega),
            De::Fijada(i) => Haz::CopiarTexto(self.fijados.textos[i].clone(), pega),
        };
        self.haz.push(haz);
        self.cerrar();
    }

    fn borrar(&mut self) {
        let Some(de) = self.filas.get(self.elegida).map(|f| f.de) else { return };
        match de {
            De::Fijada(i) => self.fijados.quitar(i),
            De::Historial(id) => {
                self.haz.push(Haz::Borrar(id));
                self.cosas.retain(|c| c.id != id);
            }
        }
        self.rehacer();
    }

    fn fijar(&mut self) {
        let Some(f) = self.filas.get(self.elegida) else { return };
        match (f.de, f.clase) {
            (De::Fijada(i), _) => {
                self.fijados.quitar(i);
                self.decir("Ya no está fijado");
                self.rehacer();
            }
            (De::Historial(_), Clase::Imagen) => self.decir("Las imágenes no se pueden fijar"),
            // La lista solo tiene el principio.
            (De::Historial(id), _) => self.por_fijar = Some(id),
        }
    }

    fn abrir_enlace(&mut self) {
        let Some(f) = self.filas.get(self.elegida).filter(|f| f.clase == Clase::Enlace) else { return };
        let haz = match f.de {
            De::Historial(id) => Haz::Abrir(id),
            De::Fijada(i) => Haz::AbrirTexto(self.fijados.textos[i].clone()),
        };
        self.haz.push(haz);
        self.cerrar();
    }

    fn limpiar(&mut self, ahora: f64) {
        if self.armado.is_none_or(|hasta| ahora >= hasta) {
            self.armado = Some(ahora + ARMADO);
            return;
        }
        self.armado = None;
        self.haz.push(Haz::Vaciar);
        self.cosas = Vec::new();
        self.rehacer();
    }

    fn tecla(&mut self, t: &Pulsada, ahora: f64) {
        // Ctrl con una letra llega como un carácter de control.
        let control = |c: char| t.control && t.texto.starts_with(c);
        let en = |f: Filtro| FILTROS.iter().position(|x| x.0 == f).unwrap_or(0);
        let otro = |d: usize| FILTROS[(en(self.filtro) + d) % FILTROS.len()].0;
        match t.cual {
            Tecla::Escape => self.cerrar(),
            // Mayús+Tab.
            Tecla::Izquierda if t.mayus => self.filtrar(otro(FILTROS.len() - 1)),
            _ if t.texto == "\t" => self.filtrar(otro(1)),
            Tecla::Izquierda | Tecla::Arriba => self.mover(-1),
            Tecla::Derecha | Tecla::Abajo => self.mover(1),
            Tecla::RePag => self.mover(-5),
            Tecla::AvPag => self.mover(5),
            _ if control('\u{10}') => self.mover(-1),
            _ if control('\u{e}') => self.mover(1),
            _ if t.texto == "\r" => {
                if !t.repetida {
                    self.elegir(!t.mayus);
                }
            }
            Tecla::Suprimir => self.borrar(),
            _ if control('\u{6}') => self.fijar(),
            _ if control('\u{f}') => self.abrir_enlace(),
            _ if control('\u{16}') => self.pega = true,
            _ => {
                let antes = self.campo.texto.clone();
                self.campo.tecla(t, ahora);
                if antes != self.campo.texto {
                    self.elegida = 0;
                    self.rehacer();
                }
            }
        }
    }

    fn atender(&mut self, e: &Entrada, ahora: f64) {
        for t in &e.teclas {
            // Lo que venga después de haberlo cerrado ya no es para aquí.
            if !self.abierto() {
                return;
            }
            self.tecla(t, ahora);
        }
        self.rueda += e.rueda;
        while self.rueda.abs() >= 1.0 {
            let d = self.rueda.signum();
            self.mover(-d as i32);
            self.rueda -= d;
        }
        for p in &e.clics {
            if let Some(b) = self.botones.iter().find(|b| b.0.contains(*p)).map(|b| b.1) {
                match b {
                    Some(f) => self.filtrar(f),
                    None => self.limpiar(ahora),
                }
            } else if let Some(i) = self.zonas.iter().find(|z| z.0.contains(*p)).map(|z| z.1) {
                self.elegida = i;
                self.elegir(true);
            } else if self.panel.is_some_and(|r| !r.contains(*p)) {
                self.cerrar();
            }
            if !self.abierto() {
                return;
            }
        }
    }

    /// Sin nada de lo copiado.
    pub fn estado(&self) -> Value {
        let filtro = FILTROS.iter().find(|f| f.0 == self.filtro).map_or("", |f| f.3);
        json!({"open": self.abierto(), "monitor": self.monitor, "filter": filtro, "count": self.filas.len(),
            "total": self.cosas.len(), "selected": self.elegida, "last": self.ultimo})
    }
}
