//! Las notificaciones que se ven: una tarjeta por app o por conversación, arriba a la derecha y unas debajo de otras.

use crate::animar::{Animar, Curva, MEDIO, Paso};
use crate::apps::App;
use crate::campo::Campo;
use crate::color::{con_alfa, entre};
use crate::entrada::{Entrada, Tecla};
use crate::fotos::Fotos;
use crate::marcas::{self, Estilo, Tramo};
use crate::nota::Nota;
use crate::tema::Tinta;
use crate::zona::{Letra, Peso, Rico, Zona, caja, cubrir, letra};
use egui::{Align, Color32, Pos2, Rect, pos2, vec2};
use serde_json::{Value, json};
use std::collections::HashSet;

/// Alrededor de las tarjetas, para la sombra.
const SOMBRA: f32 = 24.0;
const ARRIBA: f32 = 8.0;
pub const ANCHO: u32 = 372 + SOMBRA as u32;
pub const ALTO: u32 = 900;
/// De la barra (o del borde) a la ventana: 12 hasta la primera tarjeta.
pub const SOBRE: i32 = 12 - ARRIBA as i32;
const ENTRE: f32 = 8.0;
const DENTRO: f32 = 14.0;
const REDONDEO: f32 = 16.0;
/// Las tarjetas que se ven a la vez, como mucho.
const TOPE: usize = 5;
/// Los mensajes que recuerda cada una.
const MEMORIA: usize = 30;

const ENTRAR: f32 = 0.42;
const SALIR: f32 = 0.32;
const HACER_SITIO: f32 = 0.3;
/// Cuánto hay que arrastrarla para quitarla, y cuánto para que cuente como arrastrar.
const QUITAR: f32 = 90.0;
const ARRASTRE: f32 = 8.0;
/// Discord cierra el mensaje anterior de un canal cuando llega otro. Si pasado esto no ha llegado, es que se han leído.
const GRACIA: f64 = 0.4;

/// Lo que hay que contarle a quien mandó una notificación.
pub type Vuelta = (Option<u64>, Value);

/// Lo que se puede pulsar dentro de una tarjeta.
#[derive(Clone, PartialEq)]
enum Boton {
    Accion(String),
    Responder,
    Silenciar,
}

struct Tarjeta {
    turno: u64,
    /// La más nueva, la última.
    notas: Vec<Nota>,
    ultima: f64,
    /// Desde cuándo cuenta el tiempo, y desde cuándo está parado.
    desde: f64,
    parada: Option<f64>,
    /// Desde cuándo están todas cerradas por su app.
    leida: Option<f64>,
    /// Aún no se ha pintado: entra en cuanto se pinte, que abrir la ventana tarda.
    nueva: bool,
    /// Cuándo acaba de salir.
    fuera: Option<f64>,
    x: Paso,
    crece: Paso,
    visto: Paso,
    alto: Paso,
    /// De ocupar su sitio (1) a no ocupar nada (0).
    sitio: Paso,
    /// Dónde se ha pintado, y lo que se puede pulsar.
    caja: Rect,
    botones: Vec<(Rect, Boton)>,
}

impl Tarjeta {
    fn nueva(turno: u64, n: Nota, ahora: f64) -> Self {
        Self {
            turno,
            notas: vec![n],
            ultima: ahora,
            desde: ahora,
            parada: None,
            leida: None,
            nueva: true,
            fuera: None,
            x: Paso::fijo(ANCHO as f32),
            crece: Paso::fijo(0.95),
            visto: Paso::fijo(0.0),
            alto: Paso::fijo(0.0),
            sitio: Paso::fijo(1.0),
            caja: Rect::NOTHING,
            botones: Vec::new(),
        }
    }

    fn actual(&self) -> &Nota {
        self.notas.last().expect("siempre lleva una")
    }

    fn critica(&self) -> bool {
        self.actual().critica
    }

    fn acaba(&self) -> f64 {
        let fin = if self.critica() || self.parada.is_some() { f64::INFINITY } else { self.desde + self.actual().dura };
        fin.min(self.leida.map_or(f64::INFINITY, |l| l + GRACIA))
    }

    fn queda(&self, ahora: f64) -> f32 {
        (1.0 - (self.parada.unwrap_or(ahora) - self.desde) / self.actual().dura).clamp(0.0, 1.0) as f32
    }

    fn parar(&mut self, si: bool, ahora: f64) {
        match self.parada {
            None if si => self.parada = Some(ahora),
            Some(p) if !si => (self.desde, self.parada) = (self.desde + ahora - p, None),
            _ => {}
        }
    }

    fn empezar_otra_vez(&mut self, ahora: f64) {
        (self.desde, self.ultima, self.leida) = (ahora, ahora, None);
        self.parada = self.parada.map(|_| ahora);
    }

    fn salir(&mut self, ahora: f64) {
        // Si no llegó a pintarse no hay nada que esconder.
        self.fuera = Some(if self.nueva { ahora } else { ahora + SALIR as f64 });
        self.x.ir(ANCHO as f32, ahora, SALIR, Curva::Llegar);
        self.visto.ir(0.0, ahora, SALIR, Curva::Entrar);
        self.sitio.ir(0.0, ahora, HACER_SITIO, Curva::Llegar);
    }

    fn sigue(&self, ahora: f64) -> bool {
        [&self.x, &self.crece, &self.visto, &self.alto, &self.sitio].iter().any(|p| p.sigue(ahora))
    }
}

/// Lo que se está escribiendo.
struct Respuesta {
    turno: u64,
    /// A cuál: mientras se escribe puede llegar otra.
    nota: u64,
    campo: Campo,
}

#[derive(Default)]
pub struct Notas {
    tarjetas: Vec<Tarjeta>,
    turno: u64,
    pub monitor: Option<String>,
    respuesta: Option<Respuesta>,
    animar: Animar,
    vueltas: Vec<Vuelta>,
    /// Hay que leer el portapapeles.
    pub pega: bool,
}

/// Lo que sale de pintar un cuadro.
pub struct Pintada {
    /// Cuándo hace falta otro.
    pub espera: Option<f64>,
    pub encima: bool,
}

impl Notas {
    /// `ajustes`: los de `notifications`. `monitor`: en el que se está.
    pub fn llega(&mut self, n: Nota, ajustes: &Value, monitor: Option<String>, ahora: f64) {
        // Las que ya se ven se van con la nueva a donde se esté mirando, salvo que se esté escribiendo.
        if self.monitor.is_none() || self.respuesta.is_none() {
            self.monitor = monitor.or(self.monitor.take());
        }
        if self.monitor.is_none() {
            return;
        }
        let vivas = |t: &&mut Tarjeta| t.fuera.is_none();
        // La misma otra vez: se cambia por la nueva.
        let misma = |m: &Nota| m.id == n.id && m.de == n.de && n.id != 0;
        if let Some(t) = self.tarjetas.iter_mut().filter(vivas).find(|t| t.notas.iter().any(misma)) {
            if let Some(i) = t.notas.iter().position(misma) {
                let cara = n.cara.clone().or(t.notas[i].cara.take());
                t.notas[i] = Nota { cara, ..n };
            }
            return t.empezar_otra_vez(ahora);
        }
        let junta = ajustes["group"] != false && !n.critica && !n.app.is_empty();
        let rato = ajustes["groupSeconds"].as_f64().unwrap_or(10.0).max(0.0);
        // Una conversación que aún se ve no se parte en dos por mucho que haga.
        let cabe =
            |t: &&mut Tarjeta| !t.critica() && t.actual().grupo == n.grupo && (n.es_chat() || ahora - t.ultima <= rato);
        if let Some(t) = self.tarjetas.iter_mut().rev().filter(vivas).find(cabe).filter(|_| junta) {
            t.notas.push(n);
            if t.notas.len() > MEMORIA {
                let vieja = t.notas.remove(0);
                self.vueltas.push((vieja.de, json!({ "notif": vieja.id, "do": "expire" })));
            }
            return t.empezar_otra_vez(ahora);
        }
        self.turno += 1;
        self.tarjetas.push(Tarjeta::nueva(self.turno, n, ahora));
        let vivas = self.tarjetas.iter().filter(|t| t.fuera.is_none()).count();
        let escribe = self.respuesta.as_ref().map(|r| r.turno);
        let sobran = self.tarjetas.iter().filter(|t| t.fuera.is_none() && !t.critica() && Some(t.turno) != escribe);
        let sobran: Vec<u64> = sobran.map(|t| t.turno).take(vivas.saturating_sub(TOPE)).collect();
        sobran.into_iter().for_each(|t| self.despedir(t, "expire", ahora));
    }

    pub fn cara(&mut self, de: Option<u64>, id: u64, cara: String) {
        let mut todas = self.tarjetas.iter_mut().flat_map(|t| &mut t.notas);
        if let Some(n) = todas.find(|n| n.id == id && n.de == de) {
            n.cara = Some(cara);
        }
    }

    /// La app la ha cerrado. De un chat se queda como lo que se dijo antes, mientras haya otra sin cerrar.
    pub fn cierra(&mut self, de: Option<u64>, id: u64, ahora: f64) {
        for t in self.tarjetas.iter_mut().filter(|t| t.fuera.is_none()) {
            let Some(i) = t.notas.iter().position(|n| n.id == id && n.de == de) else { continue };
            t.notas[i].cerrada = true;
            if !t.notas[i].es_chat() && t.notas.len() > 1 {
                t.notas.remove(i);
            }
            if t.notas.iter().all(|n| n.cerrada) {
                t.leida = t.leida.or(Some(if t.actual().es_chat() { ahora } else { ahora - GRACIA }));
            }
            return;
        }
    }

    /// Quien las mandó se ha ido, y ya no hay a quién contarle nada.
    pub fn perder(&mut self, de: u64, ahora: f64) {
        for t in self.tarjetas.iter_mut().filter(|t| t.fuera.is_none() && t.actual().de == Some(de)) {
            t.salir(ahora);
        }
        self.dejar_de_escribir();
    }

    pub fn sin_monitor(&mut self) {
        let vivas: Vec<u64> = self.tarjetas.iter().filter(|t| t.fuera.is_none()).map(|t| t.turno).collect();
        vivas.into_iter().for_each(|t| self.despedir(t, "expire", 0.0));
        self.tarjetas.clear();
        self.monitor = None;
    }

    fn despedir(&mut self, turno: u64, como: &str, ahora: f64) {
        let Some(t) = self.tarjetas.iter_mut().find(|t| t.turno == turno && t.fuera.is_none()) else { return };
        t.salir(ahora);
        let suyas = t.notas.iter().filter(|n| !n.cerrada);
        self.vueltas.extend(suyas.map(|n| (n.de, json!({ "notif": n.id, "do": como }))));
        self.dejar_de_escribir();
    }

    /// Si la tarjeta en la que se escribía ya no está.
    fn dejar_de_escribir(&mut self) {
        let esta = |r: &mut Respuesta| self.tarjetas.iter().any(|t| t.turno == r.turno && t.fuera.is_none());
        self.respuesta.take_if(|r| !esta(r));
    }

    pub fn vueltas(&mut self) -> Vec<Vuelta> {
        std::mem::take(&mut self.vueltas)
    }

    pub fn escribe(&self) -> bool {
        self.respuesta.is_some()
    }

    pub fn pegar(&mut self, s: &str) {
        if let Some(r) = &mut self.respuesta {
            r.campo.poner(s);
        }
    }

    pub fn proximo(&self) -> f64 {
        self.tarjetas.iter().map(|t| t.fuera.unwrap_or_else(|| t.acaba())).fold(f64::INFINITY, f64::min)
    }

    /// `true` si hay que volver a pintar.
    pub fn tic(&mut self, ahora: f64) -> bool {
        let acaban: Vec<u64> =
            self.tarjetas.iter().filter(|t| t.fuera.is_none() && t.acaba() <= ahora).map(|t| t.turno).collect();
        let hay = !acaban.is_empty();
        acaban.into_iter().for_each(|t| self.despedir(t, "expire", ahora));
        self.tarjetas.retain(|t| t.fuera.is_none_or(|f| ahora < f));
        if self.tarjetas.is_empty() {
            self.monitor = None;
        }
        hay
    }

    /// Las caras y los iconos que hacen falta.
    pub fn fotos(&self) -> HashSet<&str> {
        let ultimas = self.tarjetas.iter().flat_map(|t| t.notas.iter().rev().take(8));
        ultimas.flat_map(|n| [&n.cara, &n.icono]).filter_map(|f| f.as_deref()).collect()
    }

    /// Por dónde se puede pulsar.
    pub fn pulsable(&self) -> Option<Rect> {
        let vivas = self.tarjetas.iter().filter(|t| t.fuera.is_none() && t.caja.is_positive());
        vivas.map(|t| t.caja).reduce(Rect::union).map(|r| Rect::from_min_max(r.min.floor(), r.max.ceil()))
    }

    pub fn estado(&self) -> Value {
        let una = |t: &Tarjeta| {
            let n = t.actual();
            let r = [t.caja.left(), t.caja.top(), t.caja.width(), t.caja.height()].map(f32::round);
            json!({ "app": n.app, "title": n.titulo, "text": marcas::plano(&n.cuerpo), "count": t.notas.len(), "box": r,
                "paused": t.parada.is_some() })
        };
        let vivas: Vec<Value> = self.tarjetas.iter().filter(|t| t.fuera.is_none()).map(una).collect();
        json!({ "cards": vivas, "monitor": self.monitor, "reply": self.respuesta.as_ref().map(|r| &r.campo.texto) })
    }

    // ---- lo que se hace con ellas

    fn teclas(&mut self, e: &Entrada, ahora: f64) {
        for t in &e.teclas {
            let Some(r) = &mut self.respuesta else { return };
            match t.cual {
                Tecla::Escape => self.respuesta = None,
                Tecla::Aceptar if t.texto != " " => self.enviar(ahora),
                Tecla::Letra('v') if t.control => self.pega = true,
                _ => r.campo.tecla(t, ahora),
            }
        }
    }

    fn enviar(&mut self, ahora: f64) {
        let Some(r) = self.respuesta.take() else { return };
        let texto = r.campo.texto.trim();
        if texto.is_empty() {
            return;
        }
        let Some(t) = self.tarjetas.iter().find(|t| t.turno == r.turno) else { return };
        if let Some(n) = t.notas.iter().find(|n| n.id == r.nota) {
            self.vueltas.push((n.de, json!({ "notif": n.id, "do": "reply", "text": texto })));
        }
        self.despedir(r.turno, "dismiss", ahora);
    }

    fn pulsar(&mut self, turno: u64, donde: Pos2, ahora: f64) {
        let Some(t) = self.tarjetas.iter().find(|t| t.turno == turno) else { return };
        let boton = t.botones.iter().find(|b| b.0.contains(donde)).map(|b| b.1.clone());
        let n = t.actual();
        let accion = |a: &str| (n.de, json!({ "notif": n.id, "do": "action", "action": a }));
        match boton {
            Some(Boton::Accion(a)) => {
                let v = accion(&a);
                self.vueltas.push(v);
                self.despedir(turno, "dismiss", ahora);
            }
            Some(Boton::Responder) => {
                let ya = self.respuesta.take().is_some_and(|r| r.turno == turno);
                let nueva = Respuesta { turno, nota: n.id, campo: Campo::nuevo(ahora) };
                self.respuesta = (!ya).then_some(nueva);
            }
            Some(Boton::Silenciar) => {
                let v = json!({ "notif": n.id, "do": "mute", "key": n.grupo, "name": silenciada(n) });
                self.vueltas.push((n.de, v));
                self.despedir(turno, "dismiss", ahora);
            }
            None => {
                if n.abre && !n.cerrada {
                    let v = accion("default");
                    self.vueltas.push(v);
                }
                self.despedir(turno, "dismiss", ahora);
            }
        }
    }

    /// La que tiene ese punto encima.
    fn en(&self, p: Pos2) -> Option<u64> {
        self.tarjetas.iter().find(|t| t.fuera.is_none() && t.caja.contains(p)).map(|t| t.turno)
    }

    fn raton(&mut self, e: &Entrada, ahora: f64) {
        for p in &e.derechos {
            if let Some(t) = self.en(*p) {
                self.despedir(t, "dismiss", ahora);
            }
        }
        for (de, a) in &e.sueltas {
            let suya = |t: &&mut Tarjeta| t.fuera.is_none() && t.caja.contains(*de);
            let Some(t) = self.tarjetas.iter_mut().find(suya) else { continue };
            let (turno, lejos) = (t.turno, (a.x - de.x).max(0.0));
            if a.distance(*de) > ARRASTRE {
                // Sigue desde donde y como estaba.
                (t.x, t.visto) = (Paso::fijo(lejos), Paso::fijo(apagada(lejos)));
                if lejos > QUITAR {
                    self.despedir(turno, "dismiss", ahora);
                } else {
                    t.x.ir(0.0, ahora, 0.24, Curva::Salir);
                    t.visto.ir(1.0, ahora, 0.24, Curva::Salir);
                }
            } else if t.caja.contains(*a) {
                self.pulsar(turno, *a, ahora);
            }
        }
    }

    // ---- pintar

    /// `margen`: hasta el borde derecho de la pantalla.
    pub fn pintar(&mut self, z: &Zona, t: &Tinta, e: &Entrada, caras: &Fotos, margen: f32, ahora: f64) -> Pintada {
        self.animar.empezar(ahora);
        self.teclas(e, ahora);
        self.raton(e, ahora);
        let ancho = z.todo.width() - SOMBRA - margen;
        let arrastre = e.abajo.zip(e.raton).filter(|(a, b)| a.distance(*b) > ARRASTRE);
        let (mut y, mut encima, mut espera) = (ARRIBA, false, f64::INFINITY);
        let mut tarjetas = std::mem::take(&mut self.tarjetas);
        for c in &mut tarjetas {
            let viva = c.fuera.is_none();
            let dentro = viva && e.raton.is_some_and(|p| c.caja.contains(p));
            let arrastra = arrastre.filter(|(a, _)| viva && c.caja.contains(*a));
            let escribe = self.respuesta.as_ref().filter(|r| r.turno == c.turno);
            let parada = dentro || arrastra.is_some() || escribe.is_some();
            if viva {
                c.parar(parada, ahora);
            }
            let raton = e.raton.filter(|_| dentro && arrastra.is_none());
            let mut p = Pluma {
                z: z.clone(),
                t,
                caras,
                animar: &mut self.animar,
                turno: c.turno,
                abierta: parada,
                raton,
                apretado: e.abajo.is_some(),
                escribe,
                ahora,
                pinta: false,
                y: 0.0,
                x: 0.0,
                ancho: 0.0,
                botones: Vec::new(),
            };
            let mide = p.tarjeta(&c.notas, ancho);
            if c.nueva {
                c.nueva = false;
                c.alto = Paso::fijo(mide);
                c.x = Paso::fijo(ancho);
                c.x.ir(0.0, ahora, ENTRAR, Curva::Pasarse(0.8));
                c.crece.ir(1.0, ahora, ENTRAR, Curva::Salir);
                c.visto.ir(1.0, ahora, MEDIO, Curva::Salir);
            }
            c.alto.ir(mide, ahora, MEDIO, Curva::Salir);
            let alto = c.alto.en(ahora);
            let x = arrastra.map_or(c.x.en(ahora), |(a, b)| (b.x - a.x).max(0.0));
            let r = caja(SOMBRA + x, y, ancho, alto);
            // Donde se queda, aunque aún esté entrando o se la estén llevando.
            c.caja = if viva { caja(SOMBRA, y, ancho, alto) } else { Rect::NOTHING };
            y += (alto + ENTRE) * c.sitio.en(ahora);

            let visto = if arrastra.is_some() { apagada(x) } else { c.visto.en(ahora) };
            let zt = z.escalada(r.center(), c.crece.en(ahora)).movida(r.min.to_vec2()).opaca(visto);
            let entera = Rect::from_min_size(Pos2::ZERO, r.size());
            fondo(&zt, t, entera, c.actual());
            if !c.critica() {
                let l = (ancho - 2.0 * DENTRO - 4.0) * c.queda(ahora);
                let color = c.actual().conocida.map_or(con_alfa(t.texto, 0.2), |a| con_alfa(a.color(), 0.8));
                zt.rect(caja(DENTRO + 2.0, alto - 8.0, l, 2.0), 1.0, color);
                if viva && !parada {
                    espera = ahora; // la raya avanza en cada cuadro del monitor
                }
            }
            (p.pinta, p.y) = (true, 0.0);
            p.z = if c.alto.sigue(ahora) { zt.recortada(entera) } else { zt };
            p.raton = p.raton.map(|m| m - r.min.to_vec2());
            p.botones.clear();
            p.tarjeta(&c.notas, ancho);
            c.botones = p.botones.iter().map(|(b, que)| (b.translate(r.min.to_vec2()), que.clone())).collect();
            encima |= raton.is_some_and(|m| c.actual().abre || c.botones.iter().any(|b| b.0.contains(m)));
            if let Some(r) = escribe {
                espera = espera.min(r.campo.parpadea(ahora));
            }
            if c.sigue(ahora) {
                espera = ahora;
            }
        }
        self.tarjetas = tarjetas;
        if self.animar.sigue || !e.sueltas.is_empty() || !e.derechos.is_empty() {
            espera = ahora;
        }
        Pintada { espera: espera.is_finite().then_some(espera), encima }
    }
}

/// Cuánto se ve de una tarjeta que se han llevado hasta ahí.
fn apagada(lejos: f32) -> f32 {
    1.0 - (lejos / 220.0).min(1.0)
}

/// Cómo se llama lo que se silencia, para la lista de los ajustes.
fn silenciada(n: &Nota) -> String {
    match n.conocida {
        Some(a) if a.es_discord() && n.quien.chip != "Directo" => format!("{} ({})", n.quien.chip, a.nombre),
        Some(a) => format!("{} ({})", n.quien.autor, a.nombre),
        None => n.app.clone(),
    }
}

fn fondo(z: &Zona, t: &Tinta, r: Rect, n: &Nota) {
    let marca = n.conocida.map(App::color);
    let filo = match marca {
        _ if n.critica => t.error,
        Some(c) => con_alfa(c, 0.6),
        None => t.filo(),
    };
    if !t.cristal {
        z.sombra(r, REDONDEO, 1.0);
    }
    z.superficie(r, REDONDEO, t.vidrio(), filo);
    if let Some(c) = marca {
        // Su color entra por el lado de la cara.
        let cuanto = if t.claro { 0.16 } else { 0.24 };
        let color = |x: f32| con_alfa(c, cuanto * (1.0 - (x / (0.7 * r.width())).clamp(0.0, 1.0)));
        z.degradado(r.shrink(1.0), REDONDEO - 1.0, 0.7 * r.width(), color);
    }
}

/// Va poniendo cosas de arriba abajo. Sin `pinta`, solo mide.
struct Pluma<'a> {
    z: Zona,
    t: &'a Tinta,
    caras: &'a Fotos,
    animar: &'a mut Animar,
    turno: u64,
    /// Se ve entera: el ratón está encima, o se está escribiendo.
    abierta: bool,
    raton: Option<Pos2>,
    apretado: bool,
    escribe: Option<&'a Respuesta>,
    ahora: f64,
    pinta: bool,
    x: f32,
    y: f32,
    ancho: f32,
    botones: Vec<(Rect, Boton)>,
}

impl Pluma<'_> {
    /// Devuelve lo que mide de alto.
    fn tarjeta(&mut self, notas: &[Nota], ancho: f32) -> f32 {
        let Some(n) = notas.last() else { return 0.0 };
        self.y = DENTRO;
        let lado = match n.conocida {
            Some(a) => {
                self.cara(caja(DENTRO, DENTRO, 44.0, 44.0), a, n.cara.as_deref(), true);
                58.0
            }
            None if self.icono(caja(DENTRO, DENTRO, 36.0, 36.0), n) => 48.0,
            None => 0.0,
        };
        (self.x, self.ancho) = (DENTRO + lado, ancho - 2.0 * DENTRO - lado);
        match n.conocida {
            Some(a) => self.conversacion(a, notas, n),
            None => self.sencilla(notas, n),
        }
        self.acciones(n);
        let abajo = if n.conocida.is_some() {
            44.0
        } else if lado > 0.0 {
            36.0
        } else {
            0.0
        };
        self.y.max(DENTRO + abajo) + DENTRO + 6.0
    }

    fn rico(&self, l: Letra, marca: Option<&App>) -> Rico {
        let t = self.t;
        let mencion = marca.map_or(t.texto, |a| a.letra(t.claro));
        let enlace = if marca.is_some() { mencion } else { t.texto };
        let tapado = (!self.abierta).then(|| con_alfa(t.texto, 0.28));
        Rico { l, enlace, mencion, tenue: t.tenue, fondo: t.sutil(), tapado }
    }

    fn parrafo(&mut self, v: &[Tramo], como: &Rico, filas: usize) {
        if v.is_empty() {
            return;
        }
        self.y += self.z.rico(pos2(self.x, self.y), v, como, self.ancho, filas, self.pinta).y;
    }

    fn linea(&mut self, s: &str, l: Letra, alto: f32) {
        if self.pinta {
            self.z.texto(caja(self.x, self.y, self.ancho, alto), Align::Min, s, l);
        }
        self.y += alto;
    }

    /// La de una app cualquiera.
    fn sencilla(&mut self, notas: &[Nota], n: &Nota) {
        let t = self.t;
        let cuantas = if notas.len() > 1 { format!("{} · {}", n.app, notas.len()) } else { n.app.clone() };
        if !cuantas.is_empty() {
            self.linea(&cuantas, letra(11.0, t.tenue), 14.0);
            self.y += 3.0;
        }
        let titulo = [Tramo { texto: n.titulo.clone(), e: Estilo::default() }];
        self.parrafo(&titulo, &self.rico(letra(13.0, t.texto).fuerte(), None), 2);
        if !n.cuerpo.is_empty() {
            self.y += 3.0;
            self.parrafo(&n.cuerpo, &self.rico(letra(12.0, t.cuerpo()), None), if self.abierta { 12 } else { 4 });
        }
        if self.abierta && notas.len() > 1 {
            self.y += 6.0;
            if self.pinta {
                self.z.rect(caja(self.x, self.y, self.ancho, 1.0), 0.0, t.linea());
            }
            self.y += 5.0;
            for v in notas.iter().rev().skip(1).take(3) {
                let mut todo =
                    vec![Tramo { texto: format!("{}  ", v.titulo), e: Estilo { negrita: true, ..Default::default() } }];
                todo.extend(marcas::en_linea(&v.cuerpo));
                self.parrafo(&todo, &self.rico(letra(11.0, t.cuerpo()), None), 1);
                self.y += 3.0;
            }
        }
    }

    /// La de una app conocida. Las de los chats van como en el chat: lo último, abajo.
    fn conversacion(&mut self, a: &App, notas: &[Nota], n: &Nota) {
        let t = self.t;
        let (tinta, q) = (a.letra(t.claro), &n.quien);
        // Quién y dónde.
        let (nombre, chip) = (letra(13.0, t.texto).fuerte(), letra(11.0, tinta).de(Peso::Medio));
        let cabe = if q.chip.is_empty() { 0.0 } else { (self.z.mide(&q.chip, chip).ceil() + 15.0).min(150.0) };
        let mide = (self.z.mide(&q.autor, nombre).ceil() + 1.0).min(self.ancho - cabe - 8.0);
        if self.pinta {
            self.z.texto(caja(self.x, self.y, mide, 20.0), Align::Min, &q.autor, nombre);
            if cabe > 0.0 {
                let r = caja(self.x + mide + 8.0, self.y + 1.0, cabe, 18.0);
                self.z.rect(r, 9.0, con_alfa(a.color(), 0.26));
                self.z.texto(r.shrink2(vec2(7.0, 0.0)), Align::Min, &q.chip, chip);
            }
        }
        self.y += 20.0;
        let cuantas = match notas.len() {
            1 => String::new(),
            c => format!("{c} {}", if a.chat { "mensajes" } else { "avisos" }),
        };
        let debajo =
            [q.lugar.as_str(), &cuantas].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("  ·  ");
        if !debajo.is_empty() {
            self.linea(&debajo, letra(11.0, t.tenue), 16.0);
        }
        self.y += 4.0;

        // Lo de antes. Si hablan varios, cada vez que cambia se dice quién.
        let antes = &notas[..notas.len() - 1];
        let antes = &antes[antes.len().saturating_sub(if self.abierta { 6 } else { 2 })..];
        let varios = antes.iter().any(|v| v.quien.autor != q.autor);
        let mut anterior: Option<&str> = None;
        for v in antes {
            let mut linea = v.cuerpo.clone();
            let (x, ancho) = (self.x, self.ancho);
            if varios && anterior != Some(&v.quien.autor) {
                let quien =
                    Tramo { texto: format!("{}  ", v.quien.autor), e: Estilo { negrita: true, ..Default::default() } };
                linea.insert(0, quien);
            }
            if varios {
                if anterior != Some(&v.quien.autor) {
                    self.cara(caja(x, self.y, 15.0, 15.0), a, v.cara.as_deref(), false);
                }
                (self.x, self.ancho) = (x + 21.0, ancho - 21.0);
            }
            self.con_signo(v, letra(12.0, t.tenue), a, &marcas::en_linea(&linea), if self.abierta { 2 } else { 1 });
            (self.x, self.ancho) = (x, ancho);
            self.y += 4.0;
            anterior = Some(&v.quien.autor);
        }

        let grande = marcas::solo_emojis(&n.cuerpo) && n.signo.is_none();
        let l = letra(if grande { 26.0 } else { 12.0 }, t.texto);
        self.con_signo(n, l, a, &n.cuerpo, if self.abierta { 14 } else { 4 });
    }

    /// El texto, con su icono delante si no es algo escrito.
    fn con_signo(&mut self, n: &Nota, l: Letra, a: &App, v: &[Tramo], filas: usize) {
        let (x, ancho) = (self.x, self.ancho);
        if let Some(s) = n.signo {
            if self.pinta {
                self.z.icono(caja(x, self.y, 14.0, 15.0), s, 13.0, a.letra(self.t.claro));
            }
            (self.x, self.ancho) = (x + 20.0, ancho - 20.0);
        }
        self.parrafo(v, &self.rico(l, Some(a)), filas);
        (self.x, self.ancho) = (x, ancho);
    }

    /// Los botones de la app, el de responder y, con el ratón encima, el de silenciar la conversación.
    fn acciones(&mut self, n: &Nota) {
        let mut v: Vec<(Boton, String, Option<char>)> =
            n.botones.iter().map(|(id, s)| (Boton::Accion(id.clone()), s.clone(), None)).collect();
        if n.cerrada {
            v.clear();
        } else if n.responde {
            v.push((Boton::Responder, "Responder".into(), None));
        }
        if self.abierta && n.es_chat() && n.de.is_some() {
            let que = if n.quien.chip == "Directo" || !n.conocida.is_some_and(App::es_discord) {
                &n.quien.autor
            } else {
                &n.quien.chip
            };
            v.push((Boton::Silenciar, format!("Silenciar {que}"), Some('\u{f009b}')));
        }
        if v.is_empty() {
            return;
        }
        self.y += 8.0;
        let (mut x, l) = (self.x, letra(11.0, self.t.texto));
        for (i, (que, s, signo)) in v.into_iter().enumerate() {
            let hueco = if signo.is_some() { 18.0 } else { 0.0 };
            let w = (self.z.mide(&s, l).ceil() + 20.0 + hueco).min(self.ancho);
            if x > self.x && x + w > self.x + self.ancho {
                (x, self.y) = (self.x, self.y + 30.0);
            }
            let r = caja(x, self.y, w, 24.0);
            if self.pinta {
                let sobre = self.raton.is_some_and(|p| r.contains(p));
                let puesto = que == Boton::Responder && self.escribe.is_some();
                let c = self.animar.si((self.turno, i, "sobre"), sobre, 0.1);
                let p = self.animar.si((self.turno, i, "apretado"), puesto || sobre && self.apretado, 0.1);
                let fondo = entre(entre(self.t.sutil(), self.t.encima(), c), self.t.apretado(), p);
                self.z.rect(r, 6.0, fondo);
                if let Some(s) = signo {
                    self.z.icono(caja(x + 8.0, self.y, 14.0, 24.0), s, 13.0, self.t.medio());
                }
                self.z.texto(caja(x + 10.0 + hueco, self.y, w - 20.0 - hueco, 24.0), Align::Min, &s, l);
            }
            self.botones.push((r, que));
            x += w + 6.0;
        }
        self.y += 24.0;
        if let Some(r) = self.escribe {
            self.y += 6.0;
            self.campo(r, &n.pista);
            self.y += 30.0;
        }
    }

    /// Donde se escribe la respuesta.
    fn campo(&mut self, e: &Respuesta, pista: &str) {
        if !self.pinta {
            return;
        }
        let (t, r) = (self.t, caja(self.x, self.y, self.ancho, 30.0));
        self.z.rect(r, 6.0, t.sutil());
        self.z.borde(r, 6.0, 1.0, t.tenue);
        let pista = if pista.is_empty() { "Escribe una respuesta…" } else { pista };
        let dentro = r.shrink2(vec2(10.0, 0.0));
        e.campo.pintar(&self.z, dentro, letra(12.0, t.texto), (pista, t.tenue), true, self.ahora);
    }

    /// Redonda, con el logo en la esquina si es `grande`. Sin imagen, el logo sobre su color.
    fn cara(&self, r: Rect, a: &App, cual: Option<&str>, grande: bool) {
        if !self.pinta {
            return;
        }
        let (z, radio) = (&self.z, r.width() / 2.0);
        let Some(f) = cual.and_then(|c| self.caras.ver(c)) else {
            z.circulo(r.center(), radio, a.color());
            return z.icono(r, a.logo, r.width() * 0.45, Color32::WHITE);
        };
        z.imagen(r, radio, f.nitida.id(), cubrir(f.nitida.aspect_ratio(), 1.0), 1.0);
        if grande {
            let c = r.max + vec2(4.0 - 10.0, 4.0 - 10.0);
            z.circulo(c, 10.0, self.t.panel);
            z.circulo(c, 8.0, a.color());
            z.icono(Rect::from_center_size(c, vec2(20.0, 20.0)), a.logo, 10.0, Color32::WHITE);
        }
    }

    /// `false` si no tiene, o todavía no se ha leído.
    fn icono(&self, r: Rect, n: &Nota) -> bool {
        let Some(f) = [&n.cara, &n.icono].into_iter().flatten().find_map(|f| self.caras.ver(f)) else { return false };
        if self.pinta {
            let p = f.nitida.aspect_ratio();
            let mide = if p > 1.0 { vec2(r.width(), r.width() / p) } else { vec2(r.height() * p, r.height()) };
            let entera = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            self.z.imagen(Rect::from_center_size(r.center(), mide), 0.0, f.nitida.id(), entera, 1.0);
        }
        true
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::entrada::Pulsada;
    use crate::nota::pruebas::nota;

    struct Banco {
        n: Notas,
        ctx: egui::Context,
        caras: Fotos,
        ahora: f64,
    }

    impl Banco {
        fn nuevo() -> Self {
            let ctx = egui::Context::default();
            crate::zona::letras(&ctx);
            let (manda, _) = calloop::channel::channel();
            Self { n: Notas::default(), ctx, caras: Fotos::nuevas(crate::fotos::Clase::Caras, manda), ahora: 1.0 }
        }

        fn llega(&mut self, v: Value) {
            let mut n = nota(v);
            n.de = Some(9);
            self.n.llega(n, &Value::Null, Some("DP-3".into()), self.ahora);
        }

        fn canal(&mut self, id: u64, quien: &str, texto: &str) {
            let titulo = format!("\u{2068}{quien}\u{2069} (\u{2068}#a\u{2069}, \u{2068}B\u{2069})");
            self.llega(json!({"id": id, "app": "discord", "title": titulo, "body": texto,
                "actions": [{"id": "default", "text": "Ver"}]}));
        }

        /// Pasa un rato, pintando.
        fn pasa(&mut self, rato: f64, e: Entrada) {
            let todo = Rect::from_min_size(Pos2::ZERO, vec2(ANCHO as f32, ALTO as f32));
            let t = crate::tema::Tema::nuevo().ahora(0.0);
            let mut e = Some(e);
            for _ in 0..(rato / 0.1).round().max(1.0) as usize {
                self.ahora += 0.1;
                self.n.tic(self.ahora);
                let e = e.as_mut().map(Entrada::sacar).unwrap_or_default();
                let (n, caras, ahora) = (&mut self.n, &self.caras, self.ahora);
                let mut c = self.ctx.run_ui(egui::RawInput { screen_rect: Some(todo), ..Default::default() }, |ui| {
                    let p = ui.ctx().layer_painter(egui::LayerId::background());
                    let z = Zona { todo, p, tf: egui::emath::TSTransform::IDENTITY };
                    n.pintar(&z, &t, &e, caras, 12.0, ahora);
                });
                c.textures_delta.clear();
            }
        }

        fn cuantas(&self) -> Vec<usize> {
            self.n.tarjetas.iter().filter(|t| t.fuera.is_none()).map(|t| t.notas.len()).collect()
        }

        fn dicho(&mut self) -> Vec<Value> {
            self.n.vueltas().into_iter().map(|v| v.1).collect()
        }
    }

    #[test]
    fn se_va_a_su_hora_y_lo_cuenta() {
        let mut b = Banco::nuevo();
        b.llega(json!({"id": 1, "app": "x", "title": "hola", "timeout": 2000}));
        b.llega(json!({"id": 2, "app": "y", "title": "ojo", "critical": true}));
        b.pasa(1.5, Entrada::default());
        assert_eq!(b.cuantas(), [1, 1]);
        b.pasa(1.0, Entrada::default());
        assert_eq!((b.cuantas(), b.dicho()), (vec![1], vec![json!({"notif": 1, "do": "expire"})]));
        b.pasa(30.0, Entrada::default());
        assert!(b.cuantas() == [1] && b.n.proximo() == f64::INFINITY);
        b.n.cierra(Some(9), 2, b.ahora);
        b.pasa(1.0, Entrada::default());
        assert!(b.n.monitor.is_none() && b.dicho().is_empty());
    }

    /// Discord cierra el mensaje anterior del canal cuando llega otro, y todos cuando se leen.
    #[test]
    fn un_canal_es_una_conversacion() {
        let mut b = Banco::nuevo();
        b.canal(1, "Ana", "uno");
        b.pasa(0.5, Entrada::default());
        b.n.cierra(Some(9), 1, b.ahora);
        b.pasa(0.1, Entrada::default());
        b.canal(2, "Luis", "dos");
        b.pasa(3.0, Entrada::default());
        assert_eq!(b.cuantas(), [2]);
        b.canal(3, "Ana", "tres");
        b.n.cierra(Some(9), 2, b.ahora);
        b.pasa(3.0, Entrada::default());
        assert_eq!(b.cuantas(), [3]);
        b.n.cierra(Some(9), 3, b.ahora);
        b.pasa(0.6, Entrada::default());
        assert!(b.cuantas().is_empty() && b.dicho().is_empty());
    }

    #[test]
    fn el_raton_la_para_y_la_pulsa() {
        let mut b = Banco::nuevo();
        b.canal(1, "Ana", "hola");
        b.pasa(1.0, Entrada::default());
        let dentro = pos2(200.0, 30.0);
        for _ in 0..100 {
            b.pasa(0.1, Entrada { raton: Some(dentro), ..Default::default() });
        }
        assert_eq!(b.cuantas(), [1]);
        b.pasa(0.1, Entrada { raton: Some(dentro), sueltas: vec![(dentro, dentro)], ..Default::default() });
        let abre = json!({"notif": 1, "do": "action", "action": "default"});
        assert_eq!((b.cuantas(), b.dicho()), (vec![], vec![abre, json!({"notif": 1, "do": "dismiss"})]));
    }

    #[test]
    fn se_quita_arrastrando_o_con_el_derecho() {
        let mut b = Banco::nuevo();
        b.canal(1, "Ana", "hola");
        b.pasa(1.0, Entrada::default());
        let de = pos2(100.0, 30.0);
        b.pasa(0.5, Entrada { sueltas: vec![(de, pos2(150.0, 30.0))], ..Default::default() });
        assert!(b.cuantas() == [1] && b.dicho().is_empty());
        b.pasa(0.5, Entrada { sueltas: vec![(de, pos2(260.0, 35.0))], ..Default::default() });
        assert_eq!((b.cuantas(), b.dicho()), (vec![], vec![json!({"notif": 1, "do": "dismiss"})]));
        b.canal(2, "Ana", "hola");
        b.pasa(1.0, Entrada::default());
        b.pasa(0.1, Entrada { derechos: vec![de], ..Default::default() });
        assert_eq!(b.dicho(), [json!({"notif": 2, "do": "dismiss"})]);
    }

    #[test]
    fn responde() {
        let mut b = Banco::nuevo();
        b.llega(json!({"id": 5, "app": "telegram", "title": "Ana", "body": "hola", "reply": true}));
        b.pasa(1.0, Entrada::default());
        let t = &b.n.tarjetas[0];
        let donde = t.botones.iter().find(|x| x.1 == Boton::Responder).unwrap().0.center();
        b.pasa(0.1, Entrada { sueltas: vec![(donde, donde)], ..Default::default() });
        assert!(b.n.escribe());
        let letras = ["ñ", "a", " ", "x", "é"].map(|s| Pulsada { texto: s.into(), ..Default::default() });
        let mut teclas: Vec<Pulsada> = letras.into();
        teclas.push(Pulsada { cual: Tecla::Izquierda, ..Default::default() });
        teclas.push(Pulsada { cual: Tecla::Borrar, ..Default::default() });
        b.pasa(10.0, Entrada { teclas, ..Default::default() });
        assert_eq!(b.n.estado()["reply"], "ña é");
        let teclas = vec![Pulsada { cual: Tecla::Aceptar, texto: "\r".into(), ..Default::default() }];
        b.pasa(0.1, Entrada { teclas, ..Default::default() });
        assert_eq!(b.dicho()[0], json!({"notif": 5, "do": "reply", "text": "ña é"}));
        assert!(!b.n.escribe() && b.cuantas().is_empty());
    }

    #[test]
    fn caben_cinco_y_se_van_con_quien_las_mando() {
        let mut b = Banco::nuevo();
        for i in 1..=7 {
            b.llega(json!({"id": i, "app": format!("a{i}"), "title": "x"}));
        }
        assert_eq!((b.cuantas().len(), b.dicho().len()), (5, 2));
        b.llega(json!({"id": 7, "app": "a7", "title": "cambiada"}));
        assert_eq!((b.cuantas().len(), b.n.tarjetas.last().unwrap().actual().titulo.as_str()), (5, "cambiada"));
        b.n.perder(9, b.ahora);
        b.pasa(1.0, Entrada::default());
        assert!(b.n.tarjetas.is_empty() && b.n.monitor.is_none() && b.dicho().is_empty());
    }

    /// Con textos de todas clases, con y sin el ratón encima.
    #[test]
    fn ninguna_se_cae() {
        let mut b = Banco::nuevo();
        let largo = "palabra ".repeat(300);
        let textos =
            ["", " ", "**a** ||b||", "😀", &largo, "sinespacios".repeat(60).as_str(), "<b>x", "العربية 漢字", "\n\n\n"]
                .map(str::to_owned);
        for (i, t) in textos.iter().enumerate() {
            let app = ["discord", "x", "zapzap", ""][i % 4];
            b.llega(json!({"id": i, "app": app, "title": t, "body": t, "reply": i % 2 == 0, "critical": i % 5 == 4,
                "actions": [{"id": "a", "text": t}, {"id": "b", "text": "b"}]}));
            b.canal(100 + i as u64, t, t);
            b.pasa(0.3, Entrada { raton: Some(pos2(200.0, 40.0 * i as f32)), ..Default::default() });
        }
        assert!(b.n.pulsable().is_some());
    }
}
